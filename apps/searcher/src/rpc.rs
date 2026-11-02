//! Cold-start and gap-recovery snapshots from the configured public RPC.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error as _,
    str::FromStr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, RwLock,
    },
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};
use solana_pubkey::Pubkey;

use crate::config::SnapshotRpcMode;

const TOKEN_OWNER_BATCH_SIZE: usize = 100;
const SUPPORT_ACCOUNT_BATCH_SIZE: usize = 100;
const SNAPSHOT_PAGE_ATTEMPTS: usize = 3;
const MAX_SNAPSHOT_PAGES: usize = 10_000;
const SNAPSHOT_CONTEXT_CATCHUP_TIMEOUT: Duration = Duration::from_secs(60);
const SNAPSHOT_CONTEXT_CATCHUP_POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReconciliationDiagnostics {
    pub pump_pools: usize,
    pub unsupported_pump_pools: usize,
    pub meteora_pairs: usize,
    pub matched_mints: usize,
    pub matched_pairs: usize,
    pub support_accounts: usize,
}

pub struct ReconciliationSnapshot {
    pub pump_global: AccountSnapshot,
    pub pump_pools: Vec<pump::PumpPoolDirectorySnapshot>,
    pub meteora_pairs: Vec<meteora::MeteoraPairDirectorySnapshot>,
    pub context_slot: u64,
    pub diagnostics: ReconciliationDiagnostics,
}

pub struct SupportReconciliationSnapshot {
    pub accounts: Vec<AccountSnapshot>,
    pub support_accounts: Vec<Address>,
    pub context_slot: u64,
}

#[derive(Debug, Eq, PartialEq)]
struct BootstrapPlan {
    target_mints: Vec<Address>,
    matched_pair_addresses: Vec<Address>,
}

#[derive(Clone, Debug)]
struct DirectoryBaseline {
    pump_pools: Vec<pump::PumpPoolDirectorySnapshot>,
    meteora_pairs: Vec<meteora::MeteoraPairDirectorySnapshot>,
    context_slot: u64,
}

#[derive(Clone)]
pub struct RpcReconciler {
    endpoint: String,
    snapshot_endpoint: String,
    snapshot_rpc_mode: SnapshotRpcMode,
    snapshot_page_size: usize,
    client: Client,
    snapshot_client: Client,
    request_id: Arc<AtomicU64>,
    directory_baseline: Arc<RwLock<Option<Arc<DirectoryBaseline>>>>,
}

impl RpcReconciler {
    /// Creates a redacting RPC reconciler with a bounded timeout.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying HTTP client cannot be configured.
    pub fn new(
        endpoint: String,
        snapshot_endpoint: String,
        timeout: Duration,
        snapshot_timeout: Duration,
        snapshot_rpc_mode: SnapshotRpcMode,
        snapshot_page_size: usize,
    ) -> Result<Self> {
        if !(1..=10_000).contains(&snapshot_page_size) {
            return Err(anyhow!("snapshot page size must be between 1 and 10000"));
        }
        let client = Client::builder()
            .timeout(timeout)
            .build()
            .context("failed to configure RPC client")?;
        let snapshot_client = Client::builder()
            .timeout(snapshot_timeout)
            .build()
            .context("failed to configure snapshot RPC client")?;
        Ok(Self {
            endpoint,
            snapshot_endpoint,
            snapshot_rpc_mode,
            snapshot_page_size,
            client,
            snapshot_client,
            request_id: Arc::new(AtomicU64::new(1)),
            directory_baseline: Arc::new(RwLock::new(None)),
        })
    }

    /// Builds only the compact cross-DEX directory required before live
    /// observation. Execution accounts are deliberately left for warm-set
    /// materialization.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, decoding, or relationship failures.
    #[allow(clippy::too_many_lines)] // Keep the fenced snapshot stages visible in one auditable path.
    pub async fn bootstrap(&self) -> Result<ReconciliationSnapshot> {
        let mut stage_started = Instant::now();
        let fence_slot = self.snapshot_slot().await?;
        let global = pump_global_config_address();
        let (global_slot, mut global_accounts) = self
            .snapshot_accounts(vec![global], None, Some(fence_slot))
            .await?;
        if global_accounts.len() != 1 || pump::parse_global_config(&global_accounts[0]).is_err() {
            return Err(anyhow!("Pump global config is missing or incompatible"));
        }
        let pump_global = global_accounts
            .pop()
            .ok_or_else(|| anyhow!("Pump global config is missing"))?;
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            "snapshot stage completed: Pump global"
        );
        stage_started = Instant::now();

        if self.snapshot_rpc_mode == SnapshotRpcMode::HeliusV2 {
            if let Some(baseline) = self.directory_baseline()? {
                return self
                    .bootstrap_from_directory_baseline(
                        pump_global,
                        global_slot,
                        fence_slot,
                        baseline,
                    )
                    .await;
            }
        }

        let (pump_slot, pump_accounts) = self
            .program_accounts(
                pump::program_id(),
                pump::POOL_DISCRIMINATOR,
                pump::POOL_DIRECTORY_PREFIX_LEN,
                None,
                fence_slot,
                &[(pump::POOL_QUOTE_MINT_OFFSET, wsol_address())],
            )
            .await
            .map_err(|error| anyhow!("Pump WSOL pool directory snapshot failed: {error}"))?;
        let mut pump_pools = Vec::with_capacity(pump_accounts.len());
        let mut unsupported_pump_pools = 0_usize;
        for account in pump_accounts {
            match pump::parse_pool_directory(&account) {
                Ok(pool) => {
                    pump_pools.push(pool);
                }
                Err(_) => {
                    unsupported_pump_pools = unsupported_pump_pools.saturating_add(1);
                }
            }
        }
        if pump_pools.is_empty() {
            return Err(anyhow!(
                "Pump WSOL pool directory contains no compatible account"
            ));
        }
        let pump_pool_count = pump_pools.len();
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            compatible_pump_pools = pump_pools.len(),
            unsupported_pump_pools,
            "snapshot stage completed: Pump WSOL directory"
        );
        stage_started = Instant::now();

        let (meteora_directory_slot, meteora_directory_accounts) = self
            .meteora_wsol_directory_accounts(fence_slot)
            .await
            .map_err(|error| anyhow!("Meteora WSOL directory snapshot failed: {error}"))?;
        let meteora_directory = meteora_directory_accounts
            .iter()
            .map(meteora::parse_pair_directory)
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("filtered Meteora pair snapshot is incompatible")?;
        let meteora_pair_count = meteora_directory.len();
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            meteora_wsol_pairs = meteora_directory.len(),
            "snapshot stage completed: Meteora WSOL directory"
        );
        stage_started = Instant::now();

        let plan = build_bootstrap_plan(&pump_pools, &meteora_directory);
        let targets: BTreeSet<_> = plan.target_mints.iter().copied().collect();
        let matched_pairs: Vec<_> = meteora_directory
            .iter()
            .copied()
            .filter(|pair| {
                target_mint_for_directory_pair(pair).is_some_and(|target| targets.contains(&target))
            })
            .collect();
        let matched_pair_addresses: BTreeSet<_> =
            plan.matched_pair_addresses.iter().copied().collect();
        if matched_pairs.len() != matched_pair_addresses.len()
            || matched_pairs
                .iter()
                .any(|pair| !matched_pair_addresses.contains(&pair.address))
        {
            return Err(anyhow!("matched Meteora directory join is incomplete"));
        }
        let matched_pumps: Vec<_> = pump_pools
            .iter()
            .copied()
            .filter(|pool| targets.contains(&pool.base_mint))
            .collect();
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            matched_mints = plan.target_mints.len(),
            matched_pairs = matched_pairs.len(),
            "snapshot stage completed: cross-DEX relationship join"
        );
        let directory_context_slot = pump_slot.max(meteora_directory_slot);
        self.replace_directory_baseline(DirectoryBaseline {
            pump_pools,
            meteora_pairs: meteora_directory,
            context_slot: directory_context_slot,
        })?;
        let context_slot = global_slot.max(directory_context_slot);
        Ok(ReconciliationSnapshot {
            pump_global,
            pump_pools: matched_pumps,
            meteora_pairs: matched_pairs,
            context_slot,
            diagnostics: ReconciliationDiagnostics {
                pump_pools: pump_pool_count,
                unsupported_pump_pools,
                meteora_pairs: meteora_pair_count,
                matched_mints: plan.target_mints.len(),
                matched_pairs: plan.matched_pair_addresses.len(),
                support_accounts: 0,
            },
        })
    }

    fn directory_baseline(&self) -> Result<Option<Arc<DirectoryBaseline>>> {
        self.directory_baseline
            .read()
            .map(|baseline| baseline.clone())
            .map_err(|_| anyhow!("directory baseline cache lock is poisoned"))
    }

    #[must_use]
    pub fn has_directory_baseline(&self, completed_slot: u64) -> bool {
        self.directory_baseline.read().is_ok_and(|baseline| {
            baseline
                .as_ref()
                .is_some_and(|baseline| baseline.context_slot <= completed_slot)
        })
    }

    #[must_use]
    pub fn directory_baseline_slot(&self) -> Option<u64> {
        self.directory_baseline
            .read()
            .ok()
            .and_then(|baseline| baseline.as_ref().map(|baseline| baseline.context_slot))
    }

    /// Rebuild the intersection from the complete cached directory and applied
    /// updates. Unchanged, previously unjoined pools must not be forgotten.
    ///
    /// # Errors
    /// Returns an error when a full in-process baseline is unavailable.
    pub fn merge_replayed_directory(
        &self,
        pumps: Vec<pump::PumpPoolDirectorySnapshot>,
        pairs: Vec<meteora::MeteoraPairDirectorySnapshot>,
        context_slot: u64,
    ) -> Result<crate::universe::MarketUniverse> {
        let baseline = self
            .directory_baseline()?
            .ok_or_else(|| anyhow!("complete runtime directory baseline unavailable"))?;
        let pump_pools = merge_pump_directory(&baseline.pump_pools, pumps);
        let meteora_pairs = merge_meteora_directory(&baseline.meteora_pairs, pairs);
        let universe = crate::universe::MarketUniverse::from_directories(
            &pump_pools,
            &meteora_pairs,
            wsol_address(),
        );
        // Keep newly observed unjoined pools in the full baseline too. The
        // compact universe alone cannot preserve a partner for a future join.
        self.replace_directory_baseline(DirectoryBaseline {
            pump_pools,
            meteora_pairs,
            context_slot,
        })?;
        Ok(universe)
    }

    fn replace_directory_baseline(&self, baseline: DirectoryBaseline) -> Result<()> {
        *self
            .directory_baseline
            .write()
            .map_err(|_| anyhow!("directory baseline cache lock is poisoned"))? =
            Some(Arc::new(baseline));
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    async fn bootstrap_from_directory_baseline(
        &self,
        pump_global: AccountSnapshot,
        global_slot: u64,
        fence_slot: u64,
        baseline: Arc<DirectoryBaseline>,
    ) -> Result<ReconciliationSnapshot> {
        let changed_since_slot = baseline.context_slot.saturating_sub(1);
        let stage_started = Instant::now();
        let (pump_slot, changed_pump_accounts) = self
            .program_accounts_helius_v2(
                pump::program_id(),
                pump::POOL_DISCRIMINATOR,
                pump::POOL_DIRECTORY_PREFIX_LEN,
                None,
                fence_slot,
                &[(pump::POOL_QUOTE_MINT_OFFSET, wsol_address())],
                Some(changed_since_slot),
            )
            .await
            .map_err(|error| anyhow!("Pump directory incremental snapshot failed: {error}"))?;
        let mut unsupported_pump_pools = 0_usize;
        let changed_pump_count = changed_pump_accounts.len();
        let mut changed_pump_pools = Vec::with_capacity(changed_pump_count);
        for account in changed_pump_accounts {
            match pump::parse_pool_directory(&account) {
                Ok(pool) => {
                    changed_pump_pools.push(pool);
                }
                Err(_) => {
                    unsupported_pump_pools = unsupported_pump_pools.saturating_add(1);
                }
            }
        }
        let pump_pools = merge_pump_directory(&baseline.pump_pools, changed_pump_pools);
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            changed_pump_pools = changed_pump_count,
            compatible_pump_pools = pump_pools.len(),
            "incremental directory stage completed: Pump"
        );

        let stage_started = Instant::now();
        let (meteora_slot, changed_meteora_accounts) = self
            .meteora_wsol_directory_accounts_helius_v2(fence_slot, Some(changed_since_slot))
            .await
            .map_err(|error| anyhow!("Meteora directory incremental snapshot failed: {error}"))?;
        let changed_meteora_pairs = changed_meteora_accounts
            .iter()
            .map(meteora::parse_pair_directory)
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("incremental Meteora pair snapshot is incompatible")?;
        let changed_meteora_count = changed_meteora_pairs.len();
        let meteora_directory =
            merge_meteora_directory(&baseline.meteora_pairs, changed_meteora_pairs);
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            changed_meteora_pairs = changed_meteora_count,
            meteora_wsol_pairs = meteora_directory.len(),
            "incremental directory stage completed: Meteora"
        );

        let stage_started = Instant::now();
        let plan = build_bootstrap_plan(&pump_pools, &meteora_directory);
        let targets: BTreeSet<_> = plan.target_mints.iter().copied().collect();
        let matched_pairs: Vec<_> = meteora_directory
            .iter()
            .copied()
            .filter(|pair| {
                target_mint_for_directory_pair(pair).is_some_and(|target| targets.contains(&target))
            })
            .collect();
        let matched_pair_addresses: BTreeSet<_> =
            plan.matched_pair_addresses.iter().copied().collect();
        if matched_pairs.len() != matched_pair_addresses.len()
            || matched_pairs
                .iter()
                .any(|pair| !matched_pair_addresses.contains(&pair.address))
        {
            return Err(anyhow!("incremental Meteora directory join is incomplete"));
        }
        let matched_pumps: Vec<_> = pump_pools
            .iter()
            .copied()
            .filter(|pool| targets.contains(&pool.base_mint))
            .collect();
        let directory_context_slot = baseline.context_slot.max(pump_slot).max(meteora_slot);
        let pump_pool_count = pump_pools.len();
        let meteora_pair_count = meteora_directory.len();
        self.replace_directory_baseline(DirectoryBaseline {
            pump_pools,
            meteora_pairs: meteora_directory,
            context_slot: directory_context_slot,
        })?;
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            matched_mints = plan.target_mints.len(),
            matched_pairs = matched_pairs.len(),
            "incremental directory relationship join completed"
        );
        Ok(ReconciliationSnapshot {
            pump_global,
            pump_pools: matched_pumps,
            meteora_pairs: matched_pairs,
            context_slot: global_slot.max(directory_context_slot),
            diagnostics: ReconciliationDiagnostics {
                pump_pools: pump_pool_count,
                unsupported_pump_pools,
                meteora_pairs: meteora_pair_count,
                matched_mints: plan.target_mints.len(),
                matched_pairs: plan.matched_pair_addresses.len(),
                support_accounts: 0,
            },
        })
    }

    /// Fetches current account data behind an optional slot fence. This is the
    /// bounded primitive used by warm-route materialization.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, context-fence, or malformed responses.
    pub async fn accounts(
        &self,
        addresses: Vec<Address>,
        prefix_len: Option<usize>,
        min_context_slot: Option<u64>,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        self.accounts_with(
            &self.client,
            &self.endpoint,
            addresses,
            prefix_len,
            min_context_slot,
        )
        .await
    }

    /// Reads one complete, immutable confirmed cohort for background prewarm.
    /// Never batches across banks or changes the ordinary RPC endpoint.
    /// # Errors
    /// Rejects oversized cohorts, malformed responses and unmet installation fences.
    pub async fn confirmed_accounts(
        &self,
        addresses: &BTreeSet<Address>,
        minimum: u64,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        if addresses.is_empty() || addresses.len() > 100 {
            return Err(anyhow!("prewarm cohort must contain 1..=100 accounts"));
        }
        let keys: Vec<_> = addresses.iter().map(ToString::to_string).collect();
        let result = self.call_with_limit(&self.client, &self.endpoint, "getMultipleAccounts",
            json!([keys, {"commitment":"confirmed", "encoding":"base64", "minContextSlot":minimum}]), Some(4 * 1024 * 1024)).await?;
        let slot = response_context_slot(&result)?;
        validate_context_fence(slot, Some(minimum))?;
        let values = result["value"]
            .as_array()
            .ok_or_else(|| anyhow!("prewarm values missing"))?;
        if values.len() != addresses.len() {
            return Err(anyhow!("prewarm value count mismatch"));
        }
        let mut accounts = Vec::new();
        for (address, value) in addresses.iter().zip(values) {
            if value.is_null() {
                continue;
            }
            let account = parse_account(*address, value, slot)?;
            if account.data.len() > 16 * 1024 {
                return Err(anyhow!("prewarm account exceeds size bound"));
            }
            accounts.push(account);
        }
        Ok((slot, accounts))
    }

    /// Fetches and classifies the owner of one account.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, or malformed-response failures.
    pub async fn account_owner(&self, address: Address) -> Result<Option<Address>> {
        Ok(self
            .account_owners(vec![address], None)
            .await?
            .1
            .into_iter()
            .next()
            .map(|(_, owner)| owner))
    }

    /// Fetches only newly required Meteora support accounts behind a slot fence.
    ///
    /// Missing derived PDAs are valid and remain represented by the complete
    /// `support_accounts` dependency set. Any returned account outside the
    /// pinned BinArray/bitmap layouts fails closed.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, context-fence, or layout failures.
    pub async fn support_snapshot(
        &self,
        fetch_addresses: Vec<Address>,
        mut support_accounts: Vec<Address>,
        min_context_slot: u64,
    ) -> Result<SupportReconciliationSnapshot> {
        support_accounts.sort_unstable();
        support_accounts.dedup();
        let expected: BTreeSet<_> = support_accounts.iter().copied().collect();
        if fetch_addresses
            .iter()
            .any(|address| !expected.contains(address))
        {
            return Err(anyhow!(
                "support snapshot request exceeds the dependency set"
            ));
        }
        let (context_slot, accounts) = self
            .accounts_with(
                &self.client,
                &self.endpoint,
                fetch_addresses,
                Some(meteora::SUPPORT_ACCOUNT_PREFIX_LEN),
                Some(min_context_slot),
            )
            .await?;
        if accounts.iter().any(|account| {
            account.owner != meteora::program_id()
                || meteora::parse_bin_array(account).is_err()
                    && meteora::parse_bitmap_extension(account).is_err()
                || !expected.contains(&account.address)
        }) {
            return Err(anyhow!("support snapshot contains an incompatible account"));
        }
        Ok(SupportReconciliationSnapshot {
            accounts,
            support_accounts,
            context_slot,
        })
    }

    async fn account_owners(
        &self,
        addresses: Vec<Address>,
        min_context_slot: Option<u64>,
    ) -> Result<(u64, Vec<(Address, Address)>)> {
        self.account_owners_with(&self.client, &self.endpoint, addresses, min_context_slot)
            .await
    }

    async fn account_owners_with(
        &self,
        client: &Client,
        endpoint: &str,
        addresses: Vec<Address>,
        min_context_slot: Option<u64>,
    ) -> Result<(u64, Vec<(Address, Address)>)> {
        let mut output = Vec::with_capacity(addresses.len());
        let mut context_slot = min_context_slot.unwrap_or_default();
        for chunk in addresses.chunks(TOKEN_OWNER_BATCH_SIZE) {
            let keys: Vec<_> = chunk.iter().map(ToString::to_string).collect();
            let config = account_read_config(Some(0), min_context_slot);
            let result = self
                .call_with_client(
                    client,
                    endpoint,
                    "getMultipleAccounts",
                    json!([keys, config]),
                )
                .await?;
            let slot = response_context_slot(&result)?;
            validate_context_fence(slot, min_context_slot)?;
            context_slot = context_slot.max(slot);
            let values = result["value"]
                .as_array()
                .ok_or_else(|| anyhow!("getMultipleAccounts result is missing values"))?;
            if values.len() != chunk.len() {
                return Err(anyhow!("getMultipleAccounts result length mismatch"));
            }
            for (address, account) in chunk.iter().zip(values) {
                let Some(owner) = account.get("owner").and_then(Value::as_str) else {
                    continue;
                };
                output.push((*address, owner.parse()?));
            }
        }
        Ok((context_slot, output))
    }

    async fn snapshot_accounts(
        &self,
        addresses: Vec<Address>,
        prefix_len: Option<usize>,
        min_context_slot: Option<u64>,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        self.accounts_with(
            &self.snapshot_client,
            &self.snapshot_endpoint,
            addresses,
            prefix_len,
            min_context_slot,
        )
        .await
    }

    async fn accounts_with(
        &self,
        client: &Client,
        endpoint: &str,
        addresses: Vec<Address>,
        prefix_len: Option<usize>,
        min_context_slot: Option<u64>,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        let mut context_slot = min_context_slot.unwrap_or_default();
        let mut output = Vec::new();
        for chunk in addresses.chunks(SUPPORT_ACCOUNT_BATCH_SIZE) {
            let keys: Vec<_> = chunk.iter().map(ToString::to_string).collect();
            let config = account_read_config(prefix_len, min_context_slot);
            let result = self
                .call_with_client(
                    client,
                    endpoint,
                    "getMultipleAccounts",
                    json!([keys, config]),
                )
                .await?;
            let slot = response_context_slot(&result)?;
            validate_context_fence(slot, min_context_slot)?;
            context_slot = context_slot.max(slot);
            let values = result["value"]
                .as_array()
                .ok_or_else(|| anyhow!("getMultipleAccounts result is missing values"))?;
            if values.len() != chunk.len() {
                return Err(anyhow!("getMultipleAccounts result length mismatch"));
            }
            for (address, account) in chunk.iter().zip(values) {
                if account.is_null() {
                    continue;
                }
                output.push(parse_account(*address, account, slot)?);
            }
        }
        Ok((context_slot, output))
    }

    async fn program_accounts(
        &self,
        program: Address,
        discriminator: [u8; 8],
        prefix_len: usize,
        data_size: Option<usize>,
        min_context_slot: u64,
        additional_filters: &[(usize, Address)],
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        if self.snapshot_rpc_mode == SnapshotRpcMode::HeliusV2 {
            return self
                .program_accounts_helius_v2(
                    program,
                    discriminator,
                    prefix_len,
                    data_size,
                    min_context_slot,
                    additional_filters,
                    None,
                )
                .await;
        }
        let config = program_accounts_config(
            discriminator,
            prefix_len,
            data_size,
            min_context_slot,
            additional_filters,
        );
        let result = self
            .call_with_client(
                &self.snapshot_client,
                &self.snapshot_endpoint,
                "getProgramAccounts",
                json!([program.to_string(), config]),
            )
            .await?;
        let (slot, accounts) = parse_program_accounts(&result)?;
        validate_context_fence(slot, Some(min_context_slot))?;
        Ok((slot, accounts))
    }

    #[allow(clippy::too_many_arguments)]
    async fn program_accounts_helius_v2(
        &self,
        program: Address,
        discriminator: [u8; 8],
        prefix_len: usize,
        data_size: Option<usize>,
        min_context_slot: u64,
        additional_filters: &[(usize, Address)],
        changed_since_slot: Option<u64>,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        let mut context_slot = min_context_slot;
        let mut pagination_key = None;
        let mut seen_pagination_keys = BTreeSet::new();
        let mut accounts = BTreeMap::new();
        let mut received_accounts = 0_usize;

        for page_number in 1..=MAX_SNAPSHOT_PAGES {
            let catchup_started = Instant::now();
            let mut context_wait_attempt = 0_u32;
            let (page_slot, page_accounts, next_pagination_key) = loop {
                let config = program_accounts_v2_config(
                    discriminator,
                    prefix_len,
                    data_size,
                    additional_filters,
                    self.snapshot_page_size,
                    pagination_key.as_deref(),
                    changed_since_slot,
                );
                let result = self
                    .call_snapshot_page_with_retries(
                        "getProgramAccountsV2",
                        json!([program.to_string(), config]),
                        page_number,
                    )
                    .await?;
                let page = parse_program_accounts_v2_page(&result)?;
                if page.0 >= min_context_slot {
                    break page;
                }
                if catchup_started.elapsed() >= SNAPSHOT_CONTEXT_CATCHUP_TIMEOUT {
                    return Err(anyhow!(
                        "getProgramAccountsV2 did not reach the fixed startup slot fence"
                    ));
                }
                context_wait_attempt = context_wait_attempt.saturating_add(1);
                if context_wait_attempt == 1 || context_wait_attempt.checked_rem(10) == Some(0) {
                    tracing::info!(
                        page_number,
                        context_wait_attempt,
                        slot_lag = min_context_slot.saturating_sub(page.0),
                        "paginated snapshot waiting for provider index catch-up"
                    );
                }
                tokio::time::sleep(SNAPSHOT_CONTEXT_CATCHUP_POLL).await;
            };
            context_slot = context_slot.max(page_slot);
            received_accounts = received_accounts.saturating_add(page_accounts.len());
            merge_program_account_page(&mut accounts, page_accounts);

            if page_number == 1 || page_number % 10 == 0 || next_pagination_key.is_none() {
                tracing::info!(
                    page_number,
                    received_accounts,
                    unique_accounts = accounts.len(),
                    "paginated Program account snapshot progress"
                );
            }

            let Some(next_pagination_key) = next_pagination_key else {
                return Ok((context_slot, accounts.into_values().collect()));
            };
            if !seen_pagination_keys.insert(next_pagination_key.clone()) {
                return Err(anyhow!(
                    "getProgramAccountsV2 returned a repeated pagination key"
                ));
            }
            pagination_key = Some(next_pagination_key);
        }

        Err(anyhow!(
            "getProgramAccountsV2 exceeded the bounded snapshot page limit"
        ))
    }

    async fn call_snapshot_page_with_retries(
        &self,
        method: &'static str,
        params: Value,
        page_number: usize,
    ) -> Result<Value> {
        let mut last_error = None;
        for attempt in 1..=SNAPSHOT_PAGE_ATTEMPTS {
            match self
                .call_with_client(
                    &self.snapshot_client,
                    &self.snapshot_endpoint,
                    method,
                    params.clone(),
                )
                .await
            {
                Ok(result) => return Ok(result),
                Err(error) => {
                    tracing::warn!(
                        page_number,
                        attempt,
                        max_attempts = SNAPSHOT_PAGE_ATTEMPTS,
                        error = %error,
                        "paginated snapshot page request failed"
                    );
                    last_error = Some(error);
                    if attempt < SNAPSHOT_PAGE_ATTEMPTS {
                        let backoff_ms = match attempt {
                            1 => 250,
                            2 => 500,
                            _ => 1_000,
                        };
                        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                    }
                }
            }
        }
        Err(last_error.unwrap_or_else(|| anyhow!("snapshot page request failed")))
    }

    async fn meteora_wsol_directory_accounts(
        &self,
        min_context_slot: u64,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        let mut context_slot = min_context_slot;
        let mut snapshots = Vec::new();
        for mint_offset in [
            meteora::LB_PAIR_TOKEN_X_OFFSET,
            meteora::LB_PAIR_TOKEN_Y_OFFSET,
        ] {
            let (slot, accounts) = self
                .program_accounts(
                    meteora::program_id(),
                    meteora::LB_PAIR_DISCRIMINATOR,
                    meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
                    None,
                    min_context_slot,
                    &[(mint_offset, wsol_address())],
                )
                .await?;
            context_slot = context_slot.max(slot);
            snapshots = merge_program_accounts(snapshots, accounts);
        }
        Ok((context_slot, snapshots))
    }

    async fn meteora_wsol_directory_accounts_helius_v2(
        &self,
        min_context_slot: u64,
        changed_since_slot: Option<u64>,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        let mut context_slot = min_context_slot;
        let mut snapshots = Vec::new();
        for mint_offset in [
            meteora::LB_PAIR_TOKEN_X_OFFSET,
            meteora::LB_PAIR_TOKEN_Y_OFFSET,
        ] {
            let (slot, accounts) = self
                .program_accounts_helius_v2(
                    meteora::program_id(),
                    meteora::LB_PAIR_DISCRIMINATOR,
                    meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
                    None,
                    min_context_slot,
                    &[(mint_offset, wsol_address())],
                    changed_since_slot,
                )
                .await?;
            context_slot = context_slot.max(slot);
            snapshots = merge_program_accounts(snapshots, accounts);
        }
        Ok((context_slot, snapshots))
    }

    /// Reads the processed head through the ordinary RPC, not the snapshot endpoint.
    ///
    /// # Errors
    /// Returns a sanitized transport/protocol error for an unavailable head.
    pub async fn live_slot(&self) -> Result<u64> {
        self.call_with_client(
            &self.client,
            &self.endpoint,
            "getSlot",
            json!([{"commitment":"processed"}]),
        )
        .await?
        .as_u64()
        .filter(|slot| *slot > 0)
        .ok_or_else(|| anyhow!("getSlot response is not a positive slot"))
    }

    async fn snapshot_slot(&self) -> Result<u64> {
        self.call_with_client(
            &self.snapshot_client,
            &self.snapshot_endpoint,
            "getSlot",
            json!([{"commitment": "processed"}]),
        )
        .await?
        .as_u64()
        .ok_or_else(|| anyhow!("getSlot response is not a slot"))
    }

    async fn call_with_client(
        &self,
        client: &Client,
        endpoint: &str,
        method: &'static str,
        params: Value,
    ) -> Result<Value> {
        self.call_with_limit(client, endpoint, method, params, None)
            .await
    }

    async fn call_with_limit(
        &self,
        client: &Client,
        endpoint: &str,
        method: &'static str,
        params: Value,
        max_bytes: Option<usize>,
    ) -> Result<Value> {
        let id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let mut response = client
            .post(endpoint)
            .json(&json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
            .send()
            .await
            .map_err(|error| {
                anyhow!(
                    "{method} transport failed ({}/{}) [endpoint redacted]",
                    reqwest_error_class(&error),
                    reqwest_cause_class(&error)
                )
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(anyhow!("{method} returned HTTP {status}"));
        }
        let body: Value = if let Some(limit) = max_bytes {
            if response
                .content_length()
                .is_some_and(|n| n > u64::try_from(limit).unwrap_or(u64::MAX))
            {
                return Err(anyhow!("prewarm RPC response exceeds size bound"));
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| anyhow!("prewarm RPC body unavailable"))?
            {
                if bytes
                    .len()
                    .checked_add(chunk.len())
                    .is_none_or(|n| n > limit)
                {
                    return Err(anyhow!("prewarm RPC response exceeds size bound"));
                }
                bytes.extend_from_slice(&chunk);
            }
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("prewarm RPC response malformed"))?
        } else {
            response.json().await.map_err(|error| {
                anyhow!(
                    "{method} response failed ({}/{}) [endpoint redacted]",
                    reqwest_error_class(&error),
                    reqwest_cause_class(&error)
                )
            })?
        };
        if let Some(error) = body.get("error") {
            let code = error
                .get("code")
                .and_then(Value::as_i64)
                .unwrap_or_default();
            return Err(anyhow!("{method} RPC error {code}"));
        }
        body.get("result")
            .cloned()
            .ok_or_else(|| anyhow!("{method} response is missing result"))
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

fn reqwest_cause_class(error: &reqwest::Error) -> &'static str {
    let mut source = error.source();
    while let Some(cause) = source {
        if let Some(class) = transport_cause_class(&cause.to_string()) {
            return class;
        }
        source = cause.source();
    }
    "other"
}

fn transport_cause_class(cause: &str) -> Option<&'static str> {
    let cause = cause.to_ascii_lowercase();
    if cause.contains("certificate") || cause.contains("unknown issuer") {
        Some("tls-certificate")
    } else if cause.contains("tls") || cause.contains("handshake") {
        Some("tls-handshake")
    } else if cause.contains("dns") || cause.contains("name or service not known") {
        Some("dns")
    } else if cause.contains("proxy") {
        Some("proxy")
    } else if cause.contains("invalid http version") {
        Some("http-version")
    } else if cause.contains("http/2") || cause.contains("http2") || cause.contains("h2") {
        Some("http2")
    } else if cause.contains("connection reset") {
        Some("connection-reset")
    } else if cause.contains("broken pipe") {
        Some("broken-pipe")
    } else if cause.contains("operation not permitted") || cause.contains("permission denied") {
        Some("permission")
    } else if cause.contains("invalid url") || cause.contains("relative url") {
        Some("invalid-url")
    } else {
        None
    }
}

fn reqwest_error_class(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_builder() {
        "request-builder"
    } else if error.is_redirect() {
        "redirect"
    } else if error.is_body() {
        "request-body"
    } else if error.is_decode() {
        "response-decode"
    } else if error.is_request() {
        "request"
    } else {
        "unknown"
    }
}

fn build_bootstrap_plan(
    pump_pools: &[pump::PumpPoolDirectorySnapshot],
    meteora_pairs: &[meteora::MeteoraPairDirectorySnapshot],
) -> BootstrapPlan {
    let wsol = wsol_address();
    let pump_targets: BTreeSet<_> = pump_pools
        .iter()
        .filter(|pool| pool.quote_mint == wsol)
        .map(|pool| pool.base_mint)
        .collect();
    let mut target_mints = BTreeSet::new();
    let mut matched_pair_addresses = BTreeSet::new();
    for pair in meteora_pairs {
        let target = if pair.token_x_mint == wsol {
            pair.token_y_mint
        } else if pair.token_y_mint == wsol {
            pair.token_x_mint
        } else {
            continue;
        };
        if pump_targets.contains(&target) {
            target_mints.insert(target);
            matched_pair_addresses.insert(pair.address);
        }
    }
    BootstrapPlan {
        target_mints: target_mints.into_iter().collect(),
        matched_pair_addresses: matched_pair_addresses.into_iter().collect(),
    }
}

fn target_mint_for_directory_pair(pair: &meteora::MeteoraPairDirectorySnapshot) -> Option<Address> {
    if pair.token_x_mint == wsol_address() {
        Some(pair.token_y_mint)
    } else if pair.token_y_mint == wsol_address() {
        Some(pair.token_x_mint)
    } else {
        None
    }
}

fn merge_program_accounts(
    left: Vec<AccountSnapshot>,
    right: Vec<AccountSnapshot>,
) -> Vec<AccountSnapshot> {
    let mut merged = BTreeMap::new();
    for account in left.into_iter().chain(right) {
        let replace = merged
            .get(&account.address)
            .is_none_or(|current: &AccountSnapshot| account.slot >= current.slot);
        if replace {
            merged.insert(account.address, account);
        }
    }
    merged.into_values().collect()
}

fn merge_pump_directory(
    baseline: &[pump::PumpPoolDirectorySnapshot],
    changed: Vec<pump::PumpPoolDirectorySnapshot>,
) -> Vec<pump::PumpPoolDirectorySnapshot> {
    let mut merged: BTreeMap<_, _> = baseline.iter().map(|pool| (pool.address, *pool)).collect();
    for pool in changed {
        merged.insert(pool.address, pool);
    }
    merged.into_values().collect()
}

fn merge_meteora_directory(
    baseline: &[meteora::MeteoraPairDirectorySnapshot],
    changed: Vec<meteora::MeteoraPairDirectorySnapshot>,
) -> Vec<meteora::MeteoraPairDirectorySnapshot> {
    let mut merged: BTreeMap<_, _> = baseline.iter().map(|pair| (pair.address, *pair)).collect();
    for pair in changed {
        merged.insert(pair.address, pair);
    }
    merged.into_values().collect()
}

fn account_read_config(prefix_len: Option<usize>, min_context_slot: Option<u64>) -> Value {
    let mut config = json!({"commitment": "processed", "encoding": "base64"});
    if let Some(prefix_len) = prefix_len {
        config["dataSlice"] = json!({"offset": 0, "length": prefix_len});
    }
    if let Some(slot) = min_context_slot {
        config["minContextSlot"] = json!(slot);
    }
    config
}

fn program_accounts_config(
    discriminator: [u8; 8],
    prefix_len: usize,
    data_size: Option<usize>,
    min_context_slot: u64,
    additional_filters: &[(usize, Address)],
) -> Value {
    let mut config = account_read_config(Some(prefix_len), Some(min_context_slot));
    config["withContext"] = json!(true);
    config["filters"] = Value::Array(program_account_filters(
        discriminator,
        data_size,
        additional_filters,
    ));
    config
}

fn program_accounts_v2_config(
    discriminator: [u8; 8],
    prefix_len: usize,
    data_size: Option<usize>,
    additional_filters: &[(usize, Address)],
    page_size: usize,
    pagination_key: Option<&str>,
    changed_since_slot: Option<u64>,
) -> Value {
    let mut config = json!({
        "encoding": "base64",
        "dataSlice": {"offset": 0, "length": prefix_len},
        "withContext": true,
        "limit": page_size,
        "filters": program_account_filters(discriminator, data_size, additional_filters),
    });
    if let Some(pagination_key) = pagination_key {
        config["paginationKey"] = json!(pagination_key);
    }
    if let Some(changed_since_slot) = changed_since_slot {
        config["changedSinceSlot"] = json!(changed_since_slot);
    }
    config
}

fn program_account_filters(
    discriminator: [u8; 8],
    data_size: Option<usize>,
    additional_filters: &[(usize, Address)],
) -> Vec<Value> {
    let mut filters = vec![json!({
        "memcmp": {"offset": 0, "bytes": bs58::encode(discriminator).into_string()}
    })];
    if let Some(data_size) = data_size {
        filters.push(json!({"dataSize": data_size}));
    }
    filters.extend(additional_filters.iter().map(
        |(offset, address)| json!({"memcmp": {"offset": offset, "bytes": address.to_string()}}),
    ));
    filters
}

fn wsol_address() -> Address {
    Address::from_str("So11111111111111111111111111111111111111112")
        .expect("hard-coded WSOL mint must be valid")
}

fn parse_program_accounts(result: &Value) -> Result<(u64, Vec<AccountSnapshot>)> {
    let slot = response_context_slot(result)?;
    let values = result["value"]
        .as_array()
        .ok_or_else(|| anyhow!("getProgramAccounts result is missing values"))?;
    let mut accounts = Vec::with_capacity(values.len());
    for value in values {
        let address = value["pubkey"]
            .as_str()
            .ok_or_else(|| anyhow!("getProgramAccounts entry is missing pubkey"))?
            .parse()?;
        accounts.push(parse_account(address, &value["account"], slot)?);
    }
    Ok((slot, accounts))
}

fn parse_program_accounts_v2_page(
    result: &Value,
) -> Result<(u64, Vec<AccountSnapshot>, Option<String>)> {
    let slot = response_context_slot(result)?;
    let value = result
        .get("value")
        .ok_or_else(|| anyhow!("getProgramAccountsV2 result is missing value"))?;
    let entries = value["accounts"]
        .as_array()
        .ok_or_else(|| anyhow!("getProgramAccountsV2 result is missing accounts"))?;
    let mut accounts = Vec::with_capacity(entries.len());
    for entry in entries {
        let address = entry["pubkey"]
            .as_str()
            .ok_or_else(|| anyhow!("getProgramAccountsV2 entry is missing pubkey"))?
            .parse()?;
        accounts.push(parse_account(address, &entry["account"], slot)?);
    }
    let pagination_key = match value.get("paginationKey") {
        None | Some(Value::Null) => None,
        Some(Value::String(key)) if !key.is_empty() => Some(key.clone()),
        Some(Value::String(_)) => {
            return Err(anyhow!(
                "getProgramAccountsV2 returned an empty pagination key"
            ));
        }
        Some(_) => {
            return Err(anyhow!(
                "getProgramAccountsV2 pagination key has an invalid type"
            ));
        }
    };
    Ok((slot, accounts, pagination_key))
}

fn merge_program_account_page(
    merged: &mut BTreeMap<Address, AccountSnapshot>,
    page: Vec<AccountSnapshot>,
) {
    for account in page {
        let replace = merged
            .get(&account.address)
            .is_none_or(|current| account.slot >= current.slot);
        if replace {
            merged.insert(account.address, account);
        }
    }
}

fn response_context_slot(result: &Value) -> Result<u64> {
    result["context"]["slot"]
        .as_u64()
        .ok_or_else(|| anyhow!("RPC response context slot is missing"))
}

fn validate_context_fence(actual: u64, minimum: Option<u64>) -> Result<()> {
    if minimum.is_some_and(|minimum| actual < minimum) {
        anyhow::bail!("RPC snapshot context violated the requested fence");
    }
    Ok(())
}

fn pump_global_config_address() -> Address {
    let program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let key = Pubkey::find_program_address(&[b"global_config"], &program).0;
    Address::new(key.to_bytes())
}

fn parse_account(address: Address, account: &Value, slot: u64) -> Result<AccountSnapshot> {
    let owner = account["owner"]
        .as_str()
        .ok_or_else(|| anyhow!("program account is missing owner"))?
        .parse()?;
    let encoded = account["data"]
        .as_array()
        .and_then(|parts| parts.first())
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("program account is missing base64 data"))?;
    Ok(AccountSnapshot {
        address,
        owner,
        slot,
        // WSS updates start at one. A notification from the same slot therefore
        // wins when a cold-start snapshot is merged after subscription.
        local_sequence: 0,
        data: STANDARD.decode(encoded)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_merge_preserves_unchanged_non_intersection_partner() {
        let reconciler = RpcReconciler::new(
            "http://127.0.0.1:1".to_owned(),
            "http://127.0.0.1:1".to_owned(),
            Duration::from_secs(1),
            Duration::from_secs(1),
            SnapshotRpcMode::Standard,
            5000,
        )
        .unwrap();
        assert!(!reconciler.has_directory_baseline(100));
        assert!(reconciler
            .merge_replayed_directory(Vec::new(), Vec::new(), 100)
            .is_err());
        let mint = Address::new([2; 32]);
        let pump = pump::PumpPoolDirectorySnapshot {
            address: Address::new([1; 32]),
            base_mint: mint,
            quote_mint: wsol_address(),
        };
        reconciler
            .replace_directory_baseline(DirectoryBaseline {
                pump_pools: vec![pump],
                meteora_pairs: Vec::new(),
                context_slot: 100,
            })
            .unwrap();
        assert!(!reconciler.has_directory_baseline(99));
        assert!(reconciler.has_directory_baseline(100));
        let pair = meteora::MeteoraPairDirectorySnapshot {
            address: Address::new([3; 32]),
            token_x_mint: mint,
            token_y_mint: wsol_address(),
            bin_step: 10,
        };
        let unjoined_pump = pump::PumpPoolDirectorySnapshot {
            address: Address::new([4; 32]),
            base_mint: Address::new([5; 32]),
            quote_mint: wsol_address(),
        };
        let universe = reconciler
            .merge_replayed_directory(vec![unjoined_pump], vec![pair], 110)
            .unwrap();
        assert_eq!(universe.len(), 1);
        assert_eq!(universe.entry(mint).unwrap().pump_pools, vec![pump.address]);
        assert_eq!(
            universe.entry(mint).unwrap().meteora_pairs,
            vec![pair.address]
        );
        // A second recovery must still find the new, previously unjoined Pump
        // partner even though it was absent from the published intersection.
        let new_pair = meteora::MeteoraPairDirectorySnapshot {
            address: Address::new([6; 32]),
            token_x_mint: unjoined_pump.base_mint,
            token_y_mint: wsol_address(),
            bin_step: 20,
        };
        let next = reconciler
            .merge_replayed_directory(universe.pump_directory(), vec![new_pair], 120)
            .unwrap();
        assert_eq!(next.len(), 2);
        assert_eq!(
            next.entry(unjoined_pump.base_mint).unwrap().pump_pools,
            vec![unjoined_pump.address]
        );
        assert_eq!(
            reconciler
                .directory_baseline()
                .unwrap()
                .unwrap()
                .context_slot,
            120
        );
    }

    #[test]
    fn parses_account_without_endpoint_data() {
        let account = json!({
            "owner": pump::program_id().to_string(),
            "data": [STANDARD.encode([9_u8; 8]), "base64"]
        });
        let parsed = parse_account(Address::new([1; 32]), &account, 7).unwrap();
        assert_eq!(parsed.slot, 7);
        assert_eq!(parsed.local_sequence, 0);
        assert_eq!(parsed.data, [9_u8; 8]);
    }

    #[test]
    fn derives_pinned_pump_global_config() {
        assert_eq!(
            pump_global_config_address().to_string(),
            "ADyA8hdefvWN2dbGGWFotbzWxrAvLW83WG6QCVXvJKqw"
        );
    }

    #[test]
    fn pump_directory_filter_accepts_append_only_account_extensions() {
        let config = program_accounts_config(
            pump::POOL_DISCRIMINATOR,
            pump::POOL_PREFIX_LEN,
            None,
            99,
            &[(pump::POOL_QUOTE_MINT_OFFSET, wsol_address())],
        );
        assert_eq!(config["withContext"], true);
        assert_eq!(config["minContextSlot"], 99);
        assert_eq!(config["dataSlice"]["length"], pump::POOL_PREFIX_LEN);
        assert_eq!(config["filters"][0]["memcmp"]["offset"], 0);
        assert_eq!(
            config["filters"][0]["memcmp"]["bytes"],
            bs58::encode(pump::POOL_DISCRIMINATOR).into_string()
        );
        assert_eq!(
            config["filters"][1]["memcmp"]["offset"],
            pump::POOL_QUOTE_MINT_OFFSET
        );
        assert_eq!(
            config["filters"][1]["memcmp"]["bytes"],
            wsol_address().to_string()
        );
        assert_eq!(config["filters"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn meteora_directory_filter_uses_only_the_relationship_prefix() {
        let config = program_accounts_config(
            meteora::LB_PAIR_DISCRIMINATOR,
            meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
            None,
            101,
            &[(meteora::LB_PAIR_TOKEN_X_OFFSET, wsol_address())],
        );
        assert_eq!(
            config["dataSlice"]["length"],
            meteora::LB_PAIR_DIRECTORY_PREFIX_LEN
        );
        assert_eq!(config["filters"][1]["memcmp"]["offset"], 88);
        assert_eq!(
            config["filters"][1]["memcmp"]["bytes"],
            wsol_address().to_string()
        );
    }

    #[test]
    fn helius_v2_directory_config_is_paginated_and_extension_compatible() {
        let config = program_accounts_v2_config(
            pump::POOL_DISCRIMINATOR,
            pump::POOL_DIRECTORY_PREFIX_LEN,
            None,
            &[(pump::POOL_QUOTE_MINT_OFFSET, wsol_address())],
            5_000,
            None,
            None,
        );
        assert_eq!(config["limit"], 5_000);
        assert_eq!(config["withContext"], true);
        assert_eq!(
            config["dataSlice"]["length"],
            pump::POOL_DIRECTORY_PREFIX_LEN
        );
        assert!(config.get("paginationKey").is_none());
        assert!(config.get("minContextSlot").is_none());
        assert_eq!(config["filters"].as_array().unwrap().len(), 2);
        assert_eq!(
            config["filters"][1]["memcmp"]["offset"],
            pump::POOL_QUOTE_MINT_OFFSET
        );
    }

    #[test]
    fn helius_v2_directory_config_forwards_only_an_explicit_cursor() {
        let config = program_accounts_v2_config(
            meteora::LB_PAIR_DISCRIMINATOR,
            meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
            None,
            &[(meteora::LB_PAIR_TOKEN_Y_OFFSET, wsol_address())],
            1_000,
            Some("opaque-cursor"),
            Some(77),
        );
        assert_eq!(config["paginationKey"], "opaque-cursor");
        assert_eq!(config["changedSinceSlot"], 77);
        assert_eq!(config["limit"], 1_000);
    }

    #[test]
    fn parses_helius_v2_page_and_terminal_cursor() {
        let address = Address::new([3; 32]);
        let result = json!({
            "context": {"slot": 123},
            "value": {
                "accounts": [{
                    "pubkey": address.to_string(),
                    "account": {
                        "owner": pump::program_id().to_string(),
                        "data": [STANDARD.encode([7_u8; 8]), "base64"]
                    }
                }],
                "count": 1,
                "paginationKey": null
            }
        });
        let (slot, accounts, pagination_key) = parse_program_accounts_v2_page(&result).unwrap();
        assert_eq!(slot, 123);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].address, address);
        assert!(pagination_key.is_none());
    }

    #[test]
    fn parses_helius_v2_continuation_cursor_even_for_an_empty_page() {
        let result = json!({
            "context": {"slot": 123},
            "value": {
                "accounts": [],
                "count": 0,
                "paginationKey": "next-page"
            }
        });
        let (_, accounts, pagination_key) = parse_program_accounts_v2_page(&result).unwrap();
        assert!(accounts.is_empty());
        assert_eq!(pagination_key.as_deref(), Some("next-page"));
    }

    #[test]
    fn rejects_invalid_helius_v2_cursor_shapes() {
        let result = json!({
            "context": {"slot": 123},
            "value": {"accounts": [], "paginationKey": ""}
        });
        assert!(parse_program_accounts_v2_page(&result).is_err());
    }

    #[test]
    fn rejects_snapshot_context_below_the_requested_fence() {
        assert!(validate_context_fence(99, Some(100)).is_err());
        assert!(validate_context_fence(100, Some(100)).is_ok());
        assert!(validate_context_fence(1, None).is_ok());
    }

    #[tokio::test]
    async fn support_snapshot_rejects_fetches_outside_dependency_set() {
        let reconciler = RpcReconciler::new(
            "http://127.0.0.1:1".to_owned(),
            "http://127.0.0.1:1".to_owned(),
            Duration::from_millis(1),
            Duration::from_millis(1),
            SnapshotRpcMode::Standard,
            5_000,
        )
        .unwrap();
        let result = reconciler
            .support_snapshot(vec![Address::new([1; 32])], Vec::new(), 1)
            .await;
        assert!(result.is_err());
    }

    #[test]
    fn transport_causes_are_classified_without_returning_raw_details() {
        assert_eq!(
            transport_cause_class("invalid peer certificate: UnknownIssuer"),
            Some("tls-certificate")
        );
        assert_eq!(
            transport_cause_class("HTTP/2 stream closed unexpectedly"),
            Some("http2")
        );
        assert_eq!(
            transport_cause_class("invalid HTTP version parsed"),
            Some("http-version")
        );
        assert_eq!(
            transport_cause_class("proxy authentication failed"),
            Some("proxy")
        );
        assert_eq!(
            transport_cause_class("request to https://secret.invalid/?api-key=secret failed"),
            None
        );
    }

    #[test]
    fn bootstrap_plan_keeps_only_cross_dex_wsol_markets() {
        let wsol: Address = "So11111111111111111111111111111111111111112"
            .parse()
            .unwrap();
        let target = Address::new([1; 32]);
        let pump_pool = pump::PumpPoolDirectorySnapshot {
            address: Address::new([2; 32]),
            base_mint: target,
            quote_mint: wsol,
        };
        let directory_pair = meteora::MeteoraPairDirectorySnapshot {
            address: Address::new([6; 32]),
            token_x_mint: target,
            token_y_mint: wsol,
            bin_step: 100,
        };
        let plan = build_bootstrap_plan(&[pump_pool], &[directory_pair]);
        assert_eq!(plan.target_mints, vec![target]);
        assert_eq!(plan.matched_pair_addresses, vec![Address::new([6; 32])]);
    }

    #[test]
    fn incremental_directory_merge_replaces_known_accounts_and_adds_new_accounts() {
        let pump_baseline = pump::PumpPoolDirectorySnapshot {
            address: Address::new([1; 32]),
            base_mint: Address::new([2; 32]),
            quote_mint: wsol_address(),
        };
        let pump_replacement = pump::PumpPoolDirectorySnapshot {
            base_mint: Address::new([3; 32]),
            ..pump_baseline
        };
        let pump_new = pump::PumpPoolDirectorySnapshot {
            address: Address::new([4; 32]),
            base_mint: Address::new([5; 32]),
            quote_mint: wsol_address(),
        };
        let pumps = merge_pump_directory(&[pump_baseline], vec![pump_new, pump_replacement]);
        assert_eq!(pumps.len(), 2);
        assert!(pumps.contains(&pump_replacement));
        assert!(pumps.contains(&pump_new));

        let meteora_baseline = meteora::MeteoraPairDirectorySnapshot {
            address: Address::new([6; 32]),
            token_x_mint: Address::new([7; 32]),
            token_y_mint: wsol_address(),
            bin_step: 10,
        };
        let meteora_replacement = meteora::MeteoraPairDirectorySnapshot {
            bin_step: 20,
            ..meteora_baseline
        };
        let meteora_new = meteora::MeteoraPairDirectorySnapshot {
            address: Address::new([8; 32]),
            token_x_mint: wsol_address(),
            token_y_mint: Address::new([9; 32]),
            bin_step: 25,
        };
        let pairs =
            merge_meteora_directory(&[meteora_baseline], vec![meteora_new, meteora_replacement]);
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&meteora_replacement));
        assert!(pairs.contains(&meteora_new));
    }
}

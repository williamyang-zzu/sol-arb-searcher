//! Cold-start and gap-recovery snapshots from the configured public RPC.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error as _,
    str::FromStr,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};
use solana_pubkey::Pubkey;

const TOKEN_OWNER_BATCH_SIZE: usize = 100;
const SUPPORT_ACCOUNT_BATCH_SIZE: usize = 100;
const ACTIVE_ARRAY_DELTAS: [i64; 5] = [0, -1, 1, -2, 2];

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
    pub accounts: Vec<AccountSnapshot>,
    pub mint_owners: Vec<(Address, Address)>,
    /// Meteora support accounts selected by the cold-start relationship join.
    pub support_accounts: Vec<Address>,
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

#[derive(Clone)]
pub struct RpcReconciler {
    endpoint: String,
    snapshot_endpoint: String,
    client: Client,
    snapshot_client: Client,
    request_id: std::sync::Arc<AtomicU64>,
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
    ) -> Result<Self> {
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
            client,
            snapshot_client,
            request_id: std::sync::Arc::new(AtomicU64::new(1)),
        })
    }

    /// Fetches the fixed state required before the live account stream can
    /// incrementally assemble active markets.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, decoding, or relationship failures.
    #[allow(clippy::too_many_lines)] // Keep the fenced snapshot stages visible in one auditable path.
    pub async fn bootstrap(&self) -> Result<ReconciliationSnapshot> {
        let mut stage_started = Instant::now();
        let fence_slot = self.snapshot_slot().await?;
        let global = pump_global_config_address();
        let (global_slot, mut accounts) = self
            .snapshot_accounts(vec![global], None, Some(fence_slot))
            .await?;
        if accounts.len() != 1 || pump::parse_global_config(&accounts[0]).is_err() {
            return Err(anyhow!("Pump global config is missing or incompatible"));
        }
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            "snapshot stage completed: Pump global"
        );
        stage_started = Instant::now();

        let (pump_slot, pump_accounts) = self
            .program_accounts(
                pump::program_id(),
                pump::POOL_DISCRIMINATOR,
                pump::POOL_PREFIX_LEN,
                None,
                fence_slot,
                &[(pump::POOL_QUOTE_MINT_OFFSET, wsol_address())],
            )
            .await
            .map_err(|error| anyhow!("Pump WSOL pool directory snapshot failed: {error}"))?;
        let mut compatible_pump_accounts = Vec::with_capacity(pump_accounts.len());
        let mut pump_pools = Vec::with_capacity(pump_accounts.len());
        let mut unsupported_pump_pools = 0_usize;
        for account in pump_accounts {
            match pump::parse_pool(&account) {
                Ok(pool) => {
                    compatible_pump_accounts.push(account);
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
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            meteora_wsol_pairs = meteora_directory.len(),
            "snapshot stage completed: Meteora WSOL directory"
        );
        stage_started = Instant::now();

        let plan = build_bootstrap_plan(&pump_pools, &meteora_directory);
        let (matched_pair_slot, matched_pair_accounts) = self
            .snapshot_accounts(
                plan.matched_pair_addresses.clone(),
                Some(meteora::LB_PAIR_PREFIX_LEN),
                Some(fence_slot),
            )
            .await?;
        let meteora_pairs = matched_pair_accounts
            .iter()
            .map(meteora::parse_pair)
            .collect::<std::result::Result<Vec<_>, _>>()
            .context("matched Meteora pair snapshot is incompatible")?;
        validate_matched_pairs(&plan, &meteora_pairs)?;
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            matched_mints = plan.target_mints.len(),
            matched_pairs = meteora_pairs.len(),
            "snapshot stage completed: cross-DEX relationship join"
        );
        stage_started = Instant::now();
        let (owner_slot, mint_owners) = self
            .snapshot_account_owners(plan.target_mints.clone(), Some(fence_slot))
            .await?;
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            mint_owners = mint_owners.len(),
            "snapshot stage completed: token owners"
        );
        stage_started = Instant::now();
        let support_addresses = support_account_addresses(&meteora_pairs);
        let support_account_count = support_addresses.len();
        let (support_slot, support_accounts) = self
            .snapshot_accounts(
                support_addresses.clone(),
                Some(meteora::SUPPORT_ACCOUNT_PREFIX_LEN),
                Some(fence_slot),
            )
            .await?;
        tracing::info!(
            elapsed_ms = elapsed_ms(stage_started),
            support_accounts = support_accounts.len(),
            "snapshot stage completed: Meteora support accounts"
        );

        accounts.extend(compatible_pump_accounts);
        accounts.extend(matched_pair_accounts);
        accounts.extend(support_accounts);
        let context_slot = global_slot
            .max(pump_slot)
            .max(meteora_directory_slot)
            .max(matched_pair_slot)
            .max(owner_slot)
            .max(support_slot);
        Ok(ReconciliationSnapshot {
            accounts,
            mint_owners,
            support_accounts: support_addresses,
            context_slot,
            diagnostics: ReconciliationDiagnostics {
                pump_pools: pump_pools.len(),
                unsupported_pump_pools,
                meteora_pairs: meteora_directory.len(),
                matched_mints: plan.target_mints.len(),
                matched_pairs: plan.matched_pair_addresses.len(),
                support_accounts: support_account_count,
            },
        })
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

    async fn snapshot_account_owners(
        &self,
        addresses: Vec<Address>,
        min_context_slot: Option<u64>,
    ) -> Result<(u64, Vec<(Address, Address)>)> {
        self.account_owners_with(
            &self.snapshot_client,
            &self.snapshot_endpoint,
            addresses,
            min_context_slot,
        )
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
        let id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let response = client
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
        let body: Value = response.json().await.map_err(|error| {
            anyhow!(
                "{method} response failed ({}/{}) [endpoint redacted]",
                reqwest_error_class(&error),
                reqwest_cause_class(&error)
            )
        })?;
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
    pump_pools: &[pump::PumpPoolSnapshot],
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

fn validate_matched_pairs(
    plan: &BootstrapPlan,
    pairs: &[meteora::MeteoraPairSnapshot],
) -> Result<()> {
    let expected: BTreeSet<_> = plan.matched_pair_addresses.iter().copied().collect();
    let targets: BTreeSet<_> = plan.target_mints.iter().copied().collect();
    if pairs.len() != expected.len() {
        return Err(anyhow!("matched Meteora pair snapshot is incomplete"));
    }
    for pair in pairs {
        let target = if pair.token_x_mint == wsol_address() {
            pair.token_y_mint
        } else if pair.token_y_mint == wsol_address() {
            pair.token_x_mint
        } else {
            return Err(anyhow!("matched Meteora pair no longer contains WSOL"));
        };
        if !expected.contains(&pair.address) || !targets.contains(&target) {
            return Err(anyhow!("matched Meteora pair relationship changed"));
        }
    }
    Ok(())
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

fn support_account_addresses(pairs: &[meteora::MeteoraPairSnapshot]) -> Vec<Address> {
    let mut addresses = BTreeSet::new();
    for pair in pairs {
        addresses.insert(meteora::bitmap_extension_address(pair.address));
        let active_index = meteora::bin_array_index(pair.active_id);
        for delta in ACTIVE_ARRAY_DELTAS {
            addresses.insert(meteora::bin_array_address(
                pair.address,
                active_index.saturating_add(delta),
            ));
        }
    }
    addresses.into_iter().collect()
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
    let mut filters = vec![json!({
        "memcmp": {"offset": 0, "bytes": bs58::encode(discriminator).into_string()}
    })];
    if let Some(data_size) = data_size {
        filters.push(json!({"dataSize": data_size}));
    }
    filters.extend(additional_filters.iter().map(
        |(offset, address)| json!({"memcmp": {"offset": offset, "bytes": address.to_string()}}),
    ));
    config["filters"] = Value::Array(filters);
    config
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
        let pump_pool = pump::PumpPoolSnapshot {
            address: Address::new([2; 32]),
            slot: 1,
            local_sequence: 0,
            base_mint: target,
            quote_mint: wsol,
            base_vault: Address::new([3; 32]),
            quote_vault: Address::new([4; 32]),
            coin_creator: Address::new([5; 32]),
            is_cashback_coin: false,
            virtual_quote_reserves: 1,
        };
        let directory_pair = meteora::MeteoraPairDirectorySnapshot {
            address: Address::new([6; 32]),
            token_x_mint: target,
            token_y_mint: wsol,
        };
        let pair = meteora::MeteoraPairSnapshot {
            address: directory_pair.address,
            slot: 1,
            local_sequence: 0,
            token_x_mint: directory_pair.token_x_mint,
            token_y_mint: directory_pair.token_y_mint,
            reserve_x: Address::new([7; 32]),
            reserve_y: Address::new([8; 32]),
            oracle: Address::new([9; 32]),
            active_id: 70,
            bitmap: [0; 16],
            fee_parameters: meteora::FeeParameters {
                bin_step: 1,
                base_factor: 1,
                base_fee_power_factor: 0,
                variable_fee_control: 0,
                volatility_accumulator: 0,
            },
        };

        let plan = build_bootstrap_plan(&[pump_pool], &[directory_pair]);
        assert_eq!(plan.target_mints, vec![target]);
        assert_eq!(plan.matched_pair_addresses, vec![Address::new([6; 32])]);
        validate_matched_pairs(&plan, std::slice::from_ref(&pair)).unwrap();
        assert_eq!(support_account_addresses(&[pair]).len(), 6);
    }

    #[test]
    fn matched_pair_validation_fails_closed_on_relationship_change() {
        let target = Address::new([1; 32]);
        let pair_address = Address::new([2; 32]);
        let plan = BootstrapPlan {
            target_mints: vec![target],
            matched_pair_addresses: vec![pair_address],
        };
        let pair = meteora::MeteoraPairSnapshot {
            address: pair_address,
            slot: 1,
            local_sequence: 0,
            token_x_mint: target,
            token_y_mint: Address::new([3; 32]),
            reserve_x: Address::new([4; 32]),
            reserve_y: Address::new([5; 32]),
            oracle: Address::new([6; 32]),
            active_id: 0,
            bitmap: [0; 16],
            fee_parameters: meteora::FeeParameters {
                bin_step: 1,
                base_factor: 1,
                base_fee_power_factor: 0,
                variable_fee_control: 0,
                volatility_accumulator: 0,
            },
        };

        assert!(validate_matched_pairs(&plan, &[pair]).is_err());
    }
}

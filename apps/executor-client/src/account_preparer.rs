//! Separately authorized ATA preparation and bounded target-account caching.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    str::FromStr,
    sync::Arc,
    time::Duration,
};

use anyhow::{anyhow, bail, Result};
use arb_contracts::CandidateUpdate;
use arb_executor_program_client::accounts::{ExecutorAccounts, ProgramIds};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use solana_instruction::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;
use tokio::{sync::watch, time::Instant};

use crate::{
    broadcaster::{RpcTransport, SignatureOutcome, TokenAccountSnapshot},
    candidate_readiness::{latest_with_key, CandidateReadinessKey},
    signer::SigningKey,
    startup_retry,
    transaction_builder::build_and_sign_instructions,
};

pub const MAX_MANAGED_TARGET_ATAS: usize = 50;
const CACHE_STATE_VERSION: u8 = 1;
const CACHE_STATE_FLUSH_INTERVAL_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AtaSpec {
    pub address: Pubkey,
    pub authority: Pubkey,
    pub mint: Pubkey,
    pub token_program: Pubkey,
}

#[async_trait]
pub trait AtaBackend: Send + Sync {
    async fn account_exists(&self, address: Pubkey) -> Result<bool>;
    async fn token_account(&self, address: Pubkey) -> Result<Option<TokenAccountSnapshot>>;
    async fn create_idempotent(&self, spec: AtaSpec) -> Result<()>;
    async fn close(&self, spec: AtaSpec, destination: Pubkey) -> Result<()>;
}

#[derive(Clone)]
pub struct RpcAtaBackend {
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    confirmation_timeout: Duration,
    startup_max_attempts: u32,
    startup_initial_backoff: Duration,
    stop_at: Option<Instant>,
}

impl RpcAtaBackend {
    #[must_use]
    pub fn new(
        transport: RpcTransport,
        signer: Arc<SigningKey>,
        confirmation_timeout: Duration,
        startup_max_attempts: u32,
        startup_initial_backoff: Duration,
    ) -> Self {
        Self {
            transport,
            signer,
            confirmation_timeout,
            startup_max_attempts,
            startup_initial_backoff,
            stop_at: None,
        }
    }

    /// Stops new account-control submissions at the authorized run boundary.
    #[must_use]
    pub fn with_deadline(mut self, stop_at: Option<Instant>) -> Self {
        self.stop_at = stop_at;
        self
    }

    fn check_deadline(&self) -> Result<()> {
        if self.stop_at.is_some_and(|end| Instant::now() >= end) {
            bail!("ATA preparation run stopped");
        }
        Ok(())
    }

    async fn submit(&self, instruction: Instruction) -> Result<()> {
        self.check_deadline()?;
        let blockhash = startup_retry::retry(
            "ATA control-plane blockhash acquisition",
            self.startup_max_attempts,
            self.startup_initial_backoff,
            || self.transport.latest_blockhash(),
        )
        .await?;
        let prepared = build_and_sign_instructions(&[instruction], &[], &blockhash, &self.signer)?;
        self.check_deadline()?;
        self.transport.broadcast(&prepared).await?;
        let deadline = Instant::now() + self.confirmation_timeout;
        loop {
            match self
                .transport
                .signature_outcome(&prepared.signature)
                .await?
            {
                SignatureOutcome::Confirmed => return Ok(()),
                SignatureOutcome::Failed(error) => {
                    return Err(anyhow!("ATA control-plane transaction failed: {error}"));
                }
                SignatureOutcome::Pending if Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                SignatureOutcome::Pending => {
                    bail!("ATA control-plane transaction confirmation timed out");
                }
            }
        }
    }
}

#[async_trait]
impl AtaBackend for RpcAtaBackend {
    async fn account_exists(&self, address: Pubkey) -> Result<bool> {
        self.transport.accounts_exist(&[address]).await
    }

    async fn token_account(&self, address: Pubkey) -> Result<Option<TokenAccountSnapshot>> {
        self.transport.token_account(address).await
    }

    async fn create_idempotent(&self, spec: AtaSpec) -> Result<()> {
        self.submit(create_idempotent_instruction(self.signer.pubkey(), spec))
            .await
    }

    async fn close(&self, spec: AtaSpec, destination: Pubkey) -> Result<()> {
        if spec.authority != self.signer.pubkey() {
            bail!("refusing to close an ATA not controlled by the configured signer");
        }
        self.submit(close_account_instruction(spec, destination))
            .await
    }
}

#[derive(Clone, Copy)]
struct CacheEntry {
    spec: AtaSpec,
    last_used_ms: u64,
    managed: bool,
}

#[derive(Deserialize, Serialize)]
struct PersistedCache {
    version: u8,
    trader: String,
    entries: Vec<PersistedEntry>,
}

#[derive(Deserialize, Serialize)]
struct PersistedEntry {
    address: String,
    mint: String,
    token_program: String,
    last_used_ms: u64,
}

pub struct AccountPreparer<B> {
    backend: B,
    trader: Pubkey,
    ids: ProgramIds,
    max_target_atas: usize,
    min_idle_ms: u64,
    targets: HashMap<Pubkey, CacheEntry>,
    /// Target ATAs validated or created during this process lifetime. Restored
    /// catalog entries deliberately do not enter this set until one live RPC
    /// validation succeeds.
    session_ready_targets: HashSet<Pubkey>,
    shared_ready: HashSet<Pubkey>,
    /// Non-ATA prerequisites, such as cashback accumulator PDAs, that were
    /// observed during this process lifetime.
    shared_prerequisites_ready: HashSet<Pubkey>,
    state_path: Option<PathBuf>,
    last_state_flush_ms: u64,
    new_target_creation_limit: Option<usize>,
    new_target_creation_attempts: usize,
}

impl<B: AtaBackend> AccountPreparer<B> {
    /// Creates an in-memory cache with a hard maximum of 50 target ATAs.
    ///
    /// # Errors
    ///
    /// Returns an error for a zero limit or a limit above the accepted maximum.
    pub fn new(
        backend: B,
        trader: Pubkey,
        max_target_atas: usize,
        min_idle: Duration,
    ) -> Result<Self> {
        if max_target_atas == 0 || max_target_atas > MAX_MANAGED_TARGET_ATAS {
            bail!("target ATA cache limit must be between 1 and 50");
        }
        Ok(Self {
            backend,
            trader,
            ids: ProgramIds::default(),
            max_target_atas,
            min_idle_ms: min_idle.as_millis().try_into().unwrap_or(u64::MAX),
            targets: HashMap::new(),
            session_ready_targets: HashSet::new(),
            shared_ready: HashSet::new(),
            shared_prerequisites_ready: HashSet::new(),
            state_path: None,
            last_state_flush_ms: 0,
            new_target_creation_limit: None,
            new_target_creation_attempts: 0,
        })
    }

    /// Applies a process-local cap to new target ATA creation attempts.
    /// Shared WSOL and cashback ATAs do not consume this budget.
    #[must_use]
    pub fn with_new_target_creation_limit(mut self, limit: usize) -> Self {
        self.new_target_creation_limit = Some(limit);
        self
    }

    /// Restores the process-owned target ATA catalog from a local state file.
    ///
    /// # Errors
    ///
    /// Returns an error if the catalog is malformed, belongs to another
    /// trader, exceeds the configured cap, or contains a non-canonical ATA.
    pub async fn load(
        backend: B,
        trader: Pubkey,
        max_target_atas: usize,
        min_idle: Duration,
        state_path: PathBuf,
    ) -> Result<Self> {
        let mut preparer = Self::new(backend, trader, max_target_atas, min_idle)?;
        match tokio::fs::read(&state_path).await {
            Ok(bytes) => preparer.restore(&bytes)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        preparer.state_path = Some(state_path);
        preparer.last_state_flush_ms = unix_ms();
        Ok(preparer)
    }

    /// Ensures candidate-specific accounts are ready outside the send loop.
    ///
    /// # Errors
    ///
    /// Returns an error when account inspection, creation, validation, or safe
    /// LRU eviction fails.
    pub async fn prepare(&mut self, candidate: &CandidateUpdate, now_ms: u64) -> Result<bool> {
        let accounts = ExecutorAccounts::derive(self.trader, candidate, &self.ids);
        let wsol = AtaSpec {
            address: accounts.user_wsol,
            authority: self.trader,
            mint: self.ids.wsol_mint,
            token_program: self.ids.token_program,
        };
        self.ensure_shared(wsol).await?;

        if candidate.market.pump_is_cashback_coin
            && !self.ensure_cashback_accounts(&accounts).await?
        {
            return Ok(false);
        }

        let target = AtaSpec {
            address: accounts.user_target,
            authority: self.trader,
            mint: accounts.target_mint,
            token_program: accounts.target_token_program,
        };
        self.prepare_target(target, now_ms).await
    }

    async fn ensure_cashback_accounts(&mut self, accounts: &ExecutorAccounts) -> Result<bool> {
        if !self
            .shared_prerequisites_ready
            .contains(&accounts.pump_user_volume_accumulator)
        {
            if !self
                .backend
                .account_exists(accounts.pump_user_volume_accumulator)
                .await?
            {
                return Ok(false);
            }
            self.shared_prerequisites_ready
                .insert(accounts.pump_user_volume_accumulator);
        }
        let cashback = AtaSpec {
            address: accounts.pump_user_volume_accumulator_wsol_ata,
            authority: accounts.pump_user_volume_accumulator,
            mint: self.ids.wsol_mint,
            token_program: self.ids.token_program,
        };
        self.ensure_shared(cashback).await?;
        Ok(true)
    }

    async fn prepare_target(&mut self, target: AtaSpec, now_ms: u64) -> Result<bool> {
        validate_persisted_spec(target, &self.ids)?;
        if self.session_ready_targets.contains(&target.address) {
            self.touch_target(target.address, now_ms)?;
            self.persist_if_due(now_ms, false).await?;
            return Ok(true);
        }
        if let Some(entry) = self.targets.get(&target.address).copied() {
            if let Some(snapshot) = self.backend.token_account(target.address).await? {
                validate_token_account(snapshot, target)?;
                self.session_ready_targets.insert(target.address);
                self.touch_target(target.address, now_ms)?;
                self.persist_if_due(now_ms, false).await?;
                return Ok(true);
            }
            if entry.managed {
                self.consume_target_creation_budget()?;
                self.touch_target(target.address, now_ms)?;
                self.persist_if_due(now_ms, false).await?;
                self.backend.create_idempotent(target).await?;
                let snapshot = self
                    .backend
                    .token_account(target.address)
                    .await?
                    .ok_or_else(|| {
                        anyhow!("target ATA is still missing after confirmed creation")
                    })?;
                validate_token_account(snapshot, target)?;
                self.session_ready_targets.insert(target.address);
                return Ok(true);
            }
            self.targets.remove(&target.address);
        }
        if let Some(snapshot) = self.backend.token_account(target.address).await? {
            validate_token_account(snapshot, target)?;
            if self.targets.len() < self.max_target_atas {
                self.targets.insert(
                    target.address,
                    CacheEntry {
                        spec: target,
                        last_used_ms: now_ms,
                        managed: false,
                    },
                );
                self.session_ready_targets.insert(target.address);
            }
            return Ok(true);
        }

        self.ensure_target_creation_budget()?;
        self.reserve_target_slot(now_ms).await?;
        self.targets.insert(
            target.address,
            CacheEntry {
                spec: target,
                last_used_ms: now_ms,
                managed: true,
            },
        );
        // Persist ownership before spending rent so a restart cannot orphan an
        // app-managed ATA from the bounded LRU catalog.
        self.persist_if_due(now_ms, true).await?;
        self.consume_target_creation_budget()?;
        self.backend.create_idempotent(target).await?;
        let snapshot = self
            .backend
            .token_account(target.address)
            .await?
            .ok_or_else(|| anyhow!("target ATA is still missing after confirmed creation"))?;
        validate_token_account(snapshot, target)?;
        self.session_ready_targets.insert(target.address);
        Ok(true)
    }

    fn ensure_target_creation_budget(&self) -> Result<()> {
        if self
            .new_target_creation_limit
            .is_some_and(|limit| self.new_target_creation_attempts >= limit)
        {
            bail!("smoke-run target ATA creation limit reached");
        }
        Ok(())
    }

    fn consume_target_creation_budget(&mut self) -> Result<()> {
        self.ensure_target_creation_budget()?;
        self.new_target_creation_attempts = self
            .new_target_creation_attempts
            .checked_add(1)
            .ok_or_else(|| anyhow!("target ATA creation counter overflow"))?;
        Ok(())
    }

    async fn ensure_shared(&mut self, spec: AtaSpec) -> Result<()> {
        if self.shared_ready.contains(&spec.address) {
            return Ok(());
        }
        if let Some(snapshot) = self.backend.token_account(spec.address).await? {
            validate_token_account(snapshot, spec)?;
        } else {
            self.backend.create_idempotent(spec).await?;
            let snapshot = self
                .backend
                .token_account(spec.address)
                .await?
                .ok_or_else(|| anyhow!("shared ATA is still missing after confirmed creation"))?;
            validate_token_account(snapshot, spec)?;
        }
        self.shared_ready.insert(spec.address);
        Ok(())
    }

    fn touch_target(&mut self, address: Pubkey, now_ms: u64) -> Result<()> {
        let entry = self
            .targets
            .get_mut(&address)
            .ok_or_else(|| anyhow!("target ATA cache changed unexpectedly"))?;
        entry.last_used_ms = now_ms;
        Ok(())
    }

    async fn reserve_target_slot(&mut self, now_ms: u64) -> Result<()> {
        if self.targets.len() < self.max_target_atas {
            return Ok(());
        }
        let mut candidates: Vec<_> = self.targets.values().copied().collect();
        candidates.sort_by_key(|entry| entry.last_used_ms);
        for entry in candidates {
            if now_ms.saturating_sub(entry.last_used_ms) < self.min_idle_ms {
                continue;
            }
            if !entry.managed {
                self.targets.remove(&entry.spec.address);
                self.session_ready_targets.remove(&entry.spec.address);
                return Ok(());
            }
            let Some(snapshot) = self.backend.token_account(entry.spec.address).await? else {
                self.targets.remove(&entry.spec.address);
                self.session_ready_targets.remove(&entry.spec.address);
                self.persist_if_due(now_ms, true).await?;
                return Ok(());
            };
            validate_token_account(snapshot, entry.spec)?;
            if snapshot.amount != 0 {
                continue;
            }
            self.backend.close(entry.spec, self.trader).await?;
            if self
                .backend
                .token_account(entry.spec.address)
                .await?
                .is_some()
            {
                bail!("target ATA still exists after confirmed close");
            }
            self.targets.remove(&entry.spec.address);
            self.session_ready_targets.remove(&entry.spec.address);
            self.persist_if_due(now_ms, true).await?;
            return Ok(());
        }
        bail!("target ATA cache is full and has no safely evictable LRU entry")
    }

    fn restore(&mut self, bytes: &[u8]) -> Result<()> {
        let persisted: PersistedCache = serde_json::from_slice(bytes)?;
        if persisted.version != CACHE_STATE_VERSION {
            bail!("unsupported ATA cache state version");
        }
        if persisted.trader != self.trader.to_string() {
            bail!("ATA cache state belongs to a different trader");
        }
        if persisted.entries.len() > self.max_target_atas {
            bail!("ATA cache state exceeds the configured target ATA cap");
        }
        for entry in persisted.entries {
            let spec = AtaSpec {
                address: parse_pubkey(&entry.address)?,
                authority: self.trader,
                mint: parse_pubkey(&entry.mint)?,
                token_program: parse_pubkey(&entry.token_program)?,
            };
            validate_persisted_spec(spec, &self.ids)?;
            if self
                .targets
                .insert(
                    spec.address,
                    CacheEntry {
                        spec,
                        last_used_ms: entry.last_used_ms,
                        managed: true,
                    },
                )
                .is_some()
            {
                bail!("ATA cache state contains duplicate entries");
            }
        }
        Ok(())
    }

    async fn persist_if_due(&mut self, now_ms: u64, force: bool) -> Result<()> {
        if !force && now_ms.saturating_sub(self.last_state_flush_ms) < CACHE_STATE_FLUSH_INTERVAL_MS
        {
            return Ok(());
        }
        let Some(path) = self.state_path.as_deref() else {
            return Ok(());
        };
        persist_cache(path, self.trader, &self.targets).await?;
        self.last_state_flush_ms = now_ms;
        Ok(())
    }

    #[cfg(test)]
    fn target_count(&self) -> usize {
        self.targets.len()
    }
}

fn parse_pubkey(value: &str) -> Result<Pubkey> {
    Pubkey::from_str(value).map_err(Into::into)
}

fn validate_persisted_spec(spec: AtaSpec, ids: &ProgramIds) -> Result<()> {
    let supported_program = spec.token_program == ids.token_program
        || spec.token_program == Pubkey::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")?;
    if !supported_program || spec.address != canonical_ata(spec, ids) {
        bail!("ATA cache state contains an unsupported or non-canonical entry");
    }
    Ok(())
}

fn canonical_ata(spec: AtaSpec, ids: &ProgramIds) -> Pubkey {
    Pubkey::find_program_address(
        &[
            spec.authority.as_ref(),
            spec.token_program.as_ref(),
            spec.mint.as_ref(),
        ],
        &ids.associated_token_program,
    )
    .0
}

async fn persist_cache(
    path: &Path,
    trader: Pubkey,
    targets: &HashMap<Pubkey, CacheEntry>,
) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut entries: Vec<_> = targets
        .values()
        .filter(|entry| entry.managed)
        .map(|entry| PersistedEntry {
            address: entry.spec.address.to_string(),
            mint: entry.spec.mint.to_string(),
            token_program: entry.spec.token_program.to_string(),
            last_used_ms: entry.last_used_ms,
        })
        .collect();
    entries.sort_by(|left, right| left.address.cmp(&right.address));
    let bytes = serde_json::to_vec_pretty(&PersistedCache {
        version: CACHE_STATE_VERSION,
        trader: trader.to_string(),
        entries,
    })?;
    let temporary = path.with_extension("tmp");
    tokio::fs::write(&temporary, bytes).await?;
    #[cfg(unix)]
    tokio::fs::set_permissions(
        &temporary,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .await?;
    tokio::fs::rename(temporary, path).await?;
    Ok(())
}

pub async fn run<B: AtaBackend>(
    mut candidate_receiver: watch::Receiver<Option<CandidateUpdate>>,
    ready_sender: watch::Sender<Option<CandidateUpdate>>,
    mut preparer: AccountPreparer<B>,
) {
    let mut ready_key = None;
    while candidate_receiver.changed().await.is_ok() {
        let Some(candidate) = candidate_receiver.borrow().clone() else {
            ready_key = None;
            ready_sender.send_replace(None);
            continue;
        };
        let key = CandidateReadinessKey::from_candidate(&candidate);
        if ready_key == Some(key) {
            ready_sender.send_replace(Some(candidate));
            continue;
        }

        // Never leave a previously ready, different target available while its
        // replacement is still being inspected or created.
        ready_sender.send_replace(None);
        let now_ms = unix_ms();
        match preparer.prepare(&candidate, now_ms).await {
            Ok(true) => {
                // Candidate versions can advance every slot while RPC checks
                // are in flight. Publish the newest version when it has the
                // exact prerequisites that were just verified.
                if let Some(latest) = latest_with_key(&candidate_receiver, key) {
                    ready_key = Some(key);
                    ready_sender.send_replace(Some(latest));
                }
            }
            Ok(false) => {
                ready_key = None;
                ready_sender.send_replace(None);
                tracing::warn!("candidate suppressed because a non-ATA prerequisite is missing");
            }
            Err(error) => {
                ready_key = None;
                ready_sender.send_replace(None);
                tracing::warn!(error = %error, "candidate account preparation failed");
            }
        }
    }
}

/// Freezes and prepares the first published candidate for a bounded smoke test.
///
/// # Errors
///
/// Returns an error if the candidate stream closes, preparation fails, or a
/// non-ATA prerequisite is missing.
pub async fn prepare_first<B: AtaBackend>(
    mut candidate_receiver: watch::Receiver<Option<CandidateUpdate>>,
    mut preparer: AccountPreparer<B>,
) -> Result<CandidateUpdate> {
    loop {
        candidate_receiver
            .changed()
            .await
            .map_err(|_| anyhow!("candidate stream closed before publishing a candidate"))?;
        let Some(candidate) = candidate_receiver.borrow().clone() else {
            continue;
        };
        if !preparer.prepare(&candidate, unix_ms()).await? {
            bail!("first candidate is missing a non-ATA prerequisite");
        }
        return Ok(candidate);
    }
}

fn validate_token_account(snapshot: TokenAccountSnapshot, spec: AtaSpec) -> Result<()> {
    if snapshot.program_owner != spec.token_program
        || snapshot.mint != spec.mint
        || snapshot.authority != spec.authority
        || snapshot.state != 1
    {
        bail!("derived ATA exists with incompatible token-account metadata");
    }
    Ok(())
}

/// Builds the canonical control-plane instruction without signing or submitting.
/// Constructing it does not authorize an account operation or bypass budgets.
#[must_use]
pub fn create_idempotent_instruction(payer: Pubkey, spec: AtaSpec) -> Instruction {
    let ids = ProgramIds::default();
    Instruction {
        program_id: ids.associated_token_program,
        accounts: vec![
            AccountMeta::new(payer, true),
            AccountMeta::new(spec.address, false),
            AccountMeta::new_readonly(spec.authority, false),
            AccountMeta::new_readonly(spec.mint, false),
            AccountMeta::new_readonly(ids.system_program, false),
            AccountMeta::new_readonly(spec.token_program, false),
        ],
        data: vec![1],
    }
}

pub(crate) fn close_account_instruction(spec: AtaSpec, destination: Pubkey) -> Instruction {
    Instruction {
        program_id: spec.token_program,
        accounts: vec![
            AccountMeta::new(spec.address, false),
            AccountMeta::new(destination, false),
            AccountMeta::new_readonly(spec.authority, true),
        ],
        // SPL Token and Token-2022 both retain CloseAccount at tag 9.
        data: vec![9],
    }
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    };

    use arb_contracts::{
        Address, CandidateKey, ExecutionProfileId, MarketExecutionContext, SnapshotRef,
    };

    use super::*;

    #[tokio::test]
    async fn expired_control_deadline_rejects_before_any_network_request() {
        let rpc =
            RpcTransport::new("http://127.0.0.1:9".to_owned(), Duration::from_secs(10)).unwrap();
        let backend = RpcAtaBackend::new(
            rpc,
            Arc::new(SigningKey::from_test_seed([17; 32])),
            Duration::from_secs(10),
            3,
            Duration::from_secs(1),
        )
        .with_deadline(Some(Instant::now()));
        let instruction = Instruction {
            program_id: Pubkey::default(),
            accounts: Vec::new(),
            data: Vec::new(),
        };
        let began = Instant::now();
        let error = backend.submit(instruction).await.unwrap_err();
        assert!(error.to_string().contains("run stopped"));
        assert!(began.elapsed() < Duration::from_millis(100));
    }

    #[derive(Default)]
    struct FakeState {
        accounts: HashMap<Pubkey, TokenAccountSnapshot>,
        generic_accounts: HashSet<Pubkey>,
        created: Vec<Pubkey>,
        closed: Vec<Pubkey>,
        token_account_reads: usize,
        generic_account_reads: usize,
    }

    #[derive(Clone, Default)]
    struct FakeBackend(Arc<Mutex<FakeState>>);

    #[async_trait]
    impl AtaBackend for FakeBackend {
        async fn account_exists(&self, address: Pubkey) -> Result<bool> {
            let mut state = self.0.lock().unwrap();
            state.generic_account_reads = state.generic_account_reads.saturating_add(1);
            Ok(state.generic_accounts.contains(&address))
        }

        async fn token_account(&self, address: Pubkey) -> Result<Option<TokenAccountSnapshot>> {
            let mut state = self.0.lock().unwrap();
            state.token_account_reads = state.token_account_reads.saturating_add(1);
            Ok(state.accounts.get(&address).copied())
        }

        async fn create_idempotent(&self, spec: AtaSpec) -> Result<()> {
            let mut state = self.0.lock().unwrap();
            state.created.push(spec.address);
            state
                .accounts
                .entry(spec.address)
                .or_insert(TokenAccountSnapshot {
                    program_owner: spec.token_program,
                    mint: spec.mint,
                    authority: spec.authority,
                    amount: 0,
                    state: 1,
                });
            Ok(())
        }

        async fn close(&self, spec: AtaSpec, _destination: Pubkey) -> Result<()> {
            let mut state = self.0.lock().unwrap();
            state.closed.push(spec.address);
            state.accounts.remove(&spec.address);
            Ok(())
        }
    }

    #[derive(Clone)]
    struct GatedBackend {
        inner: FakeBackend,
        permits: Arc<tokio::sync::Semaphore>,
        first_read: Arc<tokio::sync::Notify>,
        reads: Arc<AtomicUsize>,
    }

    impl Default for GatedBackend {
        fn default() -> Self {
            Self {
                inner: FakeBackend::default(),
                permits: Arc::new(tokio::sync::Semaphore::new(0)),
                first_read: Arc::new(tokio::sync::Notify::new()),
                reads: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    #[async_trait]
    impl AtaBackend for GatedBackend {
        async fn account_exists(&self, address: Pubkey) -> Result<bool> {
            self.inner.account_exists(address).await
        }

        async fn token_account(&self, address: Pubkey) -> Result<Option<TokenAccountSnapshot>> {
            if self.reads.fetch_add(1, Ordering::SeqCst) == 0 {
                self.first_read.notify_one();
            }
            self.permits.acquire().await.unwrap().forget();
            self.inner.token_account(address).await
        }

        async fn create_idempotent(&self, spec: AtaSpec) -> Result<()> {
            self.inner.create_idempotent(spec).await
        }

        async fn close(&self, spec: AtaSpec, destination: Pubkey) -> Result<()> {
            self.inner.close(spec, destination).await
        }
    }

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn candidate(byte: u8, cashback: bool) -> CandidateUpdate {
        let ids = ProgramIds::default();
        let key = CandidateKey {
            target_mint: address(byte),
            pump_pool: address(byte.saturating_add(1)),
            meteora_pool: address(byte.saturating_add(2)),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 1,
                observed_at_unix_ms: 1,
            },
            valid_until_slot: 132,
            market: MarketExecutionContext {
                target_token_program: Address::new(ids.token_program.to_bytes()),
                pump_is_cashback_coin: cashback,
                pump_global_config: address(10),
                pump_base_vault: address(11),
                pump_quote_vault: address(12),
                pump_protocol_fee_recipient: address(13),
                pump_buyback_fee_recipient: address(14),
                pump_coin_creator: address(15),
                meteora_bitmap_extension: None,
                meteora_reserve_x: address(16),
                meteora_reserve_y: address(17),
                meteora_oracle: address(18),
                meteora_bin_arrays: vec![address(19)],
            },
        }
    }

    #[tokio::test]
    async fn prepares_missing_accounts_outside_the_hot_path() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let mut preparer =
            AccountPreparer::new(backend.clone(), trader, 50, Duration::ZERO).unwrap();
        let candidate = candidate(1, false);

        assert!(preparer.prepare(&candidate, 1).await.unwrap());
        let reads_after_first = backend.0.lock().unwrap().token_account_reads;
        assert!(preparer.prepare(&candidate, 2).await.unwrap());
        assert_eq!(preparer.target_count(), 1);
        assert_eq!(backend.0.lock().unwrap().created.len(), 2);
        assert_eq!(
            backend.0.lock().unwrap().token_account_reads,
            reads_after_first,
            "a process-local ready target must not repeat RPC reads"
        );
    }

    #[tokio::test]
    async fn in_flight_preparation_releases_the_latest_compatible_version() {
        let backend = GatedBackend::default();
        let trader = Pubkey::new_unique();
        let preparer = AccountPreparer::new(backend.clone(), trader, 50, Duration::ZERO).unwrap();
        let (candidate_sender, candidate_receiver) = watch::channel(None);
        let (ready_sender, mut ready_receiver) = watch::channel(None);
        let task = tokio::spawn(run(candidate_receiver, ready_sender, preparer));

        let first = candidate(1, false);
        let started = backend.first_read.notified();
        candidate_sender.send_replace(Some(first.clone()));
        tokio::time::timeout(Duration::from_secs(1), started)
            .await
            .unwrap();

        let mut latest = first;
        latest.candidate_version = 2;
        latest.snapshot.source_slot = 101;
        latest.snapshot.version = 2;
        latest.valid_until_slot = 133;
        candidate_sender.send_replace(Some(latest.clone()));

        // A fresh candidate requires four token-account reads on its first
        // preparation. No permits remain for a second full preparation.
        backend.permits.add_permits(4);
        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                ready_receiver.changed().await.unwrap();
                if ready_receiver.borrow().is_some() {
                    break;
                }
            }
        })
        .await
        .unwrap();

        assert_eq!(ready_receiver.borrow().as_ref(), Some(&latest));
        assert_eq!(backend.reads.load(Ordering::SeqCst), 4);
        task.abort();
    }

    #[tokio::test]
    async fn feed_clear_preserves_process_local_account_readiness() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let preparer = AccountPreparer::new(backend.clone(), trader, 50, Duration::ZERO).unwrap();
        let (candidate_sender, candidate_receiver) = watch::channel(None);
        let (ready_sender, mut ready_receiver) = watch::channel(None);
        let task = tokio::spawn(run(candidate_receiver, ready_sender, preparer));
        let candidate = candidate(1, false);

        candidate_sender.send_replace(Some(candidate.clone()));
        while ready_receiver.borrow().is_none() {
            ready_receiver.changed().await.unwrap();
        }
        let first_reads = backend.0.lock().unwrap().token_account_reads;

        candidate_sender.send_replace(None);
        while ready_receiver.borrow().is_some() {
            ready_receiver.changed().await.unwrap();
        }
        candidate_sender.send_replace(Some(candidate));
        while ready_receiver.borrow().is_none() {
            ready_receiver.changed().await.unwrap();
        }

        assert_eq!(backend.0.lock().unwrap().token_account_reads, first_reads);
        task.abort();
    }

    #[tokio::test]
    async fn restored_target_is_validated_once_before_using_the_session_fast_path() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let state_path = std::env::temp_dir().join(format!(
            "sol-arb-ata-session-cache-{}-{}.json",
            std::process::id(),
            Pubkey::new_unique()
        ));
        let candidate = candidate(1, false);
        let mut first = AccountPreparer::load(
            backend.clone(),
            trader,
            MAX_MANAGED_TARGET_ATAS,
            Duration::ZERO,
            state_path.clone(),
        )
        .await
        .unwrap();
        first.prepare(&candidate, 1).await.unwrap();
        drop(first);

        let mut restored = AccountPreparer::load(
            backend.clone(),
            trader,
            MAX_MANAGED_TARGET_ATAS,
            Duration::ZERO,
            state_path.clone(),
        )
        .await
        .unwrap();
        let before = backend.0.lock().unwrap().token_account_reads;
        restored.prepare(&candidate, 2).await.unwrap();
        let after_validation = backend.0.lock().unwrap().token_account_reads;
        assert_eq!(after_validation, before + 2);
        restored.prepare(&candidate, 3).await.unwrap();
        assert_eq!(
            backend.0.lock().unwrap().token_account_reads,
            after_validation
        );
        tokio::fs::remove_file(state_path).await.unwrap();
    }

    #[test]
    fn rejects_a_target_cache_limit_above_fifty() {
        let result = AccountPreparer::new(
            FakeBackend::default(),
            Pubkey::new_unique(),
            MAX_MANAGED_TARGET_ATAS + 1,
            Duration::ZERO,
        );

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn restores_managed_lru_entries_across_restart() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let state_path = std::env::temp_dir().join(format!(
            "sol-arb-ata-cache-{}-{}.json",
            std::process::id(),
            Pubkey::new_unique()
        ));
        let candidate = candidate(1, false);
        let mut preparer = AccountPreparer::load(
            backend.clone(),
            trader,
            MAX_MANAGED_TARGET_ATAS,
            Duration::ZERO,
            state_path.clone(),
        )
        .await
        .unwrap();
        preparer.prepare(&candidate, 1).await.unwrap();
        drop(preparer);

        let restored = AccountPreparer::load(
            backend,
            trader,
            MAX_MANAGED_TARGET_ATAS,
            Duration::ZERO,
            state_path.clone(),
        )
        .await
        .unwrap();

        assert_eq!(restored.target_count(), 1);
        tokio::fs::remove_file(state_path).await.unwrap();
    }

    #[tokio::test]
    async fn evicts_zero_balance_lru_before_admitting_a_new_target() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let mut preparer =
            AccountPreparer::new(backend.clone(), trader, 2, Duration::from_millis(10)).unwrap();
        let first = candidate(1, false);
        let second = candidate(30, false);
        let third = candidate(60, false);
        let first_ata =
            ExecutorAccounts::derive(trader, &first, &ProgramIds::default()).user_target;

        preparer.prepare(&first, 1).await.unwrap();
        preparer.prepare(&second, 2).await.unwrap();
        preparer.prepare(&third, 100).await.unwrap();

        let state = backend.0.lock().unwrap();
        assert_eq!(preparer.target_count(), 2);
        assert_eq!(state.closed, vec![first_ata]);
        assert!(!state.accounts.contains_key(&first_ata));
    }

    #[tokio::test]
    async fn refuses_to_evict_nonzero_target_accounts() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let mut preparer =
            AccountPreparer::new(backend.clone(), trader, 2, Duration::ZERO).unwrap();
        let first = candidate(1, false);
        let second = candidate(30, false);
        preparer.prepare(&first, 1).await.unwrap();
        preparer.prepare(&second, 2).await.unwrap();
        for snapshot in backend.0.lock().unwrap().accounts.values_mut() {
            if snapshot.mint != ProgramIds::default().wsol_mint {
                snapshot.amount = 1;
            }
        }

        let error = preparer
            .prepare(&candidate(60, false), 100)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("no safely evictable"));
        assert!(backend.0.lock().unwrap().closed.is_empty());
        assert_eq!(preparer.target_count(), 2);
    }

    #[tokio::test]
    async fn shared_cashback_ata_does_not_consume_target_capacity() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let candidate = candidate(1, true);
        let accounts = ExecutorAccounts::derive(trader, &candidate, &ProgramIds::default());
        backend
            .0
            .lock()
            .unwrap()
            .generic_accounts
            .insert(accounts.pump_user_volume_accumulator);
        let mut preparer =
            AccountPreparer::new(backend.clone(), trader, 1, Duration::ZERO).unwrap();

        assert!(preparer.prepare(&candidate, 1).await.unwrap());
        let reads_after_first = backend.0.lock().unwrap().generic_account_reads;
        assert!(preparer.prepare(&candidate, 2).await.unwrap());
        assert_eq!(preparer.target_count(), 1);
        assert_eq!(backend.0.lock().unwrap().created.len(), 3);
        assert_eq!(
            backend.0.lock().unwrap().generic_account_reads,
            reads_after_first
        );
    }

    #[tokio::test]
    async fn smoke_limit_caps_only_new_target_ata_creation() {
        let backend = FakeBackend::default();
        let trader = Pubkey::new_unique();
        let mut preparer = AccountPreparer::new(backend.clone(), trader, 50, Duration::ZERO)
            .unwrap()
            .with_new_target_creation_limit(1);

        assert!(preparer.prepare(&candidate(1, false), 1).await.unwrap());
        let error = preparer
            .prepare(&candidate(30, false), 2)
            .await
            .unwrap_err();

        assert!(error.to_string().contains("creation limit reached"));
        assert_eq!(preparer.target_count(), 1);
        // One shared WSOL ATA plus one target ATA were created.
        assert_eq!(backend.0.lock().unwrap().created.len(), 2);
    }

    #[test]
    fn ata_instruction_shapes_are_pinned() {
        let ids = ProgramIds::default();
        let payer = Pubkey::new_unique();
        let spec = AtaSpec {
            address: Pubkey::new_unique(),
            authority: payer,
            mint: Pubkey::new_unique(),
            token_program: ids.token_program,
        };
        let create = create_idempotent_instruction(payer, spec);
        assert_eq!(create.program_id, ids.associated_token_program);
        assert_eq!(create.data, [1]);
        assert_eq!(create.accounts.len(), 6);
        assert!(create.accounts[0].is_signer);
        let close = close_account_instruction(spec, payer);
        assert_eq!(close.program_id, ids.token_program);
        assert_eq!(close.data, [9]);
        assert_eq!(close.accounts.len(), 3);
        assert!(close.accounts[2].is_signer);
    }
}

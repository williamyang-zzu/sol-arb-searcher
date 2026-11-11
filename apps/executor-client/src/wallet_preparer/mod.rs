//! Bounded wallet control plane and RPC-free local admission.
pub mod backend;
pub mod config;
pub mod intake;
mod journal;
mod worker;

use anyhow::{ensure, Result};
use arb_contracts::{Address, CandidateUpdate};
use arb_executor_program_client::accounts::{ProgramIds, TraderAccounts};
use backend::WalletBackend;
use config::WalletConfig;
use serde::{Deserialize, Serialize};
use solana_pubkey::Pubkey;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, RwLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct WalletKey {
    pub mint: Address,
    pub token_program: Address,
}

impl WalletKey {
    #[must_use]
    pub fn from_candidate(c: &CandidateUpdate) -> Self {
        Self {
            mint: c.key.target_mint,
            token_program: c.market.target_token_program,
        }
    }
    pub(super) fn valid(self) -> bool {
        !self.mint.is_default()
            && self.mint.to_string() != "So11111111111111111111111111111111111111112"
            && matches!(
                self.token_program.to_string().as_str(),
                "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
                    | "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
            )
    }
    pub(super) fn spec(self, trader: Pubkey) -> crate::account_preparer::AtaSpec {
        let mint = Pubkey::new_from_array(self.mint.to_bytes());
        let token_program = Pubkey::new_from_array(self.token_program.to_bytes());
        let accounts = TraderAccounts::derive(trader, mint, token_program, &ProgramIds::default());
        crate::account_preparer::AtaSpec {
            address: accounts.user_target,
            authority: trader,
            mint,
            token_program,
        }
    }
}

struct Gate {
    users: AtomicUsize,
    draining: AtomicBool,
    latest_expiry_height: AtomicU64,
    last_used_ms: AtomicU64,
    recovery_hold: AtomicBool,
}
impl Gate {
    fn new(recovery_hold: bool, last_used_ms: u64) -> Self {
        Self {
            users: AtomicUsize::new(0),
            draining: AtomicBool::new(false),
            latest_expiry_height: AtomicU64::new(0),
            last_used_ms: AtomicU64::new(last_used_ms),
            recovery_hold: AtomicBool::new(recovery_hold),
        }
    }
}
struct Certificate {
    first_ready: Instant,
    verified_at: Instant,
    expires_at: Instant,
    cashback: bool,
}
struct LiveEntry {
    gate: Arc<Gate>,
    certificate: Option<Certificate>,
}
#[derive(Default)]
struct LocalState {
    entries: BTreeMap<WalletKey, LiveEntry>,
}

#[derive(Default)]
struct Stats {
    batches: AtomicU64,
    rpc_errors: AtomicU64,
    local_hits: AtomicU64,
    local_misses: AtomicU64,
    skipped_ingress: AtomicU64,
    capacity_deferred: AtomicU64,
    renewals: AtomicU64,
    creations: AtomicU64,
    closures: AtomicU64,
}

#[derive(Clone)]
pub struct WalletReadiness {
    running: Arc<AtomicBool>,
    submission_expiry_bound: Arc<AtomicU64>,
    state: Arc<RwLock<LocalState>>,
    stats: Arc<Stats>,
    directory: watch::Receiver<Option<DirectorySample>>,
    directory_max_age: Duration,
}

/// Local admission evidence only; never initiates repair or changes eligibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WalletAdmissionMiss {
    Stopped,
    DirectoryUnknown,
    DirectoryNotAuthoritative,
    DirectoryExpired,
    DirectoryAfterIngress,
    StateUnavailable,
    EntryMissing,
    CertificateMissing,
    ReadyAfterIngress,
    CertificateFuture,
    CertificateExpired,
    CashbackMissing,
    Draining,
}

impl WalletAdmissionMiss {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::DirectoryUnknown => "directory-unknown",
            Self::DirectoryNotAuthoritative => "directory-not-authoritative",
            Self::DirectoryExpired => "directory-expired",
            Self::DirectoryAfterIngress => "directory-after-ingress",
            Self::StateUnavailable => "local-state-unavailable",
            Self::EntryMissing => "entry-not-admitted",
            Self::CertificateMissing => "certificate-missing",
            Self::ReadyAfterIngress => "ready-after-ingress",
            Self::CertificateFuture => "certificate-future",
            Self::CertificateExpired => "certificate-expired",
            Self::CashbackMissing => "cashback-prerequisite-missing",
            Self::Draining => "account-draining",
        }
    }
}

struct ProofOwner(WalletReadiness);
impl Drop for ProofOwner {
    fn drop(&mut self) {
        self.0.stop();
        if let Ok(mut state) = self.0.state.write() {
            for entry in state.entries.values_mut() {
                entry.certificate = None;
            }
        }
    }
}

/// A local protection against account closure; never contains an RPC client.
pub struct WalletLease {
    pub key: WalletKey,
    gate: Arc<Gate>,
}
impl WalletLease {
    /// Must run before initial submission polling, including uncertain ACKs.
    pub fn record_submission(&self, last_valid_block_height: u64) {
        self.gate
            .latest_expiry_height
            .fetch_max(last_valid_block_height, Ordering::SeqCst);
        self.gate
            .last_used_ms
            .fetch_max(unix_ms(), Ordering::SeqCst);
    }
}
impl Drop for WalletLease {
    fn drop(&mut self) {
        self.gate.users.fetch_sub(1, Ordering::SeqCst);
    }
}

impl WalletReadiness {
    /// A local comparison only; durable reservation is extended in the actor.
    #[must_use]
    pub fn permits_blockhash(&self, last_valid_height: u64) -> bool {
        self.running.load(Ordering::SeqCst)
            && last_valid_height > 0
            && last_valid_height <= self.submission_expiry_bound.load(Ordering::SeqCst)
    }
    /// Immediately withdraw all admission/control permission before task cancellation.
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
    /// Locally count finite certificates; startup never starts a Burst.
    #[must_use]
    pub fn ready_count(&self) -> usize {
        if !self.running.load(Ordering::SeqCst) {
            return 0;
        }
        let current = self.directory.borrow();
        if !current.as_ref().is_some_and(|s| {
            s.directory.authoritative && s.received.elapsed() <= self.directory_max_age
        }) {
            return 0;
        }
        self.state.try_read().map_or(0, |state| {
            state
                .entries
                .values()
                .filter(|e| {
                    !e.gate.draining.load(Ordering::SeqCst)
                        && e.certificate
                            .as_ref()
                            .is_some_and(|c| c.expires_at > Instant::now())
                })
                .count()
        })
    }

    /// Pure local try-read: contention skips instead of waiting for the actor.
    #[must_use]
    pub fn acquire(&self, candidate: &CandidateUpdate, received: Instant) -> Option<WalletLease> {
        self.acquire_diagnosed(candidate, received).ok()
    }

    /// Same nonblocking admission and accounting, with a finite diagnostic reason.
    /// # Errors
    /// Returns the actual failed local guard; does not query or repair accounts.
    pub fn acquire_diagnosed(
        &self,
        candidate: &CandidateUpdate,
        received: Instant,
    ) -> std::result::Result<WalletLease, WalletAdmissionMiss> {
        self.acquire_key_diagnosed(
            WalletKey::from_candidate(candidate),
            candidate.market.pump_is_cashback_coin,
            received,
        )
    }
    #[cfg(test)]
    fn acquire_key(
        &self,
        key: WalletKey,
        cashback: bool,
        received: Instant,
    ) -> Option<WalletLease> {
        self.acquire_key_diagnosed(key, cashback, received).ok()
    }

    fn acquire_key_diagnosed(
        &self,
        key: WalletKey,
        cashback: bool,
        received: Instant,
    ) -> std::result::Result<WalletLease, WalletAdmissionMiss> {
        let lease = (|| {
            if !self.running.load(Ordering::SeqCst) {
                return Err(WalletAdmissionMiss::Stopped);
            }
            let directory = self.directory.borrow();
            let sample = directory
                .as_ref()
                .ok_or(WalletAdmissionMiss::DirectoryUnknown)?;
            if !sample.directory.authoritative {
                return Err(WalletAdmissionMiss::DirectoryNotAuthoritative);
            }
            if sample.received.elapsed() > self.directory_max_age {
                return Err(WalletAdmissionMiss::DirectoryExpired);
            }
            if sample.continuous_since > received {
                return Err(WalletAdmissionMiss::DirectoryAfterIngress);
            }
            let state = self
                .state
                .try_read()
                .map_err(|_| WalletAdmissionMiss::StateUnavailable)?;
            let entry = state
                .entries
                .get(&key)
                .ok_or(WalletAdmissionMiss::EntryMissing)?;
            let cert = entry
                .certificate
                .as_ref()
                .ok_or(WalletAdmissionMiss::CertificateMissing)?;
            let now = Instant::now();
            if cert.first_ready > received {
                return Err(WalletAdmissionMiss::ReadyAfterIngress);
            }
            if cert.verified_at > now {
                return Err(WalletAdmissionMiss::CertificateFuture);
            }
            if cert.expires_at <= now {
                return Err(WalletAdmissionMiss::CertificateExpired);
            }
            if cashback && !cert.cashback {
                return Err(WalletAdmissionMiss::CashbackMissing);
            }
            if entry.gate.draining.load(Ordering::SeqCst) {
                return Err(WalletAdmissionMiss::Draining);
            }
            entry.gate.users.fetch_add(1, Ordering::SeqCst);
            if entry.gate.draining.load(Ordering::SeqCst) {
                entry.gate.users.fetch_sub(1, Ordering::SeqCst);
                return Err(WalletAdmissionMiss::Draining);
            }
            entry
                .gate
                .last_used_ms
                .fetch_max(unix_ms(), Ordering::SeqCst);
            Ok(WalletLease {
                key,
                gate: entry.gate.clone(),
            })
        })();
        if lease.is_ok() {
            self.stats.local_hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.stats.local_misses.fetch_add(1, Ordering::Relaxed);
        }
        lease
    }
    pub fn record_cold_ingress(&self) {
        self.stats.skipped_ingress.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct DirectorySample {
    pub directory: arb_contracts::account_preparation::AccountPreparationDirectory,
    pub received: Instant,
    /// Local uninterrupted authoritative lease start; never reset by replay.
    pub continuous_since: Instant,
}

/// Rechecked at the actual initial HTTP poll, after query-budget waiting.
pub struct ControlGuard {
    running: Arc<AtomicBool>,
    directories: watch::Receiver<Option<DirectorySample>>,
    lease_age: Duration,
    key: WalletKey,
    kind: backend::OperationKind,
    gate: Option<Arc<Gate>>,
    stop_at: Option<tokio::time::Instant>,
}
impl ControlGuard {
    #[must_use]
    pub fn allows(&self) -> bool {
        if !self.running.load(Ordering::SeqCst) {
            return false;
        }
        if self
            .stop_at
            .is_some_and(|end| tokio::time::Instant::now() >= end)
        {
            return false;
        }
        let current = self.directories.borrow();
        let Some(sample) = current
            .as_ref()
            .filter(|s| s.received.elapsed() <= self.lease_age && s.directory.authoritative)
        else {
            return false;
        };
        match self.kind {
            backend::OperationKind::Create => sample.directory.scopes.iter().any(|h| {
                h.target_mint == self.key.mint && h.token_program == self.key.token_program
            }),
            backend::OperationKind::Close => {
                !sample
                    .directory
                    .retained_target_mints
                    .contains(&self.key.mint)
                    && self.gate.as_ref().is_some_and(|g| {
                        g.draining.load(Ordering::SeqCst)
                            && g.users.load(Ordering::SeqCst) == 0
                            && !g.recovery_hold.load(Ordering::SeqCst)
                    })
            }
        }
    }
}

/// Starts the bounded actor. Dropping the returned task cancels control work.
///
/// # Errors
/// Invalid network/owner journals or locked state fail closed before publishing READY.
pub async fn start(
    config: WalletConfig,
    backend: Arc<dyn WalletBackend>,
    trader: Pubkey,
    directories: watch::Receiver<Option<DirectorySample>>,
    lease_age: Duration,
    stop_at: Option<tokio::time::Instant>,
    smoke_limit: Option<usize>,
) -> Result<(WalletReadiness, tokio::task::JoinHandle<()>)> {
    ensure!(!lease_age.is_zero(), "preparation directory lease invalid");
    let genesis = backend.genesis().await?;
    let lock = journal::OwnerLock::acquire(&genesis, &trader.to_string())?;
    let journal = journal::Journal::load(&config, genesis, trader.to_string()).await?;
    let state = Arc::new(RwLock::new(LocalState::default()));
    for r in &journal.records {
        state
            .write()
            .map_err(|_| anyhow::anyhow!("wallet state poisoned"))?
            .entries
            .insert(
                r.key,
                LiveEntry {
                    gate: Arc::new(Gate::new(r.protected, r.last_used_ms)),
                    certificate: None,
                },
            );
    }
    let handle = WalletReadiness {
        running: Arc::new(AtomicBool::new(true)),
        submission_expiry_bound: Arc::new(AtomicU64::new(0)),
        state,
        stats: Arc::new(Stats::default()),
        directory: directories.clone(),
        directory_max_age: lease_age,
    };
    let worker = worker::Worker::new(
        config,
        backend,
        trader,
        directories,
        lease_age,
        stop_at,
        smoke_limit,
        journal,
        handle.clone(),
    );
    let proof_owner = ProofOwner(handle.clone());
    let task = tokio::spawn(async move {
        let _lock = lock;
        let _proof_owner = proof_owner;
        if worker.run().await.is_err() {
            tracing::error!(
                "wallet preparation stopped; local proofs expire; funds remain reserved"
            );
        }
    });
    Ok((handle, task))
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| d.as_millis().try_into().ok())
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;

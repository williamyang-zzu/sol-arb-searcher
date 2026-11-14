//! Single budget/ownership owner; asynchronous batches never own local locks.

use super::{
    backend::{Account, ControlSubmission, OperationKind, WalletBackend},
    config::WalletConfig,
    journal::{Journal, Ownership, Pending, Receipt, Record},
    unix_ms, Certificate, ControlGuard, DirectorySample, Gate, LiveEntry, WalletKey,
    WalletReadiness,
};
use anyhow::{ensure, Result};
use arb_executor_program_client::accounts::{ProgramIds, TraderAccounts};
use solana_pubkey::Pubkey;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch};

// Reserve ahead in the background; exceeding it pauses a send, never performs I/O.
const EXPIRY_RESERVATION_BLOCKS: u64 = 512;

struct ReadTask(tokio::task::JoinHandle<()>);
impl Drop for ReadTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Batch {
    started: Instant,
    accounts: BTreeMap<Pubkey, Option<Account>>,
    finalized_height: Option<u64>,
    submission_expiry_bound: Option<u64>,
}

pub(super) struct Worker {
    config: WalletConfig,
    backend: Arc<dyn WalletBackend>,
    trader: Pubkey,
    directories: watch::Receiver<Option<DirectorySample>>,
    lease_age: Duration,
    stop_at: Option<tokio::time::Instant>,
    smoke_limit: Option<usize>,
    journal: Journal,
    recovered_expiry_bound: Option<u64>,
    local: WalletReadiness,
    requirements: BTreeMap<WalletKey, bool>,
    idle_since: BTreeMap<WalletKey, Instant>,
    last_batch: Option<Instant>,
    scope_hints: BTreeMap<
        arb_contracts::Address,
        arb_contracts::account_preparation::AccountPreparationHint,
    >,
    referenced_mints: BTreeSet<arb_contracts::Address>,
    // At most one finite diagnostic status per admitted journal record.
    validation_status: BTreeMap<WalletKey, &'static str>,
}

impl Worker {
    #[allow(clippy::too_many_arguments)] // Explicit control-plane boundary, no global configuration.
    pub fn new(
        config: WalletConfig,
        backend: Arc<dyn WalletBackend>,
        trader: Pubkey,
        directories: watch::Receiver<Option<DirectorySample>>,
        lease_age: Duration,
        stop_at: Option<tokio::time::Instant>,
        smoke_limit: Option<usize>,
        journal: Journal,
        local: WalletReadiness,
    ) -> Self {
        let recovered_expiry_bound = journal.submission_expiry_bound;
        Self {
            config,
            backend,
            trader,
            directories,
            lease_age,
            stop_at,
            smoke_limit,
            journal,
            recovered_expiry_bound,
            local,
            requirements: BTreeMap::new(),
            idle_since: BTreeMap::new(),
            last_batch: None,
            scope_hints: BTreeMap::new(),
            referenced_mints: BTreeSet::new(),
            validation_status: BTreeMap::new(),
        }
    }
    fn stopped(&self) -> bool {
        self.stop_at
            .is_some_and(|end| tokio::time::Instant::now() >= end)
    }
    fn authoritative(&self) -> bool {
        self.directories
            .borrow()
            .as_ref()
            .is_some_and(|s| s.received.elapsed() <= self.lease_age && s.directory.authoritative)
    }
    fn update_membership(&mut self) {
        if !self.authoritative() {
            return;
        }
        let sample = self
            .directories
            .borrow()
            .clone()
            .expect("checked directory");
        let mut req = BTreeMap::new();
        self.referenced_mints = sample
            .directory
            .retained_target_mints
            .iter()
            .copied()
            .collect();
        self.scope_hints
            .retain(|id, _| sample.directory.retained_scope_ids.contains(id));
        for hint in sample.directory.scopes {
            self.scope_hints.insert(hint.scope_id, hint);
        }
        for hint in self.scope_hints.values() {
            let key = WalletKey {
                mint: hint.target_mint,
                token_program: hint.token_program,
            };
            if key.valid() {
                req.entry(key)
                    .and_modify(|v| *v |= hint.needs_cashback)
                    .or_insert(hint.needs_cashback);
            }
        }
        let now = Instant::now();
        for r in &self.journal.records {
            if self.referenced_mints.contains(&r.key.mint) {
                self.idle_since.remove(&r.key);
            } else {
                self.idle_since.entry(r.key).or_insert(now);
            }
        }
        for key in req.keys() {
            if self.journal.records.iter().any(|r| r.key == *key) {
                continue;
            }
            if self.journal.records.len() >= self.config.max_targets {
                // Removing a reusable external descriptor does not close any account.
                let victim = self.journal.records.iter().position(|r| {
                    r.ownership == Ownership::External
                        // A submitted create remains External until chain evidence
                        // proves ownership. Its slot and reservations must survive
                        // directory changes, including immediately after restart.
                        && self.journal.pending.as_ref().is_none_or(|p| p.key != r.key)
                        && !self.referenced_mints.contains(&r.key.mint)
                        && self
                            .local
                            .state
                            .read()
                            .expect("wallet state")
                            .entries
                            .get(&r.key)
                            .is_some_and(|e| {
                                e.gate.users.load(Ordering::SeqCst) == 0
                                    && e.gate.latest_expiry_height.load(Ordering::SeqCst) == 0
                            })
                });
                if let Some(index) = victim {
                    let old = self.journal.records.remove(index);
                    self.local
                        .state
                        .write()
                        .expect("wallet state")
                        .entries
                        .remove(&old.key);
                    self.idle_since.remove(&old.key);
                    self.validation_status.remove(&old.key);
                } else {
                    self.local
                        .stats
                        .capacity_deferred
                        .fetch_add(1, Ordering::Relaxed);
                    continue;
                }
            }
            self.journal.records.push(Record {
                key: *key,
                ownership: Ownership::External,
                lamports: None,
                protected: false,
                last_used_ms: unix_ms(),
            });
            self.last_batch = None;
            self.local
                .state
                .write()
                .expect("wallet state")
                .entries
                .insert(
                    *key,
                    LiveEntry {
                        gate: Arc::new(Gate::new(false, unix_ms())),
                        certificate: None,
                    },
                );
        }
        self.requirements = req;
    }
    fn spawn_batch(&mut self, sender: &mpsc::Sender<Result<Batch>>) -> ReadTask {
        let mut keys = BTreeSet::new();
        let ids = ProgramIds::default();
        for r in &self.journal.records {
            let spec = r.key.spec(self.trader);
            let a = TraderAccounts::derive(self.trader, spec.mint, spec.token_program, &ids);
            keys.extend([
                a.user_target,
                a.user_wsol,
                a.volume,
                a.cashback_wsol,
                spec.mint,
            ]);
        }
        keys.insert(self.trader);
        let backend = self.backend.clone();
        let batch_size = self.config.batch_size;
        let protect_submissions = self.config.protect_submissions;
        let sender = sender.clone();
        self.last_batch = Some(Instant::now());
        self.local.stats.batches.fetch_add(1, Ordering::Relaxed);
        ReadTask(tokio::spawn(async move {
            let started = Instant::now();
            let mut accounts = BTreeMap::new();
            for chunk in keys.into_iter().collect::<Vec<_>>().chunks(batch_size) {
                let result = backend.accounts(chunk).await;
                match result {
                    Ok(values) if values.len() == chunk.len() => {
                        accounts.extend(chunk.iter().copied().zip(values));
                    }
                    result => {
                        let _ = sender
                            .send(Err(result.err().unwrap_or_else(|| {
                                anyhow::anyhow!("wallet batch shape mismatch")
                            })))
                            .await;
                        return;
                    }
                }
            }
            let submission_expiry_bound = if protect_submissions {
                match backend.latest_valid_height().await.and_then(|height| {
                    height
                        .checked_add(EXPIRY_RESERVATION_BLOCKS)
                        .ok_or_else(|| anyhow::anyhow!("wallet expiry bound overflow"))
                }) {
                    Ok(height) => Some(height),
                    Err(error) => {
                        let _ = sender.send(Err(error)).await;
                        return;
                    }
                }
            } else {
                None
            };
            let finalized_height = backend.finalized_height().await.ok();
            let _ = sender
                .send(Ok(Batch {
                    started,
                    accounts,
                    finalized_height,
                    submission_expiry_bound,
                }))
                .await;
        }))
    }

    pub async fn run(mut self) -> Result<()> {
        let (sender, mut results) = mpsc::channel::<Result<Batch>>(1);
        let mut batch_in_flight = false;
        let mut _read_task = None;
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut diagnostic_at = Instant::now();
        let mut control_at = Instant::now()
            .checked_sub(Duration::from_secs(30))
            .unwrap_or_else(Instant::now);
        loop {
            if self.stopped() {
                break;
            }
            tokio::select! {
                _=tick.tick()=>{},
                changed=self.directories.changed()=>{if changed.is_err(){break;}},
                Some(result)=results.recv()=>{
                    batch_in_flight=false;
                    match result {
                        Ok(batch)=>self.apply_batch(&batch).await?,
                        Err(error)=>{
                            self.local.stats.rpc_errors.fetch_add(1,Ordering::Relaxed);
                            let (failure_class,rpc_code)=super::backend::query_error_class(&error);
                            tracing::warn!(failure_class,rpc_code,"wallet batch unavailable; existing certificates keep original expiry");
                        }
                    }
                }
            }
            self.update_membership();
            if !batch_in_flight
                && !self.journal.records.is_empty()
                && self
                    .last_batch
                    .is_none_or(|at| at.elapsed() >= self.config.refresh)
            {
                batch_in_flight = true;
                _read_task = Some(self.spawn_batch(&sender));
            }
            if self.authoritative() && control_at.elapsed() >= Duration::from_secs(5) {
                control_at = Instant::now();
                if self.journal.pending.is_some() {
                    self.reconcile_pending().await?;
                } else if self.config.allow_close {
                    self.try_close().await?;
                }
            }
            if diagnostic_at.elapsed() >= Duration::from_secs(30) {
                self.diagnostics();
                diagnostic_at = Instant::now();
            }
        }
        self.diagnostics();
        // Invalidate on normal actor exit; a hard failure still has finite certificates.
        for e in self
            .local
            .state
            .write()
            .expect("wallet state")
            .entries
            .values_mut()
        {
            e.certificate = None;
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)] // Cohort validation, durable protection, then proof publication must stay ordered.
    async fn apply_batch(&mut self, batch: &Batch) -> Result<()> {
        if self.stopped() {
            return Ok(());
        }
        let ids = ProgramIds::default();
        let now = Instant::now();
        let mut create = None;
        let mut certificates = Vec::new();
        let recovered_drained = self
            .recovered_expiry_bound
            .is_some_and(|bound| batch.finalized_height.is_some_and(|height| height > bound));
        for r in &mut self.journal.records {
            let spec = r.key.spec(self.trader);
            if !batch.accounts.contains_key(&spec.address) {
                continue;
            }
            let accounts = TraderAccounts::derive(self.trader, spec.mint, spec.token_program, &ids);
            let valid_token = |key, spec| {
                batch
                    .accounts
                    .get(&key)
                    .and_then(Option::as_ref)
                    .is_some_and(|a| a.matches_token(spec))
            };
            let shared = crate::account_preparer::AtaSpec {
                address: accounts.user_wsol,
                authority: self.trader,
                mint: ids.wsol_mint,
                token_program: ids.token_program,
            };
            let cashback = crate::account_preparer::AtaSpec {
                address: accounts.cashback_wsol,
                authority: accounts.volume,
                ..shared
            };
            let cashback_ready = batch
                .accounts
                .get(&accounts.volume)
                .and_then(Option::as_ref)
                .is_some_and(|a| a.owner == ids.pump_program)
                && valid_token(accounts.cashback_wsol, cashback);
            let target = batch.accounts.get(&spec.address).and_then(Option::as_ref);
            r.lamports = Some(target.map_or(0, |a| a.lamports));
            let required_cashback = self.requirements.get(&r.key).copied().unwrap_or(false);
            let mint_supported = batch
                .accounts
                .get(&spec.mint)
                .and_then(Option::as_ref)
                .is_some_and(|a| a.supported_mint_account_size(spec.token_program).is_some());
            let shared_valid = valid_token(accounts.user_wsol, shared);
            let target_valid = valid_token(accounts.user_target, spec);
            let pending = self
                .journal
                .pending
                .as_ref()
                .is_some_and(|p| p.key == r.key);
            let good = mint_supported
                && shared_valid
                && target_valid
                && (!required_cashback || cashback_ready)
                && !pending;
            let reason = if !mint_supported {
                "mint-missing-or-unsupported"
            } else if !shared_valid {
                "shared-wsol-missing-or-invalid"
            } else if target.is_none() {
                "target-ata-missing"
            } else if !target_valid {
                "target-ata-invalid"
            } else if required_cashback && !cashback_ready {
                "cashback-prerequisite-missing"
            } else if pending {
                "account-operation-pending"
            } else {
                "account-prerequisites-valid"
            };
            if self.validation_status.insert(r.key, reason) != Some(reason) {
                tracing::info!(target_mint = %r.key.mint, token_program = %r.key.token_program,
                    reason, required_cashback, prerequisites_valid = good,
                    "wallet target verification changed");
            }
            {
                let mut state = self.local.state.write().expect("wallet state");
                let e = state
                    .entries
                    .get_mut(&r.key)
                    .expect("journal entry has local gate");
                if recovered_drained {
                    e.gate.recovery_hold.store(false, Ordering::SeqCst);
                }
                let first_ready = e
                    .certificate
                    .as_ref()
                    .filter(|c| c.expires_at > now && (!required_cashback || c.cashback))
                    .map(|c| (c.first_ready, c.expires_at));
                if !good {
                    e.certificate = None;
                }
                certificates.push((r.key, good, cashback_ready, first_ready));
                let expiry = e.gate.latest_expiry_height.load(Ordering::SeqCst);
                if batch.finalized_height.is_some_and(|height| height > expiry) {
                    let _ = e.gate.latest_expiry_height.compare_exchange(
                        expiry,
                        0,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    );
                }
                r.last_used_ms = r
                    .last_used_ms
                    .max(e.gate.last_used_ms.load(Ordering::SeqCst));
                // Durable before eligibility when automatic closing is enabled.
                r.protected |= good && self.config.protect_submissions;
            }
            if target.is_none()
                && self.requirements.contains_key(&r.key)
                && valid_token(accounts.user_wsol, shared)
                && (!required_cashback || cashback_ready)
            {
                create = Some(r.key);
            }
        }
        if self.config.protect_submissions {
            let bound = batch
                .submission_expiry_bound
                .ok_or_else(|| anyhow::anyhow!("wallet submission reservation unavailable"))?;
            self.journal.submission_expiry_bound =
                Some(self.journal.submission_expiry_bound.unwrap_or(0).max(bound));
        }
        if self.config.allow_create || self.config.allow_close || self.config.protect_submissions {
            self.journal.save(&self.config.state_file).await?;
        }
        if self.config.protect_submissions {
            self.local.submission_expiry_bound.store(
                self.journal.submission_expiry_bound.unwrap_or(0),
                Ordering::SeqCst,
            );
        }
        let published = Instant::now();
        {
            let mut state = self.local.state.write().expect("wallet state");
            for (key, good, cashback, first_ready) in certificates {
                if let Some(e) = state.entries.get_mut(&key) {
                    if good && !e.gate.draining.load(Ordering::SeqCst) {
                        e.certificate = Some(Certificate {
                            first_ready: first_ready
                                .filter(|(_, expires)| *expires > published)
                                .map_or(published, |(at, _)| at),
                            verified_at: batch.started,
                            expires_at: batch.started + self.config.validity,
                            cashback,
                        });
                        self.local.stats.renewals.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
        if self.config.allow_create && self.journal.pending.is_none() && self.authoritative() {
            if let Some(key) = create {
                self.try_create(key, batch).await?;
            }
        }
        Ok(())
    }

    async fn try_create(&mut self, key: WalletKey, batch: &Batch) -> Result<()> {
        if self
            .local
            .state
            .read()
            .expect("wallet state")
            .entries
            .get(&key)
            .is_none_or(|e| e.gate.recovery_hold.load(Ordering::SeqCst))
        {
            return Ok(());
        }
        let spec = key.spec(self.trader);
        let Some(mint) = batch.accounts.get(&spec.mint).and_then(Option::as_ref) else {
            return Ok(());
        };
        let Some(size) = mint.supported_mint_account_size(spec.token_program) else {
            return Ok(());
        };
        let rent = self.backend.rent(size).await?;
        let tx = self.backend.prepare(spec, OperationKind::Create).await?;
        if self.stopped() || !self.authoritative() {
            return Ok(());
        }
        let cost = rent
            .checked_add(tx.fee)
            .ok_or_else(|| anyhow::anyhow!("wallet control cost overflow"))?;
        if batch
            .accounts
            .get(&self.trader)
            .and_then(Option::as_ref)
            .is_none_or(|a| a.lamports < cost)
        {
            return Ok(());
        }
        let pending = Pending {
            key,
            kind: OperationKind::Create,
            signature: tx.prepared.signature.to_string(),
            fee_reserved: tx.fee,
            rent_reserved: rent,
            valid_until_height: tx.prepared.last_valid_block_height,
        };
        if self
            .journal
            .reserve(&self.config, pending, unix_ms(), self.smoke_limit)
            .is_err()
        {
            tracing::warn!("wallet creation deferred by budget");
            return Ok(());
        }
        if let Some(e) = self
            .local
            .state
            .write()
            .expect("wallet state")
            .entries
            .get_mut(&key)
        {
            e.certificate = None;
        }
        self.journal.save(&self.config.state_file).await?;
        let guard = ControlGuard {
            running: self.local.running.clone(),
            directories: self.directories.clone(),
            lease_age: self.lease_age,
            key,
            kind: OperationKind::Create,
            gate: None,
            stop_at: self.stop_at,
        };
        if !self.stopped()
            && self.backend.submit(&tx, &guard).await? == ControlSubmission::NotStarted
        {
            self.cancel_unstarted().await?;
        }
        Ok(())
    }

    async fn try_close(&mut self) -> Result<()> {
        let now = Instant::now();
        let candidate = self
            .journal
            .records
            .iter()
            .filter(|r| {
                matches!(r.ownership, Ownership::Managed { .. })
                    && !self.referenced_mints.contains(&r.key.mint)
            })
            .filter(|r| {
                self.idle_since
                    .get(&r.key)
                    .is_some_and(|at| now.saturating_duration_since(*at) >= self.config.idle)
            })
            .min_by_key(|r| r.last_used_ms)
            .map(|r| r.key);
        let Some(key) = candidate else {
            return Ok(());
        };
        let gate = {
            let mut state = self.local.state.write().expect("wallet state");
            let e = state.entries.get_mut(&key).expect("wallet gate");
            if e.gate.recovery_hold.load(Ordering::SeqCst)
                || e.gate.users.load(Ordering::SeqCst) > 0
            {
                return Ok(());
            }
            if u128::from(unix_ms().saturating_sub(e.gate.last_used_ms.load(Ordering::SeqCst)))
                < self.config.idle.as_millis()
            {
                return Ok(());
            }
            e.gate.draining.store(true, Ordering::SeqCst);
            e.certificate = None;
            e.gate.clone()
        };
        let result = self.close_drained(key, &gate).await;
        if self.journal.pending.as_ref().is_none_or(|p| p.key != key) {
            gate.draining.store(false, Ordering::SeqCst);
        }
        result
    }

    async fn close_drained(&mut self, key: WalletKey, gate: &Gate) -> Result<()> {
        if gate.users.load(Ordering::SeqCst) > 0 {
            return Ok(());
        }
        let expiry = gate.latest_expiry_height.load(Ordering::SeqCst);
        if expiry > 0 && self.backend.finalized_height().await? <= expiry {
            return Ok(());
        }
        let spec = key.spec(self.trader);
        let values = self.backend.accounts(&[spec.address, self.trader]).await?;
        let Some(Some(account)) = values.first() else {
            return Ok(());
        };
        if !account.matches_token(spec) || account.amount() != Some(0) {
            return Ok(());
        }
        let close_authority = account
            .data
            .get(129..133)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(u32::from_le_bytes);
        if close_authority != Some(0)
            && !(close_authority == Some(1)
                && account.data.get(133..165) == Some(self.trader.as_ref()))
        {
            return Ok(());
        }
        let tx = self.backend.prepare(spec, OperationKind::Close).await?;
        if values
            .get(1)
            .and_then(Option::as_ref)
            .is_none_or(|a| a.lamports < tx.fee)
        {
            return Ok(());
        }
        self.update_membership();
        if self.stopped()
            || !self.authoritative()
            || self.referenced_mints.contains(&key.mint)
            || gate.users.load(Ordering::SeqCst) > 0
        {
            return Ok(());
        }
        let pending = Pending {
            key,
            kind: OperationKind::Close,
            signature: tx.prepared.signature.to_string(),
            fee_reserved: tx.fee,
            rent_reserved: 0,
            valid_until_height: tx.prepared.last_valid_block_height,
        };
        if self
            .journal
            .reserve(&self.config, pending, unix_ms(), self.smoke_limit)
            .is_err()
        {
            return Ok(());
        }
        self.journal.save(&self.config.state_file).await?;
        let gate = self
            .local
            .state
            .read()
            .expect("wallet state")
            .entries
            .get(&key)
            .map(|e| e.gate.clone());
        let guard = ControlGuard {
            running: self.local.running.clone(),
            directories: self.directories.clone(),
            lease_age: self.lease_age,
            key,
            kind: OperationKind::Close,
            gate,
            stop_at: self.stop_at,
        };
        if !self.stopped()
            && self.backend.submit(&tx, &guard).await? == ControlSubmission::NotStarted
        {
            self.cancel_unstarted().await?;
        }
        Ok(())
    }

    async fn cancel_unstarted(&mut self) -> Result<()> {
        if let Some(p) = self.journal.pending.take() {
            self.journal.fees_reserved_or_paid = self
                .journal
                .fees_reserved_or_paid
                .checked_sub(p.fee_reserved)
                .ok_or_else(|| anyhow::anyhow!("wallet unused fee reservation underflow"))?;
            if let Some(e) = self
                .local
                .state
                .write()
                .expect("wallet state")
                .entries
                .get_mut(&p.key)
            {
                e.gate.draining.store(false, Ordering::SeqCst);
            }
            self.journal.save(&self.config.state_file).await?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)] // Verify chain evidence, persist receipt, then release reservations in one ordered transition.
    async fn reconcile_pending(&mut self) -> Result<()> {
        let Some(p) = self.journal.pending.clone() else {
            return Ok(());
        };
        ensure!(
            self.journal.records.iter().any(|r| r.key == p.key),
            "wallet pending operation record missing; reservation retained, manual recovery required"
        );
        let sig = p.signature.parse()?;
        let outcome = self.backend.outcome(&sig).await?;
        if outcome == crate::broadcaster::SignatureOutcome::Pending {
            return Ok(());
        }
        let Some(fee) = self.backend.paid_fee(&sig).await? else {
            return Ok(());
        };
        ensure!(
            fee <= p.fee_reserved,
            "wallet actual fee exceeds reservation; manual recovery required"
        );
        let spec = p.key.spec(self.trader);
        let account = self
            .backend
            .accounts(&[spec.address])
            .await?
            .into_iter()
            .next()
            .flatten();
        let succeeded = outcome == crate::broadcaster::SignatureOutcome::Confirmed;
        let mut rent_paid = 0;
        let mut rent_returned = 0;
        if succeeded {
            let (before, after) = self
                .backend
                .operation_balances(&sig, spec.address, self.trader)
                .await?;
            match p.kind {
                OperationKind::Create => {
                    let Some(account) = account else {
                        return Ok(());
                    };
                    ensure!(account.matches_token(spec), "created ATA metadata mismatch");
                    // A successful idempotent create alone does not prove ownership.
                    let owned = before == 0 && after > 0;
                    rent_paid = after
                        .checked_sub(before)
                        .ok_or_else(|| anyhow::anyhow!("creation balance evidence inconsistent"))?;
                    let r = self.journal.record_mut(p.key).ok_or_else(|| {
                        anyhow::anyhow!(
                            "wallet pending operation record missing; reservation retained"
                        )
                    })?;
                    r.ownership = if owned {
                        Ownership::Managed {
                            creation_signature: p.signature.clone(),
                        }
                    } else {
                        Ownership::External
                    };
                    r.lamports = Some(account.lamports);
                    self.local.stats.creations.fetch_add(1, Ordering::Relaxed);
                }
                OperationKind::Close => {
                    if account.is_some() {
                        return Ok(());
                    }
                    ensure!(after == 0, "close balance evidence inconsistent");
                    rent_returned = before;
                    self.journal.records.retain(|r| r.key != p.key);
                    self.local
                        .state
                        .write()
                        .expect("wallet state")
                        .entries
                        .remove(&p.key);
                    self.idle_since.remove(&p.key);
                    self.validation_status.remove(&p.key);
                    self.local.stats.closures.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        self.journal
            .save_receipt(
                &self.config.state_file,
                &Receipt {
                    signature: p.signature.clone(),
                    key: p.key,
                    kind: p.kind,
                    succeeded,
                    fee_lamports: fee,
                    rent_paid_lamports: rent_paid,
                    rent_returned_lamports: rent_returned,
                },
            )
            .await?;
        self.journal.fees_reserved_or_paid = self
            .journal
            .fees_reserved_or_paid
            .checked_sub(p.fee_reserved - fee)
            .ok_or_else(|| anyhow::anyhow!("wallet fee reconciliation underflow"))?;
        self.journal.pending = None;
        if let Some(e) = self
            .local
            .state
            .write()
            .expect("wallet state")
            .entries
            .get_mut(&p.key)
        {
            e.gate.draining.store(false, Ordering::SeqCst);
        }
        self.journal.save(&self.config.state_file).await?;
        Ok(())
    }

    fn diagnostics(&self) {
        let state = self.local.state.read().expect("wallet state");
        let ready = state
            .entries
            .values()
            .filter(|e| {
                e.certificate
                    .as_ref()
                    .is_some_and(|c| c.expires_at > Instant::now())
                    && !e.gate.draining.load(Ordering::SeqCst)
            })
            .count();
        let s = &self.local.stats;
        let admission_deferred_targets = self
            .requirements
            .keys()
            .filter(|key| !state.entries.contains_key(key))
            .count();
        let managed = self
            .journal
            .records
            .iter()
            .filter(|r| matches!(r.ownership, Ownership::Managed { .. }))
            .count();
        let legacy = self
            .journal
            .records
            .iter()
            .filter(|r| r.ownership == Ownership::LegacyUnverified)
            .count();
        let rent_unknown = self
            .journal
            .records
            .iter()
            .filter(|r| r.ownership != Ownership::External && r.lamports.is_none())
            .count();
        let rent_known = self
            .journal
            .records
            .iter()
            .filter(|r| r.ownership != Ownership::External)
            .filter_map(|r| r.lamports)
            .try_fold(0_u64, u64::checked_add);
        tracing::info!(
            targets = state.entries.len(),
            required_targets = self.requirements.len(),
            admission_deferred_targets,
            ready,
            managed,
            legacy_unverified = legacy,
            rent_unknown,
            rent_known_subtotal_lamports = rent_known,
            maintenance_reserved_or_paid_lamports = self.journal.fees_reserved_or_paid,
            pending_rent_reserved_lamports =
                self.journal.pending.as_ref().map_or(0, |p| p.rent_reserved),
            directory_authoritative = self.authoritative(),
            batches = s.batches.load(Ordering::Relaxed),
            rpc_query_admissions = self.backend.query_admissions(),
            rpc_errors = s.rpc_errors.load(Ordering::Relaxed),
            local_hits = s.local_hits.load(Ordering::Relaxed),
            local_misses = s.local_misses.load(Ordering::Relaxed),
            cold_ingress_skips = s.skipped_ingress.load(Ordering::Relaxed),
            capacity_deferred = s.capacity_deferred.load(Ordering::Relaxed),
            creations = s.creations.load(Ordering::Relaxed),
            closures = s.closures.load(Ordering::Relaxed),
            control_pending = self.journal.pending.is_some(),
            "wallet prewarm diagnostics"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{config, directory, handle, journal, key, Mock};
    use super::*;

    fn worker(
        keys: &[(WalletKey, bool)],
        capacity: usize,
    ) -> (Worker, watch::Sender<Option<DirectorySample>>, Arc<Mock>) {
        let mut settings = config();
        settings.max_targets = capacity;
        let (sender, receiver) = watch::channel(Some(directory(keys)));
        let mock = Arc::new(Mock::default());
        let mut worker = Worker::new(
            settings,
            mock.clone(),
            Pubkey::new_from_array([9; 32]),
            receiver,
            Duration::from_secs(60),
            None,
            Some(2),
            journal(),
            handle(),
        );
        worker.update_membership();
        (worker, sender, mock)
    }

    fn enable_operations(worker: &mut Worker) {
        worker.config.allow_create = true;
        worker.config.allow_close = true;
        worker.config.budget_epoch = 1;
        worker.journal.budget_epoch = 1;
        worker.config.rent_limit = 20_000_000;
        worker.config.fee_limit = 100_000;
        worker.config.creation_limit = 10;
    }

    fn snapshot(mock: &Mock) -> Batch {
        Batch {
            started: Instant::now(),
            accounts: mock.accounts.lock().unwrap().clone(),
            finalized_height: Some(1000),
            submission_expiry_bound: Some(200 + EXPIRY_RESERVATION_BLOCKS),
        }
    }

    #[tokio::test]
    async fn wallet_reads_split_into_bounded_batches_before_proof_publication() {
        let requirements: Vec<_> = (20..=31).map(|byte| (key(byte), false)).collect();
        let (mut w, _, mock) = worker(&requirements, 12);
        for (key, _) in &requirements {
            mock.existing(w.trader, *key, false);
        }
        let (sender, mut receiver) = mpsc::channel(1);
        let _job = w.spawn_batch(&sender);
        let result = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let lengths = mock.batch_lengths.lock().unwrap().clone();
        assert!(lengths.len() > 1 && lengths.iter().all(|n| *n <= 8));
        w.apply_batch(&result).await.unwrap();
        assert!(requirements
            .iter()
            .all(|(key, _)| w.local.acquire_key(*key, false, Instant::now()).is_some()));
    }

    #[tokio::test]
    async fn complete_target_account_cannot_hide_unknown_mint_extensions() {
        let key = key(1);
        let (mut w, _, mock) = worker(&[(key, false)], 1);
        mock.existing(w.trader, key, false);
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert!(w.local.acquire_key(key, false, Instant::now()).is_some());
        mock.accounts
            .lock()
            .unwrap()
            .get_mut(&key.spec(w.trader).mint)
            .unwrap()
            .as_mut()
            .unwrap()
            .owner = Pubkey::new_from_array([222; 32]);
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert!(w.local.acquire_key(key, false, Instant::now()).is_none());
    }

    #[tokio::test]
    async fn full_managed_catalog_blocks_admission_even_when_target_ata_exists() {
        let old = key(1);
        let new = key(2);
        let (mut w, sender, mock) = worker(&[(old, false)], 1);
        w.journal.records[0].ownership = Ownership::Managed {
            creation_signature: solana_signature::Signature::from([1; 64]).to_string(),
        };
        mock.existing(w.trader, old, false);
        mock.existing(w.trader, new, false);
        sender.send_replace(Some(directory(&[(new, false)])));
        w.update_membership();
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert_eq!(w.journal.records.len(), 1);
        assert!(w.requirements.contains_key(&new));
        assert_eq!(
            w.local
                .acquire_key_diagnosed(new, false, Instant::now())
                .err(),
            Some(super::super::WalletAdmissionMiss::EntryMissing)
        );
        assert!(w.local.stats.capacity_deferred.load(Ordering::Relaxed) > 0);
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn validation_diagnostics_distinguish_absent_and_invalid_target_accounts() {
        let key = key(1);
        let (mut w, _, mock) = worker(&[(key, false)], 1);
        mock.existing(w.trader, key, false);
        let mut batch = snapshot(&mock);
        let target = key.spec(w.trader).address;
        batch.accounts.insert(target, None);
        w.apply_batch(&batch).await.unwrap();
        assert_eq!(w.validation_status[&key], "target-ata-missing");
        let mut batch = snapshot(&mock);
        batch
            .accounts
            .get_mut(&target)
            .unwrap()
            .as_mut()
            .unwrap()
            .data[108] = 0;
        w.apply_batch(&batch).await.unwrap();
        assert_eq!(w.validation_status[&key], "target-ata-invalid");
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert_eq!(w.validation_status[&key], "account-prerequisites-valid");
        assert_eq!(w.validation_status.len(), 1);
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn predicted_feed_wallet_lease_build_and_simulation_never_send_or_rescue_cold_event() {
        predicted_feed_simulation(false).await;
        predicted_feed_simulation(true).await;
    }

    #[allow(clippy::too_many_lines)] // One controlled Feed/lease/build/RPC-simulation seam, no operator configuration.
    async fn predicted_feed_simulation(amount_intent: bool) {
        use crate::{
            broadcaster::RpcTransport,
            burst_controller::{BurstAction, BurstController, OfferOutcome},
            config::BurstPolicy,
            signer::SigningKey,
            transaction_builder::{self, BlockhashSnapshot, EnvelopeConfig, SubmissionNonce},
            trigger_intake::TriggerIntake,
            trigger_queue::TriggerQueue,
        };
        use arb_contracts::{
            ExecutionTrigger, TriggerEnvelope, TriggerEvidence, TriggerId, TriggerVenue,
            CURRENT_TRIGGER_SCHEMA_VERSION,
        };
        use arb_executor_program_client::instruction::{DynamicExecutionArgs, ExecutionArgs};
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        use tonic::codegen::tokio_stream::wrappers::TcpListenerStream;
        let signer = SigningKey::from_test_seed([42; 32]);
        let key = key(1);
        let (mut w, _directory, mock) = worker(&[(key, false)], 1);
        w.trader = signer.pubkey();
        mock.existing(w.trader, key, false);
        let target = key.spec(w.trader).address;
        let mut missing = snapshot(&mock);
        missing.accounts.insert(target, None);
        w.apply_batch(&missing).await.unwrap();
        let mut candidate = transaction_builder::tests::candidate();
        candidate.market.target_token_program = key.token_program;
        candidate.market.pump_is_cashback_coin = false;
        candidate.snapshot.source_slot = 99;
        candidate.snapshot.observed_at_unix_ms = unix_ms();
        let cold_ingress = Instant::now();
        assert!(w.local.acquire(&candidate, cold_ingress).is_none());
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert!(w.local.acquire(&candidate, cold_ingress).is_none());
        let queries_before_hot_path = mock.queries.load(Ordering::Relaxed);
        let queue = TriggerQueue::new(2);
        queue.set_wallet(w.local.clone());
        let (published, _) = tokio::sync::broadcast::channel(4);
        let service = arb_trigger_feed::server::TriggerFeedService::new(
            published.clone(),
            candidate.execution_profile_id,
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(
            tonic::transport::Server::builder()
                .add_service(
                    arb_trigger_feed::pb::trigger_feed_server::TriggerFeedServer::new(service),
                )
                .serve_with_incoming(TcpListenerStream::new(listener)),
        );
        let intake = tokio::spawn(
            TriggerIntake::new(format!("http://{address}"), candidate.execution_profile_id)
                .run(queue.clone()),
        );
        tokio::time::timeout(Duration::from_secs(2), async {
            while published.receiver_count() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let trigger = ExecutionTrigger {
            reason: if amount_intent {
                arb_contracts::TriggerReason::LargeTradeIntent {
                    valuation: arb_contracts::TradeValuation::DeclaredWsolInput,
                }
            } else {
                arb_contracts::TriggerReason::PriceMovement
            },
            evidence: TriggerEvidence::Predicted {
                state_slot: 99,
                state_version: 1,
                instruction_index: 0,
            },
            trigger_id: TriggerId([3; 32]),
            execution_profile_id: candidate.execution_profile_id,
            trigger_venue: TriggerVenue::Pump,
            trigger_slot: 100,
            observed_at_unix_ms: unix_ms(),
            trigger_signature: "controlled-prediction".into(),
            trigger_trade_quote_lamports: 5_000_000_000,
            trigger_price_move_bps: if amount_intent { None } else { Some(1) },
            observed_route: None,
            valid_until_slot: candidate.valid_until_slot,
            candidate: candidate.clone(),
        };
        let envelope = TriggerEnvelope {
            schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
            stream_epoch: 1,
            sequence: 1,
            target_failed: false,
            trigger: trigger.clone(),
        };
        envelope.validate(110).unwrap();
        published.send(envelope).unwrap();
        let received = tokio::time::timeout(Duration::from_secs(2), queue.pop_with_receipt())
            .await
            .unwrap();
        assert_eq!(received.evidence, trigger.evidence);
        assert_eq!(received.reason, trigger.reason);
        assert_eq!(
            received.trigger_price_move_bps,
            trigger.trigger_price_move_bps
        );
        assert!(received.wallet_lease.is_some());
        let mut controller = BurstController::new(
            BurstPolicy {
                duration: Duration::from_secs(10),
                max_transactions: 500,
                activation_max_age: Duration::from_secs(1),
                preempt_price_move_margin_bps: 200,
            },
            Duration::from_millis(20),
        );
        let now = tokio::time::Instant::now();
        assert_eq!(
            controller.offer_ready(received.trigger.clone(), now, unix_ms(), 110),
            OfferOutcome::Started
        );
        assert!(matches!(
            controller.poll(now, unix_ms(), 110),
            BurstAction::Send { send_index: 1, .. }
        ));
        let prepared = transaction_builder::build_and_sign(
            candidate.clone(),
            arb_contracts::ExecutionMode::BestDirection,
            ExecutionArgs::Dynamic(DynamicExecutionArgs {
                min_wsol_amount_in: 5_000_000,
                max_wsol_amount_in: 250_000_000,
                min_profit_lamports: 10_000,
            }),
            EnvelopeConfig {
                compute_unit_limit: 350_000,
                compute_unit_price_micro_lamports: 300,
                submission_nonce: SubmissionNonce::new(1),
                sender_tip: None,
            },
            &transaction_builder::tests::reusable_alt(&candidate, &signer),
            &BlockhashSnapshot {
                blockhash: solana_hash::Hash::new_from_array([7; 32]),
                context_slot: 110,
                last_valid_block_height: 200,
                fetched_at: tokio::time::Instant::now(),
            },
            &signer,
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let rpc = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let request = loop {
                let mut chunk = [0; 4096];
                let n = socket.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&chunk[..n]);
                assert!(bytes.len() < 65_536);
                if let Some(end) = bytes.windows(4).position(|x| x == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]);
                    let length = headers
                        .lines()
                        .find_map(|s| {
                            s.split_once(':')
                                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                                .map(|(_, v)| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap();
                    if bytes.len() >= end + 4 + length {
                        break serde_json::from_slice::<serde_json::Value>(
                            &bytes[end + 4..end + 4 + length],
                        )
                        .unwrap();
                    }
                }
            };
            assert_eq!(request["method"], "simulateTransaction");
            assert_eq!(request["params"][1]["sigVerify"], true);
            assert_eq!(request["params"][1]["replaceRecentBlockhash"], false);
            let body = serde_json::json!({"jsonrpc":"2.0","id":request["id"],"result":{"context":{"slot":110},"value":{"err":{"InstructionError":[2,{"Custom":6017}]},"unitsConsumed":64708,"logs":[]}}}).to_string();
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
        });
        let transport =
            RpcTransport::new(format!("http://{address}"), Duration::from_secs(2)).unwrap();
        let outcome = transport.simulate(&prepared).await.unwrap();
        assert_eq!(outcome.units_consumed, Some(64708));
        assert!(outcome.program_error.is_some());
        rpc.await.unwrap();
        assert_eq!(
            mock.queries.load(Ordering::Relaxed),
            queries_before_hot_path
        );
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
        intake.abort();
        server.abort();
    }

    fn managed_idle(worker: &mut Worker, key: WalletKey) {
        let r = worker.journal.record_mut(key).unwrap();
        r.ownership = Ownership::Managed {
            creation_signature: solana_signature::Signature::from([1; 64]).to_string(),
        };
        r.last_used_ms = 0;
        worker.idle_since.insert(
            key,
            Instant::now()
                .checked_sub(worker.config.idle + Duration::from_secs(1))
                .unwrap(),
        );
        worker.local.state.read().unwrap().entries[&key]
            .gate
            .last_used_ms
            .store(0, Ordering::SeqCst);
    }

    #[test]
    fn shared_token_routes_keep_reference_until_all_are_removed() {
        let key = key(1);
        let (mut w, sender, _) = worker(&[(key, false), (key, true)], 2);
        assert_eq!(w.journal.records.len(), 1);
        assert_eq!(w.requirements.get(&key), Some(&true));
        sender.send_replace(Some(directory(&[(key, false)])));
        w.update_membership();
        assert!(w.referenced_mints.contains(&key.mint));
        assert!(!w.idle_since.contains_key(&key));
        sender.send_replace(Some(directory(&[])));
        w.update_membership();
        assert!(w.idle_since.contains_key(&key));
        assert_eq!(w.journal.records.len(), 1);
    }

    #[test]
    fn absent_metadata_and_disconnect_never_mean_all_routes_were_deleted() {
        let key = key(1);
        let (mut w, sender, _) = worker(&[(key, false)], 1);
        let mut missing = directory(&[(key, false)]);
        missing.directory.scopes.clear();
        sender.send_replace(Some(missing));
        w.update_membership();
        assert!(w.requirements.contains_key(&key));
        assert!(w.referenced_mints.contains(&key.mint));
        sender.send_replace(None);
        w.update_membership();
        assert!(!w.authoritative());
        assert!(w.requirements.contains_key(&key));
        assert!(!w.idle_since.contains_key(&key));
    }

    #[test]
    fn managed_full_capacity_is_not_freed_by_forgetting_an_account() {
        let first = key(1);
        let second = key(2);
        let (mut w, sender, _) = worker(&[(first, false)], 1);
        w.journal.records[0].ownership = Ownership::Managed {
            creation_signature: solana_signature::Signature::from([1; 64]).to_string(),
        };
        sender.send_replace(Some(directory(&[(second, false)])));
        w.update_membership();
        assert_eq!(w.journal.records.len(), 1);
        assert_eq!(w.journal.records[0].key, first);
        assert!(!w.local.state.read().unwrap().entries.contains_key(&second));
    }

    #[tokio::test]
    async fn create_requires_confirmation_then_validation_and_cannot_rescue_old_ingress() {
        let key = key(1);
        let (mut w, _sender, mock) = worker(&[(key, false)], 2);
        enable_operations(&mut w);
        mock.existing(w.trader, key, false);
        mock.accounts
            .lock()
            .unwrap()
            .insert(key.spec(w.trader).address, None);
        let old = Instant::now();
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 1);
        assert!(w.journal.pending.is_some());
        assert!(w.local.acquire_key(key, false, Instant::now()).is_none());
        mock.pending.store(true, Ordering::Relaxed);
        w.reconcile_pending().await.unwrap();
        assert!(w.journal.pending.is_some());
        assert_eq!(w.journal.fees_reserved_or_paid, 5000);
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 1);
        mock.pending.store(false, Ordering::Relaxed);
        w.reconcile_pending().await.unwrap();
        assert!(matches!(
            w.journal.records[0].ownership,
            Ownership::Managed { .. }
        ));
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert!(w.local.acquire_key(key, false, old).is_none());
        assert!(w.local.acquire_key(key, false, Instant::now()).is_some());
        assert_eq!(w.journal.run_creations, 1);
    }

    #[tokio::test]
    async fn pending_create_keeps_catalog_slot_until_reconciled_after_directory_rotation() {
        pending_create_directory_rotation(false).await;
    }

    #[tokio::test]
    async fn recovered_pending_create_keeps_catalog_slot_and_reservation() {
        pending_create_directory_rotation(true).await;
    }

    #[tokio::test]
    async fn missing_pending_record_fails_closed_without_queries_or_releasing_funds() {
        let first = key(1);
        let (mut w, _, mock) = worker(&[(first, false)], 1);
        w.journal.pending = Some(Pending {
            key: first,
            kind: OperationKind::Create,
            signature: solana_signature::Signature::from([1; 64]).to_string(),
            fee_reserved: 5000,
            rent_reserved: 2_000_000,
            valid_until_height: 200,
        });
        w.journal.fees_reserved_or_paid = 5000;
        w.journal.records.clear();
        let error = w.reconcile_pending().await.unwrap_err();
        assert!(error
            .to_string()
            .contains("pending operation record missing"));
        assert_eq!(w.journal.pending.as_ref().unwrap().rent_reserved, 2_000_000);
        assert_eq!(w.journal.fees_reserved_or_paid, 5000);
        assert_eq!(mock.queries.load(Ordering::Relaxed), 0);
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn directory_rotation_still_evicts_unreferenced_external_descriptor_without_pending() {
        let first = key(1);
        let second = key(2);
        let (mut w, sender, mock) = worker(&[(first, false)], 1);
        sender.send_replace(Some(directory(&[(second, false)])));
        w.update_membership();
        assert_eq!(w.journal.records.len(), 1);
        assert_eq!(w.journal.records[0].key, second);
        assert!(!w.local.state.read().unwrap().entries.contains_key(&first));
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    async fn pending_create_directory_rotation(reload: bool) {
        let first = key(1);
        let second = key(2);
        let (mut w, sender, mock) = worker(&[(first, false)], 1);
        enable_operations(&mut w);
        mock.existing(w.trader, first, false);
        mock.accounts
            .lock()
            .unwrap()
            .insert(first.spec(w.trader).address, None);
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        let signature = w.journal.pending.as_ref().unwrap().signature.clone();
        if reload {
            // Only generated test state: reproduce loading a submitted operation at restart.
            w.journal = Journal::load(&w.config, w.journal.genesis.clone(), w.trader.to_string())
                .await
                .unwrap();
        }
        mock.pending.store(true, Ordering::Relaxed);
        sender.send_replace(Some(directory(&[(second, false)])));
        w.update_membership();
        assert_eq!(w.journal.records.len(), 1);
        assert_eq!(w.journal.records[0].key, first);
        assert!(!w.local.state.read().unwrap().entries.contains_key(&second));
        w.reconcile_pending().await.unwrap();
        assert_eq!(w.journal.pending.as_ref().unwrap().signature, signature);
        assert_eq!(w.journal.fees_reserved_or_paid, 5000);
        assert_eq!(w.journal.run_creations, 1);
        mock.pending.store(false, Ordering::Relaxed);
        w.reconcile_pending().await.unwrap();
        assert!(w.journal.pending.is_none());
        assert_eq!(w.journal.records[0].key, first);
        assert_eq!(
            w.journal.records[0].ownership,
            Ownership::Managed {
                creation_signature: signature.clone(),
            }
        );
        assert_eq!(w.journal.fees_reserved_or_paid, 5000);
        w.update_membership();
        assert_eq!(w.journal.records[0].key, first);
        // Reconciliation is read-only and idempotent, not a replacement creation/closure.
        w.reconcile_pending().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 1);
        assert_eq!(w.local.stats.creations.load(Ordering::Relaxed), 1);
        let receipt = w
            .config
            .state_file
            .with_extension("wallet-operations")
            .join(format!("{signature}.json"));
        let receipt: serde_json::Value =
            serde_json::from_slice(&tokio::fs::read(receipt).await.unwrap()).unwrap();
        assert_eq!(receipt["succeeded"], true);
        assert_eq!(receipt["rent_paid_lamports"], 2_000_000);
        assert_eq!(receipt["fee_lamports"], 5000);
    }

    #[tokio::test]
    async fn zero_reference_idle_managed_empty_account_closes_with_verified_receipt() {
        let key = key(1);
        let (mut w, sender, mock) = worker(&[(key, false)], 1);
        enable_operations(&mut w);
        mock.existing(w.trader, key, false);
        sender.send_replace(Some(directory(&[])));
        w.update_membership();
        managed_idle(&mut w, key);
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 1);
        assert!(w.journal.pending.is_some());
        assert_eq!(w.journal.records.len(), 1);
        let signature = w.journal.pending.as_ref().unwrap().signature.clone();
        w.reconcile_pending().await.unwrap();
        assert!(w.journal.records.is_empty());
        let receipt = w
            .config
            .state_file
            .with_extension("wallet-operations")
            .join(format!("{signature}.json"));
        let receipt: serde_json::Value =
            serde_json::from_slice(&tokio::fs::read(receipt).await.unwrap()).unwrap();
        assert_eq!(receipt["fee_lamports"], 5000);
        assert_eq!(receipt["rent_returned_lamports"], 2_000_000);
    }

    #[tokio::test]
    async fn external_nonzero_active_and_unknown_inflight_accounts_never_close() {
        let key = key(1);
        let (mut w, sender, mock) = worker(&[(key, false)], 1);
        enable_operations(&mut w);
        mock.existing(w.trader, key, false);
        sender.send_replace(Some(directory(&[])));
        w.update_membership();
        w.idle_since.insert(
            key,
            Instant::now()
                .checked_sub(w.config.idle + Duration::from_secs(1))
                .unwrap(),
        );
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0); // external
        managed_idle(&mut w, key);
        mock.accounts
            .lock()
            .unwrap()
            .get_mut(&key.spec(w.trader).address)
            .unwrap()
            .as_mut()
            .unwrap()
            .data[64..72]
            .copy_from_slice(&1_u64.to_le_bytes());
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
        mock.existing(w.trader, key, false);
        let gate = w.local.state.read().unwrap().entries[&key].gate.clone();
        gate.users.store(1, Ordering::SeqCst);
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
        gate.users.store(0, Ordering::SeqCst);
        gate.latest_expiry_height.store(2000, Ordering::SeqCst);
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn deadline_or_reentered_directory_prevents_control_request_start() {
        let key = key(1);
        let (mut w, sender, mock) = worker(&[(key, false)], 1);
        enable_operations(&mut w);
        mock.existing(w.trader, key, false);
        sender.send_replace(Some(directory(&[])));
        w.update_membership();
        managed_idle(&mut w, key);
        let gate = w.local.state.read().unwrap().entries[&key].gate.clone();
        gate.draining.store(true, Ordering::SeqCst);
        let guard = ControlGuard {
            running: w.local.running.clone(),
            directories: w.directories.clone(),
            lease_age: w.lease_age,
            key,
            kind: OperationKind::Close,
            gate: Some(gate),
            stop_at: None,
        };
        assert!(guard.allows());
        sender.send_replace(Some(directory(&[(key, false)])));
        assert!(!guard.allows());
        let transaction = mock
            .prepare(key.spec(w.trader), OperationKind::Close)
            .await
            .unwrap();
        assert_eq!(
            mock.submit(&transaction, &guard).await.unwrap(),
            ControlSubmission::NotStarted
        );
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn unrelated_partial_batch_cannot_relabel_existing_rent_as_zero() {
        let key = key(1);
        let (mut w, _sender, _) = worker(&[(key, false)], 1);
        w.journal.records[0].lamports = Some(2_000_000);
        let batch = Batch {
            started: Instant::now(),
            accounts: BTreeMap::new(),
            finalized_height: None,
            submission_expiry_bound: None,
        };
        w.apply_batch(&batch).await.unwrap();
        assert_eq!(w.journal.records[0].lamports, Some(2_000_000));
    }

    #[tokio::test]
    async fn durable_expiry_reservation_precedes_ready_and_hot_path_only_compares() {
        let key = key(1);
        let (mut w, _, mock) = worker(&[(key, false)], 1);
        mock.existing(w.trader, key, false);
        w.config.protect_submissions = true;
        assert!(!w.local.permits_blockhash(200));
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        let restored = Journal::load(&w.config, w.journal.genesis.clone(), w.trader.to_string())
            .await
            .unwrap();
        assert_eq!(restored.submission_expiry_bound, Some(712));
        assert!(restored.records[0].protected);
        let queries = mock.queries.load(Ordering::Relaxed);
        for _ in 0..1000 {
            assert!(w.local.permits_blockhash(712));
            assert!(!w.local.permits_blockhash(713));
            assert!(!w.local.permits_blockhash(0));
        }
        assert_eq!(mock.queries.load(Ordering::Relaxed), queries);
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn failed_durable_reservation_cannot_publish_a_submission_permit() {
        let key = key(1);
        let (mut w, _, mock) = worker(&[(key, false)], 1);
        mock.existing(w.trader, key, false);
        w.config.protect_submissions = true;
        let blocked = w.config.state_file.with_extension("not-a-directory");
        tokio::fs::create_dir_all(blocked.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&blocked, b"fixture").await.unwrap();
        w.config.state_file = blocked.join("journal.json");
        assert!(w.apply_batch(&snapshot(&mock)).await.is_err());
        assert!(!w.local.permits_blockhash(200));
        assert!(w.local.acquire_key(key, false, Instant::now()).is_none());
    }

    #[tokio::test]
    async fn recovered_expiry_barrier_releases_only_after_finality_and_preserves_new_inflight() {
        let key = key(1);
        let (mut w, sender, mock) = worker(&[(key, false)], 1);
        enable_operations(&mut w);
        mock.existing(w.trader, key, false);
        sender.send_replace(Some(directory(&[])));
        w.update_membership();
        managed_idle(&mut w, key);
        let gate = w.local.state.read().unwrap().entries[&key].gate.clone();
        gate.recovery_hold.store(true, Ordering::SeqCst);
        w.journal.records[0].protected = true;
        w.journal.submission_expiry_bound = Some(1000);
        w.recovered_expiry_bound = Some(1000);
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert!(gate.recovery_hold.load(Ordering::SeqCst));
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
        let mut advanced = snapshot(&mock);
        advanced.finalized_height = Some(1001);
        gate.latest_expiry_height.store(2000, Ordering::SeqCst);
        w.apply_batch(&advanced).await.unwrap();
        assert!(!gate.recovery_hold.load(Ordering::SeqCst));
        assert_eq!(gate.latest_expiry_height.load(Ordering::SeqCst), 2000);
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
        gate.latest_expiry_height.store(0, Ordering::SeqCst);
        w.try_close().await.unwrap();
        assert_eq!(mock.mutations.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn missing_historical_bound_cannot_be_replaced_with_a_new_guess() {
        let key = key(1);
        let (mut w, _, mock) = worker(&[(key, false)], 1);
        mock.existing(w.trader, key, false);
        w.config.protect_submissions = true;
        let gate = w.local.state.read().unwrap().entries[&key].gate.clone();
        gate.recovery_hold.store(true, Ordering::SeqCst);
        w.journal.records[0].protected = true;
        assert!(w.recovered_expiry_bound.is_none());
        w.apply_batch(&snapshot(&mock)).await.unwrap();
        assert!(gate.recovery_hold.load(Ordering::SeqCst));
        assert!(w.journal.submission_expiry_bound.is_some());
    }
}

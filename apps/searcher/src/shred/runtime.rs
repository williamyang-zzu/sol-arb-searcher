//! Independent bounded parsing/state workers; never block Yellowstone consumption.
use super::{
    config::ShredConfig,
    diagnostics::Diagnostics,
    transaction,
    transport::{self, EntryBatch},
    wire,
};
use crate::{
    material_event::{
        meteora_bin_movement_bps, pump_reserve_movement_bps, MaterialEventPolicy, MaterialSignal,
        MaterialTradeSide,
    },
    rpc::RpcReconciler,
};
use arb_contracts::{Address, TriggerEvidence, TriggerId};
use arb_protocol_adapters::{
    impact::{ImpactMovement, SwapIntent},
    AccountSnapshot,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch};

#[derive(Clone, Debug)]
pub struct IntentEvent {
    pub source_epoch: u64,
    pub slot: u64,
    pub signature: String,
    pub instruction_index: u32,
    pub received_at: Instant,
    pub received_at_unix_ms: u64,
    pub intent: SwapIntent,
}
pub enum StateCommand {
    Predict(IntentEvent),
    Invalidate(Address),
    Reset,
}

/// Owned complete RPC cohort; updates are never spliced across account versions.
#[derive(Clone, Debug)]
pub struct StateVersion {
    pub slot: u64,
    pub version: u64,
    pub fetched_at: Instant,
    pub accounts: Vec<AccountSnapshot>,
}
impl StateVersion {
    #[must_use]
    pub fn usable(&self, event: &IntentEvent, max_age: Duration) -> bool {
        self.slot > 0
            && self.slot < event.slot
            && self.version > 0
            && self.fetched_at.elapsed() <= max_age
    }
}

struct CachedPool {
    dependencies: Vec<Address>,
    versions: VecDeque<StateVersion>,
    touched: Instant,
    dirty: bool,
}

pub struct ShredHandle {
    pub tracked: watch::Receiver<BTreeSet<Address>>,
    pub invalidate_all: Arc<AtomicBool>,
    pub stats: Arc<ShredStats>,
    pub intents: mpsc::Receiver<IntentEvent>,
    pub commands: mpsc::Sender<StateCommand>,
    pub signals: mpsc::Receiver<(u64, MaterialSignal)>,
}

impl ShredHandle {
    /// Admit prediction work without waiting on the authoritative ingestion lane.
    /// A rejected command is counted once and never retried for this event.
    pub fn try_predict(&self, event: IntentEvent) {
        self.stats
            .diagnostics
            .point(&event.signature, event.slot, "prediction-enqueue-attempt");
        let signature = event.signature.clone();
        let slot = event.slot;
        let reason = match self.commands.try_send(StateCommand::Predict(event)) {
            Ok(()) => return,
            Err(mpsc::error::TrySendError::Full(_)) => "full",
            Err(mpsc::error::TrySendError::Closed(_)) => "closed",
        };
        self.stats
            .diagnostics
            .point(&signature, slot, "prediction-queue-rejected");
        self.stats.queue_dropped.fetch_add(1, Ordering::Relaxed);
        tracing::warn!(
            queue_stage = "prediction-command",
            queue_failure = reason,
            "shred prediction command dropped; executed-event path remains available"
        );
    }

    /// No awaited delivery on the account lane. Lost invalidation discards the
    /// prediction cache rather than silently retaining known outdated state.
    pub fn invalidate_if_tracked(&self, address: Address) {
        if self.tracked.borrow().contains(&address)
            && self
                .commands
                .try_send(StateCommand::Invalidate(address))
                .is_err()
        {
            self.invalidate_all.store(true, Ordering::Release);
        }
    }
}

#[derive(Default)]
pub struct ShredStats {
    pub diagnostics: Diagnostics,
    wire: Mutex<arb_contracts::monitor::ShredWireCounters>,
    entry_batches: AtomicU64,
    decode_rejected: AtomicU64,
    transactions: AtomicU64,
    intents: AtomicU64,
    unknown_state: AtomicU64,
    unknown_impact: AtomicU64,
    non_material: AtomicU64,
    predicted_material: AtomicU64,
    queue_dropped: AtomicU64,
}
impl ShredStats {
    #[must_use]
    pub fn snapshot(&self) -> arb_contracts::monitor::ShredCounters {
        arb_contracts::monitor::ShredCounters {
            wire: self.wire.lock().ok().map(|wire| wire.clone()),
            entry_batches: self.entry_batches.load(Ordering::Relaxed),
            decode_rejected: self.decode_rejected.load(Ordering::Relaxed),
            transactions: self.transactions.load(Ordering::Relaxed),
            intents: self.intents.load(Ordering::Relaxed),
            unknown_state: self.unknown_state.load(Ordering::Relaxed),
            unknown_impact: self.unknown_impact.load(Ordering::Relaxed),
            non_material: self.non_material.load(Ordering::Relaxed),
            predicted_material: self.predicted_material.load(Ordering::Relaxed),
            queue_dropped: self.queue_dropped.load(Ordering::Relaxed),
        }
    }
}

#[must_use]
pub fn spawn(config: ShredConfig, rpc: RpcReconciler, policy: MaterialEventPolicy) -> ShredHandle {
    let (entry_sender, entry_receiver) = mpsc::channel(config.queue_capacity);
    let (intent_sender, intents) = mpsc::channel(config.queue_capacity);
    let (commands, command_receiver) = mpsc::channel(config.queue_capacity);
    let (signal_sender, signals) = mpsc::channel(config.queue_capacity);
    let stats = Arc::new(ShredStats {
        diagnostics: Diagnostics::new(
            config.diagnostics_enabled && config.mode != super::config::SignalMode::Yellowstone,
        ),
        ..ShredStats::default()
    });
    if stats.diagnostics.enabled() {
        tracing::info!(
            queue_capacity = config.queue_capacity,
            account_cache_capacity = config.cache_capacity,
            max_event_age_ms = config.max_age.as_millis(),
            state_max_age_ms = config.state_max_age.as_millis(),
            "shred diagnostic runtime limits"
        );
    }
    let (tracked_sender, tracked) = watch::channel(BTreeSet::new());
    let invalidate_all = Arc::new(AtomicBool::new(false));
    if let Some(url) = config
        .entry_url
        .clone()
        .filter(|_| config.mode != super::config::SignalMode::Yellowstone)
    {
        tokio::spawn(transport::run_observed(
            url,
            entry_sender,
            stats.diagnostics.clone(),
        ));
        tokio::spawn(parse_loop(
            entry_receiver,
            intent_sender,
            rpc.clone(),
            config.max_age,
            Arc::clone(&stats),
        ));
        tokio::spawn(state_loop(
            command_receiver,
            signal_sender,
            rpc,
            config,
            policy,
            StateControls {
                stats: Arc::clone(&stats),
                tracked: tracked_sender,
                invalidate_all: Arc::clone(&invalidate_all),
            },
        ));
    }
    ShredHandle {
        tracked,
        invalidate_all,
        stats,
        intents,
        commands,
        signals,
    }
}

#[allow(clippy::too_many_lines)] // Keep diagnostic exits adjacent to the original ordered parser guards.
async fn parse_loop(
    mut entries: mpsc::Receiver<EntryBatch>,
    sender: mpsc::Sender<IntentEvent>,
    rpc: RpcReconciler,
    max_age: Duration,
    stats: Arc<ShredStats>,
) {
    let mut seen = std::collections::HashSet::new();
    let mut order = VecDeque::new();
    let diagnostics = &stats.diagnostics;
    let mut lookup_cache = transaction::LookupCache::diagnosed(diagnostics.clone());
    while let Some(batch) = entries.recv().await {
        let _batch_timer = diagnostics.timer("batch-parse-wall");
        diagnostics.duration("raw-queue-wait", batch.received_at.elapsed());
        stats.entry_batches.fetch_add(1, Ordering::Relaxed);
        if batch.received_at.elapsed() > max_age {
            diagnostics.count("batch-expired-before-decode");
            continue;
        }
        let decode_timer = diagnostics.timer("batch-decode");
        let decoded = wire::decode_observed_batch(&batch.bytes, diagnostics.enabled());
        drop(decode_timer);
        let transactions = match decoded {
            Ok(decoded) => {
                let trace_timer = diagnostics.timer("wire-trace-recording");
                for observation in &decoded.observations {
                    if let Some(signature) = observation.signature {
                        diagnostics.wire(
                            signature,
                            batch.slot,
                            batch.received_at,
                            observation.version,
                        );
                    } else {
                        diagnostics.count("wire-signature-missing");
                    }
                }
                drop(trace_timer);
                if let Ok(mut totals) = stats.wire.lock() {
                    let counts = decoded.counters;
                    totals.decoded_batches = totals
                        .decoded_batches
                        .saturating_add(counts.decoded_batches);
                    totals.legacy_transactions = totals
                        .legacy_transactions
                        .saturating_add(counts.legacy_transactions);
                    totals.v0_transactions = totals
                        .v0_transactions
                        .saturating_add(counts.v0_transactions);
                    totals.v1_transactions = totals
                        .v1_transactions
                        .saturating_add(counts.v1_transactions);
                    totals.skipped_v1_transactions = totals
                        .skipped_v1_transactions
                        .saturating_add(counts.skipped_v1_transactions);
                    totals.padded_batches =
                        totals.padded_batches.saturating_add(counts.padded_batches);
                    totals.padding_bytes =
                        totals.padding_bytes.saturating_add(counts.padding_bytes);
                }
                decoded.transactions
            }
            Err(reason) => {
                diagnostics.count("batch-decode-rejected");
                stats.decode_rejected.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut totals) = stats.wire.lock() {
                    let counter = match reason {
                        wire::WireError::Budget => &mut totals.rejected_budget,
                        wire::WireError::Unsupported => &mut totals.rejected_unsupported,
                        wire::WireError::Malformed => &mut totals.rejected_malformed,
                    };
                    *counter = counter.saturating_add(1);
                }
                tracing::warn!(?reason, "shred batch rejected");
                continue;
            }
        };
        let mut remaining = transactions.into_iter();
        while let Some(tx) = remaining.next() {
            stats.transactions.fetch_add(1, Ordering::Relaxed);
            if !transaction::is_direct_target(&tx) {
                tx_point(diagnostics, &tx, batch.slot, "not-direct-target");
                continue;
            }
            if batch.received_at.elapsed() > max_age {
                tx_point(diagnostics, &tx, batch.slot, "parse-expired");
                if diagnostics.enabled() {
                    for tx in remaining.by_ref() {
                        tx_point(diagnostics, &tx, batch.slot, "batch-remainder-expired");
                    }
                }
                break;
            }
            let Some(signature) = tx.signatures.first().map(ToString::to_string) else {
                continue;
            };
            if seen.contains(&signature) {
                diagnostics.point(&signature, batch.slot, "intent-duplicate");
                continue;
            }
            diagnostics.point(&signature, batch.slot, "lookup-start");
            // Same finite wait and cache semantics; instrumentation never retries.
            let lookup = tokio::time::timeout(
                max_age.saturating_sub(batch.received_at.elapsed()),
                lookup_cache.resolve(&tx, batch.slot, &rpc),
            )
            .await;
            let keys = match lookup {
                Err(_) => {
                    diagnostics.point(&signature, batch.slot, "lookup-timeout");
                    continue;
                }
                Ok(Err(_)) => {
                    diagnostics.count("lookup-failed");
                    continue;
                }
                Ok(Ok(keys)) => keys,
            };
            diagnostics.point(&signature, batch.slot, "lookup-ready");
            let (instruction_index, intent) = match transaction::extract(&tx, &keys) {
                Ok(result) => result,
                Err(error) => {
                    diagnostics.point(&signature, batch.slot, extract_error(error));
                    continue;
                }
            };
            stats.intents.fetch_add(1, Ordering::Relaxed);
            if !seen.insert(signature.clone()) {
                continue;
            }
            order.push_back(signature.clone());
            while order.len() > 8192 {
                if let Some(old) = order.pop_front() {
                    seen.remove(&old);
                }
            }
            let event = IntentEvent {
                source_epoch: 0,
                slot: batch.slot,
                signature: signature.clone(),
                instruction_index,
                received_at: batch.received_at,
                received_at_unix_ms: batch.received_at_unix_ms,
                intent,
            };
            diagnostics.point(&signature, batch.slot, "intent-enqueue-attempt");
            if sender.try_send(event).is_err() {
                diagnostics.point(&signature, batch.slot, "intent-queue-rejected");
                stats.queue_dropped.fetch_add(1, Ordering::Relaxed);
                tracing::warn!("shred parsed intent queue full/closed");
            }
        }
    }
}

fn tx_point(
    diagnostics: &Diagnostics,
    tx: &solana_transaction::versioned::VersionedTransaction,
    slot: u64,
    stage: &'static str,
) {
    if diagnostics.enabled() {
        if let Some(signature) = tx.signatures.first() {
            diagnostics.point(&signature.to_string(), slot, stage);
        }
    }
}
fn extract_error(error: arb_protocol_adapters::impact::ImpactError) -> &'static str {
    match error {
        arb_protocol_adapters::impact::ImpactError::Unsupported => "extract-unsupported",
        arb_protocol_adapters::impact::ImpactError::State => "extract-state",
        arb_protocol_adapters::impact::ImpactError::Arithmetic => "extract-arithmetic",
        arb_protocol_adapters::impact::ImpactError::Coverage => "extract-coverage",
    }
}

struct StateControls {
    stats: Arc<ShredStats>,
    tracked: watch::Sender<BTreeSet<Address>>,
    invalidate_all: Arc<AtomicBool>,
}

struct StateWorker {
    cache: BTreeMap<Address, CachedPool>,
    version: u64,
    rpc: RpcReconciler,
    config: ShredConfig,
    policy: MaterialEventPolicy,
    output: mpsc::Sender<(u64, MaterialSignal)>,
    controls: StateControls,
}

impl StateWorker {
    fn publish_tracked(&self) {
        self.controls.tracked.send_replace(
            self.cache
                .values()
                .flat_map(|c| c.dependencies.iter().copied())
                .collect(),
        );
    }

    fn reset(&mut self) {
        self.cache.clear();
        self.publish_tracked();
    }

    fn invalidate(&mut self, address: Address) {
        for (pool, cached) in &mut self.cache {
            if *pool == address || cached.dependencies.contains(&address) {
                cached.dirty = true;
            }
        }
    }

    fn admit_pool(&mut self, event: &IntentEvent) -> bool {
        let pool = event.intent.pool();
        let dependencies = event.intent.dependencies();
        if dependencies.len() * 2 > self.config.cache_capacity {
            return false;
        }
        if self
            .cache
            .get(&pool)
            .is_some_and(|c| c.dependencies != dependencies)
        {
            self.cache.remove(&pool);
        }
        if self.cache.contains_key(&pool) {
            return true;
        }
        while self
            .cache
            .values()
            .map(|v| v.dependencies.len() * 2)
            .sum::<usize>()
            + dependencies.len() * 2
            > self.config.cache_capacity
        {
            let Some(old) = self
                .cache
                .iter()
                .min_by_key(|(_, c)| c.touched)
                .map(|(key, _)| *key)
            else {
                return false;
            };
            self.cache.remove(&old);
        }
        self.cache.insert(
            pool,
            CachedPool {
                dependencies,
                versions: VecDeque::new(),
                touched: Instant::now(),
                dirty: true,
            },
        );
        // Publish dependencies before the first async fetch, not at a later tick.
        self.publish_tracked();
        true
    }

    #[allow(clippy::too_many_lines)] // Preserve state/age guard order while classifying each exit.
    async fn predict(&mut self, event: IntentEvent) {
        let diagnostics = self.controls.stats.diagnostics.clone();
        diagnostics.since(
            &event.signature,
            event.slot,
            "prediction-enqueue-attempt",
            "prediction-queue-wait",
        );
        diagnostics.point(&event.signature, event.slot, "prediction-start");
        if event.received_at.elapsed() > self.config.max_age {
            diagnostics.point(&event.signature, event.slot, "prediction-expired");
            return;
        }
        if event
            .intent
            .quote_budget_below(self.policy.minimum_quote_lamports)
        {
            diagnostics.point(&event.signature, event.slot, "policy-input-rejected");
            self.controls
                .stats
                .non_material
                .fetch_add(1, Ordering::Relaxed);
            return;
        }
        if !self.admit_pool(&event) {
            diagnostics.point(&event.signature, event.slot, "cohort-cache-budget");
            return;
        }
        let Some(cached) = self.cache.get_mut(&event.intent.pool()) else {
            return;
        };
        cached.touched = Instant::now();
        if cached.dirty || cached.versions.is_empty() {
            diagnostics.point(&event.signature, event.slot, "cohort-refresh-start");
            let outcome = refresh(
                cached,
                &self.rpc,
                &mut self.version,
                self.config.max_age,
                &diagnostics,
            )
            .await;
            diagnostics.point(&event.signature, event.slot, outcome);
        }
        if cached.dirty {
            diagnostics.point(&event.signature, event.slot, "cohort-unavailable");
            self.controls
                .stats
                .unknown_state
                .fetch_add(1, Ordering::Relaxed);
            return;
        }
        if event.received_at.elapsed() > self.config.max_age {
            diagnostics.point(
                &event.signature,
                event.slot,
                "prediction-expired-after-refresh",
            );
            return;
        }
        diagnostics.cohorts(
            &event.signature,
            event.slot,
            cached.versions.iter().map(|v| v.slot),
        );
        let Some(baseline) = cached.versions.iter().rev().find(|cohort| {
            cohort.usable(&event, self.config.state_max_age)
                && event.slot.saturating_sub(cohort.slot) <= self.config.state_max_lag_slots
        }) else {
            let reason = if cached.versions.iter().all(|v| v.slot >= event.slot) {
                "baseline-not-prior"
            } else if cached
                .versions
                .iter()
                .filter(|v| v.slot < event.slot)
                .all(|v| v.fetched_at.elapsed() > self.config.state_max_age)
            {
                "baseline-fetch-stale"
            } else {
                "baseline-slot-lag-or-invalid"
            };
            diagnostics.point(&event.signature, event.slot, reason);
            self.controls
                .stats
                .unknown_state
                .fetch_add(1, Ordering::Relaxed);
            return;
        };
        diagnostics.point(&event.signature, event.slot, "estimate-start");
        let _estimate_timer = diagnostics.timer("impact-estimate");
        match predict_signal(&event, baseline, self.policy, self.config.max_visited_bins) {
            Ok(Some(signal)) => {
                diagnostics.point(&event.signature, event.slot, "predicted-material");
                self.controls
                    .stats
                    .predicted_material
                    .fetch_add(1, Ordering::Relaxed);
                diagnostics.point(&event.signature, event.slot, "signal-enqueue-attempt");
                if self.output.try_send((event.source_epoch, signal)).is_err() {
                    diagnostics.point(&event.signature, event.slot, "signal-queue-rejected");
                    self.controls
                        .stats
                        .queue_dropped
                        .fetch_add(1, Ordering::Relaxed);
                }
            }
            Ok(None) => {
                diagnostics.point(&event.signature, event.slot, "impact-non-material");
                self.controls
                    .stats
                    .non_material
                    .fetch_add(1, Ordering::Relaxed);
            }
            Err(error) => {
                let reason = match error {
                    arb_protocol_adapters::impact::ImpactError::Unsupported => "impact-unsupported",
                    arb_protocol_adapters::impact::ImpactError::State => "impact-state",
                    arb_protocol_adapters::impact::ImpactError::Arithmetic => "impact-arithmetic",
                    arb_protocol_adapters::impact::ImpactError::Coverage => "impact-coverage",
                };
                diagnostics.point(&event.signature, event.slot, reason);
                self.controls
                    .stats
                    .unknown_impact
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    async fn refresh_one(&mut self) {
        self.cache
            .retain(|_, c| c.touched.elapsed() < Duration::from_secs(30));
        self.publish_tracked();
        let pool = self
            .cache
            .iter()
            .filter(|(_, c)| {
                c.dirty
                    || c.versions
                        .back()
                        .is_none_or(|v| v.fetched_at.elapsed() > self.config.state_max_age / 2)
            })
            .min_by_key(|(_, c)| c.versions.back().map(|v| v.fetched_at))
            .map(|(key, _)| *key);
        // Only one refresh per tick. Missed ticks do not cause catch-up RPC bursts.
        if let Some(cached) = pool.and_then(|key| self.cache.get_mut(&key)) {
            refresh(
                cached,
                &self.rpc,
                &mut self.version,
                self.config.max_age,
                &self.controls.stats.diagnostics,
            )
            .await;
        }
    }
}

async fn state_loop(
    mut commands: mpsc::Receiver<StateCommand>,
    output: mpsc::Sender<(u64, MaterialSignal)>,
    rpc: RpcReconciler,
    config: ShredConfig,
    policy: MaterialEventPolicy,
    controls: StateControls,
) {
    let mut worker = StateWorker {
        cache: BTreeMap::new(),
        version: 0,
        rpc,
        config,
        policy,
        output,
        controls,
    };
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        if worker.controls.invalidate_all.swap(false, Ordering::AcqRel) {
            worker.reset();
        }
        tokio::select! {
            command = commands.recv() => match command {
                None => break,
                Some(StateCommand::Reset) => worker.reset(),
                Some(StateCommand::Invalidate(address)) => worker.invalidate(address),
                Some(StateCommand::Predict(event)) => worker.predict(event).await,
            },
            _ = tick.tick() => worker.refresh_one().await,
        }
    }
}

async fn refresh(
    c: &mut CachedPool,
    rpc: &RpcReconciler,
    version: &mut u64,
    timeout: Duration,
    diagnostics: &Diagnostics,
) -> &'static str {
    diagnostics.count("cohort-rpc-started");
    let _timer = diagnostics.timer("cohort-rpc");
    let (slot, accounts) =
        match tokio::time::timeout(timeout, rpc.accounts(c.dependencies.clone(), None, None)).await
        {
            Err(_) => {
                diagnostics.count("cohort-rpc-timeout");
                return "cohort-rpc-timeout";
            }
            Ok(Err(_)) => {
                diagnostics.count("cohort-rpc-error");
                return "cohort-rpc-error";
            }
            Ok(Ok(value)) => value,
        };
    if accounts.len() != c.dependencies.len()
        || accounts
            .iter()
            .any(|a| a.slot != slot || a.data.len() > 16_384)
    {
        diagnostics.count("cohort-rpc-incomplete");
        return "cohort-rpc-incomplete";
    }
    *version = version.saturating_add(1);
    c.versions.push_back(StateVersion {
        slot,
        version: *version,
        fetched_at: Instant::now(),
        accounts,
    });
    while c.versions.len() > 2 {
        c.versions.pop_front();
    }
    c.dirty = false;
    diagnostics.count("cohort-rpc-ok");
    "cohort-ready"
}

/// Converts prediction evidence, never a fabricated executed `SwapObservation`.
/// # Errors
/// An incomplete/unsupported target remains Unknown and does not trigger.
pub fn predict_signal(
    event: &IntentEvent,
    state: &StateVersion,
    policy: MaterialEventPolicy,
    max_bins: usize,
) -> Result<Option<MaterialSignal>, arb_protocol_adapters::impact::ImpactError> {
    if state.slot == 0 || state.slot >= event.slot || state.version == 0 {
        return Err(arb_protocol_adapters::impact::ImpactError::State);
    }
    if state.accounts.iter().any(|a| a.slot != state.slot) {
        return Err(arb_protocol_adapters::impact::ImpactError::State);
    }
    let timestamp = i64::try_from(event.received_at_unix_ms / 1000)
        .map_err(|_| arb_protocol_adapters::impact::ImpactError::State)?;
    let impact = event.intent.predict(&state.accounts, timestamp, max_bins)?;
    let movement = match impact.movement {
        ImpactMovement::Pump {
            kind,
            base_amount,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } => pump_reserve_movement_bps(
            kind,
            base_amount,
            quote_vault_delta,
            pre_base,
            pre_quote,
            Some(i128::from(virtual_quote)),
        ),
        ImpactMovement::Meteora {
            start_bin,
            end_bin,
            bin_step,
        } => Some(meteora_bin_movement_bps(start_bin, end_bin, bin_step)),
    };
    let Some(price_move_bps) = movement.filter(|v| *v >= policy.minimum_price_move_bps) else {
        return Ok(None);
    };
    if impact.quote_lamports < policy.minimum_quote_lamports {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    hash.update(b"shred-single-swap-v1");
    hash.update(event.signature.as_bytes());
    hash.update(event.instruction_index.to_le_bytes());
    hash.update(impact.pool.to_bytes());
    Ok(Some(MaterialSignal {
        evidence: TriggerEvidence::Predicted {
            state_slot: state.slot,
            state_version: state.version,
            instruction_index: event.instruction_index,
        },
        trigger_id: TriggerId(hash.finalize().into()),
        trigger_venue: impact.venue,
        target_mint: impact.target_mint,
        trigger_pool: impact.pool,
        trigger_slot: event.slot,
        observed_at: event.received_at,
        observed_at_unix_ms: event.received_at_unix_ms,
        trigger_signature: event.signature.clone(),
        trigger_trade_quote_lamports: impact.quote_lamports,
        trigger_trade_side: if impact.is_buy {
            MaterialTradeSide::Buy
        } else {
            MaterialTradeSide::Sell
        },
        price_move_bps,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prediction_handle() -> (ShredHandle, mpsc::Receiver<StateCommand>) {
        let (_, tracked) = watch::channel(BTreeSet::new());
        let (commands, receiver) = mpsc::channel(1);
        let (_, intents) = mpsc::channel(1);
        let (_, signals) = mpsc::channel(1);
        (
            ShredHandle {
                tracked,
                invalidate_all: Arc::new(AtomicBool::new(false)),
                stats: Arc::new(ShredStats::default()),
                intents,
                commands,
                signals,
            },
            receiver,
        )
    }

    fn prediction_event(signature: &str) -> IntentEvent {
        use arb_protocol_adapters::{impact::PUMP_SELL, pump};
        let mut data = PUMP_SELL.to_vec();
        data.extend_from_slice(&100_u64.to_le_bytes());
        data.extend_from_slice(&1_u64.to_le_bytes());
        IntentEvent {
            source_epoch: 1,
            slot: 100,
            signature: signature.to_owned(),
            instruction_index: 0,
            received_at: Instant::now(),
            received_at_unix_ms: 1,
            intent: SwapIntent::decode(
                pump::program_id(),
                (1..=21).map(|byte| Address::new([byte; 32])).collect(),
                &data,
            )
            .unwrap(),
        }
    }

    struct LogWriter(Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for LogWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn capture_logs(operation: impl FnOnce()) -> String {
        let buffer = Arc::new(std::sync::Mutex::new(Vec::new()));
        let output = Arc::clone(&buffer);
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_writer(move || LogWriter(Arc::clone(&output)))
            .finish();
        tracing::subscriber::with_default(subscriber, operation);
        let bytes = buffer.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn full_prediction_lane_counts_and_logs_drop_without_replaying_it_after_recovery() {
        let (handle, mut receiver) = prediction_handle();
        handle.commands.try_send(StateCommand::Reset).unwrap();
        let logs =
            capture_logs(|| handle.try_predict(prediction_event("dropped-private-identity")));
        assert_eq!(handle.stats.snapshot().queue_dropped, 1);
        assert!(logs.contains("queue_stage=\"prediction-command\""));
        assert!(logs.contains("queue_failure=\"full\""));
        assert!(!logs.contains("dropped-private-identity"));
        assert!(matches!(receiver.try_recv(), Ok(StateCommand::Reset)));
        assert!(receiver.try_recv().is_err());
        assert!(!handle.invalidate_all.load(Ordering::Acquire));

        // Only a later independent event enters the recovered lane.
        handle.try_predict(prediction_event("later-event"));
        let StateCommand::Predict(event) = receiver.try_recv().unwrap() else {
            panic!("expected the later prediction event");
        };
        assert_eq!(event.signature, "later-event");
        assert!(receiver.try_recv().is_err());
        assert_eq!(handle.stats.snapshot().queue_dropped, 1);
    }

    #[test]
    fn closed_prediction_lane_counts_each_rejection_and_logs_only_the_failure_class() {
        let (handle, receiver) = prediction_handle();
        drop(receiver);
        let logs = capture_logs(|| {
            handle.try_predict(prediction_event("first-private-identity"));
            handle.try_predict(prediction_event("second-private-identity"));
        });
        assert_eq!(handle.stats.snapshot().queue_dropped, 2);
        assert_eq!(logs.matches("queue_failure=\"closed\"").count(), 2);
        assert!(!logs.contains("private-identity"));
        assert!(!handle.invalidate_all.load(Ordering::Acquire));
    }

    #[test]
    fn available_prediction_lane_preserves_event_and_emits_no_drop_diagnostic() {
        let (handle, mut receiver) = prediction_handle();
        let logs = capture_logs(|| handle.try_predict(prediction_event("ready-event")));
        let StateCommand::Predict(event) = receiver.try_recv().unwrap() else {
            panic!("expected a prediction command");
        };
        assert_eq!(event.signature, "ready-event");
        assert_eq!(event.source_epoch, 1);
        assert_eq!(event.slot, 100);
        assert_eq!(handle.stats.snapshot().queue_dropped, 0);
        assert!(logs.is_empty());
    }

    #[tokio::test]
    async fn parsing_commits_wire_counts_before_business_filtering_and_classifies_rejections() {
        let old = solana_transaction::versioned::VersionedTransaction {
            signatures: vec![],
            message: solana_message::VersionedMessage::Legacy(solana_message::Message::default()),
        };
        let v1 = wincode::serialize(&entry_wire_transaction::versioned::VersionedTransaction {
            signatures: vec![],
            message: entry_wire_message::VersionedMessage::V1(
                entry_wire_message::v1::Message::default(),
            ),
        })
        .unwrap();
        let mut mixed = wire::fixture_batch(&[old]);
        mixed[48..56].copy_from_slice(&2_u64.to_le_bytes());
        mixed.extend(v1);
        mixed.extend_from_slice(&[0; 155]);
        let (sender, entries) = mpsc::channel(4);
        for bytes in [
            mixed,
            vec![0; 8],
            vec![],
            vec![0; wire::MAX_ENTRY_BYTES + 1],
        ] {
            sender
                .send(EntryBatch {
                    slot: 100,
                    received_at: Instant::now(),
                    received_at_unix_ms: 10,
                    bytes,
                })
                .await
                .unwrap();
        }
        drop(sender);
        // Non-target transactions cannot perform account/ALT RPC.
        let rpc = RpcReconciler::new(
            "http://127.0.0.1:1".to_owned(),
            "http://127.0.0.1:1".to_owned(),
            Duration::from_secs(1),
            Duration::from_secs(1),
            crate::config::SnapshotRpcMode::Standard,
            100,
        )
        .unwrap();
        let (intents, mut receiver) = mpsc::channel(1);
        let stats = Arc::new(ShredStats::default());
        parse_loop(
            entries,
            intents,
            rpc,
            Duration::from_secs(60),
            Arc::clone(&stats),
        )
        .await;
        let snapshot = stats.snapshot();
        assert_eq!(snapshot.entry_batches, 4);
        assert_eq!(snapshot.decode_rejected, 3);
        assert_eq!(snapshot.transactions, 1);
        assert_eq!(snapshot.intents, 0);
        assert!(receiver.recv().await.is_none());
        let wire = snapshot.wire.unwrap();
        assert_eq!(wire.decoded_batches, 1);
        assert_eq!(wire.legacy_transactions, 1);
        assert_eq!(wire.v1_transactions, 1);
        assert_eq!(wire.skipped_v1_transactions, 1);
        assert_eq!(wire.padding_bytes, 155);
        assert_eq!(
            (
                wire.rejected_budget,
                wire.rejected_unsupported,
                wire.rejected_malformed
            ),
            (1, 1, 1)
        );
    }

    #[test]
    fn full_invalidation_lane_discards_cache_without_blocking_authoritative_events() {
        let pool = Address::new([1; 32]);
        let (tracked_sender, tracked) = watch::channel(BTreeSet::from([pool]));
        let (commands, _receiver) = mpsc::channel(1);
        commands.try_send(StateCommand::Reset).unwrap();
        let (_, intents) = mpsc::channel(1);
        let (_, signals) = mpsc::channel(1);
        let invalidate_all = Arc::new(AtomicBool::new(false));
        let handle = ShredHandle {
            tracked,
            invalidate_all: Arc::clone(&invalidate_all),
            stats: Arc::new(ShredStats::default()),
            intents,
            commands,
            signals,
        };
        handle.invalidate_if_tracked(Address::new([2; 32]));
        assert!(!invalidate_all.load(Ordering::Acquire));
        handle.invalidate_if_tracked(pool);
        assert!(invalidate_all.load(Ordering::Acquire));
        drop(tracked_sender);
    }
}

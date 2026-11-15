//! Independent bounded parsing/state workers; never block Yellowstone consumption.
use super::{
    config::ShredConfig,
    diagnostics::Diagnostics,
    transaction,
    transport::{self, EntryBatch},
    view::TransactionView,
    wire,
};
use crate::{
    material_event::{
        meteora_bin_movement_bps, pump_reserve_movement_bps, MaterialEventPolicy, MaterialSignal,
        MaterialTradeSide,
    },
    prewarm::PrewarmHandle,
    rpc::RpcReconciler,
};
use arb_contracts::{Address, TriggerEvidence, TriggerId};
use arb_protocol_adapters::{impact::ImpactMovement, large_trade::TargetIntent, AccountSnapshot};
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
    pub intent: TargetIntent,
}
pub enum StateCommand {
    Predict(IntentEvent),
    Invalidate(Address),
    Reset,
}

/// Owned projection of a sealed coherent view; actual last-write slots are retained.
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
            && self.fetched_at <= event.received_at
            && self.fetched_at.elapsed() <= max_age
    }
}

pub struct ShredHandle {
    pub tracked: watch::Receiver<BTreeSet<Address>>,
    pub invalidate_all: Arc<AtomicBool>,
    pub stats: Arc<ShredStats>,
    pub intents: mpsc::Receiver<IntentEvent>,
    pub commands: mpsc::Sender<StateCommand>,
    pub signals: mpsc::Receiver<(u64, MaterialSignal, bool)>,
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
            Err(mpsc::error::TrySendError::Full(command)) => {
                if let StateCommand::Predict(event) = command {
                    self.stats.router_stage(&event, "prediction-queue-full");
                }
                "full"
            }
            Err(mpsc::error::TrySendError::Closed(command)) => {
                if let StateCommand::Predict(event) = command {
                    self.stats.router_stage(&event, "prediction-queue-closed");
                }
                "closed"
            }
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
    router_audit: super::router_audit::RouterAudit,
    valued: AtomicU64,
    below_threshold: AtomicU64,
    amount_pass: AtomicU64,
    routed_intents: AtomicU64,
    pub parity: super::parity::ParityDiagnostics,
    pub local_state_hits: AtomicU64,
    pub local_state_misses: AtomicU64,
    pub history_miss_reasons: [AtomicU64; 10],
    pub dependency_miss_reasons: [AtomicU64; crate::prewarm::prediction::DependencyMiss::ALL.len()],
    pub impact_failure_stages: [AtomicU64; arb_protocol_adapters::impact::ImpactStage::ALL.len()],
    pub impact_failure_details:
        [[AtomicU64; 4]; arb_protocol_adapters::impact::ImpactStage::ALL.len()],
    pub alt_background_started: AtomicU64,
    pub alt_background_ok: AtomicU64,
    pub alt_background_failed: AtomicU64,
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
    fn record_impact_failure(
        &self,
        event: &IntentEvent,
        failure: arb_protocol_adapters::impact::ImpactFailure,
    ) {
        use arb_protocol_adapters::impact::ImpactError;
        let (index, reason) = match failure.error {
            ImpactError::Unsupported => (0, "impact-unsupported"),
            ImpactError::State => (1, "impact-state"),
            ImpactError::Arithmetic => (2, "impact-arithmetic"),
            ImpactError::Coverage => (3, "impact-coverage"),
        };
        self.impact_failure_stages[failure.stage as usize].fetch_add(1, Ordering::Relaxed);
        self.impact_failure_details[failure.stage as usize][index].fetch_add(1, Ordering::Relaxed);
        self.diagnostics.point(&event.signature, event.slot, reason);
        self.unknown_impact.fetch_add(1, Ordering::Relaxed);
    }
    pub fn report_local(&self) {
        let reasons = crate::prewarm::prediction::HistoryMiss::ALL
            .into_iter()
            .map(|reason| {
                (
                    reason.label(),
                    self.history_miss_reasons[reason as usize].load(Ordering::Relaxed),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let dependencies = crate::prewarm::prediction::DependencyMiss::ALL
            .into_iter()
            .map(|reason| {
                (
                    format!("{reason:?}"),
                    self.dependency_miss_reasons[reason as usize].load(Ordering::Relaxed),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let impact = arb_protocol_adapters::impact::ImpactStage::ALL
            .into_iter()
            .map(|stage| {
                (
                    format!("{stage:?}"),
                    self.impact_failure_stages[stage as usize].load(Ordering::Relaxed),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let impact_details = arb_protocol_adapters::impact::ImpactStage::ALL
            .into_iter()
            .map(|stage| {
                (
                    format!("{stage:?}"),
                    ["unsupported", "state", "arithmetic", "coverage"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, name)| {
                            (
                                name,
                                self.impact_failure_details[stage as usize][index]
                                    .load(Ordering::Relaxed),
                            )
                        })
                        .collect::<BTreeMap<_, _>>(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let values = serde_json::json!({"local_state_hits":self.local_state_hits.load(Ordering::Relaxed),"local_state_misses":self.local_state_misses.load(Ordering::Relaxed),"history_misses":reasons,"dependency_misses":dependencies,"impact_failure_stages":impact,"impact_failure_details":impact_details,"supported_estimate_comparisons":self.parity.snapshot(),"router_evidence":self.router_audit.snapshot(),"alt_background_started":self.alt_background_started.load(Ordering::Relaxed),"alt_background_ok":self.alt_background_ok.load(Ordering::Relaxed),"alt_background_failed":self.alt_background_failed.load(Ordering::Relaxed)});
        tracing::info!(diagnostic_json=%values,"shred local state counters");
    }
    /// Bounded opt-in evidence for recognized wrapper inputs, including pre-prediction gates.
    pub fn router_stage(&self, event: &IntentEvent, stage: &'static str) {
        self.router_audit.stage(event, stage, None);
    }
    #[must_use]
    pub fn snapshot(&self) -> arb_contracts::monitor::ShredCounters {
        arb_contracts::monitor::ShredCounters {
            large_trade: Some(arb_contracts::monitor::LargeTradeCounters {
                valued: self.valued.load(Ordering::Relaxed),
                below_threshold: self.below_threshold.load(Ordering::Relaxed),
                amount_pass: self.amount_pass.load(Ordering::Relaxed),
                routed_intents: self.routed_intents.load(Ordering::Relaxed),
            }),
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
pub fn spawn(
    config: ShredConfig,
    rpc: RpcReconciler,
    policy: MaterialEventPolicy,
    warm: Option<PrewarmHandle>,
) -> ShredHandle {
    let (entry_sender, entry_receiver) = mpsc::channel(config.queue_capacity);
    let (intent_sender, intents) = mpsc::channel(config.queue_capacity);
    let (commands, command_receiver) = mpsc::channel(config.queue_capacity);
    let (signal_sender, signals) = mpsc::channel(config.queue_capacity);
    let stats = Arc::new(ShredStats {
        router_audit: super::router_audit::RouterAudit::new(
            config.diagnostics_enabled && config.mode != super::config::SignalMode::Yellowstone,
        ),
        parity: super::parity::ParityDiagnostics::new(
            config.diagnostics_enabled && config.mode != super::config::SignalMode::Yellowstone,
        ),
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
    let (_tracked_sender, tracked) = watch::channel(BTreeSet::new());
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
            rpc,
            config.max_age,
            Arc::clone(&stats),
        ));
        tokio::spawn(state_loop(
            command_receiver,
            signal_sender,
            warm,
            config,
            policy,
            Arc::clone(&stats),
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
    let mut retired_slot = 0;
    let diagnostics = &stats.diagnostics;
    let lookup_cache = super::lookup::LocalLookup::spawn(rpc, Arc::clone(&stats));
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
            if tx.validate().is_err() {
                tx_point(diagnostics, &tx, batch.slot, "transaction-invalid");
                continue;
            }
            if !transaction::is_entry_target(&tx) {
                tx_point(
                    diagnostics,
                    &tx,
                    batch.slot,
                    transaction::entry_rejection_stage(&tx),
                );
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
            let Some(signature) = tx.signatures().first().map(ToString::to_string) else {
                continue;
            };
            if batch.slot <= retired_slot {
                diagnostics.point(&signature, batch.slot, "intent-retired-slot");
                continue;
            }
            if seen.contains(&signature) {
                diagnostics.point(&signature, batch.slot, "intent-duplicate");
                continue;
            }
            // Reserve identity before any cold/unsupported exit. A later duplicate
            // cannot turn a background ALT repair into a retry of this event.
            retired_slot = retired_slot.max(remember_intent(
                &mut seen,
                &mut order,
                signature.clone(),
                batch.slot,
            ));
            diagnostics.point(&signature, batch.slot, "lookup-start");
            let Ok(keys) = lookup_cache.resolve(&tx, batch.slot, batch.received_at) else {
                diagnostics.point(&signature, batch.slot, "lookup-local-unavailable");
                continue;
            };
            diagnostics.point(&signature, batch.slot, "lookup-ready");
            let (instruction_index, intent) = match transaction::extract_detailed(&tx, &keys) {
                Ok(result) => result,
                Err(error) => {
                    diagnostics.point(
                        &signature,
                        batch.slot,
                        if error.stage.starts_with("route-") {
                            error.stage
                        } else {
                            extract_error(error.error)
                        },
                    );
                    continue;
                }
            };
            stats.intents.fetch_add(1, Ordering::Relaxed);
            if let Some(profile) = intent.router_profile() {
                diagnostics.count(profile.as_str());
            }
            if matches!(intent, TargetIntent::Routed(_)) {
                stats.routed_intents.fetch_add(1, Ordering::Relaxed);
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
            stats.router_audit.stage(&event, "recognized", None);
            if sender.try_send(event).is_err() {
                diagnostics.point(&signature, batch.slot, "intent-queue-rejected");
                stats.queue_dropped.fetch_add(1, Ordering::Relaxed);
                tracing::warn!("shred parsed intent queue full/closed");
            }
        }
    }
}

fn remember_intent(
    seen: &mut std::collections::HashSet<String>,
    order: &mut VecDeque<(String, u64)>,
    signature: String,
    slot: u64,
) -> u64 {
    if seen.insert(signature.clone()) {
        order.push_back((signature, slot));
    }
    let mut retired = 0;
    while order.len() > 8192 {
        if let Some((old, slot)) = order.pop_front() {
            seen.remove(&old);
            retired = retired.max(slot);
        }
    }
    retired
}

fn tx_point(diagnostics: &Diagnostics, tx: &impl TransactionView, slot: u64, stage: &'static str) {
    if diagnostics.enabled() {
        if let Some(signature) = tx.signatures().first() {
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

async fn state_loop(
    mut commands: mpsc::Receiver<StateCommand>,
    output: mpsc::Sender<(u64, MaterialSignal, bool)>,
    warm: Option<PrewarmHandle>,
    config: ShredConfig,
    policy: MaterialEventPolicy,
    stats: Arc<ShredStats>,
) {
    // No RPC handle, timer refresh or await within prediction. Full-account work
    // is owned by the prewarm plane, with its separate bounded baseline worker.
    while let Some(command) = commands.recv().await {
        if matches!(command, StateCommand::Reset) {
            if let Some(warm) = &warm {
                warm.invalidate_authority();
            }
        }
        if let StateCommand::Predict(event) = command {
            predict_local(&event, warm.as_ref(), &config, policy, &stats, &output);
        }
    }
}

#[allow(clippy::too_many_lines)] // Keep immutable-view/epoch revalidation and nonblocking admission auditable.
pub(crate) fn predict_local(
    event: &IntentEvent,
    warm: Option<&PrewarmHandle>,
    config: &ShredConfig,
    _policy: MaterialEventPolicy,
    stats: &ShredStats,
    output: &mpsc::Sender<(u64, MaterialSignal, bool)>,
) {
    let diagnostics = &stats.diagnostics;
    diagnostics.since(
        &event.signature,
        event.slot,
        "prediction-enqueue-attempt",
        "prediction-queue-wait",
    );
    diagnostics.point(&event.signature, event.slot, "prediction-start");
    stats.router_audit.stage(event, "prediction-start", None);
    if event.received_at.elapsed() > config.max_age {
        diagnostics.point(&event.signature, event.slot, "prediction-expired");
        stats.router_audit.stage(event, "expired", None);
        return;
    }
    let dependencies = event.intent.prediction_dependencies();
    if let Some(warm) = warm {
        warm.hint_prediction(event.intent.pool(), &dependencies);
    }
    let selected = warm
        .ok_or_else(|| {
            crate::prewarm::prediction::PredictionFailure::from(
                crate::prewarm::prediction::HistoryMiss::Disabled,
            )
        })
        .and_then(|w| {
            w.prediction_view_diagnosed(
                event.intent.pool(),
                &dependencies.iter().copied().collect(),
                event.slot,
                event.received_at,
                config.state_max_age,
                config.state_max_lag_slots,
            )
        });
    let selected = match selected {
        Ok(view) => view,
        Err(failure) => {
            if let Some(detail) = failure.dependency {
                stats.dependency_miss_reasons[detail as usize].fetch_add(1, Ordering::Relaxed);
            }
            stats.local_state_misses.fetch_add(1, Ordering::Relaxed);
            stats.history_miss_reasons[failure.reason as usize].fetch_add(1, Ordering::Relaxed);
            stats.unknown_state.fetch_add(1, Ordering::Relaxed);
            diagnostics.prediction_failure(&event.signature, event.slot, failure.clone());
            stats
                .router_audit
                .stage(event, "history-unavailable", Some(failure));
            return;
        }
    };
    stats.local_state_hits.fetch_add(1, Ordering::Relaxed);
    diagnostics.point(&event.signature, event.slot, "history-local-ready");
    diagnostics.cohorts(
        &event.signature,
        event.slot,
        std::iter::once(selected.view.context_slot),
    );
    let mut baseline = StateVersion {
        slot: selected.view.context_slot,
        version: selected.version,
        fetched_at: selected.sealed_at,
        accounts: selected.view.accounts.values().flatten().cloned().collect(),
    };
    let Ok(valuation_keys) = event
        .intent
        .impact_dependencies(&baseline.accounts, config.max_visited_bins)
    else {
        stats
            .router_audit
            .stage(event, "dependency-plan-unavailable", None);
        stats.unknown_state.fetch_add(1, Ordering::Relaxed);
        return;
    };
    if valuation_keys
        .iter()
        .any(|key| !baseline.accounts.iter().any(|a| a.address == *key))
    {
        let Some(warm) = warm else {
            return;
        };
        warm.hint_prediction(event.intent.pool(), &valuation_keys);
        let Some(view) = warm.prediction_view(
            &valuation_keys.into_iter().collect(),
            Some(selected.version),
            event.slot,
            event.received_at,
            config.state_max_age,
            config.state_max_lag_slots,
        ) else {
            diagnostics.point(&event.signature, event.slot, "valuation-state-unavailable");
            stats
                .router_audit
                .stage(event, "valuation-state-unavailable", None);
            stats.unknown_state.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if view.epoch != selected.epoch {
            return;
        }
        baseline.accounts = view.view.accounts.into_values().flatten().collect();
    }
    diagnostics.point(&event.signature, event.slot, "estimate-start");
    let _timer = diagnostics.timer("intent-valuation");
    let policy = MaterialEventPolicy {
        minimum_quote_lamports: config.minimum_trade_quote_lamports,
        minimum_price_move_bps: config.minimum_price_move_bps,
    };
    match estimate_signal(
        event,
        &baseline,
        policy,
        config.max_visited_bins,
        Some(&stats.parity),
    ) {
        Ok(signal) => {
            if event.received_at.elapsed() > config.max_age
                || warm.is_none_or(|w| !w.valid_epoch(selected.epoch))
            {
                return;
            }
            stats
                .router_audit
                .estimate(event, &baseline, &signal, config.max_visited_bins);
            stats.valued.fetch_add(1, Ordering::Relaxed);
            diagnostics.point(&event.signature, event.slot, "impact-estimated");
            let amount_ok = signal.trigger_trade_quote_lamports >= policy.minimum_quote_lamports;
            let move_ok = signal
                .price_move_bps
                .is_some_and(|v| v >= policy.minimum_price_move_bps);
            if amount_ok {
                stats.amount_pass.fetch_add(1, Ordering::Relaxed);
            } else {
                stats.below_threshold.fetch_add(1, Ordering::Relaxed);
                diagnostics.point(&event.signature, event.slot, "amount-below-threshold");
            }
            if !move_ok {
                diagnostics.point(&event.signature, event.slot, "movement-below-threshold");
            }
            if amount_ok && move_ok {
                stats.predicted_material.fetch_add(1, Ordering::Relaxed);
                diagnostics.point(&event.signature, event.slot, "impact-admission-pass");
            } else {
                stats.non_material.fetch_add(1, Ordering::Relaxed);
            }
            // Keep valid low/zero-impact observations for executed parity. Zero quote
            // cannot form a valid identity; count it without inventing one lamport.
            if signal.trigger_trade_quote_lamports == 0 {
                return;
            }
            diagnostics.point(&event.signature, event.slot, "signal-enqueue-attempt");
            let router_may_activate = config.router_may_activate(event.intent.router_profile());
            if !router_may_activate {
                diagnostics.point(&event.signature, event.slot, "route-observe-only");
            }
            if output
                .try_send((event.source_epoch, signal, router_may_activate))
                .is_err()
            {
                diagnostics.point(&event.signature, event.slot, "signal-queue-rejected");
                stats.queue_dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
        Err(failure) => {
            stats.router_audit.stage(event, "impact-unsupported", None);
            stats.record_impact_failure(event, failure);
        }
    }
}

/// Build amount evidence without simulating a fill or inventing a price movement.
/// Below-threshold decisions also reach the main lane for exact-event admission bookkeeping.
/// # Errors
/// A cohort must be immutable, versioned and strictly earlier than the target.
pub fn large_trade_signal(
    event: &IntentEvent,
    state: &StateVersion,
) -> Result<Option<MaterialSignal>, arb_protocol_adapters::impact::ImpactError> {
    if state.slot == 0
        || state.slot >= event.slot
        || state.version == 0
        || state.accounts.iter().any(|a| a.slot > state.slot)
        || state.fetched_at > event.received_at
    {
        return Err(arb_protocol_adapters::impact::ImpactError::State);
    }
    let trade = event.intent.nominal(&state.accounts)?;
    let mut hash = Sha256::new();
    hash.update(b"shred-large-intent-v1");
    hash.update(event.signature.as_bytes());
    hash.update(event.instruction_index.to_le_bytes());
    hash.update(trade.pool.to_bytes());
    Ok(Some(MaterialSignal {
        ready_at: Instant::now(),
        reason: arb_contracts::TriggerReason::LargeTradeIntent {
            valuation: trade.valuation,
        },
        evidence: TriggerEvidence::Predicted {
            state_slot: state.slot,
            state_version: state.version,
            instruction_index: event.instruction_index,
        },
        trigger_id: TriggerId(hash.finalize().into()),
        trigger_venue: trade.venue,
        target_mint: trade.target_mint,
        trigger_pool: trade.pool,
        trigger_slot: event.slot,
        observed_at: event.received_at,
        observed_at_unix_ms: event.received_at_unix_ms,
        trigger_signature: event.signature.clone(),
        trigger_trade_quote_lamports: trade.quote_lamports,
        trigger_trade_side: if trade.is_buy {
            MaterialTradeSide::Buy
        } else {
            MaterialTradeSide::Sell
        },
        price_move_bps: None,
    }))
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
    predict_signal_detailed(event, state, policy, max_bins, None).map_err(|failure| failure.error)
}

fn predict_signal_detailed(
    event: &IntentEvent,
    state: &StateVersion,
    policy: MaterialEventPolicy,
    max_bins: usize,
    parity: Option<&super::parity::ParityDiagnostics>,
) -> Result<Option<MaterialSignal>, arb_protocol_adapters::impact::ImpactFailure> {
    let signal = estimate_signal(event, state, policy, max_bins, parity)?;
    Ok(
        (signal.trigger_trade_quote_lamports >= policy.minimum_quote_lamports
            && signal
                .price_move_bps
                .is_some_and(|v| v >= policy.minimum_price_move_bps))
        .then_some(signal),
    )
}

fn estimate_signal(
    event: &IntentEvent,
    state: &StateVersion,
    policy: MaterialEventPolicy,
    max_bins: usize,
    parity: Option<&super::parity::ParityDiagnostics>,
) -> Result<MaterialSignal, arb_protocol_adapters::impact::ImpactFailure> {
    if state.slot == 0
        || state.slot >= event.slot
        || state.version == 0
        || state.fetched_at > event.received_at
    {
        return Err(arb_protocol_adapters::impact::ImpactError::State.into());
    }
    if state.accounts.iter().any(|a| a.slot > state.slot) {
        return Err(arb_protocol_adapters::impact::ImpactError::State.into());
    }
    let timestamp = i64::try_from(event.received_at_unix_ms / 1000)
        .map_err(|_| arb_protocol_adapters::impact::ImpactError::State)?;
    let impact = event
        .intent
        .predict_detailed(&state.accounts, timestamp, max_bins)?;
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
    if let (Some(parity), Some(movement_bps)) = (parity, movement) {
        parity.estimate(
            &event.signature,
            event.slot,
            impact.pool,
            super::parity::Estimate {
                state_slot: state.slot,
                state_version: state.version,
                received: event.received_at,
                ready: Instant::now(),
                movement_bps,
                material: movement_bps >= policy.minimum_price_move_bps
                    && impact.quote_lamports >= policy.minimum_quote_lamports,
            },
        );
    }
    let price_move_bps = movement.ok_or(arb_protocol_adapters::impact::ImpactError::Arithmetic)?;
    let mut hash = Sha256::new();
    hash.update(b"shred-single-swap-v1");
    hash.update(event.signature.as_bytes());
    hash.update(event.instruction_index.to_le_bytes());
    hash.update(impact.pool.to_bytes());
    Ok(MaterialSignal {
        ready_at: Instant::now(),
        reason: arb_contracts::TriggerReason::PriceMovement,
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
        price_move_bps: Some(price_move_bps),
    })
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
        use arb_protocol_adapters::{
            impact::{SwapIntent, PUMP_SELL},
            pump,
        };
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
            .unwrap()
            .into(),
        }
    }

    #[test]
    fn protocol_failure_matrix_retains_error_class_with_signature_diagnostics_disabled() {
        use arb_protocol_adapters::impact::{ImpactError, ImpactFailure, ImpactStage};
        let stats = ShredStats::default();
        let event = prediction_event("not-exported");
        for (index, error) in [
            ImpactError::Unsupported,
            ImpactError::State,
            ImpactError::Arithmetic,
            ImpactError::Coverage,
        ]
        .into_iter()
        .enumerate()
        {
            stats.record_impact_failure(
                &event,
                ImpactFailure {
                    error,
                    stage: ImpactStage::MeteoraMintX,
                },
            );
            assert_eq!(
                stats.impact_failure_details[ImpactStage::MeteoraMintX as usize][index]
                    .load(Ordering::Relaxed),
                1
            );
        }
        assert!(!stats.diagnostics.enabled());
        assert_eq!(stats.snapshot().unknown_impact, 4);
        assert_eq!(
            stats.impact_failure_stages[ImpactStage::MeteoraMintX as usize].load(Ordering::Relaxed),
            4
        );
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
        assert_eq!(snapshot.transactions, 2);
        assert_eq!(snapshot.intents, 0);
        assert!(receiver.recv().await.is_none());
        let wire = snapshot.wire.unwrap();
        assert_eq!(wire.decoded_batches, 1);
        assert_eq!(wire.legacy_transactions, 1);
        assert_eq!(wire.v1_transactions, 1);
        assert_eq!(wire.skipped_v1_transactions, 0);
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

#[cfg(test)]
mod cold_identity_tests {
    use super::*;
    #[test]
    fn cold_lookup_identity_is_reserved_before_intent_exists_and_is_bounded() {
        let mut seen = std::collections::HashSet::new();
        let mut order = VecDeque::new();
        remember_intent(&mut seen, &mut order, "cold-alt".to_owned(), 100);
        assert!(seen.contains("cold-alt"));
        remember_intent(&mut seen, &mut order, "cold-alt".to_owned(), 100);
        assert_eq!(order.len(), 1);
        let mut retired = 0;
        for i in 0..9000 {
            retired = retired.max(remember_intent(&mut seen, &mut order, i.to_string(), 101));
        }
        assert_eq!(retired, 101);
        assert_eq!(seen.len(), 8192);
        assert_eq!(order.len(), 8192);
    }
}

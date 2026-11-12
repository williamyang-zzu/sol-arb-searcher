//! Market-data process entry point.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use arb_candidate_feed::{
    pb::candidate_feed_server::CandidateFeedServer, server::CandidateFeedService,
};
use arb_contracts::{Address, CandidateKey};
use arb_contracts::{
    CandidateUpdate, ExecutionTrigger, MonitorEventPayload, MonitorProducer,
    MonitorRouteRejectionReason, MonitorStage, MonitorTradeSide, SnapshotRef, TriggerEnvelope,
    TriggerId, TriggerVenue, CURRENT_TRIGGER_SCHEMA_VERSION,
};
use arb_monitor_client::MonitorClient;
use arb_protocol_adapters::{meteora, pump};
use arb_trigger_feed::{pb::trigger_feed_server::TriggerFeedServer, server::TriggerFeedService};
use sol_arb_searcher::{
    candidate::RankedCandidateSet,
    checkpoint::{CheckpointData, CheckpointHandle, CheckpointLoad, CheckpointStore},
    config::{IngestionTransport, SearcherConfig},
    freshness::{spawn_head_probe, StreamFreshness, HEALTH_INTERVAL},
    ingestion::{
        ChainEvent, RealtimeSource, ResumeRequest, StartupMode, SubscriptionPlan, WssRealtimeSource,
    },
    material_event::{
        MaterialEventDetector, MaterialSignal, MaterialTradeSide, MeteoraMaterialContext,
        SelectionMode,
    },
    materializer::{
        self, MaterializationFailureClass, MaterializationOutcome, MaterializationScope,
        MaterializedRoute,
    },
    pool_registry::{
        MaterialRouteEvaluation, MaterialRouteRejectionReason as SearcherRouteRejectionReason,
        MaterialRouteSelection, PoolRegistry, RegistryHealth, SwapObservationResult,
        WarmRouteDiagnostics,
    },
    prewarm::PrewarmHandle,
    publisher::CandidatePublisher,
    recovery::{AppliedReplayCursor, ConsumerProgress, RecoveryBuffer},
    rpc::{ReconciliationSnapshot, RpcReconciler, SupportReconciliationSnapshot},
    swap_observation::SwapObservation,
    universe::MarketUniverse,
    yellowstone::YellowstoneSource,
};
use tokio::sync::{broadcast, mpsc, watch, Semaphore};
use tokio::time::MissedTickBehavior;
use tonic::transport::Server;

// A complete universe pass is a low-frequency reconciliation/diagnostics
// safety net. Ordinary ranking changes are driven only by dirty target mints.
const DIAGNOSTICS_INTERVAL: Duration = Duration::from_secs(60);
const MAX_DIRTY_TARGETS: usize = 1_024;
const MAX_PUBLISHED_CANDIDATES: usize = arb_contracts::MAX_CANDIDATES_PER_UPDATE;
const MAX_MATERIALIZED_SCOPES: usize = 64;
const SUPPORT_FILTER_SETTLE_SLOTS: u64 = 2;

#[derive(Default)]
struct IngestionDiagnostics {
    pump_pools: u64,
    pump_globals: u64,
    pump_unrecognized: u64,
    meteora_pairs: u64,
    meteora_bin_arrays: u64,
    meteora_bitmaps: u64,
    meteora_unrecognized: u64,
    token_programs: u64,
    token_owner_lookup_failed: u64,
    token_owner_missing: u64,
    gaps: u64,
    pump_swaps_received: u64,
    pump_buy_swaps_received: u64,
    pump_sell_swaps_received: u64,
    pump_virtual_reserve_present: u64,
    pump_virtual_reserve_missing: u64,
    pump_swaps_mapped: u64,
    pump_swaps_unmapped: u64,
    pump_swaps_rejected: u64,
    pump_swaps_ignored_while_disabled: u64,
    meteora_swaps_received: u64,
    meteora_swaps_mapped: u64,
    meteora_swaps_unmapped: u64,
    meteora_swaps_rejected: u64,
    meteora_swaps_ignored_while_disabled: u64,
}

#[derive(Default)]
struct MaterialDiagnostics {
    amount_pass: u64,
    price_move_pass: u64,
    pump_movement_computed: u64,
    pump_movement_unavailable: u64,
    pump_max_movement_bps: u32,
    stale_at_ingest: u64,
    detected: u64,
    cross_venue_rejected: u64,
    enqueued: u64,
    coalesced: u64,
    queue_evicted: u64,
    route_changed: u64,
    published: u64,
    no_subscriber: u64,
    expired_pending: u64,
    empty_window_events_rejected: u64,
    local_events_skipped: u64,
}

struct PendingMaterialEvent {
    selection: MaterialRouteSelection,
    signal: MaterialSignal,
}

fn event_window_checked(
    checked: &BTreeMap<MaterializationScope, TriggerId>,
    pending: &PendingMaterialEvent,
) -> bool {
    checked.get(&pending.selection.scope) == Some(&pending.signal.trigger_id)
}

fn empty_window_rejection_payload(signal: &MaterialSignal) -> MonitorEventPayload {
    let mut payload = material_event_monitor_payload(signal, MonitorStage::AccountReadinessFailed);
    payload.normalized_error = Some("empty-reachable-bin-window".to_owned());
    payload
}

fn local_event_rejection_reason(class: MaterializationFailureClass) -> String {
    if class == MaterializationFailureClass::LocalStateUnavailable {
        "prewarm-current-event-skipped".to_owned()
    } else {
        format!("prewarm-local-rejected-{class:?}").to_ascii_lowercase()
    }
}

struct MaterialContextLease {
    scope: MaterializationScope,
    candidate: CandidateUpdate,
    expires_at_unix_ms: u64,
    strongest_price_move_bps: u32,
    latest_event_observed_at_unix_ms: u64,
}

struct ExecutedEvidence {
    slot: Option<u64>,
    quote_lamports: Option<u64>,
    received_at: Instant,
    movement: Option<u32>,
    confirmed: bool,
}

fn prediction_stage(
    diagnostics: &sol_arb_searcher::shred::diagnostics::Diagnostics,
    signal: &MaterialSignal,
    stage: &'static str,
) {
    if signal.evidence.is_predicted() {
        diagnostics.point(&signal.trigger_signature, signal.trigger_slot, stage);
    }
}

struct MaterialRuntime {
    prediction_diagnostics: sol_arb_searcher::shred::diagnostics::Diagnostics,
    prewarm: Option<PrewarmHandle>,
    detector: MaterialEventDetector,
    pending: VecDeque<PendingMaterialEvent>,
    context_leases: BTreeMap<Address, MaterialContextLease>,
    seen: HashSet<TriggerId>,
    seen_order: VecDeque<TriggerId>,
    sender: broadcast::Sender<TriggerEnvelope>,
    epoch: u64,
    sequence: u64,
    next_candidate_version: u64,
    capacity: usize,
    diagnostics: MaterialDiagnostics,
    monitor: MonitorClient,
    executed_targets: HashSet<(String, Address)>,
    executed_evidence: BTreeMap<(String, Address), ExecutedEvidence>,
    executed_order: VecDeque<(String, Address)>,
    predicted_published: VecDeque<TriggerEnvelope>,
    predicted_observed: VecDeque<MaterialSignal>,
    failed_targets: VecDeque<String>,
    amount_rejections: VecDeque<(String, Address, u64)>,
    amount_retired_slot: u64,
}

impl MaterialRuntime {
    fn reject_local_event(&mut self, trigger_id: TriggerId, reason: &str) {
        self.pending.retain(|pending| {
            if pending.signal.trigger_id != trigger_id {
                return true;
            }
            let mut payload = material_event_monitor_payload(
                &pending.signal,
                MonitorStage::AccountReadinessFailed,
            );
            prediction_stage(
                &self.prediction_diagnostics,
                &pending.signal,
                "prediction-local-rejected",
            );
            payload.normalized_error = Some(reason.to_owned());
            let _ = self.monitor.try_emit(payload);
            self.diagnostics.local_events_skipped =
                self.diagnostics.local_events_skipped.saturating_add(1);
            false
        });
    }
    fn reject_empty_window_event(&mut self, trigger_id: TriggerId) {
        self.pending.retain(|pending| {
            if pending.signal.trigger_id != trigger_id {
                return true;
            }
            let payload = empty_window_rejection_payload(&pending.signal);
            let _ = self.monitor.try_emit(payload);
            self.diagnostics.empty_window_events_rejected = self
                .diagnostics
                .empty_window_events_rejected
                .saturating_add(1);
            false
        });
    }
    fn new(sender: broadcast::Sender<TriggerEnvelope>, epoch: u64, capacity: usize) -> Self {
        Self {
            prediction_diagnostics: sol_arb_searcher::shred::diagnostics::Diagnostics::default(),
            prewarm: None,
            detector: MaterialEventDetector::default(),
            pending: VecDeque::with_capacity(capacity),
            context_leases: BTreeMap::new(),
            seen: HashSet::with_capacity(capacity.saturating_mul(2)),
            seen_order: VecDeque::with_capacity(capacity.saturating_mul(2)),
            sender,
            epoch,
            sequence: 0,
            next_candidate_version: 1,
            capacity,
            diagnostics: MaterialDiagnostics::default(),
            monitor: MonitorClient::disabled(),
            executed_targets: HashSet::new(),
            executed_evidence: BTreeMap::new(),
            executed_order: VecDeque::new(),
            predicted_published: VecDeque::new(),
            predicted_observed: VecDeque::new(),
            failed_targets: VecDeque::new(),
            amount_rejections: VecDeque::new(),
            amount_retired_slot: 0,
        }
    }

    fn with_monitor(mut self, monitor: MonitorClient) -> Self {
        self.monitor = monitor;
        self
    }

    fn enqueue(&mut self, selection: MaterialRouteSelection, signal: MaterialSignal) {
        let diagnostics = &self.prediction_diagnostics;
        let trace = |signal: &MaterialSignal, stage: &'static str| {
            prediction_stage(diagnostics, signal, stage);
        };
        if signal.evidence.is_predicted() && self.failed_targets.contains(&signal.trigger_signature)
        {
            trace(&signal, "prediction-known-failed");
            return;
        }
        if signal.evidence.is_predicted()
            && self
                .executed_targets
                .contains(&(signal.trigger_signature.clone(), signal.trigger_pool))
        {
            trace(&signal, "prediction-executed-already-seen");
            return;
        }
        if !self.seen.insert(signal.trigger_id) {
            trace(&signal, "prediction-duplicate");
            return;
        }
        self.seen_order.push_back(signal.trigger_id);
        let seen_capacity = self.capacity.saturating_mul(2);
        while self.seen_order.len() > seen_capacity {
            if let Some(trigger_id) = self.seen_order.pop_front() {
                self.seen.remove(&trigger_id);
            }
        }
        if let Some(existing) = self
            .pending
            .iter_mut()
            .find(|pending| pending.selection.scope == selection.scope)
        {
            let incoming_order = (signal.trigger_slot, signal.observed_at_unix_ms);
            let existing_order = (
                existing.signal.trigger_slot,
                existing.signal.observed_at_unix_ms,
            );
            if (signal.reason.is_large_trade(), incoming_order)
                >= (existing.signal.reason.is_large_trade(), existing_order)
            {
                trace(&signal, "prediction-pending-admitted");
                trace(&existing.signal, "prediction-pending-replaced");
                *existing = PendingMaterialEvent { selection, signal };
            } else {
                trace(&signal, "prediction-coalesced-older");
            }
            self.pending.make_contiguous().sort_by(|left, right| {
                right
                    .signal
                    .priority()
                    .cmp(&left.signal.priority())
                    .then_with(|| {
                        right
                            .signal
                            .observed_at_unix_ms
                            .cmp(&left.signal.observed_at_unix_ms)
                    })
            });
            self.diagnostics.coalesced = self.diagnostics.coalesced.saturating_add(1);
            self.diagnostics.enqueued = self.diagnostics.enqueued.saturating_add(1);
            return;
        }
        trace(&signal, "prediction-pending-admitted");
        self.pending
            .push_back(PendingMaterialEvent { selection, signal });
        self.pending.make_contiguous().sort_by(|left, right| {
            right
                .signal
                .priority()
                .cmp(&left.signal.priority())
                .then_with(|| {
                    right
                        .signal
                        .observed_at_unix_ms
                        .cmp(&left.signal.observed_at_unix_ms)
                })
        });
        if self.pending.len() > self.capacity {
            if let Some(evicted) = self.pending.pop_back() {
                trace(&evicted.signal, "prediction-pending-evicted");
            }
            self.diagnostics.queue_evicted = self.diagnostics.queue_evicted.saturating_add(1);
        }
        self.diagnostics.enqueued = self.diagnostics.enqueued.saturating_add(1);
    }

    fn pinned_scopes(&self) -> BTreeSet<MaterializationScope> {
        // Pending activations have priority over background context leases.
        // This preserves prompt first materialization while keeping total
        // execution-grade state bounded.
        let mut scopes = BTreeSet::new();
        for item in &self.pending {
            if scopes.len() >= MAX_MATERIALIZED_SCOPES {
                break;
            }
            scopes.insert(item.selection.scope);
        }
        for lease in self.context_leases.values() {
            if scopes.len() >= MAX_MATERIALIZED_SCOPES {
                break;
            }
            scopes.insert(lease.scope);
        }
        scopes
    }

    fn minimum_context_slots(&self) -> BTreeMap<MaterializationScope, u64> {
        let mut minimums = BTreeMap::new();
        for item in &self.pending {
            minimums
                .entry(item.selection.scope)
                .and_modify(|slot: &mut u64| {
                    *slot = (*slot).max(signal_context_floor(&item.signal));
                })
                .or_insert(signal_context_floor(&item.signal));
        }
        minimums
    }

    fn retain_context_lease(
        &mut self,
        selection: MaterialRouteSelection,
        candidate: CandidateUpdate,
        signal: &MaterialSignal,
        duration: Duration,
    ) {
        let duration_ms = duration.as_millis().try_into().unwrap_or(u64::MAX);
        let expires_at_unix_ms = signal.observed_at_unix_ms.saturating_add(duration_ms);
        self.context_leases
            .entry(signal.target_mint)
            .and_modify(|lease| {
                lease.scope = selection.scope;
                lease.candidate = candidate.clone();
                lease.expires_at_unix_ms = expires_at_unix_ms;
                lease.strongest_price_move_bps = lease
                    .strongest_price_move_bps
                    .max(signal.price_move_bps.unwrap_or(0));
                lease.latest_event_observed_at_unix_ms = signal.observed_at_unix_ms;
            })
            .or_insert(MaterialContextLease {
                scope: selection.scope,
                candidate,
                expires_at_unix_ms,
                strongest_price_move_bps: signal.price_move_bps.unwrap_or(0),
                latest_event_observed_at_unix_ms: signal.observed_at_unix_ms,
            });

        if self.context_leases.len() > MAX_PUBLISHED_CANDIDATES {
            let weakest = self
                .context_leases
                .iter()
                .min_by_key(|(_, lease)| {
                    (
                        lease.strongest_price_move_bps,
                        lease.latest_event_observed_at_unix_ms,
                    )
                })
                .map(|(target, _)| *target);
            if let Some(target) = weakest {
                self.context_leases.remove(&target);
            }
        }
    }

    fn prune_context_leases(&mut self, now_unix_ms: u64) {
        self.context_leases
            .retain(|_, lease| lease.expires_at_unix_ms >= now_unix_ms);
    }

    fn prune_pending(&mut self, now_unix_ms: u64, maximum_age: Duration) {
        let maximum_ms = u64::try_from(maximum_age.as_millis()).unwrap_or(u64::MAX);
        self.pending.retain(|pending| {
            if now_unix_ms.saturating_sub(pending.signal.observed_at_unix_ms) <= maximum_ms {
                return true;
            }
            let mut payload =
                material_event_monitor_payload(&pending.signal, MonitorStage::TriggerExpired);
            payload.normalized_error = Some("searcher-pending-age-expired".to_owned());
            let _ = self.monitor.try_emit(payload);
            self.diagnostics.expired_pending = self.diagnostics.expired_pending.saturating_add(1);
            false
        });
    }

    fn clear_market_state(&mut self) {
        self.detector.clear();
        self.pending.clear();
        self.context_leases.clear();
        self.seen.clear();
        self.seen_order.clear();
        self.executed_targets.clear();
        self.executed_evidence.clear();
        self.executed_order.clear();
        self.predicted_published.clear();
        self.predicted_observed.clear();
        self.failed_targets.clear();
        self.amount_rejections.clear();
        self.amount_retired_slot = 0;
    }

    fn record_amount_rejection(&mut self, signal: &MaterialSignal) {
        // A late valuation cannot retroactively cancel an executed admission.
        if self
            .executed_targets
            .contains(&(signal.trigger_signature.clone(), signal.trigger_pool))
        {
            return;
        }
        self.amount_rejections.push_back((
            signal.trigger_signature.clone(),
            signal.trigger_pool,
            signal.trigger_slot,
        ));
        while self.amount_rejections.len() > 8192 {
            if let Some((_, _, slot)) = self.amount_rejections.pop_front() {
                self.amount_retired_slot = self.amount_retired_slot.max(slot);
                self.prediction_diagnostics
                    .count("amount-admission-history-retired");
            }
        }
    }
    fn amount_rejected(&self, signature: &str, pool: Address, slot: u64) -> bool {
        (self.amount_retired_slot > 0 && slot <= self.amount_retired_slot)
            || self
                .amount_rejections
                .iter()
                .any(|(s, p, t)| s == signature && *p == pool && *t == slot)
    }

    fn record_executed(&mut self, signature: &str, pool: Address, received_at: Instant) -> bool {
        let key = (signature.to_owned(), pool);
        self.executed_evidence
            .entry(key.clone())
            .or_insert(ExecutedEvidence {
                slot: None,
                quote_lamports: None,
                received_at,
                movement: None,
                confirmed: false,
            });
        self.pending.retain(|p| {
            let replaced = p.signal.evidence.is_predicted()
                && p.signal.trigger_signature == signature
                && p.signal.trigger_pool == pool;
            if replaced {
                prediction_stage(
                    &self.prediction_diagnostics,
                    &p.signal,
                    "prediction-replaced-by-executed",
                );
            }
            !replaced
        });
        if self.executed_targets.insert(key.clone()) {
            self.executed_order.push_back(key);
        }
        while self.executed_order.len() > 8192 {
            if let Some(key) = self.executed_order.pop_front() {
                self.executed_targets.remove(&key);
                self.executed_evidence.remove(&key);
            }
        }
        self.predicted_published.iter().any(|e| {
            e.trigger.trigger_signature == signature
                && (e.trigger.candidate.key.pump_pool == pool
                    || e.trigger.candidate.key.meteora_pool == pool)
        })
    }

    fn compare_executed(
        &mut self,
        signature: &str,
        pool: Address,
        slot: u64,
        movement: Option<u32>,
        quote_lamports: Option<u64>,
    ) {
        let key = (signature.to_owned(), pool);
        if let Some(evidence) = self.executed_evidence.get_mut(&key) {
            evidence.movement = movement;
            evidence.slot = Some(slot);
            evidence.quote_lamports = quote_lamports;
        }
        self.emit_confirmation(&key);
    }

    fn record_prediction(&mut self, signal: MaterialSignal) {
        let key = (signal.trigger_signature.clone(), signal.trigger_pool);
        if self.failed_targets.contains(&signal.trigger_signature) {
            let _ = self.monitor.try_emit(material_event_monitor_payload(
                &signal,
                MonitorStage::ShredTargetFailed,
            ));
        }
        self.predicted_observed.push_back(signal);
        while self.predicted_observed.len() > 8192 {
            self.predicted_observed.pop_front();
        }
        self.emit_confirmation(&key);
    }

    fn emit_confirmation(&mut self, key: &(String, Address)) {
        let Some(signal) = self
            .predicted_observed
            .iter()
            .find(|s| s.trigger_signature == key.0 && s.trigger_pool == key.1)
        else {
            return;
        };
        let Some(evidence) = self
            .executed_evidence
            .get_mut(key)
            .filter(|e| !e.confirmed && e.slot == Some(signal.trigger_slot))
        else {
            return;
        };
        evidence.confirmed = true;
        let mut payload = material_event_monitor_payload(signal, MonitorStage::ShredConfirmed);
        payload.executed_price_move_bps = evidence.movement;
        payload.executed_trade_quote_lamports = evidence.quote_lamports;
        payload.shred_receipt_lead_us =
            Some(signed_lead_us(evidence.received_at, signal.observed_at));
        payload.shred_intent_ready_lead_us =
            Some(signed_lead_us(evidence.received_at, signal.ready_at));
        payload.shred_lead_ms = Some(signed_lead_ms(evidence.received_at, signal.observed_at));
        let _ = self.monitor.try_emit(payload);
    }

    fn target_failed(&mut self, signature: &str) {
        if self.failed_targets.iter().any(|s| s == signature) {
            return;
        }
        self.failed_targets.push_back(signature.to_owned());
        while self.failed_targets.len() > 8192 {
            self.failed_targets.pop_front();
        }
        if let Some(signal) = self
            .predicted_observed
            .iter()
            .find(|s| s.trigger_signature == signature)
        {
            let _ = self.monitor.try_emit(material_event_monitor_payload(
                signal,
                MonitorStage::ShredTargetFailed,
            ));
        }
        self.pending.retain(|p| {
            !(p.signal.evidence.is_predicted() && p.signal.trigger_signature == signature)
        });
        for envelope in &mut self.predicted_published {
            if envelope.trigger.trigger_signature == signature && !envelope.target_failed {
                self.sequence = self.sequence.saturating_add(1);
                envelope.sequence = self.sequence;
                envelope.target_failed = true;
                let _ = self.sender.send(envelope.clone());
            }
        }
    }
}

fn signal_context_floor(signal: &MaterialSignal) -> u64 {
    match signal.evidence {
        arb_contracts::TriggerEvidence::Executed => signal.trigger_slot,
        arb_contracts::TriggerEvidence::Predicted { state_slot, .. } => state_slot,
    }
}

fn signed_lead_us(executed: Instant, entry: Instant) -> i64 {
    if executed >= entry {
        i64::try_from(executed.duration_since(entry).as_micros()).unwrap_or(i64::MAX)
    } else {
        -i64::try_from(entry.duration_since(executed).as_micros()).unwrap_or(i64::MAX)
    }
}

fn signed_lead_ms(executed: Instant, entry: Instant) -> i64 {
    let (duration, positive) = executed
        .checked_duration_since(entry)
        .map_or_else(|| (entry.duration_since(executed), false), |v| (v, true));
    let ms = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
    if positive {
        ms
    } else {
        -ms
    }
}

fn material_event_monitor_payload(
    signal: &MaterialSignal,
    stage: MonitorStage,
) -> MonitorEventPayload {
    let mut payload = MonitorEventPayload::new(stage);
    payload.trigger_evidence = Some(signal.evidence);
    payload.trigger_id = Some(signal.trigger_id);
    payload.target_mint = Some(signal.target_mint);
    payload.trigger_venue = Some(signal.trigger_venue);
    payload.trigger_pool = Some(signal.trigger_pool);
    payload.trigger_slot = Some(signal.trigger_slot);
    payload.trigger_signature = Some(signal.trigger_signature.clone());
    payload.trigger_trade_side = Some(match signal.trigger_trade_side {
        MaterialTradeSide::Buy => MonitorTradeSide::Buy,
        MaterialTradeSide::Sell => MonitorTradeSide::Sell,
    });
    payload.trigger_trade_quote_lamports = Some(signal.trigger_trade_quote_lamports);
    payload.trigger_price_move_bps = signal.price_move_bps;
    payload.trigger_reason = Some(signal.reason);
    match signal.trigger_venue {
        TriggerVenue::Pump => payload.pump_pool = Some(signal.trigger_pool),
        TriggerVenue::Meteora => payload.meteora_pool = Some(signal.trigger_pool),
    }
    payload
}

fn monitor_rejection_reason(reason: SearcherRouteRejectionReason) -> MonitorRouteRejectionReason {
    match reason {
        SearcherRouteRejectionReason::TargetNotInUniverse => {
            MonitorRouteRejectionReason::TargetNotInUniverse
        }
        SearcherRouteRejectionReason::MissingPumpPool => {
            MonitorRouteRejectionReason::MissingPumpPool
        }
        SearcherRouteRejectionReason::MissingPumpFeeState => {
            MonitorRouteRejectionReason::MissingPumpFeeState
        }
        SearcherRouteRejectionReason::MissingMeteoraPair => {
            MonitorRouteRejectionReason::MissingMeteoraPair
        }
        SearcherRouteRejectionReason::MissingBothTrades => {
            MonitorRouteRejectionReason::MissingBothTrades
        }
        SearcherRouteRejectionReason::MissingPumpTrade => {
            MonitorRouteRejectionReason::MissingPumpTrade
        }
        SearcherRouteRejectionReason::MissingMeteoraTrade => {
            MonitorRouteRejectionReason::MissingMeteoraTrade
        }
        SearcherRouteRejectionReason::StaleTradePrice => {
            MonitorRouteRejectionReason::StaleTradePrice
        }
        SearcherRouteRejectionReason::NotionalMismatch => {
            MonitorRouteRejectionReason::NotionalMismatch
        }
        SearcherRouteRejectionReason::MissingMeteoraState => {
            MonitorRouteRejectionReason::MissingMeteoraState
        }
        SearcherRouteRejectionReason::InvalidMeteoraFee => {
            MonitorRouteRejectionReason::InvalidMeteoraFee
        }
        SearcherRouteRejectionReason::InsufficientObservedGap => {
            MonitorRouteRejectionReason::InsufficientObservedGap
        }
    }
}

fn emit_material_route_rejections(
    monitor: &MonitorClient,
    signal: &MaterialSignal,
    evaluation: &MaterialRouteEvaluation,
) {
    for rejection in &evaluation.rejections {
        let mut payload =
            material_event_monitor_payload(signal, MonitorStage::CrossVenueRouteRejected);
        payload.pump_pool = rejection.pump_pool;
        payload.meteora_pool = rejection.meteora_pool;
        payload.route_rejection_reason = Some(monitor_rejection_reason(rejection.reason));
        let _ = monitor.try_emit(payload);
    }
}

fn emit_material_route_selected(
    monitor: &MonitorClient,
    signal: &MaterialSignal,
    selection: MaterialRouteSelection,
) {
    let mut payload = material_event_monitor_payload(signal, MonitorStage::CrossVenueRouteSelected);
    payload.pump_pool = Some(selection.key.pump_pool);
    payload.meteora_pool = Some(selection.key.meteora_pool);
    let _ = monitor.try_emit(payload);
}

impl IngestionDiagnostics {
    fn reset_swap_funnel(&mut self) {
        self.pump_swaps_received = 0;
        self.pump_buy_swaps_received = 0;
        self.pump_sell_swaps_received = 0;
        self.pump_virtual_reserve_present = 0;
        self.pump_virtual_reserve_missing = 0;
        self.pump_swaps_mapped = 0;
        self.pump_swaps_unmapped = 0;
        self.pump_swaps_rejected = 0;
        self.pump_swaps_ignored_while_disabled = 0;
        self.meteora_swaps_received = 0;
        self.meteora_swaps_mapped = 0;
        self.meteora_swaps_unmapped = 0;
        self.meteora_swaps_rejected = 0;
        self.meteora_swaps_ignored_while_disabled = 0;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DirtyImpact {
    None,
    All,
    Target(Address),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AccountImpact {
    candidates: DirtyImpact,
    support_set_may_change: bool,
    checkpoint_eligible: bool,
}

impl AccountImpact {
    const NONE: Self = Self {
        candidates: DirtyImpact::None,
        support_set_may_change: false,
        checkpoint_eligible: false,
    };
}

#[derive(Default)]
struct DirtyCandidates {
    all: bool,
    targets: BTreeSet<Address>,
}

impl DirtyCandidates {
    fn merge(&mut self, impact: DirtyImpact) {
        match impact {
            DirtyImpact::All => {
                self.all = true;
                self.targets.clear();
            }
            DirtyImpact::Target(target) if !self.all => {
                self.targets.insert(target);
                if self.targets.len() > MAX_DIRTY_TARGETS {
                    self.all = true;
                    self.targets.clear();
                }
            }
            DirtyImpact::None | DirtyImpact::Target(_) => {}
        }
    }

    fn is_dirty(&self) -> bool {
        self.all || !self.targets.is_empty()
    }

    fn take_targets(&mut self) -> BTreeSet<Address> {
        std::mem::take(&mut self.targets)
    }

    fn clear(&mut self) {
        self.all = false;
        self.targets.clear();
    }
}

#[derive(Clone, Copy, Debug)]
enum PreparationOrigin {
    Rpc,
    Prewarm(Option<sol_arb_searcher::prewarm::event::LocalProof>),
}
type MaterializationMessage = (
    MaterializationScope,
    u64,
    u64,
    Option<TriggerId>,
    PreparationOrigin,
    Result<MaterializationOutcome, MaterializationFailureClass>,
);

#[derive(Debug, Default)]
struct MaterializationRunDiagnostics {
    attempts: u64,
    successes: u64,
    failures: u64,
    empty_reserve_filter_events: u64,
    empty_reserve_pools_filtered: u64,
    total_latency_ms: u64,
    max_latency_ms: u64,
    failures_by_class: BTreeMap<MaterializationFailureClass, u64>,
}

impl MaterializationRunDiagnostics {
    fn observe_latency(&mut self, latency_ms: u64) {
        self.attempts = self.attempts.saturating_add(1);
        self.total_latency_ms = self.total_latency_ms.saturating_add(latency_ms);
        self.max_latency_ms = self.max_latency_ms.max(latency_ms);
    }

    fn average_latency_ms(&self) -> u64 {
        self.total_latency_ms
            .checked_div(self.attempts)
            .unwrap_or_default()
    }
}

struct CachedRoute {
    route: MaterializedRoute,
    cached_at: Instant,
}

#[derive(Default)]
struct MaterializationState {
    local_epochs: HashMap<MaterializationScope, u64>,
    checked_triggers: BTreeMap<MaterializationScope, TriggerId>,
    desired: BTreeSet<MaterializationScope>,
    generations: HashMap<MaterializationScope, u64>,
    in_flight: BTreeSet<MaterializationScope>,
    materialized_at: HashMap<MaterializationScope, Instant>,
    retry_after: HashMap<MaterializationScope, Instant>,
    cache: HashMap<MaterializationScope, CachedRoute>,
}

impl MaterializationState {
    fn next_generation(&mut self, scope: MaterializationScope) -> u64 {
        let generation = self.generations.entry(scope).or_default();
        *generation = generation.saturating_add(1);
        *generation
    }

    fn invalidate_removed(&mut self, desired: &BTreeSet<MaterializationScope>) {
        let removed: Vec<_> = self.desired.difference(desired).copied().collect();
        for scope in removed {
            self.local_epochs.remove(&scope);
            self.checked_triggers.remove(&scope);
            self.next_generation(scope);
            self.in_flight.remove(&scope);
            self.materialized_at.remove(&scope);
        }
        self.desired.clone_from(desired);
    }

    fn prune_cache(&mut self, now: Instant, ttl: Duration) {
        self.cache
            .retain(|_, cached| now.duration_since(cached.cached_at) <= ttl);
    }

    fn invalidate_target(&mut self, target: Address) {
        let keys: Vec<_> = self
            .generations
            .keys()
            .chain(self.desired.iter())
            .filter(|scope| scope.target_mint() == target)
            .copied()
            .collect();
        for scope in keys {
            self.local_epochs.remove(&scope);
            self.checked_triggers.remove(&scope);
            self.next_generation(scope);
            self.in_flight.remove(&scope);
            self.materialized_at.remove(&scope);
            self.retry_after.remove(&scope);
            self.cache.remove(&scope);
        }
    }
}

#[tokio::main]
#[allow(clippy::too_many_lines)] // Fail-closed process wiring remains visible in one path.
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .compact()
        .init();
    let config = SearcherConfig::from_env()?;
    let monitor = MonitorClient::from_env(MonitorProducer::Searcher)
        .map_err(anyhow::Error::msg)
        .context("failed to initialize Searcher Monitor client")?;
    let checkpoint_store = CheckpointStore::new(config.checkpoint_path.clone());
    let loaded_checkpoint = match checkpoint_store.load().await {
        CheckpointLoad::Absent => None,
        CheckpointLoad::Ready(checkpoint) => {
            tracing::info!(checkpoint_slot = checkpoint.slot, "checkpoint validated");
            Some(checkpoint)
        }
        CheckpointLoad::Rejected(reason) => {
            tracing::warn!(reason = ?reason, "checkpoint rejected; full reconciliation required");
            None
        }
    };
    let resume_request = if config.ingestion_transport == IngestionTransport::Yellowstone {
        loaded_checkpoint.as_ref().map(|checkpoint| ResumeRequest {
            checkpoint_slot: checkpoint.slot,
            overlap_slots: config.replay_overlap_slots,
            max_replay_slots: config.max_replay_slots,
        })
    } else {
        None
    };
    let checkpoint = CheckpointHandle::spawn(
        checkpoint_store,
        config.checkpoint_interval,
        config.event_channel_capacity,
        loaded_checkpoint.clone(),
    );
    let epoch = unix_ms()?.max(1);
    let (mut publisher, receiver) = CandidatePublisher::new(epoch);
    let feed_service = CandidateFeedService::new(receiver, config.profile_id);
    let mut preparation_directory =
        arb_contracts::account_preparation::AccountPreparationDirectory {
            schema_version: arb_contracts::account_preparation::ACCOUNT_PREPARATION_SCHEMA,
            profile_id: config.profile_id,
            stream_epoch: epoch,
            sequence: 1,
            authoritative: false,
            scopes: Vec::new(),
            retained_scope_ids: Vec::new(),
            retained_target_mints: Vec::new(),
        };
    let (preparation_sender, preparation_receiver) = watch::channel(preparation_directory.clone());
    let preparation_service = arb_candidate_feed::preparation::PreparationFeedService::new(
        preparation_receiver,
        config.profile_id,
    );
    let mut preparation_published_at = Instant::now();
    let (trigger_sender, _) = broadcast::channel(config.trigger_feed_capacity);
    let trigger_service = TriggerFeedService::new(trigger_sender.clone(), config.profile_id);
    let feed_address = config.feed_bind;
    tokio::spawn(async move {
        if let Err(error) = Server::builder()
            .add_service(CandidateFeedServer::new(feed_service))
            .add_service(TriggerFeedServer::new(trigger_service))
            .add_service(arb_candidate_feed::pb::account_preparation_feed_server::AccountPreparationFeedServer::new(preparation_service))
            .serve(feed_address)
            .await
        {
            tracing::error!(error = %error, "candidate feed stopped");
        }
    });
    let reconciler = RpcReconciler::new(
        config.rpc_url.clone(),
        config.snapshot_rpc_url.clone(),
        config.rpc_timeout,
        config.snapshot_rpc_timeout,
        config.snapshot_rpc_mode,
        config.snapshot_page_size,
    )?;
    let prewarm = PrewarmHandle::spawn(&config, reconciler.clone());
    let mut head_receiver = spawn_head_probe(reconciler.clone(), config.source_freshness.max_age);
    let shred_enabled =
        config.shred.mode != sol_arb_searcher::shred::config::SignalMode::Yellowstone;
    let mut shred = sol_arb_searcher::shred::runtime::spawn(
        config.shred.clone(),
        reconciler.clone(),
        config.material_event,
        prewarm.clone(),
    );
    let (target_outcome_sender, mut target_outcome_receiver) = mpsc::channel(1024);
    tracing::info!(signal_mode=?config.shred.mode,"signal source selected; Yellowstone remains authoritative");
    let mut stream_freshness = StreamFreshness::default();
    let mut last_health_publish = None::<Instant>;
    let mut last_health_ready = false;
    let mut last_health_reason = "starting";
    let (sender, mut receiver) = mpsc::channel(config.event_channel_capacity);
    let (swap_sender, mut swap_receiver) = mpsc::channel(config.swap_event_channel_capacity);
    let (runtime_cursor_sender, runtime_cursor_receiver) =
        watch::channel(None::<AppliedReplayCursor>);
    let (connection_epoch_sender, connection_epoch_receiver) = watch::channel(0_u64);
    let source: Arc<dyn RealtimeSource> = match config.ingestion_transport {
        IngestionTransport::Yellowstone => Arc::new(
            YellowstoneSource::new(
                config
                    .grpc_url
                    .as_deref()
                    .context("Yellowstone ingestion endpoint is missing")?,
                config
                    .grpc_x_token
                    .as_ref()
                    .map(|token| token.expose().to_owned()),
                config.grpc_connect_timeout,
            )?
            .with_target_outcomes(shred_enabled.then_some(target_outcome_sender))
            .with_runtime_replay(
                runtime_cursor_receiver,
                connection_epoch_sender,
                config.replay_overlap_slots,
                config.max_replay_slots,
                config.runtime_replay_timeout,
            ),
        ),
        IngestionTransport::Wss => Arc::new(WssRealtimeSource::new(
            config
                .wss_url
                .clone()
                .context("WSS ingestion endpoint is missing")?,
        )),
    };
    tracing::info!(
        transport = source.transport_name(),
        "chain ingestion selected"
    );
    let (slot_sender, mut slot_receiver) = watch::channel(0_u64);
    // Yellowstone keeps one stable discriminator-filtered wire subscription.
    // Wire filters remain stable. Static directory accounts always pass the
    // local filter; execution support begins empty for both replay and snapshot
    // startup and is admitted only for bounded warm routes.
    // Static Pump/Meteora directory accounts are always forwarded. Dynamic
    // support accounts begin empty and are added only for warm routes.
    let initial_subscription_plan = SubscriptionPlan::targeted(0, Vec::new());
    let (subscription_sender, subscription_receiver) = watch::channel(initial_subscription_plan);
    let ingestion_sender = sender.clone();
    let (source_ready_sender, mut source_ready_receiver) = watch::channel(false);
    let (startup_mode_sender, startup_mode_receiver) = watch::channel(StartupMode::Pending);
    tokio::spawn(async move {
        if let Err(error) = source
            .run(
                ingestion_sender,
                swap_sender,
                slot_sender,
                source_ready_sender,
                subscription_receiver,
                startup_mode_sender,
                resume_request,
            )
            .await
        {
            tracing::error!(error = %error, "chain ingestion stopped");
        }
    });
    wait_for_source_ready(&mut source_ready_receiver).await?;
    let startup_mode = *startup_mode_receiver.borrow();

    let metrics_started_at = Instant::now();
    let mut registry = PoolRegistry::new_with_selection_mode(
        config.coverage_policy(),
        config.min_pump_swap_quote_lamports,
        metrics_started_at,
        config.opportunity_selection,
        config.selection_mode,
    );
    let mut ranked = (config.selection_mode == SelectionMode::HistoricalSpam).then(|| {
        RankedCandidateSet::new(
            config.profile_id,
            config.candidate_ttl_slots,
            config.max_total_fee_bps,
            config.excluded_target_mints.clone(),
            config.opportunity_selection,
        )
    });
    let mut material_runtime =
        MaterialRuntime::new(trigger_sender, epoch, config.trigger_feed_capacity)
            .with_monitor(monitor);
    material_runtime.prewarm.clone_from(&prewarm);
    material_runtime.prediction_diagnostics = shred.stats.diagnostics.clone();
    let (recovery_sender, mut recovery_receiver) = mpsc::channel(1);
    let (support_refresh_sender, mut support_refresh_receiver) = mpsc::channel(1);
    let (materialization_sender, mut materialization_receiver) =
        mpsc::channel::<MaterializationMessage>(config.warm_set_size.saturating_mul(2));
    let materialization_semaphore = Arc::new(Semaphore::new(config.materializer_concurrency));
    let mut materialization_state = MaterializationState::default();
    let mut materialization_diagnostics = MaterializationRunDiagnostics::default();
    let mut recovery_generation = 0_u64;
    let mut source_connection_id = 0_u64;
    let mut consumer_progress = ConsumerProgress::default();
    let mut pending_sync_slot = None::<u64>;
    let mut recovery_started_at = Instant::now();
    let mut runtime_replay_active = false;
    let mut replay_active = matches!(startup_mode, StartupMode::Replay { .. });
    let mut accept_swap_metrics = !replay_active;
    let mut replay_checkpoint_support = loaded_checkpoint.as_ref().map(|_| Vec::new());
    let mut recovery_active = !replay_active;
    let mut support_refresh_active = false;
    let mut recovery_needed = false;
    let mut recovery_buffer = RecoveryBuffer::new(config.event_channel_capacity);
    if replay_active {
        let checkpoint = loaded_checkpoint
            .as_ref()
            .context("replay mode requires a validated checkpoint")?;
        apply_checkpoint(&mut registry, checkpoint);
        if let Some(warm) = &prewarm {
            warm.capture_directory(&registry);
        }
        registry.set_health(RegistryHealth::Recovering);
        tracing::info!(
            checkpoint_slot = checkpoint.slot,
            "checkpoint restored; bounded replay recovery started"
        );
    } else {
        registry.set_health(RegistryHealth::Recovering);
        spawn_recovery(
            reconciler.clone(),
            recovery_sender.clone(),
            recovery_generation,
        );
    }
    let mut ingestion_diagnostics = IngestionDiagnostics::default();
    let mut diagnostics_tick = tokio::time::interval(DIAGNOSTICS_INTERVAL);
    diagnostics_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut evaluation_tick = tokio::time::interval(config.evaluation_interval);
    evaluation_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut expiration_tick = tokio::time::interval(Duration::from_secs(1));
    expiration_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut metrics_were_warm = false;
    let mut dirty_candidates = DirtyCandidates::default();
    loop {
        let mut emit_diagnostics = false;
        let mut evaluation_due = false;
        tokio::select! {
            Some(mut intent) = shred.intents.recv(), if shred_enabled => {
                let diagnostic=&shred.stats.diagnostics;
                diagnostic.since(&intent.signature,intent.slot,"intent-enqueue-attempt","intent-queue-wait");
                let rejection = if registry.health()!=RegistryHealth::Synced {Some("gate-not-synced")}
                    else if !*source_ready_receiver.borrow() {Some("gate-source-not-ready")}
                    else if *connection_epoch_receiver.borrow()!=source_connection_id {Some("gate-epoch")}
                    else if !stream_freshness.evaluate(config.source_freshness,true,*head_receiver.borrow(),Instant::now()).0.ready {Some("gate-source-stale")}
                    else if registry.universe().target_for_pool(intent.intent.pool()).is_none_or(|mint| registry.universe().entry(mint).is_none_or(|e| e.meteora_pairs.is_empty())) {Some("gate-outside-intersection")}
                    else {None};
                if let Some(reason)=rejection {diagnostic.point(&intent.signature,intent.slot,reason);}
                else {
                    diagnostic.point(&intent.signature,intent.slot,"gate-admitted");
                    intent.source_epoch=source_connection_id;
                    shred.try_predict(intent);
                }
            }
            Some((signal_epoch, signal)) = shred.signals.recv(), if shred_enabled => {
                shred.stats.diagnostics.since(&signal.trigger_signature,signal.trigger_slot,"signal-enqueue-attempt","signal-queue-wait");
                let healthy = registry.health() == RegistryHealth::Synced && *source_ready_receiver.borrow()
                    && *connection_epoch_receiver.borrow() == source_connection_id
                    && stream_freshness.evaluate(config.source_freshness, true, *head_receiver.borrow(), Instant::now()).0.ready;
                if !healthy {shred.stats.diagnostics.point(&signal.trigger_signature,signal.trigger_slot,"signal-source-gated");}
                else if signal_epoch!=source_connection_id {shred.stats.diagnostics.point(&signal.trigger_signature,signal.trigger_slot,"signal-epoch-gated");}
                else if signal.observed_at.elapsed()>config.shred.max_age {shred.stats.diagnostics.point(&signal.trigger_signature,signal.trigger_slot,"signal-expired");}
                let historical_valid=match signal.evidence {
                    arb_contracts::TriggerEvidence::Predicted{state_version,..}=>prewarm.as_ref().is_some_and(|w| w.prediction_valid(state_version,signal.trigger_slot,signal.observed_at,config.shred.state_max_age,config.shred.state_max_lag_slots)),
                    arb_contracts::TriggerEvidence::Executed=>false,
                };
                if !historical_valid {shred.stats.diagnostics.point(&signal.trigger_signature,signal.trigger_slot,"signal-history-invalid");}
                if healthy && historical_valid && signal_epoch == source_connection_id && signal.observed_at.elapsed() <= config.shred.max_age {
                    // Correlate every positive known nominal value, including non-triggering
                    // decisions. Observation is independent of amount admission in both modes.
                    if signal.trigger_trade_quote_lamports>0 {
                        material_runtime.record_prediction(signal.clone());
                        let _ = material_runtime.monitor.try_emit(material_event_monitor_payload(&signal, MonitorStage::ShredPredicted));
                    }
                    if signal.reason.is_large_trade() && !sol_arb_searcher::shred::config::amount_admitted(signal.trigger_trade_quote_lamports,config.shred.minimum_trade_quote_lamports) {
                        shred.stats.diagnostics.point(&signal.trigger_signature,signal.trigger_slot,"amount-below-threshold");
                        if config.shred.mode.publishes_predictions() { material_runtime.record_amount_rejection(&signal); }
                        continue;
                    }
                    shred.stats.diagnostics.point(&signal.trigger_signature,signal.trigger_slot,"prediction-observed");
                    if config.shred.mode.publishes_predictions() {
                        let evaluation = registry.evaluate_material_route_for_event(signal.target_mint,signal.trigger_venue,signal.trigger_pool);
                        if let Some(selection) = evaluation.selection {
                            if prewarm.as_ref().is_none_or(|warm|warm.event_allowed(selection.scope,signal.trigger_pool,signal.trigger_slot,signal.observed_at)) {
                                material_runtime.enqueue(selection, signal);
                                evaluation_due=true; // Entry lead must not wait for the periodic scan tick.
                            } else { prediction_stage(&shred.stats.diagnostics, &signal, "prediction-pool-not-mature"); }
                        } else { prediction_stage(&shred.stats.diagnostics, &signal, "prediction-route-unavailable"); }
                    } else { prediction_stage(&shred.stats.diagnostics, &signal, "prediction-shadow-only"); }
                }
            }
            Some(outcome) = target_outcome_receiver.recv(), if shred_enabled => {
                if outcome.connection_id == source_connection_id && outcome.failed {
                    material_runtime.target_failed(&outcome.signature);
                }
            }
            swap = swap_receiver.recv() => {
                let Some(swap) = swap else {
                    break;
                };
                let is_pump = matches!(&swap, SwapObservation::Pump { .. });
                if is_pump {
                    ingestion_diagnostics.pump_swaps_received =
                        ingestion_diagnostics.pump_swaps_received.saturating_add(1);
                    if let SwapObservation::Pump {
                        kind,
                        virtual_quote_reserves,
                        ..
                    } = &swap
                    {
                        match kind {
                            arb_protocol_adapters::pump::PumpSwapKind::Buy => {
                                ingestion_diagnostics.pump_buy_swaps_received = ingestion_diagnostics
                                    .pump_buy_swaps_received
                                    .saturating_add(1);
                            }
                            arb_protocol_adapters::pump::PumpSwapKind::Sell => {
                                ingestion_diagnostics.pump_sell_swaps_received = ingestion_diagnostics
                                    .pump_sell_swaps_received
                                    .saturating_add(1);
                            }
                        }
                        if virtual_quote_reserves.is_some() {
                            ingestion_diagnostics.pump_virtual_reserve_present =
                                ingestion_diagnostics.pump_virtual_reserve_present.saturating_add(1);
                        } else {
                            ingestion_diagnostics.pump_virtual_reserve_missing =
                                ingestion_diagnostics.pump_virtual_reserve_missing.saturating_add(1);
                        }
                    }
                } else {
                    ingestion_diagnostics.meteora_swaps_received =
                        ingestion_diagnostics.meteora_swaps_received.saturating_add(1);
                }
                if accept_swap_metrics && registry.health() == RegistryHealth::Synced
                    && *source_ready_receiver.borrow()
                    && stream_freshness.evaluate(config.source_freshness, true, *head_receiver.borrow(), Instant::now()).0.ready
                    && (config.ingestion_transport != IngestionTransport::Yellowstone
                        || *connection_epoch_receiver.borrow() == source_connection_id)
                {
                    let live_head_slot = head_receiver.borrow().map_or(0, |head| head.health.observed_slot)
                        .max(*slot_receiver.borrow());
                    registry.observe_slot(live_head_slot);
                    registry.observe_slot(swap.slot());
                    let material_observation = swap.clone();
                    let executed_signature = match &swap { SwapObservation::Pump { id, .. } | SwapObservation::Meteora { id, .. } => &id.signature };
                    let amount_rejected = config.shred.mode.publishes_predictions() && material_runtime.amount_rejected(executed_signature,swap.pool(),swap.slot());
                    let predicted_already_published = shred_enabled && material_runtime.record_executed(executed_signature, swap.pool(), swap.ingress_observed_at());
                    if shred_enabled { shred.invalidate_if_tracked(swap.pool()); }
                    let meteora_target_is_x = registry.meteora_target_is_x(swap.pool());
                    let meteora_material_context = meteora_target_is_x
                        .zip(registry.meteora_bin_step(swap.pool()))
                        .map(|(target_is_x, bin_step)| MeteoraMaterialContext {
                            target_is_x,
                            bin_step,
                        });
                    match registry.observe_swap(swap) {
                        SwapObservationResult::Mapped(target) => {
                            if is_pump {
                                ingestion_diagnostics.pump_swaps_mapped = ingestion_diagnostics
                                    .pump_swaps_mapped
                                    .saturating_add(1);
                            } else {
                                ingestion_diagnostics.meteora_swaps_mapped = ingestion_diagnostics
                                    .meteora_swaps_mapped
                                    .saturating_add(1);
                            }
                            dirty_candidates.merge(DirtyImpact::Target(target));
                            if let Some(warm) = &prewarm {
                                let venue = if is_pump { TriggerVenue::Pump } else { TriggerVenue::Meteora };
                                if let Some(selection) = registry.evaluate_material_route_for_event(target,venue,material_observation.pool()).selection {
                                    if let Some(request) = registry.materialization_request(selection.scope) { warm.hint(request,false); }
                                }
                            }
                            if config.selection_mode == SelectionMode::MaterialEvent
                                && material_event_is_fresh_at_ingest(
                                    live_head_slot,
                                    material_observation.slot(),
                                    config.material_event_max_ingest_lag_slots,
                                )
                            {
                                let evaluation = material_runtime.detector.evaluate(
                                    target,
                                    &material_observation,
                                    meteora_material_context,
                                    unix_ms()?,
                                    config.material_event,
                                );
                                let signature = match &material_observation { SwapObservation::Pump {id,..}|SwapObservation::Meteora{id,..}=>&id.signature };
                                if shred_enabled { material_runtime.compare_executed(signature,material_observation.pool(),material_observation.slot(),evaluation.price_move_bps,evaluation.quote_lamports); }
                                if shred_enabled { shred.stats.parity.execution(signature,material_observation.slot(),material_observation.pool(),evaluation.price_move_bps,material_observation.ingress_observed_at()); }
                                if is_pump {
                                    if let Some(movement_bps) = evaluation.price_move_bps {
                                        material_runtime.diagnostics.pump_movement_computed =
                                            material_runtime
                                                .diagnostics
                                                .pump_movement_computed
                                                .saturating_add(1);
                                        material_runtime.diagnostics.pump_max_movement_bps =
                                            material_runtime
                                                .diagnostics
                                                .pump_max_movement_bps
                                                .max(movement_bps);
                                    } else {
                                        material_runtime.diagnostics.pump_movement_unavailable =
                                            material_runtime
                                                .diagnostics
                                                .pump_movement_unavailable
                                                .saturating_add(1);
                                    }
                                }
                                if evaluation.amount_pass {
                                    material_runtime.diagnostics.amount_pass = material_runtime
                                        .diagnostics
                                        .amount_pass
                                        .saturating_add(1);
                                }
                                if evaluation.price_move_pass {
                                    material_runtime.diagnostics.price_move_pass = material_runtime
                                        .diagnostics
                                        .price_move_pass
                                        .saturating_add(1);
                                }
                                if let Some(signal) = evaluation.signal.filter(|_|!predicted_already_published && !amount_rejected) {
                                    if shred_enabled { shred.stats.diagnostics.material(&signal.trigger_signature,signal.trigger_slot,signal.observed_at); }
                                    material_runtime.diagnostics.detected = material_runtime
                                        .diagnostics
                                        .detected
                                        .saturating_add(1);
                                    let detected = material_event_monitor_payload(
                                        &signal,
                                        MonitorStage::MaterialEventDetected,
                                    );
                                    let _ = material_runtime.monitor.try_emit(detected);
                                    let route_evaluation =
                                        registry.evaluate_material_route_for_event(
                                        target,
                                        signal.trigger_venue,
                                        signal.trigger_pool,
                                    );
                                    emit_material_route_rejections(
                                        &material_runtime.monitor,
                                        &signal,
                                        &route_evaluation,
                                    );
                                    if let Some(selection) = route_evaluation.selection {
                                        if prewarm.as_ref().is_none_or(|warm|warm.event_allowed(selection.scope,signal.trigger_pool,signal.trigger_slot,signal.observed_at)) {
                                            material_runtime.enqueue(selection, signal);
                                        }
                                    } else {
                                        material_runtime.diagnostics.cross_venue_rejected =
                                            material_runtime
                                                .diagnostics
                                                .cross_venue_rejected
                                                .saturating_add(1);
                                    }
                                }
                            } else if config.selection_mode == SelectionMode::MaterialEvent {
                                material_runtime.diagnostics.stale_at_ingest = material_runtime
                                    .diagnostics
                                    .stale_at_ingest
                                    .saturating_add(1);
                            }
                        }
                        SwapObservationResult::Unmapped => {
                            if is_pump {
                                ingestion_diagnostics.pump_swaps_unmapped = ingestion_diagnostics
                                    .pump_swaps_unmapped
                                    .saturating_add(1);
                            } else {
                                ingestion_diagnostics.meteora_swaps_unmapped =
                                    ingestion_diagnostics
                                        .meteora_swaps_unmapped
                                        .saturating_add(1);
                            }
                        }
                        SwapObservationResult::Rejected => {
                            if is_pump {
                                ingestion_diagnostics.pump_swaps_rejected = ingestion_diagnostics
                                    .pump_swaps_rejected
                                    .saturating_add(1);
                            } else {
                                ingestion_diagnostics.meteora_swaps_rejected =
                                    ingestion_diagnostics
                                        .meteora_swaps_rejected
                                        .saturating_add(1);
                            }
                        }
                    }
                } else if is_pump {
                    ingestion_diagnostics.pump_swaps_ignored_while_disabled =
                        ingestion_diagnostics
                            .pump_swaps_ignored_while_disabled
                            .saturating_add(1);
                } else {
                    ingestion_diagnostics.meteora_swaps_ignored_while_disabled =
                        ingestion_diagnostics
                            .meteora_swaps_ignored_while_disabled
                            .saturating_add(1);
                }
            }
            _ = expiration_tick.tick() => {
                let now = Instant::now();
                for target in registry.expire_rolling_metrics(now) {
                    dirty_candidates.merge(DirtyImpact::Target(target));
                }
                let metrics_are_warm = registry.rolling_metrics_are_warm(now);
                if metrics_are_warm != metrics_were_warm {
                    metrics_were_warm = metrics_are_warm;
                    dirty_candidates.merge(DirtyImpact::All);
                }
                // Candidate freshness advances only when the warm route is
                // re-materialized or receives relevant account updates.
            }
            _ = evaluation_tick.tick() => {
                evaluation_due = true;
            }
            _ = diagnostics_tick.tick() => {
                emit_diagnostics = true;
                dirty_candidates.merge(DirtyImpact::All);
            }
            changed = head_receiver.changed() => {
                if changed.is_err() { anyhow::bail!("source head probe stopped"); }
            }
            changed = slot_receiver.changed() => {
                if changed.is_err() {
                    break;
                }
                registry.observe_slot(*slot_receiver.borrow_and_update());
            }
            changed = source_ready_receiver.changed() => {
                if changed.is_err() {
                    break;
                }
                let source_ready = *source_ready_receiver.borrow_and_update();
                if !source_ready {
                    publisher.refresh_health(arb_contracts::SourceHealth::default());
                    stream_freshness.reset();
                    accept_swap_metrics = false;
                    registry.reset_rolling_metrics(Instant::now());
                    ingestion_diagnostics.reset_swap_funnel();
                    metrics_were_warm = false;
                    publisher.clear();
                    material_runtime.clear_market_state();
                } else if !replay_active {
                    registry.reset_rolling_metrics(Instant::now());
                    ingestion_diagnostics.reset_swap_funnel();
                    metrics_were_warm = false;
                    accept_swap_metrics = registry.health() == RegistryHealth::Synced;
                    material_runtime.clear_market_state();
                }
                if source_ready
                    && recovery_needed
                    && !recovery_active
                    && config.ingestion_transport != IngestionTransport::Yellowstone
                {
                    spawn_recovery(
                        reconciler.clone(),
                        recovery_sender.clone(),
                        recovery_generation,
                    );
                    recovery_active = true;
                    recovery_needed = false;
                }
            }
            materialization = materialization_receiver.recv() => {
                let Some((scope, generation, latency_ms, checked_trigger, origin, result)) = materialization else {
                    break;
                };
                materialization_state.in_flight.remove(&scope);
                if !materialization_state.desired.contains(&scope)
                    || materialization_state.generations.get(&scope).copied() != Some(generation)
                {
                    continue;
                }
                if let PreparationOrigin::Prewarm(Some(proof)) = origin {
                    if prewarm.as_ref().is_none_or(|warm|!warm.accepts_local_proof(proof)) {
                        if let Some(id)=checked_trigger {
                            material_runtime.reject_local_event(id,"prewarm-proof-invalidated");
                            if materialization_state.checked_triggers.get(&scope)==Some(&id) {
                                materialization_state.checked_triggers.remove(&scope);
                            }
                        }
                        continue;
                    }
                }
                materialization_diagnostics.observe_latency(latency_ms);
                match result {
                    Ok(outcome) => {
                        if let Some(epoch) = outcome.local_epoch {
                            if prewarm.as_ref().is_none_or(|warm|!warm.valid_epoch(epoch)) { continue; }
                            materialization_state.local_epochs.insert(scope,epoch);
                        } else { materialization_state.local_epochs.remove(&scope); }
                        materialization_diagnostics.successes =
                            materialization_diagnostics.successes.saturating_add(1);
                        if outcome.diagnostics.empty_reserve_pairs > 0 {
                            materialization_diagnostics.empty_reserve_filter_events =
                                materialization_diagnostics
                                    .empty_reserve_filter_events
                                    .saturating_add(1);
                            materialization_diagnostics.empty_reserve_pools_filtered =
                                materialization_diagnostics
                                    .empty_reserve_pools_filtered
                                    .saturating_add(
                                        u64::try_from(outcome.diagnostics.empty_reserve_pairs)
                                            .unwrap_or(u64::MAX),
                                    );
                        }
                        let now = Instant::now();
                        let cached_route = outcome.route.clone();
                        if registry.apply_materialized_route(outcome.route) {
                            if let Some(trigger_id) = checked_trigger {
                                materialization_state.checked_triggers.insert(scope, trigger_id);
                            }
                            materialization_state.materialized_at.insert(scope, now);
                            materialization_state.retry_after.remove(&scope);
                            materialization_state.cache.insert(scope, CachedRoute {
                                route: cached_route,
                                cached_at: now,
                            });
                            let support_accounts = registry.support_account_addresses();
                            subscription_sender.send_replace(SubscriptionPlan::targeted(
                                recovery_generation,
                                support_accounts,
                            ));
                            dirty_candidates.merge(DirtyImpact::Target(scope.target_mint()));
                            tracing::info!(
                                empty_reserve_pools_filtered = outcome.diagnostics.empty_reserve_pairs,
                                empty_quote_window_pools_filtered = outcome.diagnostics.empty_quote_window_pairs,
                                incompatible_pools = outcome.diagnostics.incompatible_pairs,
                                read_origin = if outcome.local_epoch.is_some() {"prewarm"} else {"rpc"},
                                checked_trigger = ?checked_trigger.map(|id|bs58::encode(id.0).into_string()),
                                context_slot = registry.candidate_for_scope(scope).map(|c|c.source_slot),
                                latency_ms,
                                "warm route materialized"
                            );
                        }
                    }
                    Err(class) => {
                        materialization_diagnostics.failures =
                            materialization_diagnostics.failures.saturating_add(1);
                        let class_count = materialization_diagnostics
                            .failures_by_class
                            .entry(class)
                            .or_default();
                        *class_count = class_count.saturating_add(1);
                        if let Some(trigger_id) = checked_trigger.filter(|_| matches!(origin, PreparationOrigin::Prewarm(_))) {
                            let reason = local_event_rejection_reason(class);
                            material_runtime.reject_local_event(trigger_id,&reason);
                            if materialization_state.checked_triggers.get(&scope)==Some(&trigger_id) {
                                materialization_state.checked_triggers.remove(&scope);
                            }
                            materialization_state.cache.remove(&scope);
                            materialization_state.retry_after.remove(&scope);
                            if !material_runtime.context_leases.values().any(|lease|lease.scope==scope) {
                                registry.evict_materialized_target(scope.target_mint());
                            }
                        } else if let Some(trigger_id) = checked_trigger.filter(|_| class == MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow) {
                            // Reject only the event that requested this check. A
                            // newer event queued while RPC was in flight survives.
                            material_runtime.reject_empty_window_event(trigger_id);
                            materialization_state.checked_triggers.remove(&scope);
                            materialization_state.cache.remove(&scope);
                            materialization_state.retry_after.remove(&scope);
                            // Admission failure does not add a new pause/end rule
                            // to an already activated context lease/Burst.
                            if !material_runtime.context_leases.values().any(|lease| lease.scope == scope) {
                                registry.evict_materialized_target(scope.target_mint());
                            }
                        } else {
                            registry.evict_materialized_target(scope.target_mint());
                            materialization_state.retry_after.insert(
                                scope,
                                Instant::now() + Duration::from_secs(1),
                            );
                        }
                        dirty_candidates.merge(DirtyImpact::Target(scope.target_mint()));
                        if *class_count == 1 {
                            tracing::warn!(
                                failure_class = ?class,
                                "warm route materialization failed closed"
                            );
                        }
                    }
                }
            }
            recovery = recovery_receiver.recv(), if recovery_active => {
                let Some((generation, snapshot)) = recovery else {
                    break;
                };
                recovery_active = false;
                if generation == recovery_generation {
                    if !*source_ready_receiver.borrow()
                        || (config.ingestion_transport == IngestionTransport::Yellowstone
                            && *connection_epoch_receiver.borrow() != source_connection_id) {
                        recovery_needed = true;
                        continue;
                    }
                    let recovery_diagnostics = snapshot.diagnostics;
                    let snapshot_sync_slot = snapshot.context_slot;
                    let snapshot_support_accounts = Vec::new();
                    apply_reconciliation(&mut registry, &snapshot, unix_ms()?);
                    if let Some(warm)=&prewarm {warm.capture_directory(&registry);}
                    if !checkpoint
                        .replace(CheckpointData::from_reconciliation(snapshot))
                        .await
                    {
                        tracing::warn!("checkpoint writer stopped accepting replacement state");
                    }
                    let buffered_updates = recovery_buffer.len();
                    let (accounts, token_programs) = recovery_buffer.take();
                    let event_time = unix_ms()?;
                    for account in accounts {
                        let impact = apply_account_update(
                            &account,
                            event_time,
                            &mut registry,
                            &mut ingestion_diagnostics,
                            &reconciler,
                            &sender,
                        );
                        if impact.checkpoint_eligible && !checkpoint.account(account).await {
                            tracing::warn!("checkpoint writer stopped accepting account state");
                        }
                    }
                    for (mint, program) in token_programs {
                        registry.set_token_program(mint, program);
                    }
                    accept_swap_metrics = false;
                    let current_support_accounts = registry.support_account_addresses();
                    if config.ingestion_transport == IngestionTransport::Yellowstone
                        && current_support_accounts != snapshot_support_accounts
                    {
                        recovery_generation = recovery_generation.saturating_add(1);
                        let _ = checkpoint.recovering().await;
                        let added_support_accounts = added_support_accounts(
                            &snapshot_support_accounts,
                            &current_support_accounts,
                        );
                        subscription_sender.send_replace(SubscriptionPlan::targeted(
                            recovery_generation,
                            current_support_accounts.clone(),
                        ));
                        registry.set_health(RegistryHealth::Recovering);
                        publisher.clear();
                        recovery_buffer.clear();
                        spawn_support_refresh(
                            reconciler.clone(),
                            support_refresh_sender.clone(),
                            recovery_generation,
                            current_support_accounts,
                            added_support_accounts,
                            registry.latest_slot(),
                            slot_receiver.clone(),
                        );
                        support_refresh_active = true;
                        continue;
                    }
                    registry.set_health(RegistryHealth::Recovering);
                    pending_sync_slot = Some(snapshot_sync_slot);
                    recovery_needed = false;
                    dirty_candidates.merge(DirtyImpact::All);
                    subscription_sender.send_replace(SubscriptionPlan::targeted(
                        recovery_generation,
                        current_support_accounts.clone(),
                    ));
                    tracing::info!(
                        context_slot = registry.latest_slot(),
                        pump_pools = recovery_diagnostics.pump_pools,
                        unsupported_pump_pools = recovery_diagnostics.unsupported_pump_pools,
                        meteora_pairs = recovery_diagnostics.meteora_pairs,
                        matched_mints = recovery_diagnostics.matched_mints,
                        matched_pairs = recovery_diagnostics.matched_pairs,
                        support_accounts_requested = recovery_diagnostics.support_accounts,
                        buffered_updates,
                        "searcher snapshot applied; waiting for consumer catch-up"
                    );
                } else {
                    recovery_needed = true;
                    if *source_ready_receiver.borrow() {
                        spawn_recovery(
                            reconciler.clone(),
                            recovery_sender.clone(),
                            recovery_generation,
                        );
                        recovery_active = true;
                        recovery_needed = false;
                    }
                    continue;
                }
            }
            support_refresh = support_refresh_receiver.recv() => {
                let Some((generation, snapshot)) = support_refresh else {
                    break;
                };
                if generation != recovery_generation || !support_refresh_active {
                    continue;
                }
                support_refresh_active = false;
                if !*source_ready_receiver.borrow()
                    || (config.ingestion_transport == IngestionTransport::Yellowstone
                        && *connection_epoch_receiver.borrow() != source_connection_id) {
                    subscription_sender.send_replace(SubscriptionPlan::targeted(
                        recovery_generation,
                        Vec::new(),
                    ));
                    recovery_needed = true;
                    continue;
                }
                let SupportReconciliationSnapshot {
                    accounts,
                    support_accounts: snapshot_support_accounts,
                    context_slot,
                } = snapshot;
                let fetched_accounts = accounts.len();
                registry.observe_slot(context_slot);
                let event_time = unix_ms()?;
                for account in accounts {
                    let impact = apply_account_update(
                        &account,
                        event_time,
                        &mut registry,
                        &mut ingestion_diagnostics,
                        &reconciler,
                        &sender,
                    );
                    if impact.checkpoint_eligible && !checkpoint.account(account).await {
                        tracing::warn!("checkpoint writer stopped accepting support state");
                    }
                }
                let buffered_updates = recovery_buffer.len();
                let (accounts, token_programs) = recovery_buffer.take();
                for account in accounts {
                    let impact = apply_account_update(
                        &account,
                        event_time,
                        &mut registry,
                        &mut ingestion_diagnostics,
                        &reconciler,
                        &sender,
                    );
                    if impact.checkpoint_eligible && !checkpoint.account(account).await {
                        tracing::warn!("checkpoint writer stopped accepting buffered state");
                    }
                }
                for (mint, program) in token_programs {
                    registry.set_token_program(mint, program);
                }
                let current_support_accounts = registry.support_account_addresses();
                registry.retain_support_accounts(&current_support_accounts);
                if current_support_accounts != snapshot_support_accounts {
                    recovery_generation = recovery_generation.saturating_add(1);
                    let _ = checkpoint.recovering().await;
                    let added_support_accounts = added_support_accounts(
                        &snapshot_support_accounts,
                        &current_support_accounts,
                    );
                    subscription_sender.send_replace(SubscriptionPlan::targeted(
                        recovery_generation,
                        current_support_accounts.clone(),
                    ));
                    registry.set_health(RegistryHealth::Recovering);
                    publisher.clear();
                    spawn_support_refresh(
                        reconciler.clone(),
                        support_refresh_sender.clone(),
                        recovery_generation,
                        current_support_accounts,
                        added_support_accounts,
                        registry.latest_slot(),
                        slot_receiver.clone(),
                    );
                    support_refresh_active = true;
                    continue;
                }
                registry.set_health(RegistryHealth::Recovering);
                pending_sync_slot = Some(context_slot);
                accept_swap_metrics = false;
                dirty_candidates.merge(DirtyImpact::All);
                subscription_sender.send_replace(SubscriptionPlan::targeted(
                    recovery_generation,
                    current_support_accounts.clone(),
                ));
                tracing::info!(
                    context_slot = registry.latest_slot(),
                    support_accounts_requested = snapshot_support_accounts.len(),
                    fetched_accounts,
                    buffered_updates,
                    "searcher support-account refresh completed"
                );
            }
            event = receiver.recv() => {
                let Some(event) = event else {
                    break;
                };
                // These markers use the same FIFO as accounts. Watch-based
                // readiness or the live slot clock must never overtake them.
                match event {
                    ChainEvent::ConnectionStarted { connection_id, mode } => {
                        let is_initial = source_connection_id == 0;
                        if shred_enabled && !is_initial {if let Some(warm)=&prewarm {warm.invalidate_authority();}}
                        source_connection_id = connection_id;
                        consumer_progress.begin_connection(connection_id);
                        stream_freshness.reset();
                        publisher.refresh_health(arb_contracts::SourceHealth::default());
                        if is_initial { continue; }
                        pending_sync_slot = None;
                        while swap_receiver.try_recv().is_ok() {}
                        accept_swap_metrics = false;
                        publisher.clear();
                        material_runtime.clear_market_state();
                        match mode {
                            StartupMode::Replay { .. } => {
                                replay_active = true;
                                runtime_replay_active = true;
                                recovery_active = false;
                                recovery_needed = false;
                                support_refresh_active = false;
                                recovery_buffer.clear();
                                registry.retain_materialized_scopes(&BTreeSet::new());
                                replay_checkpoint_support = Some(Vec::new());
                                registry.set_health(RegistryHealth::Recovering);
                                tracing::info!(connection_id, "runtime account replay started");
                            }
                            StartupMode::Snapshot | StartupMode::Pending => {
                                replay_active = false;
                                runtime_replay_active = false;
                                if !recovery_active {
                                    spawn_recovery(reconciler.clone(), recovery_sender.clone(), recovery_generation);
                                    recovery_active = true;
                                    recovery_needed = false;
                                }
                                tracing::info!(connection_id, "runtime snapshot fallback started");
                            }
                        }
                        continue;
                    }
                    ChainEvent::AppliedSlotFence { connection_id, completed_slot } => {
                        consumer_progress.observe(connection_id, completed_slot);
                        if connection_id == source_connection_id
                            && *connection_epoch_receiver.borrow() == connection_id
                        {
                            stream_freshness.observe(completed_slot, Instant::now());
                        }
                        if connection_id == source_connection_id
                            && *connection_epoch_receiver.borrow() == connection_id
                            && registry.health() == RegistryHealth::Synced
                            && *source_ready_receiver.borrow()
                            && reconciler.has_directory_baseline(completed_slot)
                        {
                            runtime_cursor_sender.send_if_modified(|cursor| {
                                if cursor.is_some_and(|old| old.connection_id == connection_id && old.completed_slot >= completed_slot) {
                                    return false;
                                }
                                *cursor = Some(AppliedReplayCursor { connection_id, completed_slot });
                                true
                            });
                        }
                    }
                    ChainEvent::GapDetected(failure) => {
                        if let Some(warm)=&prewarm {warm.invalidate_authority();}
                        ingestion_diagnostics.gaps = ingestion_diagnostics.gaps.saturating_add(1);
                        pending_sync_slot = None;
                        recovery_started_at = Instant::now();
                        replay_active = false;
                        runtime_replay_active = false;
                        if failure != sol_arb_searcher::ingestion::ContinuityFailure::StreamDisconnected {
                            runtime_cursor_sender.send_replace(None);
                        }
                        accept_swap_metrics = false;
                        registry.reset_rolling_metrics(Instant::now());
                        metrics_were_warm = false;
                        replay_checkpoint_support = None;
                        recovery_generation = recovery_generation.saturating_add(1);
                        let _ = checkpoint.recovering().await;
                        subscription_sender.send_replace(SubscriptionPlan::targeted(recovery_generation, Vec::new()));
                        publisher.clear();
                        material_runtime.clear_market_state();
                        materialization_state.invalidate_removed(&BTreeSet::new());
                        materialization_state.cache.clear();
                        while swap_receiver.try_recv().is_ok() {}
                        support_refresh_active = false;
                        registry.set_health(RegistryHealth::Recovering);
                        recovery_buffer.clear();
                        recovery_needed = true;
                        if config.ingestion_transport != IngestionTransport::Yellowstone
                            && !recovery_active && *source_ready_receiver.borrow() {
                            spawn_recovery(reconciler.clone(), recovery_sender.clone(), recovery_generation);
                            recovery_active = true;
                            recovery_needed = false;
                        }
                        continue;
                    }
                    _ => {}
                }
                let event_time = unix_ms()?;
                if recovery_active || recovery_needed || support_refresh_active {
                    let buffered = match event {
                        ChainEvent::Account(account) => recovery_buffer.insert_account(account),
                        ChainEvent::TokenProgram { mint, program } => {
                            recovery_buffer.insert_token_program(mint, program)
                        }
                        ChainEvent::Activity { slot, signature, program } => {
                            registry.observe_slot(slot);
                            drop((signature, program));
                            true
                        }
                        ChainEvent::ReplayComplete { .. } | ChainEvent::AppliedSlotFence { .. } => true,
                        ChainEvent::ConnectionStarted { .. } => unreachable!("handled FIFO control marker"),
                        ChainEvent::GapDetected(_) => unreachable!("handled FIFO gap marker"),
                        ChainEvent::TokenProgramLookupFailed => {
                            ingestion_diagnostics.token_owner_lookup_failed = ingestion_diagnostics
                                .token_owner_lookup_failed
                                .saturating_add(1);
                            true
                        }
                        ChainEvent::TokenProgramOwnerMissing => {
                            ingestion_diagnostics.token_owner_missing = ingestion_diagnostics
                                .token_owner_missing
                                .saturating_add(1);
                            true
                        }
                    };
                    if !buffered {
                        pending_sync_slot = None;
                        runtime_cursor_sender.send_replace(None);
                        accept_swap_metrics = false;
                        registry.reset_rolling_metrics(Instant::now());
                        metrics_were_warm = false;
                        support_refresh_active = false;
                        recovery_generation = recovery_generation.saturating_add(1);
                        let _ = checkpoint.recovering().await;
                        subscription_sender.send_replace(SubscriptionPlan::targeted(
                            recovery_generation,
                            Vec::new(),
                        ));
                        recovery_needed = true;
                        recovery_buffer.clear();
                        registry.set_health(RegistryHealth::Recovering);
                        publisher.clear();
                        if !recovery_active && *source_ready_receiver.borrow() {
                            spawn_recovery(
                                reconciler.clone(),
                                recovery_sender.clone(),
                                recovery_generation,
                            );
                            recovery_active = true;
                            recovery_needed = false;
                        }
                    }
                    continue;
                }
                match event {
                    ChainEvent::Account(account) => {
                        if shred_enabled { shred.invalidate_if_tracked(account.address); }
                        let impact = apply_account_update(
                            &account,
                            event_time,
                            &mut registry,
                            &mut ingestion_diagnostics,
                            &reconciler,
                            &sender,
                        );
                        dirty_candidates.merge(impact.candidates);
                        if impact.checkpoint_eligible && !checkpoint.account(account).await {
                            tracing::warn!("checkpoint writer stopped accepting account state");
                        }
                        if impact.support_set_may_change {
                            if let DirtyImpact::Target(target) = impact.candidates {
                                registry.evict_materialized_target(target);
                                materialization_state.invalidate_target(target);
                            }
                            subscription_sender.send_replace(SubscriptionPlan::targeted(
                                recovery_generation,
                                registry.support_account_addresses(),
                            ));
                        }
                    }
                    ChainEvent::ReplayComplete { target_slot } => {
                        if !replay_active {
                            continue;
                        }
                        registry.observe_slot(target_slot);
                        if runtime_replay_active {
                            let merged = reconciler.merge_replayed_directory(
                                registry.universe().pump_directory(),
                                registry.universe().meteora_directory(),
                                target_slot,
                            );
                            let Ok(universe) = merged else {
                                runtime_cursor_sender.send_replace(None);
                                replay_active = false;
                                runtime_replay_active = false;
                                accept_swap_metrics = false;
                                replay_checkpoint_support = None;
                                recovery_generation = recovery_generation.saturating_add(1);
                                let _ = checkpoint.recovering().await;
                                spawn_recovery(reconciler.clone(), recovery_sender.clone(), recovery_generation);
                                recovery_active = true;
                                recovery_needed = false;
                                tracing::warn!("runtime directory merge unavailable; snapshot fallback selected");
                                continue;
                            };
                            registry.replace_universe(universe);
                            runtime_replay_active = false;
                            tracing::info!(target_slot, "runtime directory replay applied without snapshot RPC");
                        }
                        let current_support_accounts = registry.support_account_addresses();
                        let previous_support_accounts =
                            replay_checkpoint_support.take().unwrap_or_default();
                        let support_is_complete =
                            previous_support_accounts == current_support_accounts;
                        if !support_is_complete {
                            replay_active = false;
                            recovery_generation = recovery_generation.saturating_add(1);
                            let _ = checkpoint.recovering().await;
                            let added_support_accounts = added_support_accounts(
                                &previous_support_accounts,
                                &current_support_accounts,
                            );
                            subscription_sender.send_replace(SubscriptionPlan::targeted(
                                recovery_generation,
                                current_support_accounts.clone(),
                            ));
                            registry.set_health(RegistryHealth::Recovering);
                            publisher.clear();
                            recovery_buffer.clear();
                            spawn_support_refresh(
                                reconciler.clone(),
                                support_refresh_sender.clone(),
                                recovery_generation,
                                current_support_accounts,
                                added_support_accounts,
                                registry.latest_slot(),
                                slot_receiver.clone(),
                            );
                            support_refresh_active = true;
                            tracing::info!(
                                "replayed dependency set changed; incremental support refresh started"
                            );
                            continue;
                        }
                        replay_active = false;
                        accept_swap_metrics = false;
                        registry.set_health(RegistryHealth::Recovering);
                        pending_sync_slot = Some(target_slot);
                        dirty_candidates.merge(DirtyImpact::All);
                        subscription_sender.send_replace(SubscriptionPlan::targeted(
                            recovery_generation,
                            current_support_accounts.clone(),
                        ));
                        tracing::info!(
                            replay_target_slot = target_slot,
                            context_slot = registry.latest_slot(),
                            "bounded checkpoint replay completed"
                        );
                    }
                    ChainEvent::GapDetected(_) => unreachable!("handled FIFO gap marker"),
                    ChainEvent::TokenProgram { mint, program } => {
                        ingestion_diagnostics.token_programs =
                            ingestion_diagnostics.token_programs.saturating_add(1);
                        registry.set_token_program(mint, program);
                        dirty_candidates.merge(DirtyImpact::Target(mint));
                    }
                    ChainEvent::TokenProgramLookupFailed => {
                        ingestion_diagnostics.token_owner_lookup_failed = ingestion_diagnostics
                            .token_owner_lookup_failed
                            .saturating_add(1);
                    }
                    ChainEvent::TokenProgramOwnerMissing => {
                        ingestion_diagnostics.token_owner_missing = ingestion_diagnostics
                            .token_owner_missing
                            .saturating_add(1);
                    }
                    ChainEvent::Activity {
                        slot,
                        signature,
                        program,
                    } => {
                        registry.observe_slot(slot);
                        // The dedicated successful-Swap stream owns ranking metrics.
                        // This compatibility event contributes liveness only.
                        drop((signature, program));
                    }
                    ChainEvent::AppliedSlotFence { .. } => {},
                    ChainEvent::ConnectionStarted { .. } => unreachable!("handled FIFO control marker"),
                }
            }
        }
        if let Some(required_slot) = pending_sync_slot {
            let baseline_slot = reconciler.directory_baseline_slot();
            let minimum_slot = baseline_slot.unwrap_or(required_slot).max(required_slot);
            let is_yellowstone = config.ingestion_transport == IngestionTransport::Yellowstone;
            let cursor = consumer_progress.cursor(
                minimum_slot,
                *source_ready_receiver.borrow(),
                *connection_epoch_receiver.borrow(),
            );
            if !recovery_active
                && !recovery_needed
                && !support_refresh_active
                && !replay_active
                && *source_ready_receiver.borrow()
                && (!is_yellowstone || cursor.is_some())
            {
                // Cursor and publication readiness commit together; no account
                // work is skipped or replaced by a watch notification.
                if let Some(cursor) = cursor.filter(|_| baseline_slot.is_some()) {
                    runtime_cursor_sender.send_replace(Some(cursor));
                }
                pending_sync_slot = None;
                registry.set_health(RegistryHealth::Synced);
                restart_rolling_warmup_after_reconciliation(
                    &mut registry,
                    &mut accept_swap_metrics,
                    &mut metrics_were_warm,
                    Instant::now(),
                );
                ingestion_diagnostics.reset_swap_funnel();
                dirty_candidates.merge(DirtyImpact::All);
                if !checkpoint
                    .synced(
                        cursor.map_or(required_slot, |c| c.completed_slot),
                        registry.support_account_addresses(),
                    )
                    .await
                {
                    tracing::warn!("checkpoint writer stopped before consumer-fenced commit");
                }
                tracing::info!(
                    connection_id = source_connection_id,
                    required_slot,
                    consumer_completed_slot = consumer_progress.completed_slot,
                    baseline_slot,
                    recovery_elapsed_ms = u64::try_from(recovery_started_at.elapsed().as_millis())
                        .unwrap_or(u64::MAX),
                    runtime_replay_ready = runtime_cursor_sender
                        .borrow()
                        .is_some_and(|c| c.connection_id == source_connection_id),
                    "searcher consumer catch-up completed; synchronized"
                );
            }
        }
        let consistent = registry.health() == RegistryHealth::Synced
            && *source_ready_receiver.borrow()
            && (config.ingestion_transport != IngestionTransport::Yellowstone
                || *connection_epoch_receiver.borrow() == source_connection_id);
        let (source_health, freshness_reason) = stream_freshness.evaluate(
            config.source_freshness,
            consistent,
            *head_receiver.borrow(),
            Instant::now(),
        );
        if source_health.ready != last_health_ready || freshness_reason != last_health_reason {
            tracing::info!(
                ready = source_health.ready,
                reason = freshness_reason,
                consumer_slot = source_health.observed_slot,
                rpc_head_slot = head_receiver.borrow().map(|head| head.health.observed_slot),
                "searcher source freshness changed"
            );
            if !source_health.ready {
                // Never resurrect a queued event after loss of live evidence.
                // Context caches/leases remain bounded and can be refreshed on recovery.
                material_runtime.pending.clear();
            }
            last_health_reason = freshness_reason;
        }
        if source_health.ready != last_health_ready
            || last_health_publish.is_none_or(|at| at.elapsed() >= HEALTH_INTERVAL)
        {
            publisher.refresh_health(source_health);
            last_health_publish = Some(Instant::now());
        }
        last_health_ready = source_health.ready;
        if preparation_published_at.elapsed() >= HEALTH_INTERVAL {
            preparation_directory.sequence = preparation_directory
                .sequence
                .checked_add(1)
                .context("preparation directory sequence exhausted")?;
            let state = prewarm
                .as_ref()
                .filter(|_| source_health.ready)
                .and_then(PrewarmHandle::account_preparation_hints);
            preparation_directory.authoritative = state.is_some();
            let (ids, mints, hints) = state.unwrap_or_default();
            preparation_directory.retained_scope_ids = ids;
            preparation_directory.retained_target_mints = mints;
            preparation_directory.scopes = hints;
            preparation_sender.send_replace(preparation_directory.clone());
            preparation_published_at = Instant::now();
        }
        if emit_diagnostics {
            if let Some(warm) = &prewarm {
                warm.diagnostics();
            }
            if shred_enabled {
                shred.stats.diagnostics.report();
                shred.stats.report_local();
                let counters = shred.stats.snapshot();
                tracing::info!(?counters, "shred signal lane diagnostics");
                let mut payload = MonitorEventPayload::new(MonitorStage::ShredStatus);
                payload.shred_counters = Some(counters);
                let _ = material_runtime.monitor.try_emit(payload);
            }
            tracing::info!(
                connection_id = source_connection_id,
                consumer_completed_slot = consumer_progress.completed_slot,
                baseline_slot = reconciler.directory_baseline_slot(),
                pending_sync_slot,
                observed_slot = *slot_receiver.borrow(),
                consumer_lag_slots = consumer_progress
                    .completed_slot
                    .map(|slot| (*slot_receiver.borrow()).saturating_sub(slot)),
                runtime_cursor_connection = runtime_cursor_sender.borrow().map(|c| c.connection_id),
                runtime_cursor_slot = runtime_cursor_sender.borrow().map(|c| c.completed_slot),
                "searcher recovery progress"
            );
        }
        if let Some(warm) = &prewarm {
            let pins = material_runtime.pinned_scopes();
            warm.set_pins(&pins);
            for scope in &pins {
                if let Some(request) = registry.materialization_request(*scope) {
                    warm.hint(request, true);
                }
            }
            let invalid: Vec<_> = materialization_state
                .local_epochs
                .iter()
                .filter(|(_, epoch)| !warm.valid_epoch(**epoch))
                .map(|(scope, _)| *scope)
                .collect();
            for scope in invalid {
                materialization_state.invalidate_target(scope.target_mint());
                materialization_state.local_epochs.remove(&scope);
                registry.evict_materialized_target(scope.target_mint());
            }
        }
        if config.selection_mode == SelectionMode::MaterialEvent {
            material_runtime.prune_context_leases(unix_ms()?);
            material_runtime.prune_pending(unix_ms()?, config.material_activation_max_age);
        }
        let material_preparation_due = config.selection_mode == SelectionMode::MaterialEvent
            && (!material_runtime.pending.is_empty()
                || !material_runtime.context_leases.is_empty());
        if evaluation_due
            && (dirty_candidates.is_dirty() || material_preparation_due)
            && source_health.ready
            && registry.health() == RegistryHealth::Synced
            && *source_ready_receiver.borrow()
            && (config.ingestion_transport != IngestionTransport::Yellowstone
                || *connection_epoch_receiver.borrow() == source_connection_id)
            && (config.selection_mode == SelectionMode::MaterialEvent
                || registry.rolling_metrics_are_warm(Instant::now()))
        {
            let pinned_scopes = material_runtime.pinned_scopes();
            let minimum_context_slots = material_runtime.minimum_context_slots();
            let predicted_scopes = material_runtime
                .pending
                .iter()
                .filter(|p| p.signal.evidence.is_predicted())
                .map(|p| p.selection.scope)
                .collect::<BTreeSet<_>>();
            let predicted_versions = material_runtime
                .pending
                .iter()
                .filter_map(|p| match p.signal.evidence {
                    arb_contracts::TriggerEvidence::Predicted { state_version, .. } => {
                        Some((p.selection.scope, (state_version, p.signal.trigger_slot)))
                    }
                    arb_contracts::TriggerEvidence::Executed => None,
                })
                .collect();
            let pending_triggers = material_runtime
                .pending
                .iter()
                .map(|pending| (pending.selection.scope, pending.signal.trigger_id))
                .collect();
            let pending_received = material_runtime
                .pending
                .iter()
                .map(|pending| (pending.selection.scope, pending.signal.observed_at))
                .collect();
            let context_routes = material_runtime
                .context_leases
                .values()
                .map(|lease| (lease.scope, lease.candidate.key))
                .collect();
            reconcile_materializations(
                &mut registry,
                &mut materialization_state,
                &MaterializationReconcileContext {
                    prewarm: prewarm.as_ref(),
                    config: &config,
                    reconciler: &reconciler,
                    sender: &materialization_sender,
                    semaphore: &materialization_semaphore,
                    pinned_scopes: &pinned_scopes,
                    minimum_context_slots: &minimum_context_slots,
                    predicted_scopes: &predicted_scopes,
                    predicted_versions: &predicted_versions,
                    pending_triggers: &pending_triggers,
                    pending_received: &pending_received,
                    context_routes: &context_routes,
                },
            );
        }
        if !source_health.ready {
            publisher.clear();
            continue;
        }
        if config.selection_mode == SelectionMode::MaterialEvent
            && *source_ready_receiver.borrow()
            && (config.ingestion_transport != IngestionTransport::Yellowstone
                || *connection_epoch_receiver.borrow() == source_connection_id)
        {
            let now_unix_ms = unix_ms()?;
            publish_ready_material_triggers(
                &registry,
                &config,
                &mut material_runtime,
                &materialization_state.checked_triggers,
                now_unix_ms,
            );
            publish_material_contexts(
                &registry,
                &config,
                &mut material_runtime,
                &mut publisher,
                now_unix_ms,
            );
            if emit_diagnostics {
                tracing::info!(
                    registry_health = ?registry.health(),
                    latest_slot = registry.latest_slot(),
                    pending_material_events = material_runtime.pending.len(),
                    pending_material_events_expired = material_runtime.diagnostics.expired_pending,
                    material_events_detected = material_runtime.diagnostics.detected,
                    pump_buy_swaps_received = ingestion_diagnostics.pump_buy_swaps_received,
                    pump_sell_swaps_received = ingestion_diagnostics.pump_sell_swaps_received,
                    pump_virtual_reserve_present = ingestion_diagnostics.pump_virtual_reserve_present,
                    pump_virtual_reserve_missing = ingestion_diagnostics.pump_virtual_reserve_missing,
                    pump_movement_computed = material_runtime.diagnostics.pump_movement_computed,
                    pump_movement_unavailable = material_runtime.diagnostics.pump_movement_unavailable,
                    pump_max_movement_bps = material_runtime.diagnostics.pump_max_movement_bps,
                    material_events_stale_at_ingest = material_runtime.diagnostics.stale_at_ingest,
                    material_events_enqueued = material_runtime.diagnostics.enqueued,
                    material_events_coalesced = material_runtime.diagnostics.coalesced,
                    cross_venue_rejected = material_runtime.diagnostics.cross_venue_rejected,
                    triggers_published = material_runtime.diagnostics.published,
                    empty_window_events_rejected = material_runtime.diagnostics.empty_window_events_rejected,
                    local_events_skipped = material_runtime.diagnostics.local_events_skipped,
                    trigger_no_subscriber = material_runtime.diagnostics.no_subscriber,
                    materialization_attempts = materialization_diagnostics.attempts,
                    materialization_successes = materialization_diagnostics.successes,
                    materialization_failures = materialization_diagnostics.failures,
                    materialization_failures_by_class = ?materialization_diagnostics.failures_by_class,
                    materialization_average_latency_ms =
                        materialization_diagnostics.average_latency_ms(),
                    materialization_max_latency_ms = materialization_diagnostics.max_latency_ms,
                    monitor_dropped_events = material_runtime.monitor.dropped_events(),
                    "searcher material-event pipeline ready"
                );
            }
            dirty_candidates.clear();
            continue;
        }
        let ranked = ranked
            .as_mut()
            .expect("historical-spam mode must construct the legacy candidate ranker");
        if !(emit_diagnostics || evaluation_due && dirty_candidates.is_dirty()) {
            continue;
        }
        let now_ms = unix_ms()?;
        let (registry_diagnostics, ranking_diagnostics) =
            if emit_diagnostics || dirty_candidates.all {
                let evaluation = registry.evaluate_candidates();
                let registry_diagnostics = Some(evaluation.diagnostics);
                let ranking_diagnostics = Some(ranked.replace(evaluation.candidates));
                dirty_candidates.clear();
                (registry_diagnostics, ranking_diagnostics)
            } else if dirty_candidates.is_dirty() {
                let targets = dirty_candidates.take_targets();
                let candidates = registry.candidates_for_targets(&targets);
                (None, Some(ranked.replace_targets(&targets, candidates)))
            } else {
                (None, None)
            };
        let fresh_candidates = ranked.fresh_count(registry.latest_slot());
        let candidates = ranked.top(now_ms, registry.latest_slot(), MAX_PUBLISHED_CANDIDATES);
        if emit_diagnostics {
            let registry_diagnostics = registry_diagnostics
                .expect("diagnostics emission always performs a full candidate evaluation");
            let ranking_diagnostics = ranking_diagnostics
                .expect("diagnostics emission always performs a full ranking evaluation");
            let retry_excluded =
                exact_materialization_keys(materialization_state.retry_after.keys());
            let warm_diagnostics = registry
                .evaluate_warm_routes(Instant::now(), &retry_excluded, config.warm_set_size)
                .diagnostics;
            emit_warm_route_funnel(
                warm_diagnostics,
                &ingestion_diagnostics,
                &materialization_state,
                registry.rolling_metrics_are_warm(Instant::now()),
                registry
                    .rolling_warmup_remaining(Instant::now())
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX),
            );
            if candidates.is_empty() {
                tracing::warn!(
                    registry_health = ?registry_diagnostics.health,
                    latest_slot = registry_diagnostics.latest_slot,
                    pump_global_present = registry_diagnostics.pump_global_present,
                    pump_pools = registry_diagnostics.pump_pools,
                    pump_wsol_pools = registry_diagnostics.pump_wsol_pools,
                    meteora_pairs = registry_diagnostics.meteora_pairs,
                    meteora_wsol_pairs = registry_diagnostics.meteora_wsol_pairs,
                    bin_array_pairs = registry_diagnostics.bin_array_pairs,
                    bin_arrays = registry_diagnostics.bin_arrays,
                    token_programs = registry_diagnostics.token_programs,
                    missing_token_program = registry_diagnostics.missing_token_program,
                    missing_meteora_pair = registry_diagnostics.missing_meteora_pair,
                    joined_routes = registry_diagnostics.joined_routes,
                    missing_bin_arrays = registry_diagnostics.missing_bin_arrays,
                    missing_bitmap_extension = registry_diagnostics.missing_bitmap_extension,
                    empty_quote_window = registry_diagnostics.empty_quote_window,
                    coverage_required_1 = registry_diagnostics.coverage_required_1,
                    coverage_required_2 = registry_diagnostics.coverage_required_2,
                    coverage_required_3 = registry_diagnostics.coverage_required_3,
                    coverage_required_4 = registry_diagnostics.coverage_required_4,
                    coverage_required_over_4 = registry_diagnostics.coverage_required_over_4,
                    coverage_over_policy = registry_diagnostics.coverage_over_policy,
                    coverage_over_capability = registry_diagnostics.coverage_over_capability,
                    invalid_meteora_fee = registry_diagnostics.invalid_meteora_fee,
                    executable_candidates = registry_diagnostics.executable_candidates,
                    fee_filtered = ranking_diagnostics.fee_filtered,
                    target_filtered = ranking_diagnostics.target_filtered,
                    activity_filtered = ranking_diagnostics.activity_filtered,
                    opportunity_filtered = ranking_diagnostics.opportunity_filtered,
                    eligible_candidates = ranking_diagnostics.eligible_candidates,
                    fresh_candidates,
                    stream_pump_pool_updates = ingestion_diagnostics.pump_pools,
                    stream_pump_global_updates = ingestion_diagnostics.pump_globals,
                    stream_pump_unrecognized = ingestion_diagnostics.pump_unrecognized,
                    stream_meteora_pair_updates = ingestion_diagnostics.meteora_pairs,
                    stream_meteora_bin_array_updates = ingestion_diagnostics.meteora_bin_arrays,
                    stream_meteora_bitmap_updates = ingestion_diagnostics.meteora_bitmaps,
                    stream_meteora_unrecognized = ingestion_diagnostics.meteora_unrecognized,
                    token_owner_updates = ingestion_diagnostics.token_programs,
                    token_owner_lookup_failed = ingestion_diagnostics.token_owner_lookup_failed,
                    token_owner_missing = ingestion_diagnostics.token_owner_missing,
                    stream_gaps = ingestion_diagnostics.gaps,
                    recovery_buffered_updates = recovery_buffer.len(),
                    materialization_attempts = materialization_diagnostics.attempts,
                    materialization_successes = materialization_diagnostics.successes,
                    materialization_failures = materialization_diagnostics.failures,
                    materialization_average_latency_ms = materialization_diagnostics.average_latency_ms(),
                    materialization_max_latency_ms = materialization_diagnostics.max_latency_ms,
                    empty_reserve_filter_events = materialization_diagnostics.empty_reserve_filter_events,
                    empty_reserve_pools_filtered = materialization_diagnostics.empty_reserve_pools_filtered,
                    materialization_failures_by_class = ?materialization_diagnostics.failures_by_class,
                    material_amount_pass = material_runtime.diagnostics.amount_pass,
                    material_price_move_pass = material_runtime.diagnostics.price_move_pass,
                    material_events_detected = material_runtime.diagnostics.detected,
                    material_cross_venue_rejected = material_runtime.diagnostics.cross_venue_rejected,
                    material_events_enqueued = material_runtime.diagnostics.enqueued,
                    material_events_coalesced = material_runtime.diagnostics.coalesced,
                    material_queue_evicted = material_runtime.diagnostics.queue_evicted,
                    material_route_changed = material_runtime.diagnostics.route_changed,
                    material_triggers_published = material_runtime.diagnostics.published,
                    material_trigger_no_subscriber = material_runtime.diagnostics.no_subscriber,
                    monitor_dropped_events = material_runtime.monitor.dropped_events(),
                    "searcher candidate pipeline has no publishable candidate"
                );
            } else {
                tracing::info!(
                    registry_health = ?registry_diagnostics.health,
                    latest_slot = registry_diagnostics.latest_slot,
                    pump_pools = registry_diagnostics.pump_pools,
                    meteora_pairs = registry_diagnostics.meteora_pairs,
                    joined_routes = registry_diagnostics.joined_routes,
                    executable_candidates = registry_diagnostics.executable_candidates,
                    coverage_required_1 = registry_diagnostics.coverage_required_1,
                    coverage_required_2 = registry_diagnostics.coverage_required_2,
                    coverage_required_3 = registry_diagnostics.coverage_required_3,
                    coverage_required_4 = registry_diagnostics.coverage_required_4,
                    coverage_required_over_4 = registry_diagnostics.coverage_required_over_4,
                    coverage_over_policy = registry_diagnostics.coverage_over_policy,
                    coverage_over_capability = registry_diagnostics.coverage_over_capability,
                    empty_quote_window = registry_diagnostics.empty_quote_window,
                    fee_filtered = ranking_diagnostics.fee_filtered,
                    target_filtered = ranking_diagnostics.target_filtered,
                    activity_filtered = ranking_diagnostics.activity_filtered,
                    opportunity_filtered = ranking_diagnostics.opportunity_filtered,
                    fresh_candidates,
                    materialization_attempts = materialization_diagnostics.attempts,
                    materialization_successes = materialization_diagnostics.successes,
                    materialization_failures = materialization_diagnostics.failures,
                    materialization_average_latency_ms = materialization_diagnostics.average_latency_ms(),
                    materialization_max_latency_ms = materialization_diagnostics.max_latency_ms,
                    empty_reserve_filter_events = materialization_diagnostics.empty_reserve_filter_events,
                    empty_reserve_pools_filtered = materialization_diagnostics.empty_reserve_pools_filtered,
                    materialization_failures_by_class = ?materialization_diagnostics.failures_by_class,
                    monitor_dropped_events = material_runtime.monitor.dropped_events(),
                    "searcher candidate pipeline ready"
                );
            }
        }
        let metrics_are_warm = registry.rolling_metrics_are_warm(Instant::now());
        if config.selection_mode == SelectionMode::MaterialEvent {
            // Trigger Feed remains the sole activation/preemption source.
            // Candidate Feed carries only latest execution-context revisions
            // for already triggered routes in Material Event mode.
        } else if !metrics_are_warm {
            if emit_diagnostics {
                tracing::info!(
                    remaining_ms = registry
                        .rolling_warmup_remaining(Instant::now())
                        .as_millis(),
                    "searcher rolling market metrics are warming up"
                );
            }
            publisher.clear();
        } else if candidates.is_empty() {
            publisher.clear();
        } else {
            publisher.set(candidates);
        }
    }
    Ok(())
}

fn exact_materialization_keys<'a>(
    scopes: impl Iterator<Item = &'a MaterializationScope>,
) -> BTreeSet<CandidateKey> {
    scopes
        .filter_map(|scope| match scope {
            MaterializationScope::Exact(key) => Some(*key),
            MaterializationScope::PumpAnchored { .. } => None,
        })
        .collect()
}

struct MaterializationReconcileContext<'a> {
    prewarm: Option<&'a PrewarmHandle>,
    config: &'a SearcherConfig,
    reconciler: &'a RpcReconciler,
    sender: &'a mpsc::Sender<MaterializationMessage>,
    semaphore: &'a Arc<Semaphore>,
    pinned_scopes: &'a BTreeSet<MaterializationScope>,
    minimum_context_slots: &'a BTreeMap<MaterializationScope, u64>,
    predicted_scopes: &'a BTreeSet<MaterializationScope>,
    predicted_versions: &'a BTreeMap<MaterializationScope, (u64, u64)>,
    pending_triggers: &'a BTreeMap<MaterializationScope, TriggerId>,
    pending_received: &'a BTreeMap<MaterializationScope, Instant>,
    context_routes: &'a BTreeMap<MaterializationScope, CandidateKey>,
}

fn reconcile_materializations(
    registry: &mut PoolRegistry,
    state: &mut MaterializationState,
    context: &MaterializationReconcileContext<'_>,
) {
    let now = Instant::now();
    state.prune_cache(now, context.config.route_cache_ttl);
    state
        .retry_after
        .retain(|_, retry_after| *retry_after > now);
    let excluded: BTreeSet<_> = state.retry_after.keys().copied().collect();
    let (desired_limit, ranked_routes) = match context.config.selection_mode {
        SelectionMode::MaterialEvent => (
            context.pinned_scopes.len().min(MAX_MATERIALIZED_SCOPES),
            Vec::new(),
        ),
        SelectionMode::HistoricalSpam => {
            let backfill = excluded.len();
            let desired_limit = context
                .config
                .warm_set_size
                .saturating_add(backfill)
                .saturating_add(context.pinned_scopes.len())
                .min(MAX_MATERIALIZED_SCOPES);
            let ranked_routes = registry.warm_routes(
                now,
                &exact_materialization_keys(excluded.iter()),
                desired_limit.saturating_add(4).min(MAX_MATERIALIZED_SCOPES),
            );
            (desired_limit, ranked_routes)
        }
    };
    // A small rank buffer retains an already-warm route through boundary
    // jitter, then fills remaining capacity in current rank order.
    let ranked_scopes: Vec<_> = ranked_routes
        .into_iter()
        .map(MaterializationScope::Exact)
        .collect();
    let hysteresis_window: BTreeSet<_> = ranked_scopes.iter().copied().collect();
    let mut desired: BTreeSet<_> = context
        .pinned_scopes
        .iter()
        .copied()
        .take(desired_limit)
        .collect();
    desired.extend(
        state
            .desired
            .intersection(&hysteresis_window)
            .copied()
            .take(desired_limit.saturating_sub(desired.len())),
    );
    for scope in ranked_scopes {
        if desired.len() >= desired_limit {
            break;
        }
        desired.insert(scope);
    }
    state.invalidate_removed(&desired);
    registry.retain_materialized_scopes(&desired);

    for scope in desired {
        reconcile_materialization_scope(registry, state, context, now, scope);
    }
}

#[allow(clippy::too_many_lines)] // Local and RPC lanes share admission, generation and result ownership.
fn reconcile_materialization_scope(
    registry: &mut PoolRegistry,
    state: &mut MaterializationState,
    context: &MaterializationReconcileContext<'_>,
    now: Instant,
    scope: MaterializationScope,
) {
    let checked_trigger = context.pending_triggers.get(&scope).copied();
    let admission_due =
        checked_trigger.is_some_and(|id| state.checked_triggers.get(&scope) != Some(&id));
    let local_only = context.prewarm.is_some();
    if state.in_flight.contains(&scope)
        || state
            .retry_after
            .get(&scope)
            .is_some_and(|retry_after| *retry_after > now)
    {
        return;
    }
    let context_is_too_old =
        context
            .minimum_context_slots
            .get(&scope)
            .is_some_and(|minimum_slot| {
                registry
                    .candidate_for_scope(scope)
                    .is_none_or(|context| context.source_slot < *minimum_slot)
            });
    let refresh_due = admission_due
        || context_is_too_old
        || state
            .materialized_at
            .get(&scope)
            .is_none_or(|materialized_at| {
                now.duration_since(*materialized_at)
                    >= context.config.materialization_refresh_interval
            });
    if !refresh_due {
        return;
    }
    if !local_only && !admission_due && !registry.is_materialized_scope(scope) {
        if let Some(cached) = state.cache.get(&scope) {
            let slot_is_fresh = cached
                .route
                .context_slot
                .saturating_add(context.config.candidate_ttl_slots)
                >= registry.latest_slot()
                && context
                    .minimum_context_slots
                    .get(&scope)
                    .is_none_or(|minimum_slot| cached.route.context_slot >= *minimum_slot);
            if slot_is_fresh && registry.apply_materialized_route(cached.route.clone()) {
                state.materialized_at.insert(scope, now);
                return;
            }
        }
    }
    let Some(mut request) = registry.materialization_request(scope) else {
        if local_only && admission_due {
            let generation = state.next_generation(scope);
            state.in_flight.insert(scope);
            let sender = context.sender.clone();
            tokio::spawn(async move {
                tracing::info!(
                    read_origin = "prewarm",
                    preparation_policy = "prewarm-local-only",
                    local_check_performed = false,
                    prewarm_miss = "directory-request-unavailable",
                    checked_trigger = ?checked_trigger.map(|id|bs58::encode(id.0).into_string()),
                    checked_trigger_present = true,
                    latency_ms = 0,
                    success = false,
                    failure_class = ?MaterializationFailureClass::LocalStateUnavailable,
                    "route preparation attempt completed"
                );
                let _ = sender
                    .send((
                        scope,
                        generation,
                        0,
                        checked_trigger,
                        PreparationOrigin::Prewarm(None),
                        Err(MaterializationFailureClass::LocalStateUnavailable),
                    ))
                    .await;
            });
            return;
        }
        state
            .retry_after
            .insert(scope, now + Duration::from_secs(1));
        return;
    };
    // The predicted lane may prepare from its real pre-target baseline. Never
    // relabel that cohort as target-slot state; real events retain their fence.
    if let Some(minimum) = context
        .minimum_context_slots
        .get(&scope)
        .filter(|_| context.predicted_scopes.contains(&scope))
    {
        request.min_context_slot = *minimum;
    }
    if !admission_due && context.config.selection_mode == SelectionMode::MaterialEvent {
        if let Some(key) = context.context_routes.get(&scope).copied().or_else(|| {
            registry
                .candidate_for_scope(scope)
                .map(|current| current.key)
        }) {
            request.retain_context_pair(key);
        }
    }
    let local_request = if context.predicted_scopes.contains(&scope) || context.prewarm.is_none() {
        None
    } else {
        let mut local_request = request.clone();
        local_request.min_context_slot = context
            .minimum_context_slots
            .get(&scope)
            .copied()
            .or_else(|| registry.candidate_for_scope(scope).map(|c| c.source_slot))
            .unwrap_or(request.min_context_slot);
        Some(local_request)
    };
    let local_head = registry.latest_slot();
    let received = context.pending_received.get(&scope).copied().unwrap_or(now);
    let catchup_budget = context
        .config
        .material_activation_max_age
        .min(Duration::from_millis(500));
    let generation = state.next_generation(scope);
    state.in_flight.insert(scope);
    let reconciler = context.reconciler.clone();
    let sender = context.sender.clone();
    let semaphore = Arc::clone(context.semaphore);
    let policy = context.config.coverage_policy();
    let prewarm_handle = context.prewarm.cloned();
    let predicted_version = context.predicted_versions.get(&scope).copied();
    tokio::spawn(async move {
        let started = Instant::now();
        let prewarm_scope = prewarm_handle
            .as_ref()
            .map(|warm| warm.scope_snapshot(scope));
        let (origin, prewarm_miss, result) = if let Some((version, target)) = predicted_version {
            let local = if let Some(warm) = &prewarm_handle {
                warm.prepare_prediction(&request, version, target, received, policy, admission_due)
                    .await
            } else {
                sol_arb_searcher::prewarm::event::LocalPreparation{proof:None,miss:Some(sol_arb_searcher::prewarm::ViewMiss::Transport),result:Err(sol_arb_searcher::materializer::MaterializationFailureClass::LocalStateUnavailable)}
            };
            (
                PreparationOrigin::Prewarm(local.proof),
                local.miss.map(sol_arb_searcher::prewarm::ViewMiss::as_str),
                local.result,
            )
        } else if let (Some(warm), Some(local_request)) = (&prewarm_handle, local_request) {
            let local = warm
                .prepare_event(
                    &local_request,
                    received,
                    local_head,
                    policy,
                    admission_due,
                    catchup_budget,
                )
                .await;
            (
                PreparationOrigin::Prewarm(local.proof),
                local.miss.map(sol_arb_searcher::prewarm::ViewMiss::as_str),
                local.result,
            )
        } else {
            let Ok(_permit) = semaphore.acquire_owned().await else {
                return;
            };
            let result = materializer::materialize(&reconciler, &request, policy, admission_due)
                .await
                .map_err(|error| materializer::classify_failure(&error));
            (PreparationOrigin::Rpc, None, result)
        };
        let (read_origin, local_check_performed, local_context_slot) = match origin {
            PreparationOrigin::Prewarm(proof) => {
                ("prewarm", proof.is_some(), proof.map(|p| p.context_slot))
            }
            PreparationOrigin::Rpc => ("rpc", false, None),
        };
        let preparation_policy = if local_only {
            "prewarm-local-only"
        } else if prewarm_handle.is_some() {
            "predicted-local-only"
        } else {
            "compatibility-rpc"
        };
        let latency_ms = started.elapsed().as_millis().try_into().unwrap_or(u64::MAX);
        tracing::info!(read_origin,preparation_policy,local_check_performed,local_context_slot,prewarm_miss,
            prewarm_scope=?prewarm_scope,latency_ms,success=result.is_ok(),failure_class=?result.as_ref().err(),
            checked_trigger=?checked_trigger.filter(|_|admission_due).map(|id|bs58::encode(id.0).into_string()),
            checked_trigger_present=checked_trigger.is_some() && admission_due,
            "route preparation attempt completed");
        let _ = sender
            .send((
                scope,
                generation,
                latency_ms,
                checked_trigger.filter(|_| admission_due),
                origin,
                result,
            ))
            .await;
    });
}

#[allow(clippy::too_many_lines)] // Keep validation, publication and journaling in one auditable path.
fn publish_ready_material_triggers(
    registry: &PoolRegistry,
    config: &SearcherConfig,
    runtime: &mut MaterialRuntime,
    checked_triggers: &BTreeMap<MaterializationScope, TriggerId>,
    now_unix_ms: u64,
) {
    runtime.prune_pending(now_unix_ms, config.material_activation_max_age);
    if registry.health() != RegistryHealth::Synced {
        return;
    }
    let current_slot = registry.latest_slot();
    let mut retained = VecDeque::with_capacity(runtime.pending.len());
    while let Some(mut pending) = runtime.pending.pop_front() {
        if pending.signal.evidence.is_predicted()
            && pending.signal.observed_at.elapsed() > config.shred.max_age
        {
            let mut payload =
                material_event_monitor_payload(&pending.signal, MonitorStage::TriggerExpired);
            payload.normalized_error = Some("shred-pending-age-expired".to_owned());
            let _ = runtime.monitor.try_emit(payload);
            continue;
        }
        if !event_window_checked(checked_triggers, &pending) {
            prediction_stage(
                &runtime.prediction_diagnostics,
                &pending.signal,
                "prediction-awaiting-route-check",
            );
            retained.push_back(pending);
            continue;
        }
        let route_evaluation = registry.evaluate_material_route_for_event(
            pending.signal.target_mint,
            pending.signal.trigger_venue,
            pending.signal.trigger_pool,
        );
        let Some(current_selection) = route_evaluation.selection else {
            emit_material_route_rejections(&runtime.monitor, &pending.signal, &route_evaluation);
            runtime.diagnostics.cross_venue_rejected =
                runtime.diagnostics.cross_venue_rejected.saturating_add(1);
            continue;
        };
        if current_selection.scope != pending.selection.scope {
            runtime.diagnostics.route_changed = runtime.diagnostics.route_changed.saturating_add(1);
        }
        pending.selection = current_selection;
        if !event_window_checked(checked_triggers, &pending) {
            prediction_stage(
                &runtime.prediction_diagnostics,
                &pending.signal,
                "prediction-awaiting-route-check",
            );
            retained.push_back(pending);
            continue;
        }
        let Some(context) = registry.candidate_for_scope(pending.selection.scope) else {
            prediction_stage(
                &runtime.prediction_diagnostics,
                &pending.signal,
                "prediction-context-unavailable",
            );
            retained.push_back(pending);
            continue;
        };
        if runtime.prewarm.as_ref().is_some_and(|warm| {
            [context.key.pump_pool, context.key.meteora_pool]
                .into_iter()
                .any(|pool| {
                    !warm.event_allowed(
                        pending.selection.scope,
                        pool,
                        pending.signal.trigger_slot,
                        pending.signal.observed_at,
                    )
                })
        }) {
            continue;
        }
        // A Material Event may arrive while the same route is already warm.
        // Never publish that event with the older cached coverage: retain it
        // until the forced materialization is fenced at or after the event.
        if context.source_slot < signal_context_floor(&pending.signal) {
            prediction_stage(
                &runtime.prediction_diagnostics,
                &pending.signal,
                "prediction-context-before-baseline",
            );
            retained.push_back(pending);
            continue;
        }
        let valid_until_slot = context
            .source_slot
            .saturating_add(config.candidate_ttl_slots);
        if current_slot > valid_until_slot {
            retained.push_back(pending);
            continue;
        }
        emit_material_route_selected(
            &runtime.monitor,
            &pending.signal,
            MaterialRouteSelection {
                key: context.key,
                scope: pending.selection.scope,
            },
        );
        let candidate_version = runtime.next_candidate_version;
        runtime.next_candidate_version = runtime.next_candidate_version.saturating_add(1);
        let candidate = CandidateUpdate {
            candidate_id: context.key.id(),
            candidate_version,
            execution_profile_id: config.profile_id,
            key: context.key,
            snapshot: SnapshotRef {
                source_slot: context.source_slot,
                version: candidate_version,
                observed_at_unix_ms: now_unix_ms,
            },
            valid_until_slot,
            market: context.market,
        };
        runtime.sequence = runtime.sequence.saturating_add(1);
        let signal = pending.signal.clone();
        let envelope = TriggerEnvelope {
            target_failed: false,
            schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
            stream_epoch: runtime.epoch,
            sequence: runtime.sequence,
            trigger: ExecutionTrigger {
                evidence: signal.evidence,
                trigger_id: signal.trigger_id,
                execution_profile_id: config.profile_id,
                trigger_venue: signal.trigger_venue,
                trigger_slot: signal.trigger_slot,
                observed_at_unix_ms: signal.observed_at_unix_ms,
                trigger_signature: signal.trigger_signature.clone(),
                trigger_trade_quote_lamports: signal.trigger_trade_quote_lamports,
                trigger_price_move_bps: signal.price_move_bps,
                reason: signal.reason,
                observed_route: None,
                valid_until_slot,
                candidate,
            },
        };
        let mut monitor_payload = MonitorEventPayload::new(MonitorStage::TriggerPublished);
        monitor_payload.trigger_evidence = Some(envelope.trigger.evidence);
        monitor_payload.trigger_id = Some(envelope.trigger.trigger_id);
        monitor_payload.candidate_id = Some(envelope.trigger.candidate.candidate_id);
        monitor_payload.target_mint = Some(envelope.trigger.candidate.key.target_mint);
        monitor_payload.pump_pool = Some(envelope.trigger.candidate.key.pump_pool);
        monitor_payload.meteora_pool = Some(envelope.trigger.candidate.key.meteora_pool);
        monitor_payload.source_slot = Some(envelope.trigger.candidate.snapshot.source_slot);
        monitor_payload.valid_until_slot = Some(envelope.trigger.valid_until_slot);
        let lease_candidate = envelope.trigger.candidate.clone();
        let predicted_envelope = envelope
            .trigger
            .evidence
            .is_predicted()
            .then(|| envelope.clone());
        if runtime.sender.send(envelope).is_ok() {
            prediction_stage(
                &runtime.prediction_diagnostics,
                &signal,
                "prediction-trigger-published",
            );
            if let Some(envelope) = predicted_envelope {
                runtime.predicted_published.push_back(envelope);
                while runtime.predicted_published.len() > 128 {
                    runtime.predicted_published.pop_front();
                }
            }
            runtime.diagnostics.published = runtime.diagnostics.published.saturating_add(1);
            let _ = runtime.monitor.try_emit(monitor_payload);
            runtime.retain_context_lease(
                pending.selection,
                lease_candidate,
                &signal,
                config.material_context_refresh_duration,
            );
        } else {
            prediction_stage(
                &runtime.prediction_diagnostics,
                &signal,
                "prediction-no-subscriber",
            );
            runtime.diagnostics.no_subscriber = runtime.diagnostics.no_subscriber.saturating_add(1);
        }
    }
    runtime.pending = retained;
}

fn publish_material_contexts(
    registry: &PoolRegistry,
    config: &SearcherConfig,
    runtime: &mut MaterialRuntime,
    publisher: &mut CandidatePublisher,
    now_unix_ms: u64,
) {
    if registry.health() != RegistryHealth::Synced {
        publisher.clear();
        return;
    }
    runtime.prune_context_leases(now_unix_ms);
    let current_slot = registry.latest_slot();
    let mut next_candidate_version = runtime.next_candidate_version;
    let mut candidates = Vec::with_capacity(runtime.context_leases.len());
    for lease in runtime.context_leases.values_mut() {
        if let Some(context) = registry.candidate_for_scope(lease.scope) {
            let context_changed = context.source_slot > lease.candidate.snapshot.source_slot
                || context.key != lease.candidate.key
                || context.market != lease.candidate.market;
            if context_changed {
                let candidate_version = next_candidate_version;
                next_candidate_version = next_candidate_version.saturating_add(1);
                let valid_until_slot = context
                    .source_slot
                    .saturating_add(config.candidate_ttl_slots);
                lease.candidate = CandidateUpdate {
                    candidate_id: context.key.id(),
                    candidate_version,
                    execution_profile_id: config.profile_id,
                    key: context.key,
                    snapshot: SnapshotRef {
                        source_slot: context.source_slot,
                        version: candidate_version,
                        observed_at_unix_ms: now_unix_ms,
                    },
                    valid_until_slot,
                    market: context.market,
                };
            }
        }
        if lease.candidate.validate(current_slot).is_ok() {
            candidates.push(lease.candidate.clone());
        }
    }
    runtime.next_candidate_version = next_candidate_version;
    if candidates.is_empty() {
        publisher.clear();
    } else {
        publisher.set(candidates);
    }
}

fn restart_rolling_warmup_after_reconciliation(
    registry: &mut PoolRegistry,
    accept_swap_metrics: &mut bool,
    metrics_were_warm: &mut bool,
    now: Instant,
) {
    registry.reset_rolling_metrics(now);
    *metrics_were_warm = false;
    *accept_swap_metrics = true;
}

#[allow(clippy::too_many_lines)]
fn emit_warm_route_funnel(
    diagnostics: WarmRouteDiagnostics,
    ingestion: &IngestionDiagnostics,
    materialization: &MaterializationState,
    warmup_ready: bool,
    warmup_remaining_ms: u64,
) {
    tracing::info!(
        warmup_ready,
        warmup_remaining_ms,
        pump_swaps_received = ingestion.pump_swaps_received,
        pump_swaps_mapped = ingestion.pump_swaps_mapped,
        pump_swaps_unmapped = ingestion.pump_swaps_unmapped,
        pump_swaps_rejected = ingestion.pump_swaps_rejected,
        pump_swaps_ignored_while_disabled = ingestion.pump_swaps_ignored_while_disabled,
        meteora_swaps_received = ingestion.meteora_swaps_received,
        meteora_swaps_mapped = ingestion.meteora_swaps_mapped,
        meteora_swaps_unmapped = ingestion.meteora_swaps_unmapped,
        meteora_swaps_rejected = ingestion.meteora_swaps_rejected,
        meteora_swaps_ignored_while_disabled = ingestion.meteora_swaps_ignored_while_disabled,
        universe_mints = diagnostics.universe_mints,
        universe_routes = diagnostics.universe_routes,
        primary_pump_mints = diagnostics.primary_pump_mints,
        pump_trades_10s_pass_mints = diagnostics.pump_trades_10s_pass_mints,
        pump_trades_60s_pass_mints = diagnostics.pump_trades_60s_pass_mints,
        pump_last_trade_fresh_pass_mints = diagnostics.pump_last_trade_fresh_pass_mints,
        pump_last_trade_hold_pass_mints = diagnostics.pump_last_trade_hold_pass_mints,
        pump_activity_eligible_mints = diagnostics.pump_activity_eligible_mints,
        routes_after_pump_activity = diagnostics.routes_after_pump_activity,
        retry_excluded_routes = diagnostics.retry_excluded_routes,
        pump_price_present_routes = diagnostics.pump_price_present_routes,
        meteora_price_present_routes = diagnostics.meteora_price_present_routes,
        both_prices_present_routes = diagnostics.both_prices_present_routes,
        both_prices_fresh_routes = diagnostics.both_prices_fresh_routes,
        comparable_notional_routes = diagnostics.comparable_notional_routes,
        current_gap_at_or_above_start_routes = diagnostics.current_gap_at_or_above_start_routes,
        opportunity_tracker_routes = diagnostics.opportunity_tracker_routes,
        price_gap_valid_routes = diagnostics.price_gap_valid_routes,
        opportunity_retained_by_hold_routes = diagnostics.opportunity_retained_by_hold_routes,
        opportunity_count_pass_routes = diagnostics.opportunity_count_pass_routes,
        average_duration_pass_routes = diagnostics.average_duration_pass_routes,
        opportunity_eligible_routes = diagnostics.opportunity_eligible_routes,
        warm_eligible_mints = diagnostics.warm_eligible_mints,
        warm_routes_returned = diagnostics.warm_routes_returned,
        warm_set_desired = materialization.desired.len(),
        warm_set_in_flight = materialization.in_flight.len(),
        warm_set_materialized = materialization.materialized_at.len(),
        "searcher observed-market warm-set funnel"
    );
}

async fn wait_for_source_ready(receiver: &mut watch::Receiver<bool>) -> Result<()> {
    while !*receiver.borrow_and_update() {
        receiver
            .changed()
            .await
            .context("ingestion readiness channel closed before the source became ready")?;
    }
    Ok(())
}

fn apply_account_update(
    account: &arb_protocol_adapters::AccountSnapshot,
    event_time: u64,
    registry: &mut PoolRegistry,
    diagnostics: &mut IngestionDiagnostics,
    _reconciler: &RpcReconciler,
    _sender: &mpsc::Sender<ChainEvent>,
) -> AccountImpact {
    if account.owner == pump::program_id() {
        if let Ok(pool) = pump::parse_pool(account) {
            diagnostics.pump_pools = diagnostics.pump_pools.saturating_add(1);
            let mint = pool.base_mint;
            registry.observe_pump_snapshot(pool, event_time);
            return AccountImpact {
                candidates: DirtyImpact::Target(mint),
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        if let Ok(global) = pump::parse_global_config(account) {
            diagnostics.pump_globals = diagnostics.pump_globals.saturating_add(1);
            registry.set_pump_global(global);
            return AccountImpact {
                candidates: DirtyImpact::All,
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        diagnostics.pump_unrecognized = diagnostics.pump_unrecognized.saturating_add(1);
    } else if account.owner == meteora::program_id() {
        if let Ok(pair) = meteora::parse_pair(account) {
            diagnostics.meteora_pairs = diagnostics.meteora_pairs.saturating_add(1);
            let pair_address = pair.address;
            let support_set_may_change = registry.is_materialized_pair(pair_address);
            registry.observe_meteora_snapshot(pair, event_time);
            return AccountImpact {
                candidates: registry
                    .target_mint_for_meteora_pair(pair_address)
                    .map_or(DirtyImpact::None, DirtyImpact::Target),
                support_set_may_change,
                checkpoint_eligible: true,
            };
        }
        if let Ok(array) = meteora::parse_bin_array(account) {
            diagnostics.meteora_bin_arrays = diagnostics.meteora_bin_arrays.saturating_add(1);
            let pair = array.lb_pair;
            registry.upsert_bin_array(array);
            return AccountImpact {
                candidates: registry
                    .target_mint_for_meteora_pair(pair)
                    .map_or(DirtyImpact::None, DirtyImpact::Target),
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        if let Ok(bitmap) = meteora::parse_bitmap_extension(account) {
            diagnostics.meteora_bitmaps = diagnostics.meteora_bitmaps.saturating_add(1);
            let pair = bitmap.lb_pair;
            registry.upsert_bitmap_extension(bitmap);
            return AccountImpact {
                candidates: registry
                    .target_mint_for_meteora_pair(pair)
                    .map_or(DirtyImpact::None, DirtyImpact::Target),
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        diagnostics.meteora_unrecognized = diagnostics.meteora_unrecognized.saturating_add(1);
    }
    AccountImpact::NONE
}

fn added_support_accounts(previous: &[Address], current: &[Address]) -> Vec<Address> {
    let previous: BTreeSet<_> = previous.iter().copied().collect();
    current
        .iter()
        .copied()
        .filter(|address| !previous.contains(address))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn spawn_support_refresh(
    reconciler: RpcReconciler,
    sender: mpsc::Sender<(u64, SupportReconciliationSnapshot)>,
    generation: u64,
    support_accounts: Vec<Address>,
    fetch_addresses: Vec<Address>,
    subscription_slot: u64,
    mut slots: watch::Receiver<u64>,
) {
    tokio::spawn(async move {
        let settle_slot = subscription_slot.saturating_add(SUPPORT_FILTER_SETTLE_SLOTS);
        let min_context_slot = loop {
            let current = *slots.borrow_and_update();
            if current >= settle_slot {
                break current;
            }
            if slots.changed().await.is_err() {
                return;
            }
        };
        let mut retry_delay = Duration::from_millis(250);
        loop {
            match reconciler
                .support_snapshot(
                    fetch_addresses.clone(),
                    support_accounts.clone(),
                    min_context_slot,
                )
                .await
            {
                Ok(snapshot) => {
                    let _ = sender.send((generation, snapshot)).await;
                    return;
                }
                Err(error) => tracing::warn!(
                    generation,
                    error = %error,
                    "support-account refresh retry scheduled"
                ),
            }
            tokio::time::sleep(retry_delay).await;
            retry_delay = (retry_delay * 2).min(Duration::from_secs(8));
        }
    });
}

fn spawn_recovery(
    reconciler: RpcReconciler,
    sender: mpsc::Sender<(u64, ReconciliationSnapshot)>,
    generation: u64,
) {
    tokio::spawn(async move {
        let mut retry_delay = Duration::from_millis(250);
        loop {
            match reconciler.bootstrap().await {
                Ok(snapshot) => {
                    let _ = sender.send((generation, snapshot)).await;
                    return;
                }
                Err(error) => tracing::warn!(
                    generation,
                    error = %error,
                    "RPC reconciliation retry scheduled"
                ),
            }
            tokio::time::sleep(retry_delay).await;
            retry_delay = (retry_delay * 2).min(Duration::from_secs(8));
        }
    });
}

fn apply_reconciliation(
    registry: &mut PoolRegistry,
    snapshot: &ReconciliationSnapshot,
    _now_ms: u64,
) {
    registry.replace_universe(MarketUniverse::from_directories(
        &snapshot.pump_pools,
        &snapshot.meteora_pairs,
        wsol_address(),
    ));
    if let Ok(global) = pump::parse_global_config(&snapshot.pump_global) {
        registry.set_pump_global(global);
    }
    registry.observe_slot(snapshot.context_slot);
}

fn apply_checkpoint(registry: &mut PoolRegistry, checkpoint: &CheckpointData) {
    registry.replace_universe(MarketUniverse::from_directories(
        &checkpoint.pump_pools,
        &checkpoint.meteora_pairs,
        wsol_address(),
    ));
    if let Ok(global) = pump::parse_global_config(&checkpoint.pump_global) {
        registry.set_pump_global(global);
    }
    registry.observe_slot(checkpoint.slot);
}

fn wsol_address() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .expect("hard-coded WSOL mint must be valid")
}

fn unix_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp does not fit u64")
}

fn material_event_is_fresh_at_ingest(
    live_head_slot: u64,
    event_slot: u64,
    maximum_lag_slots: u64,
) -> bool {
    live_head_slot.saturating_sub(event_slot) <= maximum_lag_slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_material_work_is_removed_before_hydration_and_publication() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        let selection = MaterialRouteSelection {
            key,
            scope: MaterializationScope::Exact(key),
        };
        let signal = MaterialSignal {
            ready_at: Instant::now(),
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([4; 32]),
            trigger_venue: TriggerVenue::Pump,
            target_mint: key.target_mint,
            trigger_pool: key.pump_pool,
            trigger_slot: 100,
            observed_at: Instant::now(),
            observed_at_unix_ms: 1_000,
            trigger_signature: "fixture-signature".to_owned(),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_trade_side: MaterialTradeSide::Buy,
            price_move_bps: Some(700),
        };
        runtime.enqueue(selection, signal);
        runtime.prune_pending(11_000, Duration::from_secs(10));
        assert_eq!(runtime.pending.len(), 1); // inclusive boundary matches Executor
        runtime.prune_pending(11_001, Duration::from_secs(10));
        assert!(runtime.pending.is_empty());
        assert!(runtime.pinned_scopes().is_empty());
        assert!(runtime.minimum_context_slots().is_empty());
        assert_eq!(runtime.diagnostics.expired_pending, 1);
        runtime.prune_pending(20_000, Duration::from_secs(10));
        assert_eq!(runtime.diagnostics.expired_pending, 1);
    }

    #[test]
    fn material_event_ingest_freshness_rejects_replayed_backlog() {
        assert!(!material_event_is_fresh_at_ingest(
            448_440_038,
            448_437_966,
            32,
        ));
    }

    #[test]
    fn material_event_ingest_freshness_accepts_boundary_and_head_lag() {
        assert!(material_event_is_fresh_at_ingest(132, 100, 32));
        assert!(material_event_is_fresh_at_ingest(99, 100, 32));
    }

    #[test]
    fn dirty_target_burst_collapses_to_bounded_full_rebuild() {
        let mut dirty = DirtyCandidates::default();
        for value in 0..100_000 {
            let mut bytes = [0_u8; 32];
            bytes[..8].copy_from_slice(&u64::try_from(value).unwrap().to_le_bytes());
            dirty.merge(DirtyImpact::Target(Address::new(bytes)));
        }
        assert!(dirty.all);
        assert!(dirty.targets.is_empty());
    }

    #[test]
    fn full_rebuild_dominates_later_target_updates() {
        let mut dirty = DirtyCandidates::default();
        dirty.merge(DirtyImpact::All);
        dirty.merge(DirtyImpact::Target(Address::new([1; 32])));
        assert!(dirty.all);
        assert!(dirty.targets.is_empty());
    }

    #[test]
    fn support_delta_fetches_only_new_addresses() {
        let retained = Address::new([1; 32]);
        let removed = Address::new([2; 32]);
        let added = Address::new([3; 32]);
        assert_eq!(
            added_support_accounts(&[removed, retained], &[retained, added]),
            vec![added]
        );
    }

    #[test]
    fn leaving_warm_set_invalidates_in_flight_generation() {
        let key = CandidateKey {
            target_mint: Address::new([4; 32]),
            pump_pool: Address::new([5; 32]),
            meteora_pool: Address::new([6; 32]),
        };
        let scope = MaterializationScope::Exact(key);
        let mut state = MaterializationState::default();
        state.desired.insert(scope);
        state.in_flight.insert(scope);
        let issued_generation = state.next_generation(scope);
        state.invalidate_removed(&BTreeSet::new());
        assert!(!state.in_flight.contains(&scope));
        assert_ne!(
            state.generations.get(&scope).copied(),
            Some(issued_generation)
        );
    }

    #[test]
    fn route_dependency_change_invalidates_only_matching_target_cache() {
        let first = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        let second = CandidateKey {
            target_mint: Address::new([4; 32]),
            pump_pool: Address::new([5; 32]),
            meteora_pool: Address::new([6; 32]),
        };
        let first_scope = MaterializationScope::Exact(first);
        let second_scope = MaterializationScope::Exact(second);
        let mut state = MaterializationState::default();
        state.desired.extend([first_scope, second_scope]);
        state.in_flight.extend([first_scope, second_scope]);
        state.next_generation(first_scope);
        state.next_generation(second_scope);
        state.invalidate_target(first.target_mint);
        assert!(!state.in_flight.contains(&first_scope));
        assert!(state.in_flight.contains(&second_scope));
    }

    #[test]
    fn reconciliation_restarts_the_full_rolling_warmup_window() {
        let now = Instant::now();
        let old_start = now.checked_sub(Duration::from_secs(61)).unwrap();
        let mut registry = PoolRegistry::new_with_metrics(
            sol_arb_searcher::coverage::CoveragePolicy::default(),
            0,
            old_start,
        );
        assert!(registry.rolling_metrics_are_warm(now));
        let mut accept_swap_metrics = false;
        let mut metrics_were_warm = true;

        restart_rolling_warmup_after_reconciliation(
            &mut registry,
            &mut accept_swap_metrics,
            &mut metrics_were_warm,
            now,
        );

        assert!(!registry.rolling_metrics_are_warm(now));
        assert_eq!(
            registry.rolling_warmup_remaining(now),
            Duration::from_secs(60)
        );
        assert!(accept_swap_metrics);
        assert!(!metrics_were_warm);
    }

    #[test]
    fn swap_funnel_reset_preserves_non_swap_ingestion_counters() {
        let mut diagnostics = IngestionDiagnostics {
            pump_pools: 7,
            pump_swaps_received: 9,
            pump_swaps_mapped: 4,
            meteora_swaps_received: 8,
            meteora_swaps_unmapped: 3,
            ..IngestionDiagnostics::default()
        };
        diagnostics.reset_swap_funnel();
        assert_eq!(diagnostics.pump_pools, 7);
        assert_eq!(diagnostics.pump_swaps_received, 0);
        assert_eq!(diagnostics.pump_swaps_mapped, 0);
        assert_eq!(diagnostics.meteora_swaps_received, 0);
        assert_eq!(diagnostics.meteora_swaps_unmapped, 0);
    }

    #[test]
    fn material_runtime_coalesces_routes_and_retains_the_strongest_pending_work() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 2);
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        let selection = |byte| {
            let key = CandidateKey {
                target_mint: Address::new([byte; 32]),
                pump_pool: Address::new([byte.saturating_add(1); 32]),
                meteora_pool: Address::new([byte.saturating_add(2); 32]),
            };
            MaterialRouteSelection {
                key,
                scope: MaterializationScope::Exact(key),
            }
        };
        let signal = |byte, key: CandidateKey| MaterialSignal {
            ready_at: Instant::now(),
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([byte; 32]),
            trigger_venue: TriggerVenue::Pump,
            target_mint: key.target_mint,
            trigger_pool: key.pump_pool,
            trigger_slot: u64::from(byte),
            observed_at: Instant::now(),
            observed_at_unix_ms: u64::from(byte),
            trigger_signature: format!("signature-{byte}"),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_trade_side: MaterialTradeSide::Buy,
            price_move_bps: Some(700),
        };

        let first_route = MaterialRouteSelection {
            key,
            scope: MaterializationScope::Exact(key),
        };
        runtime.enqueue(first_route, signal(1, key));
        runtime.enqueue(first_route, signal(1, key));
        assert_eq!(runtime.pending.len(), 1);
        runtime.enqueue(first_route, signal(2, key));
        assert_eq!(runtime.pending.len(), 1);
        assert_eq!(runtime.pending[0].signal.trigger_id, TriggerId([2; 32]));
        assert_eq!(
            runtime.minimum_context_slots().get(&first_route.scope),
            Some(&2)
        );
        assert_eq!(runtime.diagnostics.coalesced, 1);

        let second_route = selection(10);
        runtime.enqueue(second_route, signal(10, second_route.key));
        assert_eq!(runtime.pending.len(), 2);
        let third_route = selection(20);
        runtime.enqueue(third_route, signal(20, third_route.key));
        assert_eq!(runtime.pending.len(), 2);
        assert_eq!(runtime.diagnostics.queue_evicted, 1);
        assert_eq!(runtime.pending[0].selection, third_route);
        assert_eq!(runtime.pending[1].selection, second_route);
    }

    fn predicted_fixture() -> (MaterialSignal, MaterialRouteSelection) {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        (
            MaterialSignal {
                ready_at: Instant::now(),
                reason: arb_contracts::TriggerReason::PriceMovement,
                evidence: arb_contracts::TriggerEvidence::Predicted {
                    state_slot: 98,
                    state_version: 1,
                    instruction_index: 0,
                },
                trigger_id: TriggerId([7; 32]),
                trigger_venue: TriggerVenue::Pump,
                target_mint: key.target_mint,
                trigger_pool: key.pump_pool,
                trigger_slot: 100,
                observed_at: Instant::now(),
                observed_at_unix_ms: 1000,
                trigger_signature: "same-target-invocation".to_owned(),
                trigger_trade_quote_lamports: 1000,
                trigger_trade_side: MaterialTradeSide::Buy,
                price_move_bps: Some(1000),
            },
            MaterialRouteSelection {
                key,
                scope: MaterializationScope::Exact(key),
            },
        )
    }

    #[tokio::test]
    async fn executed_confirmation_replaces_unpublished_prediction_without_double_activation() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        runtime.prediction_diagnostics =
            sol_arb_searcher::shred::diagnostics::Diagnostics::new(true);
        let (mut signal, selection) = predicted_fixture();
        signal.trigger_signature = bs58::encode([39; 64]).into_string();
        runtime.enqueue(selection, signal.clone());
        assert_eq!(runtime.minimum_context_slots()[&selection.scope], 98);
        assert!(!runtime.record_executed(
            &signal.trigger_signature,
            signal.trigger_pool,
            Instant::now()
        ));
        assert!(runtime.pending.is_empty());
        let counters = runtime.prediction_diagnostics.snapshot().unwrap();
        assert_eq!(counters["counters"]["prediction-pending-admitted"], 1);
        assert_eq!(counters["counters"]["prediction-replaced-by-executed"], 1);
        runtime.enqueue(selection, signal.clone());
        assert!(runtime.pending.is_empty());
        signal.trigger_id = TriggerId([8; 32]);
        signal.evidence = arb_contracts::TriggerEvidence::Executed;
        runtime.enqueue(selection, signal);
        assert_eq!(runtime.pending.len(), 1);
        assert_eq!(runtime.minimum_context_slots()[&selection.scope], 100);
    }

    #[test]
    fn known_failed_target_cannot_publish_a_prediction_that_finishes_later() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        let (signal, selection) = predicted_fixture();
        runtime.target_failed(&signal.trigger_signature);
        runtime.enqueue(selection, signal.clone());
        assert!(runtime.pending.is_empty());
        let mut next = signal;
        next.trigger_id = TriggerId([9; 32]);
        next.trigger_signature = "new-event-same-token".to_owned();
        runtime.enqueue(selection, next);
        assert_eq!(runtime.pending.len(), 1);
    }

    #[test]
    fn source_lead_uses_ingress_instants_not_queue_processing_time() {
        let entry = Instant::now();
        let executed = entry + Duration::from_millis(125);
        assert_eq!(signed_lead_ms(executed, entry), 125);
        assert_eq!(signed_lead_ms(entry, executed), -125);
        assert_eq!(signed_lead_ms(entry, entry), 0);
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        let (signal, _) = predicted_fixture();
        let key = (signal.trigger_signature.clone(), signal.trigger_pool);
        // Executed evidence may be processed before a slow prediction finishes.
        runtime.record_executed(&key.0, key.1, executed);
        runtime.compare_executed(&key.0, key.1, signal.trigger_slot, Some(1234), Some(100));
        runtime.record_prediction(signal);
        assert!(runtime.executed_evidence[&key].confirmed);
        assert_eq!(runtime.executed_evidence[&key].movement, Some(1234));
    }

    #[test]
    fn material_context_lease_pins_then_expires_a_triggered_route() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 2);
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        let selection = MaterialRouteSelection {
            key,
            scope: MaterializationScope::Exact(key),
        };
        let signal = MaterialSignal {
            ready_at: Instant::now(),
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([4; 32]),
            trigger_venue: TriggerVenue::Pump,
            target_mint: key.target_mint,
            trigger_pool: key.pump_pool,
            trigger_slot: 100,
            observed_at: Instant::now(),
            observed_at_unix_ms: 1_000,
            trigger_signature: "signature".to_owned(),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_trade_side: MaterialTradeSide::Buy,
            price_move_bps: Some(700),
        };
        let candidate = CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: arb_contracts::ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 1,
                observed_at_unix_ms: 1_000,
            },
            valid_until_slot: 132,
            market: arb_contracts::MarketExecutionContext {
                target_token_program: Address::new([5; 32]),
                pump_is_cashback_coin: false,
                pump_global_config: Address::new([6; 32]),
                pump_base_vault: Address::new([7; 32]),
                pump_quote_vault: Address::new([8; 32]),
                pump_protocol_fee_recipient: Address::new([9; 32]),
                pump_buyback_fee_recipient: Address::new([10; 32]),
                pump_coin_creator: Address::new([11; 32]),
                meteora_bitmap_extension: None,
                meteora_reserve_x: Address::new([12; 32]),
                meteora_reserve_y: Address::new([13; 32]),
                meteora_oracle: Address::new([14; 32]),
                meteora_bin_arrays: vec![Address::new([15; 32])],
            },
        };

        runtime.retain_context_lease(selection, candidate, &signal, Duration::from_secs(60));
        let mut later = signal.clone();
        later.trigger_id = TriggerId([5; 32]);
        runtime.enqueue(selection, later);
        runtime.reject_empty_window_event(TriggerId([5; 32]));
        assert!(runtime.pending.is_empty());
        assert_eq!(
            runtime.context_leases[&key.target_mint].expires_at_unix_ms,
            61_000
        );
        assert!(runtime.pinned_scopes().contains(&selection.scope));
        runtime.prune_context_leases(60_999);
        assert!(runtime.pinned_scopes().contains(&selection.scope));
        runtime.prune_context_leases(61_001);
        assert!(!runtime.pinned_scopes().contains(&selection.scope));
    }

    #[test]
    fn empty_window_rejects_one_event_without_cooldown_or_rejecting_newer_work() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 2);
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        let selection = MaterialRouteSelection {
            key,
            scope: MaterializationScope::Exact(key),
        };
        let mut signal = MaterialSignal {
            ready_at: Instant::now(),
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([1; 32]),
            trigger_venue: TriggerVenue::Pump,
            target_mint: key.target_mint,
            trigger_pool: key.pump_pool,
            trigger_slot: 100,
            observed_at: Instant::now(),
            observed_at_unix_ms: 1000,
            trigger_signature: "event-one".to_owned(),
            trigger_trade_quote_lamports: 1,
            trigger_trade_side: MaterialTradeSide::Buy,
            price_move_bps: Some(1),
        };
        runtime.enqueue(selection, signal.clone());
        let event = arb_contracts::MonitorEvent {
            schema_version: arb_contracts::CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::Searcher,
            boot_id: [1; 16],
            sequence: 1,
            observed_at_unix_ms: 1000,
            payload: empty_window_rejection_payload(&signal),
        };
        assert!(event.validate().is_ok());
        let mut checked = BTreeMap::new();
        assert!(!event_window_checked(&checked, &runtime.pending[0]));
        checked.insert(selection.scope, signal.trigger_id);
        assert!(event_window_checked(&checked, &runtime.pending[0]));
        runtime.reject_empty_window_event(signal.trigger_id);
        runtime.enqueue(selection, signal.clone());
        assert!(runtime.pending.is_empty()); // same event stays deduplicated
        signal.trigger_id = TriggerId([2; 32]);
        signal.trigger_slot += 1;
        runtime.enqueue(selection, signal.clone());
        assert_eq!(runtime.pending.len(), 1); // new event, same mint: no cooldown
        assert!(!event_window_checked(&checked, &runtime.pending[0]));
        runtime.reject_empty_window_event(TriggerId([1; 32])); // late result of older RPC
        assert_eq!(runtime.pending.len(), 1);
        assert_eq!(runtime.pending[0].signal.trigger_id, signal.trigger_id);
        assert_eq!(runtime.diagnostics.empty_window_events_rejected, 1);
    }
    #[test]
    fn cold_event_skip_is_permanent_for_that_id_and_preserves_later_work() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        let (mut signal, selection) = predicted_fixture();
        signal.evidence = arb_contracts::TriggerEvidence::Executed;
        runtime.enqueue(selection, signal.clone());
        runtime.reject_local_event(signal.trigger_id, "prewarm-current-event-skipped");
        runtime.enqueue(selection, signal.clone());
        assert!(runtime.pending.is_empty());
        let old = signal.trigger_id;
        signal.trigger_id = TriggerId([21; 32]);
        runtime.enqueue(selection, signal.clone());
        runtime.reject_local_event(old, "prewarm-local-rejected-PumpAccount");
        assert_eq!(runtime.pending.len(), 1);
        assert_eq!(runtime.pending[0].signal.trigger_id, signal.trigger_id);
        assert_eq!(runtime.diagnostics.local_events_skipped, 1);
    }
    #[test]
    fn local_rejection_labels_satisfy_the_monitor_contract() {
        use MaterializationFailureClass::*;
        let (signal, _) = predicted_fixture();
        for class in [
            LocalStateUnavailable,
            AllMeteoraPoolsHaveEmptyQuoteWindow,
            PumpAccount,
        ] {
            let mut payload =
                material_event_monitor_payload(&signal, MonitorStage::AccountReadinessFailed);
            payload.normalized_error = Some(local_event_rejection_reason(class));
            let event = arb_contracts::MonitorEvent {
                schema_version: arb_contracts::CURRENT_MONITOR_SCHEMA_VERSION,
                producer: MonitorProducer::Searcher,
                boot_id: [1; 16],
                sequence: 1,
                observed_at_unix_ms: 1000,
                payload,
            };
            assert!(event.validate().is_ok(), "{class:?}");
        }
    }
    #[test]
    fn amount_rejection_is_exact_event_bounded_and_cannot_retroactively_cancel_execution() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        let mut signal = MaterialSignal {
            ready_at: Instant::now(),
            reason: arb_contracts::TriggerReason::LargeTradeIntent {
                valuation: arb_contracts::TradeValuation::LocalTokenInput,
            },
            evidence: arb_contracts::TriggerEvidence::Predicted {
                state_slot: 99,
                state_version: 1,
                instruction_index: 0,
            },
            trigger_id: TriggerId([1; 32]),
            trigger_venue: TriggerVenue::Pump,
            target_mint: Address::new([1; 32]),
            trigger_pool: Address::new([2; 32]),
            trigger_slot: 100,
            observed_at: Instant::now(),
            observed_at_unix_ms: 1000,
            trigger_signature: "below".to_owned(),
            trigger_trade_quote_lamports: 1,
            trigger_trade_side: MaterialTradeSide::Sell,
            price_move_bps: None,
        };
        runtime.record_amount_rejection(&signal);
        assert!(runtime.amount_rejected("below", signal.trigger_pool, 100));
        assert!(!runtime.amount_rejected("independent", signal.trigger_pool, 100));
        assert!(!runtime.amount_rejected("below", Address::new([3; 32]), 100));
        runtime.clear_market_state();
        runtime.record_executed("below", signal.trigger_pool, Instant::now());
        runtime.record_amount_rejection(&signal);
        assert!(!runtime.amount_rejected("below", signal.trigger_pool, 100));
        runtime.clear_market_state();
        for slot in 1..=8200 {
            signal.trigger_slot = slot;
            signal.trigger_signature = format!("event-{slot}");
            runtime.record_amount_rejection(&signal);
        }
        assert_eq!(runtime.amount_rejections.len(), 8192);
        assert!(runtime.amount_rejected("event-1", signal.trigger_pool, 1));
        assert!(!runtime.amount_rejected("later", signal.trigger_pool, 8201));
        runtime.clear_market_state();
        assert!(!runtime.amount_rejected("event-1", signal.trigger_pool, 1));
    }
    #[test]
    fn nontriggering_nominal_observation_correlates_without_suppressing_shadow_fallback() {
        let (sender, _) = broadcast::channel(4);
        let mut runtime = MaterialRuntime::new(sender, 1, 4);
        let (mut signal, selection) = predicted_fixture();
        signal.reason = arb_contracts::TriggerReason::LargeTradeIntent {
            valuation: arb_contracts::TradeValuation::LocalTokenInput,
        };
        signal.price_move_bps = None;
        signal.trigger_trade_quote_lamports = 1;
        runtime.record_prediction(signal.clone());
        assert!(runtime.pending.is_empty());
        assert!(!runtime.amount_rejected(
            &signal.trigger_signature,
            signal.trigger_pool,
            signal.trigger_slot
        ));
        assert!(!runtime.record_executed(
            &signal.trigger_signature,
            signal.trigger_pool,
            signal.observed_at + Duration::from_millis(10)
        ));
        runtime.compare_executed(
            &signal.trigger_signature,
            signal.trigger_pool,
            signal.trigger_slot,
            Some(1000),
            Some(2),
        );
        let evidence =
            &runtime.executed_evidence[&(signal.trigger_signature.clone(), signal.trigger_pool)];
        assert!(evidence.confirmed);
        assert_eq!(evidence.quote_lamports, Some(2));
        signal.evidence = arb_contracts::TriggerEvidence::Executed;
        signal.reason = arb_contracts::TriggerReason::PriceMovement;
        signal.price_move_bps = Some(1000);
        runtime.enqueue(selection, signal);
        assert_eq!(runtime.pending.len(), 1);
    }
}

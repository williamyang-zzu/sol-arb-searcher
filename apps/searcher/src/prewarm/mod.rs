//! Optional bounded execution-account plane; the primary directory stays authoritative.
pub mod cache;
pub mod config;
mod diagnostics;
pub mod event;
mod history;
pub mod prediction;
mod retention;
pub mod transport;

use crate::{
    config::SearcherConfig,
    materializer::{self, AccountReader, MaterializationRequest, MaterializationScope},
    pool_registry::PoolRegistry,
    rpc::RpcReconciler,
};
use arb_contracts::Address;
use cache::{Cache, LocalView, MissingDependencies, WriteFailure};
use config::PrewarmConfig;
pub use diagnostics::ViewMiss;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch};
use transport::{Event, Plan};

const MIN_ROUTE_RESIDENCE: Duration = Duration::from_secs(30);
#[derive(Clone, Copy)]
enum ViewUse {
    ReadyRoute,
    EventCheck { received: Instant },
}
struct Recipe {
    request: MaterializationRequest,
    required: BTreeSet<Address>,
    prediction_keys: BTreeSet<Address>,
    prediction_base_keys: BTreeSet<Address>,
    prediction_sets: BTreeMap<Address, BTreeSet<Address>>,
    touched: Instant,
    admitted: Instant,
    pinned: bool,
    ready_since: Option<(Instant, u64)>,
    retry_at: Instant,
    baseline_started: Option<Instant>,
    baseline_loaded_at: Option<Instant>,
    recent_until: Option<Instant>,
    unready_since: Option<Instant>,
    account_admitted_at: Option<Instant>,
    budget_blocked: bool,
    prepared_once: bool,
    last_check_failure: Option<materializer::MaterializationFailureClass>,
    readmitted_after: Option<diagnostics::RetiredReason>,
}
impl Recipe {
    fn invalidate(&mut self, now: Instant) {
        if self.ready_since.take().is_some() || self.unready_since.is_none() {
            self.unready_since = Some(now);
        }
    }
}
#[derive(Default)]
struct State {
    prediction_max_bins: usize,
    cache: Cache,
    epoch: u64,
    connected_epoch: Option<u64>,
    recipes: BTreeMap<MaterializationScope, Recipe>,
    baseline_pools: Option<BTreeSet<Address>>,
    matured_pools: BTreeMap<Address, (Instant, u64)>,
    counters: Counters,
    retired: BTreeMap<MaterializationScope, (Instant, diagnostics::RetiredReason)>,
    miss_reasons: BTreeMap<ViewMiss, u64>,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Counters {
    pub local_views: u64,
    pub local_hits: u64,
    pub local_rejections: u64,
    pub local_reject_missing: u64,
    pub local_reject_liquidity: u64,
    pub local_reject_other: u64,
    pub local_deferred: u64,
    pub local_known_failures: u64,
    pub shared_views: u64,
    pub catchup_waits: u64,
    pub catchup_ready: u64,
    pub catchup_timeout: u64,
    pub local_misses: u64,
    pub rpc_fallbacks: u64,
    pub baseline_reads: u64,
    pub baseline_continuations: u64,
    pub baseline_failures: u64,
    pub baseline_rate_limited: u64,
    pub baseline_min_slot: u64,
    pub state_repairs: u64,
    pub repair_connection: u64,
    pub repair_transport_gap: u64,
    pub repair_authority_gap: u64,
    pub repair_late_write: u64,
    pub repair_conflicting_write: u64,
    pub repair_versions: u64,
    pub repair_bytes: u64,
    pub admission_deferred: u64,
    pub new_pool_skips: u64,
    pub budget_rejections: u64,
    pub scope_evictions: u64,
    pub ready_idle_expired: u64,
    pub unready_expired: u64,
    pub account_deferred: u64,
    pub account_evictions: u64,
    pub ready_scope_evictions: u64,
    pub ready_account_evictions: u64,
    pub dependency_expansions: u64,
    pub miss_transport: u64,
    pub miss_scope: u64,
    pub miss_coverage: u64,
    pub miss_stale: u64,
    pub miss_dependencies: u64,
}
#[derive(Clone, Copy, Debug)]
enum RepairReason {
    Connection,
    TransportGap,
    AuthorityGap,
    LateWrite,
    ConflictingWrite,
    Versions,
    Bytes,
}
impl State {
    fn reset(&mut self, reason: RepairReason) {
        let counter = match reason {
            RepairReason::Connection => &mut self.counters.repair_connection,
            RepairReason::TransportGap => &mut self.counters.repair_transport_gap,
            RepairReason::AuthorityGap => &mut self.counters.repair_authority_gap,
            RepairReason::LateWrite => &mut self.counters.repair_late_write,
            RepairReason::ConflictingWrite => &mut self.counters.repair_conflicting_write,
            RepairReason::Versions => &mut self.counters.repair_versions,
            RepairReason::Bytes => &mut self.counters.repair_bytes,
        };
        *counter = counter.saturating_add(1);
        tracing::info!(
            ?reason,
            generation = self.cache.plan.generation,
            completed_slot = self.cache.completed,
            "prewarm state invalidated"
        );
        self.epoch = self.epoch.checked_add(1).expect("prewarm epoch exhausted");
        self.cache.reset();
        for r in self.recipes.values_mut() {
            r.invalidate(Instant::now());
            r.retry_at = Instant::now();
            r.baseline_loaded_at = None;
        }
        self.counters.state_repairs = self.counters.state_repairs.saturating_add(1);
    }
}
#[derive(Clone)]
pub struct PrewarmHandle {
    state: Arc<RwLock<State>>,
    transport_healthy: watch::Receiver<Option<u64>>,
    config: PrewarmConfig,
    max_lag: u64,
    max_age: Duration,
}
impl PrewarmHandle {
    /// Public wallet requirements can be known before complete route coverage.
    /// No wallet, RPC or signing work is performed here.
    ///
    /// # Panics
    /// A poisoned state lock fails closed.
    #[must_use]
    pub fn account_preparation_hints(
        &self,
    ) -> Option<(
        Vec<Address>,
        Vec<Address>,
        Vec<arb_contracts::account_preparation::AccountPreparationHint>,
    )> {
        use arb_contracts::{account_preparation::AccountPreparationHint, CandidateKey};
        use arb_protocol_adapters::{pump, token};
        let s = self.state.read().expect("prewarm lock");
        if !self.transport_current(&s)
            || s.cache
                .progress_at
                .is_none_or(|t| t.elapsed() > self.max_age)
        {
            return None;
        }
        let scope_key = |scope: &MaterializationScope| match scope {
            MaterializationScope::Exact(key) => *key,
            MaterializationScope::PumpAnchored {
                target_mint,
                pump_pool,
            } => CandidateKey {
                target_mint: *target_mint,
                pump_pool: *pump_pool,
                meteora_pool: Address::default(),
            },
        };
        let ids = s
            .recipes
            .keys()
            .map(|scope| Address::new(scope_key(scope).id().0))
            .collect();
        let hints = s
            .recipes
            .keys()
            .filter_map(|scope| {
                let mint = scope.target_mint();
                let pool = scope.pump_pool();
                let keys = [mint, pool].into_iter().collect();
                let view = s.cache.view(
                    &keys,
                    s.cache.completed,
                    self.max_lag,
                    self.max_age,
                    Instant::now(),
                )?;
                let mint_account = view.accounts.get(&mint)?.as_ref()?;
                token::classify_owner(mint_account.owner).ok()?;
                let pump = pump::parse_pool(view.accounts.get(&pool)?.as_ref()?).ok()?;
                if pump.base_mint != mint || pump.quote_mint != crate::universe::wsol_address() {
                    return None;
                }
                let key = match scope {
                    MaterializationScope::Exact(key) => *key,
                    MaterializationScope::PumpAnchored { .. } => CandidateKey {
                        target_mint: mint,
                        pump_pool: pool,
                        meteora_pool: Address::default(),
                    },
                };
                Some(AccountPreparationHint {
                    scope_id: Address::new(key.id().0),
                    target_mint: mint,
                    token_program: mint_account.owner,
                    needs_cashback: pump.is_cashback_coin,
                })
            })
            .collect();
        let mints = s.recipes.keys().map(|scope| scope.target_mint()).collect();
        Some((ids, mints, hints))
    }

    fn transport_current(&self, state: &State) -> bool {
        self.transport_healthy
            .borrow()
            .is_some_and(|epoch| state.connected_epoch == Some(epoch))
    }
    /// Starts only the optional account plane, never an Executor or a transaction.
    #[must_use]
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn spawn(config: &SearcherConfig, rpc: RpcReconciler) -> Option<Self> {
        if !config.prewarm.enabled {
            return None;
        }
        let handle = Self::start(
            config.prewarm.clone(),
            transport::ConnectionConfig {
                endpoint: config
                    .grpc_url
                    .clone()
                    .expect("validated Yellowstone endpoint"),
                token: config.grpc_x_token.as_ref().map(|t| t.expose().to_owned()),
                timeout: config.grpc_connect_timeout,
                update_interval: config.prewarm.update_interval,
            },
            rpc,
            config.coverage_policy(),
            config.source_freshness,
        )
        .expect("validated prewarm settings");
        if config.shred.mode != crate::shred::config::SignalMode::Yellowstone {
            handle
                .enable_prediction_history(config.shred.cache_capacity)
                .expect("validated history budget");
            handle
                .state
                .write()
                .expect("prewarm lock")
                .prediction_max_bins = config.shred.max_visited_bins;
        }
        Some(handle)
    }
    /// Configure bounded history before ingestion starts; no extra stream is opened.
    /// # Errors
    /// Rejects account-version capacities outside the existing Shred cache bounds.
    /// # Panics
    /// A poisoned internal lock terminates fail closed.
    pub fn enable_prediction_history(&self, capacity: usize) -> anyhow::Result<()> {
        anyhow::ensure!(
            (16..=4096).contains(&capacity),
            "invalid historical account-version capacity"
        );
        let mut state = self.state.write().expect("prewarm lock");
        state.cache.history.capacity = capacity;
        if state.prediction_max_bins == 0 {
            state.prediction_max_bins = 256;
        }
        Ok(())
    }
    /// Starts an isolated account plane from explicit settings; never loads configuration files.
    /// # Errors
    /// Rejects invalid resource bounds before creating any task.
    pub fn start(
        config: PrewarmConfig,
        connection: transport::ConnectionConfig,
        rpc: RpcReconciler,
        policy: crate::coverage::CoveragePolicy,
        freshness: arb_contracts::SourceFreshnessPolicy,
    ) -> anyhow::Result<Self> {
        config.validate()?;
        let (plans, receiver) = watch::channel(Plan::default());
        let (events, event_rx) = mpsc::channel(256);
        let (healthy, health_rx) = watch::channel(None);
        let handle = Self {
            state: Arc::new(RwLock::new(State::default())),
            transport_healthy: health_rx,
            config,
            max_lag: freshness.max_lag_slots,
            max_age: freshness.max_age,
        };
        tokio::spawn(transport::run(connection, receiver, events, healthy));
        tokio::spawn(worker(handle.clone(), rpc, plans, event_rx, policy));
        Ok(handle)
    }
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    #[must_use]
    pub fn counters(&self) -> Counters {
        self.state.read().expect("prewarm lock").counters
    }
    /// Primary continuity loss invalidates local proof without reopening this stream.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub fn invalidate_authority(&self) {
        self.state
            .write()
            .expect("prewarm lock")
            .reset(RepairReason::AuthorityGap);
    }
    /// Capture the first synchronized directory once; reconnects cannot turn new pools into old ones.
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn capture_directory(&self, registry: &PoolRegistry) {
        let mut s = self.state.write().expect("prewarm lock");
        if s.baseline_pools.is_none() {
            s.baseline_pools = Some(
                registry
                    .universe()
                    .entries()
                    .flat_map(|e| e.pump_pools.iter().chain(&e.meteora_pairs))
                    .copied()
                    .collect(),
            );
        }
    }
    /// Recent ordinary swaps are hints only; retention never selects or triggers a trade.
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn hint(&self, request: MaterializationRequest, pinned: bool) {
        let now = Instant::now();
        let mut s = self.state.write().expect("prewarm lock");
        if let Some(r) = s.recipes.get_mut(&request.scope) {
            if pair_keys(&r.request) != pair_keys(&request) {
                r.required = initial_keys(&request);
                r.invalidate(now);
                r.baseline_loaded_at = None;
            }
            r.request = request;
            r.touched = now;
            r.pinned |= pinned;
            if pinned {
                r.recent_until = now.checked_add(self.config.recent_ttl);
            }
            return;
        }
        if initial_keys(&request).len() > 100 {
            s.counters.budget_rejections = s.counters.budget_rejections.saturating_add(1);
            return;
        }
        if s.recipes.len() >= self.config.max_routes {
            // Cold residence protects preparation from other cold churn, but
            // cannot force an ordinary hint to evict established state.
            let all_established = s
                .recipes
                .values()
                .all(|r| r.prepared_once || r.ready_since.is_some());
            let victim = s
                .recipes
                .iter()
                .filter(|(_, r)| {
                    !r.pinned
                        && (pinned
                            || all_established
                            || !(r.prepared_once || r.ready_since.is_some()))
                        && (pinned
                            || (r.recent_until.is_none_or(|until| until <= now)
                                && now.saturating_duration_since(r.admitted)
                                    >= MIN_ROUTE_RESIDENCE.min(self.config.unready_timeout)))
                })
                .min_by_key(|(_, r)| {
                    (
                        r.recent_until.is_some_and(|until| until > now),
                        r.prepared_once || r.ready_since.is_some(),
                        r.touched,
                    )
                })
                .map(|(k, _)| *k);
            if let Some(victim) = victim {
                if s.recipes
                    .remove(&victim)
                    .is_some_and(|r| r.ready_since.is_some())
                {
                    s.counters.ready_scope_evictions =
                        s.counters.ready_scope_evictions.saturating_add(1);
                }
                s.remember_retirement(victim, diagnostics::RetiredReason::Capacity, now);
                s.counters.scope_evictions = s.counters.scope_evictions.saturating_add(1);
            } else {
                s.counters.admission_deferred = s.counters.admission_deferred.saturating_add(1);
                return;
            }
        }
        let readmitted_after = s.retired.remove(&request.scope).map(|(_, reason)| reason);
        s.recipes.insert(
            request.scope,
            Recipe {
                required: initial_keys(&request),
                prediction_keys: BTreeSet::new(),
                prediction_base_keys: BTreeSet::new(),
                prediction_sets: BTreeMap::new(),
                request,
                touched: now,
                admitted: now,
                pinned,
                ready_since: None,
                retry_at: now,
                baseline_started: None,
                baseline_loaded_at: None,
                recent_until: pinned
                    .then(|| now.checked_add(self.config.recent_ttl))
                    .flatten(),
                unready_since: Some(now),
                account_admitted_at: None,
                budget_blocked: false,
                prepared_once: false,
                last_check_failure: None,
                readmitted_after,
            },
        );
    }
    /// Recompute pins rather than accumulating permanent leases.
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn set_pins(&self, pins: &BTreeSet<MaterializationScope>) {
        for (scope, r) in &mut self.state.write().expect("prewarm lock").recipes {
            r.pinned = pins.contains(scope);
            if r.pinned {
                r.touched = Instant::now();
            }
        }
    }
    /// A live discovery must have been ready before this independent event; no retroactive admission.
    #[must_use]
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn event_allowed(
        &self,
        _scope: MaterializationScope,
        pool: Address,
        event_slot: u64,
        received: Instant,
    ) -> bool {
        let mut s = self.state.write().expect("prewarm lock");
        let old = s.baseline_pools.as_ref().is_some_and(|p| p.contains(&pool));
        let ready = s
            .matured_pools
            .get(&pool)
            .is_some_and(|(at, slot)| *at < received && *slot < event_slot);
        if !old && !ready {
            s.counters.new_pool_skips = s.counters.new_pool_skips.saturating_add(1);
        }
        old || ready
    }
    #[must_use]
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn view(&self, request: &MaterializationRequest) -> Option<(u64, LocalView)> {
        self.view_at(request, request.min_context_slot)
    }
    fn select_view(
        &self,
        s: &State,
        request: &MaterializationRequest,
        head: u64,
    ) -> Result<(LocalView, bool), ViewMiss> {
        self.select_view_for(s, request, head, ViewUse::ReadyRoute)
    }
    fn select_view_for(
        &self,
        s: &State,
        request: &MaterializationRequest,
        head: u64,
        purpose: ViewUse,
    ) -> Result<(LocalView, bool), ViewMiss> {
        if !self.transport_current(s) {
            return Err(ViewMiss::Transport);
        }
        if s.cache
            .progress_at
            .is_none_or(|at| at.elapsed() > self.max_age)
        {
            return Err(ViewMiss::Stale);
        }
        let mut required = initial_keys(request);
        let mut covered = BTreeSet::new();
        let mut sources = BTreeSet::new();
        let wanted = pair_keys(request);
        let family = s
            .recipes
            .iter()
            .filter(|(scope, recipe)| {
                recipe.account_admitted_at.is_some()
                    && (matches!(purpose, ViewUse::EventCheck { .. })
                        || recipe.ready_since.is_some())
                    && scope.target_mint() == request.scope.target_mint()
                    && scope.pump_pool() == request.scope.pump_pool()
            })
            .collect::<Vec<_>>();
        // A larger cache must not make a small complete event view exceed its
        // cohort budget by pulling in unrelated READY siblings.
        let single = family
            .iter()
            .copied()
            .filter(|(_, r)| wanted.is_subset(&pair_keys(&r.request)))
            .filter(|(_, r)| {
                s.cache
                    .view(
                        &r.required,
                        s.cache.completed,
                        self.max_lag,
                        self.max_age,
                        Instant::now(),
                    )
                    .is_some()
            })
            .filter(|(_, r)| preexisting_baselines(s, r, purpose))
            .min_by_key(|(scope, r)| {
                (
                    r.ready_since.is_none(),
                    **scope != request.scope,
                    r.required.len(),
                )
            });
        let selected = single.map_or_else(
            || {
                family
                    .into_iter()
                    .filter(|(_, r)| !wanted.is_disjoint(&pair_keys(&r.request)))
                    .filter(|(_, r)| preexisting_baselines(s, r, purpose))
                    .collect::<Vec<_>>()
            },
            |source| vec![source],
        );
        for (scope, recipe) in selected {
            required.extend(&recipe.required);
            covered.extend(pair_keys(&recipe.request));
            sources.insert(*scope);
        }
        if required.len() > 100 {
            return Err(ViewMiss::CohortTooLarge);
        }
        if sources.is_empty() {
            return Err(absent_view_miss(s, request, purpose));
        }
        if !pair_keys(request).is_subset(&covered) {
            return Err(ViewMiss::PairCoverage);
        }
        if let ViewUse::EventCheck { received } = purpose {
            if !s.cache.baselines_precede(&required, received) {
                return Err(ViewMiss::BaselineAfterEvent);
            }
        }
        if s.cache.completed < request.min_context_slot {
            return Err(ViewMiss::EventFence);
        }
        if head.saturating_sub(s.cache.completed) > self.max_lag {
            return Err(ViewMiss::HeadLag);
        }
        let view = s
            .cache
            .view(
                &required,
                request.min_context_slot,
                self.max_lag,
                self.max_age,
                Instant::now(),
            )
            .ok_or_else(|| {
                s.cache
                    .readiness_gap(&required)
                    .map_or(ViewMiss::ViewUnavailable, ViewMiss::from_gap)
            })?;
        Ok((view, !sources.contains(&request.scope)))
    }
    fn record_view(
        s: &mut State,
        selected: Result<(LocalView, bool), ViewMiss>,
    ) -> Result<(u64, LocalView), ViewMiss> {
        match selected {
            Ok((view, shared)) => {
                s.counters.local_views = s.counters.local_views.saturating_add(1);
                if shared {
                    s.counters.shared_views = s.counters.shared_views.saturating_add(1);
                }
                Ok((s.epoch, view))
            }
            Err(miss) => {
                s.counters.local_misses = s.counters.local_misses.saturating_add(1);
                let counter = match miss {
                    ViewMiss::Transport => &mut s.counters.miss_transport,
                    ViewMiss::Stale => &mut s.counters.miss_stale,
                    ViewMiss::EventFence | ViewMiss::HeadLag => &mut s.counters.miss_coverage,
                    ViewMiss::ScopeAbsent | ViewMiss::ScopeEvicted | ViewMiss::ScopeExpired => {
                        &mut s.counters.miss_scope
                    }
                    _ => &mut s.counters.miss_dependencies,
                };
                *counter = counter.saturating_add(1);
                let count = s.miss_reasons.entry(miss).or_default();
                *count = count.saturating_add(1);
                Err(miss)
            }
        }
    }
    /// Selects a certified view from READY scopes in the same pool family.
    /// The request's own selector and liquidity checks still run on these bytes.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    #[must_use]
    pub fn view_at(&self, request: &MaterializationRequest, head: u64) -> Option<(u64, LocalView)> {
        let mut s = self.state.write().expect("prewarm lock");
        let selected = self.select_view(&s, request, head);
        Self::record_view(&mut s, selected).ok()
    }
    #[must_use]
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn valid_epoch(&self, epoch: u64) -> bool {
        {
            let s = self.state.read().expect("prewarm lock");
            self.transport_current(&s)
                && s.epoch == epoch
                && s.cache
                    .progress_at
                    .is_some_and(|at| at.elapsed() <= self.max_age)
        }
    }
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn local_result(&self, accepted: bool) {
        let mut s = self.state.write().expect("prewarm lock");
        if accepted {
            s.counters.local_hits = s.counters.local_hits.saturating_add(1);
        } else {
            s.counters.local_rejections = s.counters.local_rejections.saturating_add(1);
        }
    }
    /// Records a rejected local check and schedules missing dependencies only in background.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub fn local_rejection(&self, scope: MaterializationScope, error: &anyhow::Error) {
        let class = materializer::classify_failure(error);
        let mut s = self.state.write().expect("prewarm lock");
        s.counters.local_rejections = s.counters.local_rejections.saturating_add(1);
        if class == materializer::MaterializationFailureClass::LocalStateUnavailable {
            s.counters.local_deferred = s.counters.local_deferred.saturating_add(1);
        } else {
            s.counters.local_known_failures = s.counters.local_known_failures.saturating_add(1);
        }
        let counter = match class {
            materializer::MaterializationFailureClass::LocalStateUnavailable => {
                &mut s.counters.local_reject_missing
            }
            materializer::MaterializationFailureClass::AllMeteoraPoolsHaveEmptyReserve
            | materializer::MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow => {
                &mut s.counters.local_reject_liquidity
            }
            _ => &mut s.counters.local_reject_other,
        };
        *counter = counter.saturating_add(1);
        if let Some(missing) = error.downcast_ref::<MissingDependencies>() {
            if let Some(r) = s.recipes.get_mut(&scope) {
                if r.required.union(&missing.0).count() <= 100 {
                    r.required.extend(&missing.0);
                    r.invalidate(Instant::now());
                    r.retry_at = Instant::now();
                }
            }
        }
        tracing::info!(read_origin="prewarm", failure_class=?class,
            "local route check rejected");
    }
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub fn rpc_fallback(&self) {
        let mut s = self.state.write().expect("prewarm lock");
        s.counters.rpc_fallbacks = s.counters.rpc_fallbacks.saturating_add(1);
    }
    /// # Panics
    /// A poisoned internal state lock or exhausted generation terminates fail closed.
    pub fn diagnostics(&self) {
        {
            let s = self.state.read().expect("prewarm lock");
            let history = &s.cache.history;
            if history.capacity > 0 {
                tracing::info!(
                    history_views = history.views.len(),
                    history_account_versions =
                        history.views.iter().map(|v| v.members.len()).sum::<usize>(),
                    history_capacity = history.capacity,
                    history_bytes = history.bytes(),
                    history_evictions = history.evictions,
                    history_latest_slot = history.views.back().map_or(0, |v| v.slot),
                    "shred history diagnostics"
                );
            }
        }
        let s = self.state.read().expect("prewarm lock");
        let ready = if self.transport_current(&s)
            && s.cache
                .progress_at
                .is_some_and(|at| at.elapsed() <= self.max_age)
        {
            s.recipes
                .values()
                .filter(|r| {
                    r.ready_since.is_some()
                        && r.account_admitted_at.is_some()
                        && s.cache
                            .view(
                                &r.required,
                                s.cache.completed,
                                self.max_lag,
                                self.max_age,
                                Instant::now(),
                            )
                            .is_some()
                })
                .count()
        } else {
            0
        };
        let account_admitted = s
            .recipes
            .values()
            .filter(|r| r.account_admitted_at.is_some())
            .count();
        let account_blocked = s.recipes.values().filter(|r| r.budget_blocked).count();
        let oldest_ready_idle_ms = s
            .recipes
            .values()
            .filter(|r| r.ready_since.is_some())
            .map(|r| r.touched.elapsed().as_millis())
            .max()
            .unwrap_or(0);
        Self::readiness_diagnostics(&s);
        if s.cache.history.capacity > 0 {
            tracing::info!(diagnostic_json=%serde_json::to_string(&s.prediction_budget(self.config.max_accounts)).expect("bounded integer diagnostics"), "prewarm prediction budget");
        }
        tracing::info!(counters=?s.counters, routes=s.recipes.len(), ready,
            account_admitted, account_blocked, oldest_ready_idle_ms,
            cold_write_repairs=s.cache.cold_write_repairs, same_slot_coalesced=s.cache.same_slot_coalesced,
            accounts=s.cache.plan.accounts.len(), bytes=s.cache.bytes(), completed_slot=s.cache.completed,
            stream_healthy=self.transport_current(&s), "prewarm diagnostics");
    }
}
fn absent_view_miss(state: &State, request: &MaterializationRequest, purpose: ViewUse) -> ViewMiss {
    if let ViewUse::EventCheck { received } = purpose {
        if state.recipes.get(&request.scope).is_some_and(|recipe| {
            state.cache.readiness_gap(&recipe.required).is_none()
                && !state.cache.baselines_precede(&recipe.required, received)
        }) {
            return ViewMiss::BaselineAfterEvent;
        }
    }
    state.scope_miss(request)
}

fn preexisting_baselines(state: &State, recipe: &Recipe, purpose: ViewUse) -> bool {
    match purpose {
        ViewUse::ReadyRoute => true,
        ViewUse::EventCheck { received } => {
            state.cache.baselines_precede(&recipe.required, received)
        }
    }
}

fn pair_keys(request: &MaterializationRequest) -> BTreeSet<Address> {
    request.meteora_pairs.iter().map(|p| p.address).collect()
}
fn initial_keys(request: &MaterializationRequest) -> BTreeSet<Address> {
    [request.scope.target_mint(), request.scope.pump_pool()]
        .into_iter()
        .chain(request.meteora_pairs.iter().map(|p| p.address))
        .collect()
}

fn background_keys(recipe: &Recipe, admitted: &BTreeSet<Address>) -> BTreeSet<Address> {
    let mut keys = recipe.required.clone();
    if recipe.prediction_keys.is_subset(admitted) {
        keys.extend(&recipe.prediction_keys);
    }
    keys
}

struct BaselineResult {
    epoch: u64,
    scope: MaterializationScope,
    keys: BTreeSet<Address>,
    result: anyhow::Result<(u64, Vec<arb_protocol_adapters::AccountSnapshot>)>,
}

#[allow(clippy::too_many_lines)] // One FIFO owner coordinates state repair and one background baseline job.
async fn worker(
    handle: PrewarmHandle,
    rpc: RpcReconciler,
    plans: watch::Sender<Plan>,
    mut events: mpsc::Receiver<Event>,
    policy: crate::coverage::CoveragePolicy,
) {
    let (done, mut results) = mpsc::channel::<BaselineResult>(1);
    let mut in_flight = false;
    let mut last_read = Instant::now()
        .checked_sub(handle.config.rpc_interval)
        .unwrap_or_else(Instant::now);
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let mut inspect_due = false;
        tokio::select! {
            Some(event)=events.recv()=>{
                let mut s=handle.state.write().expect("prewarm lock");
                match event {
                    Event::Connected{epoch}=>{s.reset(RepairReason::Connection);s.connected_epoch=Some(epoch);},
                    Event::Gap=>{s.reset(RepairReason::TransportGap);s.connected_epoch=None;},
                    Event::Account{account,deleted}=>{
                        if deleted {
                            s.matured_pools.remove(&account.address);
                            if let Some(pools)=&mut s.baseline_pools {pools.remove(&account.address);}
                        }
                        let slot=account.slot;
                        if let Err(error)=s.cache.write(account,deleted) {
                            tracing::warn!(?error, slot, completed_slot=s.cache.completed,
                                generation=s.cache.plan.generation, "prewarm account continuity rejected");
                            let reason=match error {
                                WriteFailure::BehindFence{..}=>RepairReason::LateWrite,
                                WriteFailure::ConflictingVersion=>RepairReason::ConflictingWrite,
                                WriteFailure::VersionCapacity=>RepairReason::Versions,
                            };
                            s.reset(reason);
                        } else {
                            s.cache.trim_history(handle.config.max_bytes);
                    if s.cache.bytes()>handle.config.max_bytes {s.reset(RepairReason::Bytes);}
                        }
                    }
                    Event::Completed{generation,slot}=>{
                        let now=Instant::now();
                        s.cache.completed(generation,slot,now);
                        s.cache.seal_history();
                        s.cache.compact();
                        s.cache.trim_history(handle.config.max_bytes);
                    if s.cache.bytes()>handle.config.max_bytes {s.reset(RepairReason::Bytes);}
                    }
                }
            }
            Some(result)=results.recv()=>{
                in_flight=false;
                let mut s=handle.state.write().expect("prewarm lock");
                if result.epoch==s.epoch && s.recipes.get(&result.scope).is_some_and(|r| background_keys(r,&s.cache.plan.accounts)==result.keys) {
                    let applied=result.result.and_then(|(slot,accounts)|s.cache.baseline(&result.keys,slot,accounts));
                    if applied.is_ok() {
                        if let Some(r)=s.recipes.get_mut(&result.scope) {r.baseline_loaded_at=Some(Instant::now());}
                    }
                    if let Err(error)=applied {
                        let class=materializer::classify_failure(&error);
                        if class==materializer::MaterializationFailureClass::RpcRateLimited {s.counters.baseline_rate_limited=s.counters.baseline_rate_limited.saturating_add(1);}
                        if class==materializer::MaterializationFailureClass::RpcMinContextSlot {s.counters.baseline_min_slot=s.counters.baseline_min_slot.saturating_add(1);}
                        s.counters.baseline_failures=s.counters.baseline_failures.saturating_add(1);
                        if let Some(r)=s.recipes.get_mut(&result.scope) {r.retry_at=Instant::now()+Duration::from_secs(5);}
                        tracing::warn!(failure_class=?class,"prewarm baseline unavailable; bounded background retry");
                    }
                    s.cache.trim_history(handle.config.max_bytes);
                    if s.cache.bytes()>handle.config.max_bytes {s.reset(RepairReason::Bytes);}
                }
            }
            _=tick.tick()=>{inspect_due=true;}
            else=>break,
        }
        if !handle.transport_current(&handle.state.read().expect("prewarm lock")) {
            continue;
        }
        if !inspect_due {
            continue;
        }
        handle.seed_prediction_dependencies();
        maintain(&handle, &plans);
        // Inspect full local state without awaiting RPC or holding the cache lock.
        let checks = {
            let s = handle.state.read().expect("prewarm lock");
            s.recipes
                .iter()
                .filter_map(|(scope, r)| {
                    r.account_admitted_at?;
                    let view = s.cache.view(
                        &r.required,
                        s.cache.completed,
                        handle.max_lag,
                        handle.max_age,
                        Instant::now(),
                    )?;
                    let mut request = r.request.clone();
                    request.min_context_slot = view.context_slot;
                    Some((*scope, s.epoch, request, view))
                })
                .collect::<Vec<_>>()
        };
        for (scope, epoch, request, view) in checks {
            let requested = std::sync::Mutex::new(BTreeSet::new());
            let result = materializer::materialize_from(
                AccountReader::TracingLocal {
                    view: &view,
                    requested: &requested,
                },
                &request,
                policy,
                true,
            )
            .await;
            let mut s = handle.state.write().expect("prewarm lock");
            if s.epoch != epoch {
                continue;
            }
            let Some(r) = s.recipes.get_mut(&scope) else {
                continue;
            };
            let mut matured = None;
            match result {
                Ok(outcome) => {
                    matured = Some([
                        outcome.route.pump.address,
                        outcome.route.meteora_pair.address,
                    ]);
                    let mut required = requested.into_inner().expect("prewarm read trace");
                    required.extend(initial_keys(&request));
                    r.required = required;
                    r.ready_since
                        .get_or_insert((Instant::now(), view.context_slot));
                    r.unready_since = None;
                    r.prepared_once = true;
                    r.last_check_failure = None;
                }
                Err(error) => {
                    r.last_check_failure = Some(materializer::classify_failure(&error));
                    r.invalidate(Instant::now());
                    if let Some(missing) = error.downcast_ref::<MissingDependencies>() {
                        if r.required.union(&missing.0).count() <= 100 {
                            let before = r.required.len();
                            r.required.extend(&missing.0);
                            r.retry_at = Instant::now();
                            if r.required.len() > before {
                                s.counters.dependency_expansions =
                                    s.counters.dependency_expansions.saturating_add(1);
                            }
                        }
                    }
                }
            }
            if let Some(pools) = matured {
                for pool in pools {
                    s.matured_pools
                        .entry(pool)
                        .or_insert((Instant::now(), view.context_slot));
                }
                // Lightweight process-local discovery metadata is bounded independently of payloads.
                while s.matured_pools.len() > 4096 {
                    let oldest = s
                        .matured_pools
                        .iter()
                        .min_by_key(|(_, boundary)| boundary.0)
                        .map(|(pool, _)| *pool);
                    if let Some(oldest) = oldest {
                        s.matured_pools.remove(&oldest);
                    }
                }
            }
        }
        if in_flight || last_read.elapsed() < handle.config.rpc_interval {
            continue;
        }
        let job = {
            let mut s = handle.state.write().expect("prewarm lock");
            let now = Instant::now();
            let next = s
                .recipes
                .iter()
                .filter(|(_, r)| r.retry_at <= now)
                .filter_map(|(scope, r)| {
                    r.account_admitted_at?;
                    // Missing baseline only: ordinary healthy updates never cause polling RPC.
                    let keys = background_keys(r, &s.cache.plan.accounts);
                    if !s.cache.needs_baseline(&keys) {
                        return None;
                    }
                    let floor = s.cache.installation_floor(&keys)?;
                    Some((*scope, keys, floor))
                })
                .min_by_key(|(scope, _, _)| retention::baseline_priority(&s.recipes[scope], now));
            next.map(|(scope, keys, floor)| {
                if s.recipes[&scope].baseline_loaded_at.is_some() {
                    s.counters.baseline_continuations =
                        s.counters.baseline_continuations.saturating_add(1);
                }
                s.counters.baseline_reads = s.counters.baseline_reads.saturating_add(1);
                if let Some(r) = s.recipes.get_mut(&scope) {
                    r.retry_at = now + Duration::from_secs(5);
                    r.baseline_started = Some(now);
                }
                (s.epoch, scope, keys, floor)
            })
        };
        if let Some((epoch, scope, keys, floor)) = job {
            in_flight = true;
            last_read = Instant::now();
            let rpc = rpc.clone();
            let done = done.clone();
            tokio::spawn(async move {
                let result = rpc.confirmed_accounts(&keys, floor).await;
                let _ = done
                    .send(BaselineResult {
                        epoch,
                        scope,
                        keys,
                        result,
                    })
                    .await;
            });
        }
    }
}
fn maintain(handle: &PrewarmHandle, plans: &watch::Sender<Plan>) {
    let mut s = handle.state.write().expect("prewarm lock");
    let now = Instant::now();
    retention::expire(&mut s, &handle.config, now);
    // At most one unacknowledged generation. Input hints coalesce while it installs.
    if s.cache.applied_generation != Some(s.cache.plan.generation) {
        return;
    }
    let union = retention::allocate(&mut s, &handle.config, now);
    if union != s.cache.plan.accounts {
        let generation = s
            .cache
            .plan
            .generation
            .checked_add(1)
            .expect("prewarm plan exhausted");
        let plan = Plan {
            generation,
            accounts: union,
        };
        s.cache.replace_plan(plan.clone());
        plans.send_replace(plan);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod transport_tests;

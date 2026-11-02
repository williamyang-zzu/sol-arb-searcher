//! Optional bounded execution-account plane; the primary directory stays authoritative.
pub mod cache;
pub mod config;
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
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, watch};
use transport::{Event, Plan};

const MIN_ROUTE_RESIDENCE: Duration = Duration::from_secs(30);
struct Recipe {
    request: MaterializationRequest,
    required: BTreeSet<Address>,
    touched: Instant,
    admitted: Instant,
    pinned: bool,
    ready_since: Option<(Instant, u64)>,
    retry_at: Instant,
    baseline_started: Option<Instant>,
    recent_until: Option<Instant>,
}
#[derive(Default)]
struct State {
    cache: Cache,
    epoch: u64,
    connected_epoch: Option<u64>,
    recipes: BTreeMap<MaterializationScope, Recipe>,
    baseline_pools: Option<BTreeSet<Address>>,
    matured_pools: BTreeMap<Address, (Instant, u64)>,
    counters: Counters,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Counters {
    pub local_views: u64,
    pub local_hits: u64,
    pub local_rejections: u64,
    pub local_reject_missing: u64,
    pub local_reject_liquidity: u64,
    pub local_reject_other: u64,
    pub shared_views: u64,
    pub catchup_waits: u64,
    pub catchup_ready: u64,
    pub catchup_timeout: u64,
    pub local_misses: u64,
    pub rpc_fallbacks: u64,
    pub baseline_reads: u64,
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
            r.ready_since = None;
            r.retry_at = Instant::now();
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
        Some(
            Self::start(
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
            .expect("validated prewarm settings"),
        )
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
                r.ready_since = None;
            }
            r.request = request;
            r.touched = now;
            r.pinned |= pinned;
            if pinned {
                r.recent_until = now.checked_add(self.config.idle_ttl);
            }
            return;
        }
        if initial_keys(&request).len() > 100 {
            s.counters.budget_rejections = s.counters.budget_rejections.saturating_add(1);
            return;
        }
        if s.recipes.len() >= self.config.max_routes {
            let victim = s
                .recipes
                .iter()
                .filter(|(_, r)| {
                    !r.pinned
                        && (pinned
                            || (r.recent_until.is_none_or(|until| until <= now)
                                && now.saturating_duration_since(r.admitted)
                                    >= MIN_ROUTE_RESIDENCE.min(self.config.idle_ttl)))
                })
                .min_by_key(|(_, r)| (r.recent_until.is_some_and(|until| until > now), r.touched))
                .map(|(k, _)| *k);
            if let Some(victim) = victim {
                s.recipes.remove(&victim);
            } else {
                s.counters.admission_deferred = s.counters.admission_deferred.saturating_add(1);
                return;
            }
        }
        s.recipes.insert(
            request.scope,
            Recipe {
                required: initial_keys(&request),
                request,
                touched: now,
                admitted: now,
                pinned,
                ready_since: None,
                retry_at: now,
                baseline_started: None,
                recent_until: pinned
                    .then(|| now.checked_add(self.config.idle_ttl))
                    .flatten(),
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
    ) -> Result<(LocalView, bool), u8> {
        if !self.transport_current(s) {
            return Err(1);
        }
        if s.cache
            .progress_at
            .is_none_or(|at| at.elapsed() > self.max_age)
        {
            return Err(2);
        }
        let mut required = initial_keys(request);
        let mut covered = BTreeSet::new();
        let mut sources = BTreeSet::new();
        for (scope, recipe) in &s.recipes {
            if recipe.ready_since.is_some()
                && scope.target_mint() == request.scope.target_mint()
                && scope.pump_pool() == request.scope.pump_pool()
            {
                required.extend(&recipe.required);
                covered.extend(pair_keys(&recipe.request));
                sources.insert(*scope);
            }
        }
        if sources.is_empty() || !pair_keys(request).is_subset(&covered) || required.len() > 100 {
            return Err(if s.recipes.contains_key(&request.scope) {
                5
            } else {
                4
            });
        }
        if s.cache.completed < request.min_context_slot
            || head.saturating_sub(s.cache.completed) > self.max_lag
        {
            return Err(3);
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
            .ok_or(5)?;
        Ok((view, !sources.contains(&request.scope)))
    }
    fn record_view(
        s: &mut State,
        selected: Result<(LocalView, bool), u8>,
    ) -> Option<(u64, LocalView)> {
        match selected {
            Ok((view, shared)) => {
                s.counters.local_views = s.counters.local_views.saturating_add(1);
                if shared {
                    s.counters.shared_views = s.counters.shared_views.saturating_add(1);
                }
                Some((s.epoch, view))
            }
            Err(miss) => {
                s.counters.local_misses = s.counters.local_misses.saturating_add(1);
                let counter = match miss {
                    1 => &mut s.counters.miss_transport,
                    2 => &mut s.counters.miss_stale,
                    3 => &mut s.counters.miss_coverage,
                    4 => &mut s.counters.miss_scope,
                    _ => &mut s.counters.miss_dependencies,
                };
                *counter = counter.saturating_add(1);
                None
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
        Self::record_view(&mut s, selected)
    }
    /// Gives an already complete READY cohort a bounded chance to cross the event fence.
    /// Cold, incomplete, stale or disconnected state never waits. No RPC is used here.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub async fn view_after_catchup(
        &self,
        request: &MaterializationRequest,
        head: u64,
        budget: Duration,
    ) -> Option<(u64, LocalView)> {
        let budget = budget.min(Duration::from_millis(500));
        let started = Instant::now();
        let mut waiting_epoch = None;
        loop {
            {
                let mut s = self.state.write().expect("prewarm lock");
                if waiting_epoch.is_some_and(|epoch| epoch != s.epoch) {
                    return Self::record_view(&mut s, Err(1));
                }
                let selected = self.select_view(&s, request, head);
                if selected.is_ok() {
                    if waiting_epoch.is_some() {
                        s.counters.catchup_ready = s.counters.catchup_ready.saturating_add(1);
                    }
                    return Self::record_view(&mut s, selected);
                }
                let mut probe = request.clone();
                probe.min_context_slot = s.cache.completed;
                let can_wait = matches!(selected, Err(3))
                    && s.cache.completed < request.min_context_slot
                    && self.select_view(&s, &probe, head).is_ok();
                if !can_wait || started.elapsed() >= budget {
                    if can_wait && waiting_epoch.is_some() {
                        s.counters.catchup_timeout = s.counters.catchup_timeout.saturating_add(1);
                    }
                    return Self::record_view(&mut s, selected);
                }
                if waiting_epoch.is_none() {
                    waiting_epoch = Some(s.epoch);
                    s.counters.catchup_waits = s.counters.catchup_waits.saturating_add(1);
                }
            }
            tokio::time::sleep(
                budget
                    .saturating_sub(started.elapsed())
                    .min(Duration::from_millis(20)),
            )
            .await;
        }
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
                    r.ready_since = None;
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
        let s = self.state.read().expect("prewarm lock");
        let ready = if self.transport_current(&s)
            && s.cache
                .progress_at
                .is_some_and(|at| at.elapsed() <= self.max_age)
        {
            s.recipes
                .values()
                .filter(|r| r.ready_since.is_some())
                .count()
        } else {
            0
        };
        tracing::info!(counters=?s.counters, routes=s.recipes.len(), ready,
            accounts=s.cache.plan.accounts.len(), bytes=s.cache.bytes(), completed_slot=s.cache.completed,
            stream_healthy=self.transport_current(&s), "prewarm diagnostics");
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
                        } else if s.cache.bytes()>handle.config.max_bytes {s.reset(RepairReason::Bytes);}
                    }
                    Event::Completed{generation,slot}=>{
                        s.cache.completed(generation,slot,Instant::now());
                        s.cache.compact();
                    }
                }
            }
            Some(result)=results.recv()=>{
                in_flight=false;
                let mut s=handle.state.write().expect("prewarm lock");
                if result.epoch==s.epoch && s.recipes.get(&result.scope).is_some_and(|r|r.required==result.keys) {
                    let applied=result.result.and_then(|(slot,accounts)|s.cache.baseline(&result.keys,slot,accounts));
                    if let Err(error)=applied {
                        let class=materializer::classify_failure(&error);
                        if class==materializer::MaterializationFailureClass::RpcRateLimited {s.counters.baseline_rate_limited=s.counters.baseline_rate_limited.saturating_add(1);}
                        if class==materializer::MaterializationFailureClass::RpcMinContextSlot {s.counters.baseline_min_slot=s.counters.baseline_min_slot.saturating_add(1);}
                        s.counters.baseline_failures=s.counters.baseline_failures.saturating_add(1);
                        if let Some(r)=s.recipes.get_mut(&result.scope) {r.retry_at=Instant::now()+Duration::from_secs(5);}
                        tracing::warn!(failure_class=?class,"prewarm baseline unavailable; bounded background retry");
                    }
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
        maintain(&handle, &plans);
        // Inspect full local state without awaiting RPC or holding the cache lock.
        let checks = {
            let s = handle.state.read().expect("prewarm lock");
            s.recipes
                .iter()
                .filter_map(|(scope, r)| {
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
                }
                Err(error) => {
                    r.ready_since = None;
                    if let Some(missing) = error.downcast_ref::<MissingDependencies>() {
                        if r.required.len() + missing.0.len() <= 100 {
                            r.required.extend(&missing.0);
                            r.retry_at = Instant::now();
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
                    // Missing baseline only: ordinary healthy updates never cause polling RPC.
                    if s.cache
                        .view(
                            &r.required,
                            s.cache.completed,
                            handle.max_lag,
                            handle.max_age,
                            now,
                        )
                        .is_some()
                    {
                        return None;
                    }
                    Some((
                        *scope,
                        r.required.clone(),
                        s.cache.installation_floor(&r.required)?,
                        r.baseline_started,
                    ))
                })
                .min_by_key(|(_, _, _, started)| *started);
            next.map(|(scope, keys, floor, _)| {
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
    s.recipes.retain(|_, r| {
        r.pinned || now.saturating_duration_since(r.touched) < handle.config.idle_ttl
    });
    // At most one unacknowledged generation. Input hints coalesce while it installs.
    if s.cache.applied_generation != Some(s.cache.plan.generation) {
        return;
    }
    let mut union = BTreeSet::new();
    for r in s.recipes.values() {
        union.extend(&r.required);
    }
    if union.len() > handle.config.max_accounts {
        s.counters.budget_rejections = s.counters.budget_rejections.saturating_add(1);
        return;
    }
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

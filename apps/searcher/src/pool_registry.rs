//! Maintains supported pool relationships, snapshots, and freshness metadata.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    str::FromStr,
    time::Instant,
};

use arb_contracts::{Address, CandidateKey, MarketExecutionContext, TriggerVenue};
use arb_protocol_adapters::{
    meteora::{self, BinArraySnapshot, BitmapExtensionSnapshot, MeteoraPairSnapshot},
    pump::{PumpGlobalSnapshot, PumpPoolSnapshot},
    token,
};

use crate::{
    coverage::{self, CoverageError, CoveragePolicy, SUPPORT_ACCOUNT_ARRAY_RADIUS},
    material_event::SelectionMode,
    materializer::{
        MaterializationRequest, MaterializationScope, MaterializedRoute, PairMaterializationRef,
    },
    opportunity::{
        evaluate_direction_neutral_gap, DirectionNeutralGapEvaluation, OpportunitySelectionPolicy,
        OpportunitySummary, OpportunityWindow, VenuePrices,
    },
    rolling_metrics::{PumpMetrics, RecentTradeBook, RollingMetrics},
    swap_observation::SwapObservation,
    universe::{MarketUniverse, TokenUniverseEntry},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryHealth {
    Bootstrapping,
    Synced,
    Degraded,
    Recovering,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandidateContext {
    pub key: CandidateKey,
    pub source_slot: u64,
    pub pump_fee_bps: u32,
    pub meteora_fee_bps: u32,
    pub meteora_fee_rate: u128,
    pub pump_swap_count_10s: u64,
    pub pump_swap_count_1m: u64,
    pub pump_amplitude_1m_bps: u32,
    pub opportunity: OpportunitySummary,
    pub market: MarketExecutionContext,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct MaterialRouteSelection {
    pub key: CandidateKey,
    pub scope: MaterializationScope,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialRouteRejectionReason {
    TargetNotInUniverse,
    MissingPumpPool,
    MissingPumpFeeState,
    MissingMeteoraPair,
    MissingBothTrades,
    MissingPumpTrade,
    MissingMeteoraTrade,
    StaleTradePrice,
    NotionalMismatch,
    MissingMeteoraState,
    InvalidMeteoraFee,
    InsufficientObservedGap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MaterialRouteRejection {
    pub pump_pool: Option<Address>,
    pub meteora_pool: Option<Address>,
    pub reason: MaterialRouteRejectionReason,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaterialRouteEvaluation {
    pub selection: Option<MaterialRouteSelection>,
    pub rejections: Vec<MaterialRouteRejection>,
}

impl MaterialRouteEvaluation {
    fn rejected(
        pump_pool: Option<Address>,
        meteora_pool: Option<Address>,
        reason: MaterialRouteRejectionReason,
    ) -> Self {
        Self {
            selection: None,
            rejections: vec![MaterialRouteRejection {
                pump_pool,
                meteora_pool,
                reason,
            }],
        }
    }
}

/// Aggregate, address-free explanation of the registry's candidate pipeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateDiagnostics {
    pub health: RegistryHealth,
    pub latest_slot: u64,
    pub pump_global_present: bool,
    pub pump_pools: usize,
    pub pump_wsol_pools: usize,
    pub meteora_pairs: usize,
    pub meteora_wsol_pairs: usize,
    pub bin_array_pairs: usize,
    pub bin_arrays: usize,
    pub token_programs: usize,
    pub missing_token_program: usize,
    pub missing_meteora_pair: usize,
    pub joined_routes: usize,
    pub missing_bin_arrays: usize,
    pub missing_bitmap_extension: usize,
    pub empty_quote_window: usize,
    pub coverage_required_1: usize,
    pub coverage_required_2: usize,
    pub coverage_required_3: usize,
    pub coverage_required_4: usize,
    pub coverage_required_over_4: usize,
    pub coverage_over_policy: usize,
    pub coverage_over_capability: usize,
    pub invalid_meteora_fee: usize,
    pub executable_candidates: usize,
}

pub struct CandidateEvaluation {
    pub candidates: Vec<CandidateContext>,
    pub diagnostics: CandidateDiagnostics,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SwapObservationResult {
    Mapped(Address),
    Unmapped,
    Rejected,
}

/// Aggregate, address-free explanation of the observed-market Warm Set funnel.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WarmRouteDiagnostics {
    pub universe_mints: usize,
    pub universe_routes: usize,
    pub primary_pump_mints: usize,
    pub pump_trades_10s_pass_mints: usize,
    pub pump_trades_60s_pass_mints: usize,
    pub pump_last_trade_fresh_pass_mints: usize,
    pub pump_last_trade_hold_pass_mints: usize,
    pub pump_activity_eligible_mints: usize,
    pub routes_after_pump_activity: usize,
    pub retry_excluded_routes: usize,
    pub pump_price_present_routes: usize,
    pub meteora_price_present_routes: usize,
    pub both_prices_present_routes: usize,
    pub both_prices_fresh_routes: usize,
    pub comparable_notional_routes: usize,
    pub current_gap_at_or_above_start_routes: usize,
    pub opportunity_tracker_routes: usize,
    pub price_gap_valid_routes: usize,
    pub opportunity_retained_by_hold_routes: usize,
    pub opportunity_count_pass_routes: usize,
    pub average_duration_pass_routes: usize,
    pub opportunity_eligible_routes: usize,
    pub warm_eligible_mints: usize,
    pub warm_routes_returned: usize,
}

pub struct WarmRouteEvaluation {
    pub routes: Vec<CandidateKey>,
    pub diagnostics: WarmRouteDiagnostics,
}

pub struct PoolRegistry {
    coverage_policy: CoveragePolicy,
    health: RegistryHealth,
    latest_slot: u64,
    pump_global: Option<PumpGlobalSnapshot>,
    universe: MarketUniverse,
    pump_pools: HashMap<Address, PumpPoolSnapshot>,
    meteora_pairs: HashMap<Address, MeteoraPairSnapshot>,
    bin_arrays: HashMap<Address, BTreeMap<i64, BinArraySnapshot>>,
    bitmap_extensions: HashMap<Address, BitmapExtensionSnapshot>,
    token_programs: HashMap<Address, Address>,
    materialized_slots: HashMap<Address, u64>,
    materialized_keys: HashMap<Address, CandidateKey>,
    meteora_fee_rates: HashMap<Address, u128>,
    recent_trades: RecentTradeBook,
    rolling_metrics: Option<RollingMetrics>,
    opportunity_policy: OpportunitySelectionPolicy,
    opportunities: HashMap<CandidateKey, OpportunityWindow>,
}

impl Default for PoolRegistry {
    fn default() -> Self {
        Self::new(CoveragePolicy::default())
    }
}

impl PoolRegistry {
    #[must_use]
    pub fn new(coverage_policy: CoveragePolicy) -> Self {
        Self::new_with_metrics(coverage_policy, 0, Instant::now())
    }

    #[must_use]
    pub fn new_with_metrics(
        coverage_policy: CoveragePolicy,
        minimum_pump_quote_amount: u64,
        started_at: Instant,
    ) -> Self {
        Self::new_with_selection(
            coverage_policy,
            minimum_pump_quote_amount,
            started_at,
            OpportunitySelectionPolicy::default(),
        )
    }

    #[must_use]
    pub fn new_with_selection(
        coverage_policy: CoveragePolicy,
        minimum_pump_quote_amount: u64,
        started_at: Instant,
        opportunity_policy: OpportunitySelectionPolicy,
    ) -> Self {
        Self::new_with_selection_mode(
            coverage_policy,
            minimum_pump_quote_amount,
            started_at,
            opportunity_policy,
            SelectionMode::HistoricalSpam,
        )
    }

    #[must_use]
    pub fn new_with_selection_mode(
        coverage_policy: CoveragePolicy,
        minimum_pump_quote_amount: u64,
        started_at: Instant,
        opportunity_policy: OpportunitySelectionPolicy,
        selection_mode: SelectionMode,
    ) -> Self {
        Self {
            coverage_policy,
            health: RegistryHealth::Bootstrapping,
            latest_slot: 0,
            pump_global: None,
            universe: MarketUniverse::default(),
            pump_pools: HashMap::new(),
            meteora_pairs: HashMap::new(),
            bin_arrays: HashMap::new(),
            bitmap_extensions: HashMap::new(),
            token_programs: HashMap::new(),
            materialized_slots: HashMap::new(),
            materialized_keys: HashMap::new(),
            meteora_fee_rates: HashMap::new(),
            recent_trades: RecentTradeBook::default(),
            rolling_metrics: (selection_mode == SelectionMode::HistoricalSpam)
                .then(|| RollingMetrics::new(started_at, minimum_pump_quote_amount)),
            opportunity_policy,
            opportunities: HashMap::new(),
        }
    }

    #[must_use]
    pub fn coverage_policy(&self) -> CoveragePolicy {
        self.coverage_policy
    }

    #[must_use]
    pub fn latest_slot(&self) -> u64 {
        self.latest_slot
    }

    pub fn set_health(&mut self, health: RegistryHealth) {
        self.health = health;
    }

    #[must_use]
    pub fn health(&self) -> RegistryHealth {
        self.health
    }

    pub fn observe_slot(&mut self, slot: u64) {
        self.latest_slot = self.latest_slot.max(slot);
    }

    pub fn set_pump_global(&mut self, snapshot: PumpGlobalSnapshot) {
        if self
            .pump_global
            .as_ref()
            .is_none_or(|current| current.slot <= snapshot.slot)
        {
            self.pump_global = Some(snapshot);
        }
    }

    pub fn replace_universe(&mut self, universe: MarketUniverse) {
        self.universe = universe;
        self.pump_pools.clear();
        self.meteora_pairs.clear();
        self.bin_arrays.clear();
        self.bitmap_extensions.clear();
        self.token_programs.clear();
        self.materialized_slots.clear();
        self.materialized_keys.clear();
        self.meteora_fee_rates.clear();
        self.opportunities.clear();
    }

    #[must_use]
    pub fn universe(&self) -> &MarketUniverse {
        &self.universe
    }

    #[must_use]
    pub fn meteora_target_is_x(&self, pair: Address) -> Option<bool> {
        self.universe.meteora_target_is_x(pair)
    }

    #[must_use]
    pub fn meteora_bin_step(&self, pair: Address) -> Option<u16> {
        self.universe.meteora_bin_step(pair)
    }

    pub fn set_token_program(&mut self, mint: Address, program: Address) {
        if token::classify_owner(program).is_ok() {
            self.token_programs.insert(mint, program);
        }
    }

    #[must_use]
    pub fn has_token_program(&self, mint: Address) -> bool {
        self.token_programs.contains_key(&mint)
    }

    pub fn reset_rolling_metrics(&mut self, now: Instant) {
        self.recent_trades.reset();
        if let Some(metrics) = &mut self.rolling_metrics {
            metrics.reset(now);
        }
        self.opportunities.clear();
    }

    #[must_use]
    pub fn rolling_metrics_are_warm(&self, now: Instant) -> bool {
        self.rolling_metrics
            .as_ref()
            .is_none_or(|metrics| metrics.is_warm(now))
    }

    #[must_use]
    pub fn rolling_warmup_remaining(&self, now: Instant) -> std::time::Duration {
        self.rolling_metrics
            .as_ref()
            .map_or(std::time::Duration::ZERO, |metrics| {
                metrics.warmup_remaining(now)
            })
    }

    pub fn observe_swap(&mut self, observation: SwapObservation) -> SwapObservationResult {
        let observed_at = observation.ingress_observed_at();
        let pool = observation.pool();
        let target_is_x = self.universe.meteora_target_is_x(pool);
        if self
            .recent_trades
            .observe(&observation, target_is_x)
            .is_none()
        {
            return SwapObservationResult::Rejected;
        }
        let Some(target) = self.target_mint_for_pool(pool) else {
            return SwapObservationResult::Unmapped;
        };
        if let Some(metrics) = &mut self.rolling_metrics {
            let accepted = metrics.observe(observation, target_is_x).is_some();
            debug_assert!(accepted, "recent trade and rolling metric dedup must agree");
            self.refresh_target_opportunities(target, observed_at);
        }
        SwapObservationResult::Mapped(target)
    }

    /// Evaluates routes causally anchored to the pool that emitted a Material Event.
    #[must_use]
    pub fn evaluate_material_route_for_event(
        &self,
        target: Address,
        trigger_venue: TriggerVenue,
        trigger_pool: Address,
    ) -> MaterialRouteEvaluation {
        let Some(entry) = self.universe.entry(target) else {
            return MaterialRouteEvaluation::rejected(
                (trigger_venue == TriggerVenue::Pump).then_some(trigger_pool),
                (trigger_venue == TriggerVenue::Meteora).then_some(trigger_pool),
                MaterialRouteRejectionReason::TargetNotInUniverse,
            );
        };
        let pump_pools = match trigger_venue {
            TriggerVenue::Pump if entry.pump_pools.contains(&trigger_pool) => vec![trigger_pool],
            TriggerVenue::Pump => {
                return MaterialRouteEvaluation::rejected(
                    Some(trigger_pool),
                    None,
                    MaterialRouteRejectionReason::MissingPumpPool,
                );
            }
            TriggerVenue::Meteora => entry.pump_pools.clone(),
        };
        if pump_pools.is_empty() {
            return MaterialRouteEvaluation::rejected(
                None,
                (trigger_venue == TriggerVenue::Meteora).then_some(trigger_pool),
                MaterialRouteRejectionReason::MissingPumpPool,
            );
        }
        let meteora_pools = match trigger_venue {
            TriggerVenue::Meteora if entry.meteora_pairs.contains(&trigger_pool) => {
                vec![trigger_pool]
            }
            TriggerVenue::Meteora => {
                return MaterialRouteEvaluation::rejected(
                    None,
                    Some(trigger_pool),
                    MaterialRouteRejectionReason::MissingMeteoraPair,
                );
            }
            TriggerVenue::Pump => entry.meteora_pairs.clone(),
        };
        if meteora_pools.is_empty() {
            return MaterialRouteEvaluation::rejected(
                (trigger_venue == TriggerVenue::Pump).then_some(trigger_pool),
                None,
                MaterialRouteRejectionReason::MissingMeteoraPair,
            );
        }
        if self.pump_global.is_none() {
            return MaterialRouteEvaluation::rejected(
                (trigger_venue == TriggerVenue::Pump).then_some(trigger_pool),
                (trigger_venue == TriggerVenue::Meteora).then_some(trigger_pool),
                MaterialRouteRejectionReason::MissingPumpFeeState,
            );
        }
        // Material Event admission deliberately does not inspect recent trades,
        // derive an off-chain gap, or require already-materialized execution
        // state. The triggering pool is anchored here; Pump-triggered scopes
        // defer the final Meteora choice until current reserves can exclude
        // reserve-ineligible pools. The bounded materializer then validates current
        // accounts, fees and complete BinArray coverage.
        let key = pump_pools
            .into_iter()
            .flat_map(|pump_pool| {
                meteora_pools
                    .iter()
                    .copied()
                    .map(move |meteora_pool| CandidateKey {
                        target_mint: target,
                        pump_pool,
                        meteora_pool,
                    })
            })
            .min();
        let selection = key.map(|key| MaterialRouteSelection {
            key,
            scope: match trigger_venue {
                TriggerVenue::Pump => MaterializationScope::PumpAnchored {
                    target_mint: target,
                    pump_pool: key.pump_pool,
                },
                TriggerVenue::Meteora => MaterializationScope::Exact(key),
            },
        });
        MaterialRouteEvaluation {
            selection,
            rejections: Vec::new(),
        }
    }

    /// Evaluates all currently observed cross-venue routes for compatibility callers.
    ///
    /// Material Event scheduling uses `evaluate_material_route_for_event` so
    /// the trigger venue remains causally anchored.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn evaluate_material_route(
        &self,
        target: Address,
        preferred_pump_pool: Option<Address>,
        safety_buffer_bps: u32,
        minimum_net_gap_bps: u32,
        now: Instant,
    ) -> MaterialRouteEvaluation {
        let Some(entry) = self.universe.entry(target) else {
            return MaterialRouteEvaluation::rejected(
                preferred_pump_pool,
                None,
                MaterialRouteRejectionReason::TargetNotInUniverse,
            );
        };
        let Some(pump_pool) = preferred_pump_pool
            .filter(|pool| entry.pump_pools.contains(pool))
            .or_else(|| self.primary_pump(entry, now))
        else {
            return MaterialRouteEvaluation::rejected(
                None,
                None,
                MaterialRouteRejectionReason::MissingPumpPool,
            );
        };
        let Some(pump_global) = self.pump_global.as_ref() else {
            return MaterialRouteEvaluation::rejected(
                Some(pump_pool),
                None,
                MaterialRouteRejectionReason::MissingPumpFeeState,
            );
        };
        if entry.meteora_pairs.is_empty() {
            return MaterialRouteEvaluation::rejected(
                Some(pump_pool),
                None,
                MaterialRouteRejectionReason::MissingMeteoraPair,
            );
        }
        let pump_fee_bps = pump_global.fees.total_bps();
        let mut eligible = Vec::new();
        let mut rejections = Vec::new();
        for meteora_pool in &entry.meteora_pairs {
            let evaluation = evaluate_direction_neutral_gap(
                self.recent_trades.pump_prices(pump_pool),
                self.recent_trades.meteora_prices(*meteora_pool),
                now,
                self.opportunity_policy.tracker.maximum_price_age,
                self.opportunity_policy.tracker.maximum_notional_ratio_bps,
            );
            let Some(observed_gap_bps) = evaluation.valid_gap_bps() else {
                rejections.push(MaterialRouteRejection {
                    pump_pool: Some(pump_pool),
                    meteora_pool: Some(*meteora_pool),
                    reason: material_gap_rejection_reason(evaluation),
                });
                continue;
            };
            let Some(pair) = self.meteora_pairs.get(meteora_pool) else {
                rejections.push(MaterialRouteRejection {
                    pump_pool: Some(pump_pool),
                    meteora_pool: Some(*meteora_pool),
                    reason: MaterialRouteRejectionReason::MissingMeteoraState,
                });
                continue;
            };
            let (Ok(meteora_fee_rate), Ok(meteora_fee_bps)) = (
                pair.fee_parameters.total_rate(),
                pair.fee_parameters.total_bps_ceil(),
            ) else {
                rejections.push(MaterialRouteRejection {
                    pump_pool: Some(pump_pool),
                    meteora_pool: Some(*meteora_pool),
                    reason: MaterialRouteRejectionReason::InvalidMeteoraFee,
                });
                continue;
            };
            let required_gap_bps = pump_fee_bps
                .saturating_add(meteora_fee_bps)
                .saturating_add(safety_buffer_bps)
                .saturating_add(minimum_net_gap_bps);
            if observed_gap_bps < required_gap_bps {
                rejections.push(MaterialRouteRejection {
                    pump_pool: Some(pump_pool),
                    meteora_pool: Some(*meteora_pool),
                    reason: MaterialRouteRejectionReason::InsufficientObservedGap,
                });
                continue;
            }
            let key = CandidateKey {
                target_mint: target,
                pump_pool,
                meteora_pool: *meteora_pool,
            };
            let selection = MaterialRouteSelection {
                key,
                scope: MaterializationScope::Exact(key),
            };
            eligible.push((
                observed_gap_bps,
                std::cmp::Reverse(meteora_fee_rate),
                selection,
            ));
        }
        MaterialRouteEvaluation {
            selection: eligible
                .into_iter()
                .max()
                .map(|(_, _, selection)| selection),
            rejections,
        }
    }

    /// Selects the strongest currently observed route without retaining diagnostics.
    #[must_use]
    pub fn material_route(
        &self,
        target: Address,
        preferred_pump_pool: Option<Address>,
        safety_buffer_bps: u32,
        minimum_net_gap_bps: u32,
        now: Instant,
    ) -> Option<MaterialRouteSelection> {
        self.evaluate_material_route(
            target,
            preferred_pump_pool,
            safety_buffer_bps,
            minimum_net_gap_bps,
            now,
        )
        .selection
    }

    #[must_use]
    pub fn candidate_for_key(&self, key: CandidateKey) -> Option<CandidateContext> {
        if self.health != RegistryHealth::Synced || !self.is_materialized(key) {
            return None;
        }
        let global = self.pump_global.as_ref()?;
        let token_program = self.token_programs.get(&key.target_mint).copied()?;
        let pump = self.pump_pools.get(&key.pump_pool)?;
        let pair = self.meteora_pairs.get(&key.meteora_pool)?;
        if pump.base_mint != key.target_mint
            || pump.quote_mint != wsol_address()
            || target_mint_for_pair(pair) != Some(key.target_mint)
        {
            return None;
        }
        let coverage = coverage::plan(
            pair,
            self.bitmap_extensions.get(&key.meteora_pool),
            self.bin_arrays.get(&key.meteora_pool)?,
            self.coverage_policy,
        )
        .ok()?;
        let meteora_fee_rate = pair.fee_parameters.total_rate().ok()?;
        let meteora_fee_bps = pair.fee_parameters.total_bps_ceil().ok()?;
        let now = Instant::now();
        let pump_metrics = self.rolling_pump(key.pump_pool, now);
        let opportunity = self
            .opportunities
            .get(&key)
            .map_or_else(OpportunitySummary::default, |window| window.summary(now));
        Some(CandidateContext {
            key,
            source_slot: self
                .materialized_slots
                .get(&key.target_mint)
                .copied()
                .unwrap_or(self.latest_slot),
            pump_fee_bps: global.fees.total_bps(),
            meteora_fee_bps,
            meteora_fee_rate,
            pump_swap_count_10s: pump_metrics.swap_count_10s,
            pump_swap_count_1m: pump_metrics.swap_count_60s,
            pump_amplitude_1m_bps: pump_metrics.amplitude_bps,
            opportunity,
            market: self.market_context(
                token_program,
                pump,
                global,
                pair,
                coverage.provided_bin_arrays,
            ),
        })
    }

    pub fn expire_rolling_metrics(&mut self, now: Instant) -> BTreeSet<Address> {
        self.recent_trades.expire(now);
        let Some(metrics) = &mut self.rolling_metrics else {
            return BTreeSet::new();
        };
        let expired_pools = metrics.expire(now);
        let mut targets: BTreeSet<_> = expired_pools
            .into_iter()
            .filter_map(|pool| self.target_mint_for_pool(pool))
            .collect();
        targets.extend(self.opportunities.keys().map(|key| key.target_mint));
        for target in &targets {
            self.refresh_target_opportunities(*target, now);
        }
        targets
    }

    fn target_mint_for_pool(&self, pool: Address) -> Option<Address> {
        self.universe.target_for_pool(pool)
    }

    fn refresh_target_opportunities(&mut self, target: Address, now: Instant) {
        if self.rolling_metrics.is_none() {
            return;
        }
        let Some(entry) = self.universe.entry(target).cloned() else {
            return;
        };
        let Some(pump_pool) = self.primary_pump(&entry, now) else {
            return;
        };
        let pump_prices = self.rolling_pump_prices(pump_pool);
        for meteora_pool in entry.meteora_pairs {
            let key = CandidateKey {
                target_mint: target,
                pump_pool,
                meteora_pool,
            };
            let meteora_prices = self.rolling_meteora_prices(meteora_pool);
            self.opportunities.entry(key).or_default().refresh(
                pump_prices,
                meteora_prices,
                now,
                self.opportunity_policy.tracker,
            );
        }
        self.opportunities
            .retain(|key, _| key.target_mint != target || key.pump_pool == pump_pool);
    }

    fn primary_pump(&self, entry: &TokenUniverseEntry, now: Instant) -> Option<Address> {
        entry.pump_pools.iter().copied().max_by(|left, right| {
            compare_primary_pump(
                self.rolling_pump(*left, now),
                *left,
                self.rolling_pump(*right, now),
                *right,
            )
        })
    }

    fn rolling_pump(&self, pool: Address, now: Instant) -> PumpMetrics {
        self.rolling_metrics
            .as_ref()
            .map_or_else(PumpMetrics::default, |metrics| metrics.pump(pool, now))
    }

    fn rolling_pump_prices(&self, pool: Address) -> VenuePrices {
        self.rolling_metrics
            .as_ref()
            .map_or_else(VenuePrices::default, |metrics| metrics.pump_prices(pool))
    }

    fn rolling_meteora_prices(&self, pool: Address) -> VenuePrices {
        self.rolling_metrics
            .as_ref()
            .map_or_else(VenuePrices::default, |metrics| metrics.meteora_prices(pool))
    }

    fn rolling_meteora_swap_count(&self, pool: Address) -> u64 {
        self.rolling_metrics
            .as_ref()
            .map_or(0, |metrics| metrics.meteora_swap_count(pool))
    }

    fn pump_activity_is_eligible(&self, metrics: PumpMetrics) -> bool {
        metrics.swap_count_10s >= self.opportunity_policy.minimum_pump_trades_10s
            && metrics.swap_count_60s >= self.opportunity_policy.minimum_pump_trades_60s
            && metrics.last_trade_age_ms
                <= self
                    .opportunity_policy
                    .candidate_hold_duration
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX)
    }

    fn opportunity_is_eligible(&self, summary: OpportunitySummary) -> bool {
        self.opportunity_policy.retains_opportunity(summary)
            && summary.opportunity_start_count_60s
                >= self.opportunity_policy.minimum_opportunity_starts_60s
            && summary.average_started_opportunity_duration_ms_60s
                >= self
                    .opportunity_policy
                    .minimum_average_started_duration
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX)
    }

    pub fn upsert_pump(&mut self, snapshot: PumpPoolSnapshot, _now_ms: u64) {
        self.observe_slot(snapshot.slot);
        if snapshot.quote_mint == wsol_address() {
            self.universe
                .insert_pump(snapshot.address, snapshot.base_mint);
        }
        let replace = self
            .pump_pools
            .get(&snapshot.address)
            .is_none_or(|current| {
                (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
            });
        if replace {
            self.pump_pools.insert(snapshot.address, snapshot);
        }
    }

    /// Applies a live static-account update without promoting a cold universe
    /// route into execution state.
    pub fn observe_pump_snapshot(&mut self, snapshot: PumpPoolSnapshot, now_ms: u64) {
        let is_materialized = self.pump_pools.contains_key(&snapshot.address);
        self.observe_slot(snapshot.slot);
        if snapshot.quote_mint == wsol_address() {
            self.universe
                .insert_pump(snapshot.address, snapshot.base_mint);
        }
        if is_materialized {
            self.upsert_pump(snapshot, now_ms);
        }
    }

    pub fn upsert_meteora(&mut self, snapshot: MeteoraPairSnapshot, _now_ms: u64) {
        self.observe_slot(snapshot.slot);
        if let Some(target) = target_mint_for_pair(&snapshot) {
            self.universe.insert_meteora_with_side(
                snapshot.address,
                target,
                snapshot.token_x_mint == target,
                snapshot.fee_parameters.bin_step,
            );
        }
        if let Ok(fee_rate) = snapshot.fee_parameters.total_rate() {
            self.meteora_fee_rates.insert(snapshot.address, fee_rate);
        }
        let replace = self
            .meteora_pairs
            .get(&snapshot.address)
            .is_none_or(|current| {
                (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
            });
        if replace {
            self.meteora_pairs.insert(snapshot.address, snapshot);
        }
    }

    /// Applies a live pair update only to an already materialized route while
    /// keeping the compact relationship directory current for all pairs.
    pub fn observe_meteora_snapshot(&mut self, snapshot: MeteoraPairSnapshot, now_ms: u64) {
        let is_materialized = self.meteora_pairs.contains_key(&snapshot.address);
        self.observe_slot(snapshot.slot);
        if let Some(target) = target_mint_for_pair(&snapshot) {
            self.universe.insert_meteora_with_side(
                snapshot.address,
                target,
                snapshot.token_x_mint == target,
                snapshot.fee_parameters.bin_step,
            );
        }
        if let Ok(fee_rate) = snapshot.fee_parameters.total_rate() {
            self.meteora_fee_rates.insert(snapshot.address, fee_rate);
        }
        if is_materialized {
            self.upsert_meteora(snapshot, now_ms);
        }
    }

    pub fn upsert_bin_array(&mut self, snapshot: BinArraySnapshot) {
        self.observe_slot(snapshot.slot);
        let arrays = self.bin_arrays.entry(snapshot.lb_pair).or_default();
        let replace = arrays.get(&snapshot.index).is_none_or(|current| {
            (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
        });
        if replace {
            arrays.insert(snapshot.index, snapshot);
        }
    }

    pub fn upsert_bitmap_extension(&mut self, snapshot: BitmapExtensionSnapshot) {
        self.observe_slot(snapshot.slot);
        let replace = self
            .bitmap_extensions
            .get(&snapshot.lb_pair)
            .is_none_or(|current| {
                (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
            });
        if replace {
            self.bitmap_extensions.insert(snapshot.lb_pair, snapshot);
        }
    }

    /// Retains only support state covered by the current exact subscription.
    pub fn retain_support_accounts(&mut self, addresses: &[Address]) {
        let addresses: BTreeSet<_> = addresses.iter().copied().collect();
        self.bin_arrays.retain(|_, arrays| {
            arrays.retain(|_, array| addresses.contains(&array.address));
            !arrays.is_empty()
        });
        self.bitmap_extensions
            .retain(|_, bitmap| addresses.contains(&bitmap.address));
    }

    #[must_use]
    pub fn materialization_request(
        &self,
        scope: MaterializationScope,
    ) -> Option<MaterializationRequest> {
        let target_mint = scope.target_mint();
        let pump_pool = scope.pump_pool();
        let entry = self.universe.entry(target_mint)?;
        if !entry.pump_pools.contains(&pump_pool) {
            return None;
        }
        let meteora_pairs: Vec<_> = match scope {
            MaterializationScope::Exact(key) => {
                if !entry.meteora_pairs.contains(&key.meteora_pool) {
                    return None;
                }
                vec![key.meteora_pool]
            }
            MaterializationScope::PumpAnchored { .. } => entry.meteora_pairs.clone(),
        };
        Some(MaterializationRequest {
            scope,
            meteora_pairs: meteora_pairs
                .into_iter()
                .map(|address| PairMaterializationRef {
                    address,
                    swap_count_1m: self.rolling_meteora_swap_count(address),
                })
                .collect(),
            min_context_slot: self.latest_slot,
        })
    }

    pub fn apply_materialized_route(&mut self, route: MaterializedRoute) -> bool {
        let Some(entry) = self.universe.entry(route.target_mint) else {
            return false;
        };
        if !entry.pump_pools.contains(&route.pump.address)
            || !entry.meteora_pairs.contains(&route.meteora_pair.address)
            || target_mint_for_pair(&route.meteora_pair) != Some(route.target_mint)
        {
            return false;
        }
        self.evict_materialized_target(route.target_mint);
        self.observe_slot(route.context_slot);
        self.set_token_program(route.target_mint, route.target_token_program);
        self.materialized_slots
            .insert(route.target_mint, route.context_slot);
        self.materialized_keys.insert(
            route.target_mint,
            CandidateKey {
                target_mint: route.target_mint,
                pump_pool: route.pump.address,
                meteora_pool: route.meteora_pair.address,
            },
        );
        self.upsert_pump(route.pump, 0);
        let pair_address = route.meteora_pair.address;
        self.upsert_meteora(route.meteora_pair, 0);
        self.bin_arrays.insert(pair_address, route.bin_arrays);
        if let Some(bitmap) = route.bitmap_extension {
            self.bitmap_extensions.insert(pair_address, bitmap);
        }
        true
    }

    #[must_use]
    pub fn is_materialized(&self, key: CandidateKey) -> bool {
        self.materialized_keys.get(&key.target_mint) == Some(&key)
            && self.token_programs.contains_key(&key.target_mint)
            && self.pump_pools.contains_key(&key.pump_pool)
            && self.meteora_pairs.contains_key(&key.meteora_pool)
    }

    #[must_use]
    pub fn candidate_for_scope(&self, scope: MaterializationScope) -> Option<CandidateContext> {
        let key = self.materialized_keys.get(&scope.target_mint()).copied()?;
        if !scope.accepts(key) {
            return None;
        }
        self.candidate_for_key(key)
    }

    #[must_use]
    pub fn is_materialized_scope(&self, scope: MaterializationScope) -> bool {
        self.materialized_keys
            .get(&scope.target_mint())
            .copied()
            .is_some_and(|key| scope.accepts(key) && self.is_materialized(key))
    }

    #[must_use]
    pub fn is_materialized_pair(&self, pair: Address) -> bool {
        self.meteora_pairs.contains_key(&pair)
    }

    pub fn retain_materialized_routes(&mut self, routes: &BTreeSet<CandidateKey>) {
        let removed: Vec<_> = self
            .materialized_keys
            .iter()
            .filter_map(|(target, key)| (!routes.contains(key)).then_some(*target))
            .collect();
        for target in removed {
            self.evict_materialized_target(target);
        }
    }

    pub fn retain_materialized_scopes(&mut self, scopes: &BTreeSet<MaterializationScope>) {
        let removed: Vec<_> = self
            .materialized_keys
            .iter()
            .filter_map(|(target, key)| {
                (!scopes.iter().any(|scope| scope.accepts(*key))).then_some(*target)
            })
            .collect();
        for target in removed {
            self.evict_materialized_target(target);
        }
    }

    pub fn evict_materialized_target(&mut self, target: Address) {
        self.pump_pools.retain(|_, pool| pool.base_mint != target);
        let removed_pairs: BTreeSet<_> = self
            .meteora_pairs
            .iter()
            .filter_map(|(address, pair)| {
                (target_mint_for_pair(pair) == Some(target)).then_some(*address)
            })
            .collect();
        self.meteora_pairs
            .retain(|address, _| !removed_pairs.contains(address));
        self.bin_arrays
            .retain(|address, _| !removed_pairs.contains(address));
        self.bitmap_extensions
            .retain(|address, _| !removed_pairs.contains(address));
        self.token_programs.remove(&target);
        self.materialized_slots.remove(&target);
        self.materialized_keys.remove(&target);
    }

    /// Returns the cheap observed-trade ranking used to form the warm set.
    /// Execution accounts and `BinArrays` do not participate in this ordering.
    #[must_use]
    pub fn warm_routes(
        &self,
        now: Instant,
        excluded: &BTreeSet<CandidateKey>,
        limit: usize,
    ) -> Vec<CandidateKey> {
        self.evaluate_warm_routes(now, excluded, limit).routes
    }

    /// Builds the cheap Warm Set and an aggregate explanation of every gate.
    #[must_use]
    #[allow(clippy::too_many_lines)] // Keep the ordered, address-free funnel visible in one path.
    pub fn evaluate_warm_routes(
        &self,
        now: Instant,
        excluded: &BTreeSet<CandidateKey>,
        limit: usize,
    ) -> WarmRouteEvaluation {
        let mut diagnostics = WarmRouteDiagnostics::default();
        let mut routes = Vec::new();
        let maximum_pump_age_ms = self
            .opportunity_policy
            .maximum_pump_last_trade_age
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX);
        let candidate_hold_ms = self
            .opportunity_policy
            .candidate_hold_duration
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX);
        let minimum_average_duration_ms = self
            .opportunity_policy
            .minimum_average_started_duration
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX);
        for entry in self.universe.entries() {
            diagnostics.universe_mints = diagnostics.universe_mints.saturating_add(1);
            diagnostics.universe_routes = diagnostics
                .universe_routes
                .saturating_add(entry.meteora_pairs.len());
            let Some(pump_pool) = self.primary_pump(entry, now) else {
                continue;
            };
            diagnostics.primary_pump_mints = diagnostics.primary_pump_mints.saturating_add(1);
            let metrics = self.rolling_pump(pump_pool, now);
            if metrics.swap_count_10s < self.opportunity_policy.minimum_pump_trades_10s {
                continue;
            }
            diagnostics.pump_trades_10s_pass_mints =
                diagnostics.pump_trades_10s_pass_mints.saturating_add(1);
            if metrics.swap_count_60s < self.opportunity_policy.minimum_pump_trades_60s {
                continue;
            }
            diagnostics.pump_trades_60s_pass_mints =
                diagnostics.pump_trades_60s_pass_mints.saturating_add(1);
            if metrics.last_trade_age_ms <= maximum_pump_age_ms {
                diagnostics.pump_last_trade_fresh_pass_mints = diagnostics
                    .pump_last_trade_fresh_pass_mints
                    .saturating_add(1);
            }
            if metrics.last_trade_age_ms > candidate_hold_ms {
                continue;
            }
            diagnostics.pump_last_trade_hold_pass_mints = diagnostics
                .pump_last_trade_hold_pass_mints
                .saturating_add(1);
            debug_assert!(self.pump_activity_is_eligible(metrics));
            diagnostics.pump_activity_eligible_mints =
                diagnostics.pump_activity_eligible_mints.saturating_add(1);
            diagnostics.routes_after_pump_activity = diagnostics
                .routes_after_pump_activity
                .saturating_add(entry.meteora_pairs.len());
            let pump_prices = self.rolling_pump_prices(pump_pool);
            let mut best_route = None;
            for pair in &entry.meteora_pairs {
                let key = CandidateKey {
                    target_mint: entry.mint,
                    pump_pool,
                    meteora_pool: *pair,
                };
                if excluded.contains(&key) {
                    diagnostics.retry_excluded_routes =
                        diagnostics.retry_excluded_routes.saturating_add(1);
                    continue;
                }
                let gap = evaluate_direction_neutral_gap(
                    pump_prices,
                    self.rolling_meteora_prices(*pair),
                    now,
                    self.opportunity_policy.tracker.maximum_price_age,
                    self.opportunity_policy.tracker.maximum_notional_ratio_bps,
                );
                if gap.pump_trade_present() {
                    diagnostics.pump_price_present_routes =
                        diagnostics.pump_price_present_routes.saturating_add(1);
                }
                if gap.meteora_trade_present() {
                    diagnostics.meteora_price_present_routes =
                        diagnostics.meteora_price_present_routes.saturating_add(1);
                }
                if gap.pump_trade_present() && gap.meteora_trade_present() {
                    diagnostics.both_prices_present_routes =
                        diagnostics.both_prices_present_routes.saturating_add(1);
                }
                if gap.both_prices_fresh() {
                    diagnostics.both_prices_fresh_routes =
                        diagnostics.both_prices_fresh_routes.saturating_add(1);
                }
                if gap.comparable_notional() {
                    diagnostics.comparable_notional_routes =
                        diagnostics.comparable_notional_routes.saturating_add(1);
                }
                if gap
                    .observed_gap_bps()
                    .is_some_and(|bps| bps >= self.opportunity_policy.tracker.start_bps)
                {
                    diagnostics.current_gap_at_or_above_start_routes = diagnostics
                        .current_gap_at_or_above_start_routes
                        .saturating_add(1);
                }
                let Some(window) = self.opportunities.get(&key) else {
                    continue;
                };
                diagnostics.opportunity_tracker_routes =
                    diagnostics.opportunity_tracker_routes.saturating_add(1);
                let opportunity = window.summary(now);
                if opportunity.price_gap_valid {
                    diagnostics.price_gap_valid_routes =
                        diagnostics.price_gap_valid_routes.saturating_add(1);
                } else if self.opportunity_policy.retains_opportunity(opportunity) {
                    diagnostics.opportunity_retained_by_hold_routes = diagnostics
                        .opportunity_retained_by_hold_routes
                        .saturating_add(1);
                } else {
                    continue;
                }
                if opportunity.opportunity_start_count_60s
                    < self.opportunity_policy.minimum_opportunity_starts_60s
                {
                    continue;
                }
                diagnostics.opportunity_count_pass_routes =
                    diagnostics.opportunity_count_pass_routes.saturating_add(1);
                if opportunity.average_started_opportunity_duration_ms_60s
                    < minimum_average_duration_ms
                {
                    continue;
                }
                diagnostics.average_duration_pass_routes =
                    diagnostics.average_duration_pass_routes.saturating_add(1);
                debug_assert!(self.opportunity_is_eligible(opportunity));
                diagnostics.opportunity_eligible_routes =
                    diagnostics.opportunity_eligible_routes.saturating_add(1);
                let rank = WarmRouteRank {
                    key,
                    opportunity,
                    pump: metrics,
                    meteora_fee_rate: self
                        .meteora_fee_rates
                        .get(pair)
                        .copied()
                        .unwrap_or(u128::MAX),
                };
                if best_route.as_ref().is_none_or(|current| rank > *current) {
                    best_route = Some(rank);
                }
            }
            if let Some(route) = best_route {
                diagnostics.warm_eligible_mints = diagnostics.warm_eligible_mints.saturating_add(1);
                routes.push(route);
            }
        }
        routes.sort_unstable_by(|left, right| right.cmp(left));
        let routes: Vec<_> = routes
            .into_iter()
            .take(limit)
            .map(|rank| rank.key)
            .collect();
        diagnostics.warm_routes_returned = routes.len();
        WarmRouteEvaluation {
            routes,
            diagnostics,
        }
    }

    /// Builds executable candidates from synchronized supported pool state.
    ///
    /// # Panics
    ///
    /// Panics only if the compile-time pinned WSOL address is malformed.
    #[must_use]
    pub fn candidates(&self) -> Vec<CandidateContext> {
        self.evaluate_candidates().candidates
    }

    /// Builds candidates together with an address-free diagnostic snapshot.
    ///
    /// # Panics
    ///
    /// Panics only if the compile-time pinned WSOL address is malformed.
    #[must_use]
    pub fn evaluate_candidates(&self) -> CandidateEvaluation {
        self.evaluate_candidates_filtered(None)
    }

    /// Rebuilds only routes whose target mint is dirty.
    #[must_use]
    pub fn candidates_for_targets(&self, targets: &BTreeSet<Address>) -> Vec<CandidateContext> {
        self.evaluate_candidates_filtered(Some(targets)).candidates
    }

    /// Resolves the target mint for a tracked WSOL Meteora pair.
    #[must_use]
    pub fn target_mint_for_meteora_pair(&self, pair: Address) -> Option<Address> {
        self.universe.target_for_pool(pair)
    }

    /// Derives the exact Meteora support-account set for currently joined
    /// Pump/WSOL and Meteora/WSOL markets.
    #[must_use]
    pub fn support_account_addresses(&self) -> Vec<Address> {
        let wsol = wsol_address();
        let pump_targets: BTreeSet<_> = self
            .pump_pools
            .values()
            .filter(|pool| pool.quote_mint == wsol)
            .map(|pool| pool.base_mint)
            .collect();
        let mut addresses = BTreeSet::new();
        for pair in self.meteora_pairs.values() {
            let Some(target) = target_mint_for_pair(pair) else {
                continue;
            };
            if !pump_targets.contains(&target) {
                continue;
            }
            addresses.insert(meteora::bitmap_extension_address(pair.address));
            let active_index = meteora::bin_array_index(pair.active_id);
            // This is an ingestion overfetch set, not transaction-account
            // selection. The configured maximum drift plus both 16-bin quote
            // windows are proven to fit within this radius; Coverage Planner
            // later selects or rejects the complete transaction superset.
            for delta in 0..=SUPPORT_ACCOUNT_ARRAY_RADIUS {
                addresses.insert(meteora::bin_array_address(
                    pair.address,
                    active_index.saturating_sub(delta),
                ));
                addresses.insert(meteora::bin_array_address(
                    pair.address,
                    active_index.saturating_add(delta),
                ));
            }
        }
        addresses.into_iter().collect()
    }

    #[allow(clippy::too_many_lines)] // Keep the fail-closed join pipeline visible in one path.
    fn evaluate_candidates_filtered(
        &self,
        targets: Option<&BTreeSet<Address>>,
    ) -> CandidateEvaluation {
        let mut diagnostics = self.candidate_diagnostics();
        if self.health != RegistryHealth::Synced {
            return CandidateEvaluation {
                candidates: Vec::new(),
                diagnostics,
            };
        }
        let Some(global) = self.pump_global.clone() else {
            return CandidateEvaluation {
                candidates: Vec::new(),
                diagnostics,
            };
        };
        let wsol = wsol_address();
        let mut pumps_by_target: HashMap<Address, Vec<PumpPoolSnapshot>> = HashMap::new();
        for pump in self.pump_pools.values() {
            if pump.quote_mint != wsol {
                continue;
            }
            if targets.is_some_and(|targets| !targets.contains(&pump.base_mint)) {
                continue;
            }
            diagnostics.pump_wsol_pools = diagnostics.pump_wsol_pools.saturating_add(1);
            pumps_by_target
                .entry(pump.base_mint)
                .or_default()
                .push(pump.clone());
        }
        let mut pairs_by_target: HashMap<Address, Vec<MeteoraPairSnapshot>> = HashMap::new();
        for pair in self.meteora_pairs.values() {
            let Some(target) = target_mint_for_pair(pair) else {
                continue;
            };
            if targets.is_some_and(|targets| !targets.contains(&target)) {
                continue;
            }
            diagnostics.meteora_wsol_pairs = diagnostics.meteora_wsol_pairs.saturating_add(1);
            pairs_by_target
                .entry(target)
                .or_default()
                .push(pair.clone());
        }
        let now = Instant::now();
        let mut output = Vec::new();
        for (target, pump_pools) in pumps_by_target {
            let materialized_key = self.materialized_keys.get(&target).copied();
            let Some(token_program) = self.token_programs.get(&target).copied() else {
                diagnostics.missing_token_program =
                    diagnostics.missing_token_program.saturating_add(1);
                continue;
            };
            let Some(meteora_pairs) = pairs_by_target.get(&target) else {
                diagnostics.missing_meteora_pair =
                    diagnostics.missing_meteora_pair.saturating_add(1);
                continue;
            };
            let Some(pump) = pump_pools.into_iter().max_by(|left, right| {
                let left_selected =
                    materialized_key.is_some_and(|key| key.pump_pool == left.address);
                let right_selected =
                    materialized_key.is_some_and(|key| key.pump_pool == right.address);
                left_selected.cmp(&right_selected).then_with(|| {
                    compare_primary_pump(
                        self.rolling_pump(left.address, now),
                        left.address,
                        self.rolling_pump(right.address, now),
                        right.address,
                    )
                })
            }) else {
                continue;
            };
            let pump_metrics = self.rolling_pump(pump.address, now);
            let mut best_route: Option<SelectedMeteoraRoute> = None;
            for pair in meteora_pairs {
                if materialized_key.is_some_and(|key| pair.address != key.meteora_pool) {
                    continue;
                }
                diagnostics.joined_routes = diagnostics.joined_routes.saturating_add(1);
                let Some(known_arrays) = self.bin_arrays.get(&pair.address) else {
                    diagnostics.missing_bin_arrays =
                        diagnostics.missing_bin_arrays.saturating_add(1);
                    continue;
                };
                let coverage = match coverage::plan(
                    pair,
                    self.bitmap_extensions.get(&pair.address),
                    known_arrays,
                    self.coverage_policy,
                ) {
                    Ok(plan) => plan,
                    Err(CoverageError::BitmapExtensionUnavailable) => {
                        diagnostics.missing_bitmap_extension =
                            diagnostics.missing_bitmap_extension.saturating_add(1);
                        continue;
                    }
                    Err(CoverageError::NoInitializedBinArrayInQuoteWindow) => {
                        diagnostics.empty_quote_window =
                            diagnostics.empty_quote_window.saturating_add(1);
                        continue;
                    }
                    Err(
                        CoverageError::MissingRequiredBinArray | CoverageError::NoKnownBinArray,
                    ) => {
                        diagnostics.missing_bin_arrays =
                            diagnostics.missing_bin_arrays.saturating_add(1);
                        continue;
                    }
                    Err(CoverageError::ExceedsPolicyBudget { required, .. }) => {
                        record_coverage_count(&mut diagnostics, required);
                        diagnostics.coverage_over_policy =
                            diagnostics.coverage_over_policy.saturating_add(1);
                        continue;
                    }
                    Err(CoverageError::ExceedsExecutorCapability { required, .. }) => {
                        record_coverage_count(&mut diagnostics, required);
                        diagnostics.coverage_over_capability =
                            diagnostics.coverage_over_capability.saturating_add(1);
                        continue;
                    }
                };
                record_coverage_count(&mut diagnostics, coverage.required_count);
                let (Ok(meteora_fee_rate), Ok(meteora_fee_bps)) = (
                    pair.fee_parameters.total_rate(),
                    pair.fee_parameters.total_bps_ceil(),
                ) else {
                    diagnostics.invalid_meteora_fee =
                        diagnostics.invalid_meteora_fee.saturating_add(1);
                    continue;
                };
                let route = SelectedMeteoraRoute {
                    pair: pair.clone(),
                    provided_bin_arrays: coverage.provided_bin_arrays,
                    fee_rate: meteora_fee_rate,
                    fee_bps: meteora_fee_bps,
                    swap_count: self.rolling_meteora_swap_count(pair.address),
                };
                if best_route
                    .as_ref()
                    .is_none_or(|current| route.is_better_than(current))
                {
                    best_route = Some(route);
                }
            }
            let Some(route) = best_route else {
                continue;
            };
            let opportunity = self
                .opportunities
                .get(&CandidateKey {
                    target_mint: target,
                    pump_pool: pump.address,
                    meteora_pool: route.pair.address,
                })
                .map_or_else(OpportunitySummary::default, |window| window.summary(now));
            output.push(CandidateContext {
                key: CandidateKey {
                    target_mint: target,
                    pump_pool: pump.address,
                    meteora_pool: route.pair.address,
                },
                source_slot: self
                    .materialized_slots
                    .get(&target)
                    .copied()
                    .unwrap_or(self.latest_slot),
                pump_fee_bps: global.fees.total_bps(),
                meteora_fee_bps: route.fee_bps,
                meteora_fee_rate: route.fee_rate,
                pump_swap_count_10s: pump_metrics.swap_count_10s,
                pump_swap_count_1m: pump_metrics.swap_count_60s,
                pump_amplitude_1m_bps: pump_metrics.amplitude_bps,
                opportunity,
                market: self.market_context(
                    token_program,
                    &pump,
                    &global,
                    &route.pair,
                    route.provided_bin_arrays,
                ),
            });
        }
        diagnostics.executable_candidates = output.len();
        CandidateEvaluation {
            candidates: output,
            diagnostics,
        }
    }

    fn candidate_diagnostics(&self) -> CandidateDiagnostics {
        CandidateDiagnostics {
            health: self.health,
            latest_slot: self.latest_slot,
            pump_global_present: self.pump_global.is_some(),
            pump_pools: self.universe.pump_pool_count(),
            pump_wsol_pools: 0,
            meteora_pairs: self.universe.meteora_pair_count(),
            meteora_wsol_pairs: 0,
            bin_array_pairs: self.bin_arrays.len(),
            bin_arrays: self.bin_arrays.values().map(BTreeMap::len).sum(),
            token_programs: self.token_programs.len(),
            missing_token_program: 0,
            missing_meteora_pair: 0,
            joined_routes: 0,
            missing_bin_arrays: 0,
            missing_bitmap_extension: 0,
            empty_quote_window: 0,
            coverage_required_1: 0,
            coverage_required_2: 0,
            coverage_required_3: 0,
            coverage_required_4: 0,
            coverage_required_over_4: 0,
            coverage_over_policy: 0,
            coverage_over_capability: 0,
            invalid_meteora_fee: 0,
            executable_candidates: 0,
        }
    }

    fn market_context(
        &self,
        token_program: Address,
        pump: &PumpPoolSnapshot,
        global: &PumpGlobalSnapshot,
        pair: &MeteoraPairSnapshot,
        arrays: Vec<Address>,
    ) -> MarketExecutionContext {
        MarketExecutionContext {
            target_token_program: token_program,
            pump_is_cashback_coin: pump.is_cashback_coin,
            pump_global_config: global.address,
            pump_base_vault: pump.base_vault,
            pump_quote_vault: pump.quote_vault,
            pump_protocol_fee_recipient: global.protocol_fee_recipient,
            pump_buyback_fee_recipient: global.buyback_fee_recipient,
            pump_coin_creator: pump.coin_creator,
            meteora_bitmap_extension: self
                .bitmap_extensions
                .get(&pair.address)
                .map(|snapshot| snapshot.address),
            meteora_reserve_x: pair.reserve_x,
            meteora_reserve_y: pair.reserve_y,
            meteora_oracle: pair.oracle,
            meteora_bin_arrays: arrays,
        }
    }
}

struct SelectedMeteoraRoute {
    pair: MeteoraPairSnapshot,
    provided_bin_arrays: Vec<Address>,
    fee_rate: u128,
    fee_bps: u32,
    swap_count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct WarmRouteRank {
    key: CandidateKey,
    opportunity: OpportunitySummary,
    pump: PumpMetrics,
    meteora_fee_rate: u128,
}

impl Ord for WarmRouteRank {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.opportunity
            .opportunity_start_count_60s
            .cmp(&other.opportunity.opportunity_start_count_60s)
            .then_with(|| {
                self.opportunity
                    .current_opportunity
                    .cmp(&other.opportunity.current_opportunity)
            })
            .then_with(|| self.pump.swap_count_10s.cmp(&other.pump.swap_count_10s))
            .then_with(|| self.pump.swap_count_60s.cmp(&other.pump.swap_count_60s))
            .then_with(|| self.pump.amplitude_bps.cmp(&other.pump.amplitude_bps))
            .then_with(|| other.meteora_fee_rate.cmp(&self.meteora_fee_rate))
            .then_with(|| other.key.cmp(&self.key))
    }
}

impl PartialOrd for WarmRouteRank {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl SelectedMeteoraRoute {
    fn is_better_than(&self, other: &Self) -> bool {
        self.fee_rate < other.fee_rate
            || self.fee_rate == other.fee_rate
                && (self.swap_count > other.swap_count
                    || self.swap_count == other.swap_count
                        && self.pair.address < other.pair.address)
    }
}

fn compare_primary_pump(
    left: PumpMetrics,
    left_address: Address,
    right: PumpMetrics,
    right_address: Address,
) -> std::cmp::Ordering {
    left.swap_count_10s
        .cmp(&right.swap_count_10s)
        .then_with(|| left.swap_count_60s.cmp(&right.swap_count_60s))
        .then_with(|| left.quote_volume.cmp(&right.quote_volume))
        .then_with(|| left.latest_quote_reserve.cmp(&right.latest_quote_reserve))
        .then_with(|| right_address.cmp(&left_address))
}

fn record_coverage_count(diagnostics: &mut CandidateDiagnostics, required: usize) {
    match required {
        1 => diagnostics.coverage_required_1 = diagnostics.coverage_required_1.saturating_add(1),
        2 => diagnostics.coverage_required_2 = diagnostics.coverage_required_2.saturating_add(1),
        3 => diagnostics.coverage_required_3 = diagnostics.coverage_required_3.saturating_add(1),
        4 => diagnostics.coverage_required_4 = diagnostics.coverage_required_4.saturating_add(1),
        _ => {
            diagnostics.coverage_required_over_4 =
                diagnostics.coverage_required_over_4.saturating_add(1);
        }
    }
}

fn wsol_address() -> Address {
    Address::from_str("So11111111111111111111111111111111111111112")
        .expect("hard-coded WSOL mint must be valid")
}

fn material_gap_rejection_reason(
    evaluation: DirectionNeutralGapEvaluation,
) -> MaterialRouteRejectionReason {
    match (
        evaluation.pump_trade_present(),
        evaluation.meteora_trade_present(),
        evaluation.both_prices_fresh(),
        evaluation.comparable_notional(),
    ) {
        (false, false, _, _) => MaterialRouteRejectionReason::MissingBothTrades,
        (false, true, _, _) => MaterialRouteRejectionReason::MissingPumpTrade,
        (true, false, _, _) => MaterialRouteRejectionReason::MissingMeteoraTrade,
        (true, true, false, _) => MaterialRouteRejectionReason::StaleTradePrice,
        (true, true, true, false) => MaterialRouteRejectionReason::NotionalMismatch,
        (true, true, true, true) => {
            debug_assert!(false, "valid gap must not be classified as a rejection");
            MaterialRouteRejectionReason::InsufficientObservedGap
        }
    }
}

fn target_mint_for_pair(pair: &MeteoraPairSnapshot) -> Option<Address> {
    let wsol = wsol_address();
    if pair.token_x_mint == wsol {
        Some(pair.token_y_mint)
    } else if pair.token_y_mint == wsol {
        Some(pair.token_x_mint)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use crate::swap_observation::SwapEventId;
    use arb_protocol_adapters::pump::PumpSwapKind;
    use arb_protocol_adapters::{meteora::FeeParameters, pump};

    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn initialized_default_bitmap(indices: &[i64]) -> [u64; 16] {
        let mut bitmap = [0_u64; 16];
        for index in indices {
            let bit = usize::try_from(*index + 512).unwrap();
            bitmap[bit / 64] |= 1_u64 << (bit % 64);
        }
        bitmap
    }

    fn pump_observation(
        now: Instant,
        signature: String,
        ordinal: u32,
        pool: Address,
        quote_reserve: u64,
    ) -> SwapObservation {
        SwapObservation::Pump {
            slot: 100,
            ingress_observed_at: now,
            id: SwapEventId {
                signature,
                transaction_index: 0,
                event_ordinal: ordinal,
            },
            pool,
            kind: PumpSwapKind::Buy,
            base_amount: 10,
            quote_amount: 10,
            pool_quote_reserve_delta: 10,
            pool_base_token_reserves: 100,
            pool_quote_token_reserves: quote_reserve,
            virtual_quote_reserves: Some(0),
        }
    }

    fn normalized_replay_fixture(reverse: bool) -> PoolRegistry {
        normalized_replay_fixture_for_mode(reverse, SelectionMode::HistoricalSpam)
    }

    fn normalized_replay_fixture_for_mode(
        reverse: bool,
        selection_mode: SelectionMode,
    ) -> PoolRegistry {
        let mut registry = PoolRegistry::new_with_selection_mode(
            CoveragePolicy::default(),
            0,
            Instant::now(),
            OpportunitySelectionPolicy::default(),
            selection_mode,
        );
        let target = address(1);
        let wsol = wsol_address();
        let global = PumpGlobalSnapshot {
            address: address(2),
            slot: 10,
            fees: arb_protocol_adapters::pump::PumpFees {
                lp_fee_bps: 10,
                protocol_fee_bps: 5,
                creator_fee_bps: 5,
            },
            protocol_fee_recipient: address(3),
            buyback_fee_recipient: address(4),
        };
        let pump = PumpPoolSnapshot {
            address: address(5),
            slot: 10,
            local_sequence: 1,
            base_mint: target,
            quote_mint: wsol,
            base_vault: address(6),
            quote_vault: address(7),
            coin_creator: address(8),
            is_cashback_coin: false,
            virtual_quote_reserves: 0,
        };
        let pair = MeteoraPairSnapshot {
            address: address(9),
            slot: 11,
            local_sequence: 2,
            token_x_mint: target,
            token_y_mint: wsol,
            reserve_x: address(10),
            reserve_y: address(11),
            oracle: address(12),
            active_id: 7,
            bitmap: initialized_default_bitmap(&[0]),
            fee_parameters: FeeParameters {
                bin_step: 10,
                base_factor: 200,
                base_fee_power_factor: 0,
                variable_fee_control: 0,
                volatility_accumulator: 0,
            },
        };
        let array = BinArraySnapshot {
            address: address(13),
            slot: 11,
            local_sequence: 3,
            index: 0,
            lb_pair: address(9),
        };
        registry.set_health(RegistryHealth::Synced);
        registry.set_token_program(target, token::legacy_program_id());
        if reverse {
            registry.upsert_bin_array(array);
            registry.upsert_meteora(pair, 1_000);
            registry.upsert_pump(pump, 1_000);
            registry.set_pump_global(global);
        } else {
            registry.set_pump_global(global);
            registry.upsert_pump(pump, 1_000);
            registry.upsert_meteora(pair, 1_000);
            registry.upsert_bin_array(array);
        }
        registry.observe_slot(100);
        registry
    }

    #[test]
    fn unhealthy_registry_does_not_publish_candidates() {
        let registry = PoolRegistry::default();
        let evaluation = registry.evaluate_candidates();
        assert!(evaluation.candidates.is_empty());
        assert_eq!(evaluation.diagnostics.health, RegistryHealth::Bootstrapping);
        assert!(!evaluation.diagnostics.pump_global_present);
    }

    #[test]
    fn joins_matching_pump_and_meteora_pools() {
        let mut registry = PoolRegistry::default();
        let target = address(1);
        let wsol = Address::from_str("So11111111111111111111111111111111111111112").unwrap();
        registry.set_health(RegistryHealth::Synced);
        registry.set_token_program(target, token::legacy_program_id());
        registry.set_pump_global(PumpGlobalSnapshot {
            address: address(2),
            slot: 10,
            fees: arb_protocol_adapters::pump::PumpFees {
                lp_fee_bps: 10,
                protocol_fee_bps: 5,
                creator_fee_bps: 5,
            },
            protocol_fee_recipient: address(3),
            buyback_fee_recipient: address(4),
        });
        registry.upsert_pump(
            PumpPoolSnapshot {
                address: address(5),
                slot: 10,
                local_sequence: 1,
                base_mint: target,
                quote_mint: wsol,
                base_vault: address(6),
                quote_vault: address(7),
                coin_creator: address(8),
                is_cashback_coin: false,
                virtual_quote_reserves: 0,
            },
            1_000,
        );
        registry.upsert_meteora(
            MeteoraPairSnapshot {
                address: address(9),
                slot: 11,
                local_sequence: 2,
                token_x_mint: target,
                token_y_mint: wsol,
                reserve_x: address(10),
                reserve_y: address(11),
                oracle: address(12),
                active_id: 7,
                bitmap: initialized_default_bitmap(&[0]),
                fee_parameters: FeeParameters {
                    bin_step: 10,
                    base_factor: 200,
                    base_fee_power_factor: 0,
                    variable_fee_control: 0,
                    volatility_accumulator: 0,
                },
            },
            1_000,
        );
        registry.upsert_bin_array(BinArraySnapshot {
            address: address(13),
            slot: 11,
            local_sequence: 3,
            index: 0,
            lb_pair: address(9),
        });
        assert_eq!(registry.support_account_addresses().len(), 6);
        registry.observe_slot(100);
        let candidates = registry.candidates();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].key.target_mint, target);
        assert_eq!(candidates[0].source_slot, 100);
    }

    #[test]
    fn diagnostics_explain_incomplete_join_without_addresses() {
        let mut registry = PoolRegistry::default();
        let target = address(1);
        let wsol = Address::from_str("So11111111111111111111111111111111111111112").unwrap();
        registry.set_health(RegistryHealth::Synced);
        registry.set_pump_global(PumpGlobalSnapshot {
            address: address(2),
            slot: 10,
            fees: arb_protocol_adapters::pump::PumpFees {
                lp_fee_bps: 10,
                protocol_fee_bps: 5,
                creator_fee_bps: 5,
            },
            protocol_fee_recipient: address(3),
            buyback_fee_recipient: address(4),
        });
        registry.upsert_pump(
            PumpPoolSnapshot {
                address: address(5),
                slot: 10,
                local_sequence: 1,
                base_mint: target,
                quote_mint: wsol,
                base_vault: address(6),
                quote_vault: address(7),
                coin_creator: address(8),
                is_cashback_coin: false,
                virtual_quote_reserves: 0,
            },
            1_000,
        );

        let evaluation = registry.evaluate_candidates();
        assert!(evaluation.candidates.is_empty());
        assert_eq!(evaluation.diagnostics.pump_pools, 1);
        assert_eq!(evaluation.diagnostics.pump_wsol_pools, 1);
        assert_eq!(evaluation.diagnostics.missing_token_program, 1);
        assert_eq!(evaluation.diagnostics.missing_meteora_pair, 0);
    }

    #[test]
    fn over_budget_coverage_is_rejected_before_candidate_publication() {
        let mut registry = normalized_replay_fixture(false);
        registry.coverage_policy = CoveragePolicy::new(32, 2).unwrap();
        registry
            .meteora_pairs
            .get_mut(&address(9))
            .unwrap()
            .active_id = 35;
        for (index, byte) in [(-1, 14), (1, 15)] {
            registry.upsert_bin_array(BinArraySnapshot {
                address: address(byte),
                slot: 11,
                local_sequence: 4,
                index,
                lb_pair: address(9),
            });
        }

        let evaluation = registry.evaluate_candidates();
        assert!(evaluation.candidates.is_empty());
        assert_eq!(evaluation.diagnostics.coverage_required_3, 1);
        assert_eq!(evaluation.diagnostics.coverage_over_policy, 1);
    }

    #[test]
    fn unsupported_token_program_is_not_registered() {
        let mut registry = PoolRegistry::default();
        let mint = address(1);
        registry.set_token_program(mint, address(2));
        assert!(!registry.has_token_program(mint));
    }

    #[test]
    fn support_retention_prunes_old_arrays_and_bitmaps() {
        let pair = address(1);
        let retained = address(2);

        let mut registry = PoolRegistry::default();
        registry.upsert_bin_array(BinArraySnapshot {
            address: retained,
            slot: 1,
            local_sequence: 1,
            index: 0,
            lb_pair: pair,
        });
        registry.upsert_bin_array(BinArraySnapshot {
            address: address(3),
            slot: 1,
            local_sequence: 1,
            index: 1,
            lb_pair: pair,
        });
        registry.upsert_bitmap_extension(BitmapExtensionSnapshot {
            address: address(4),
            slot: 1,
            local_sequence: 1,
            lb_pair: pair,
            positive_bitmap: [[0; 8]; 12],
            negative_bitmap: [[0; 8]; 12],
        });

        registry.retain_support_accounts(&[retained]);
        assert_eq!(registry.bin_arrays[&pair].len(), 1);
        assert_eq!(registry.bin_arrays[&pair][&0].address, retained);
        assert!(registry.bitmap_extensions.is_empty());
    }

    #[test]
    fn target_evaluation_excludes_unrelated_mints() {
        let registry = PoolRegistry::default();
        let targets = BTreeSet::from([address(99)]);
        assert!(registry.candidates_for_targets(&targets).is_empty());
    }

    #[test]
    fn normalized_source_replay_orders_converge_to_the_same_registry_output() {
        let wss_order = normalized_replay_fixture(false);
        let yellowstone_order = normalized_replay_fixture(true);
        assert_eq!(wss_order.candidates(), yellowstone_order.candidates());
        assert_eq!(
            wss_order.support_account_addresses(),
            yellowstone_order.support_account_addresses()
        );
    }

    #[test]
    fn one_mint_selects_only_the_lowest_fee_executable_meteora_pool() {
        let mut registry = normalized_replay_fixture(false);
        let original_pair = registry.meteora_pairs[&address(9)].clone();
        let mut lower_fee_pair = original_pair;
        lower_fee_pair.address = address(20);
        lower_fee_pair.reserve_x = address(21);
        lower_fee_pair.reserve_y = address(22);
        lower_fee_pair.oracle = address(23);
        lower_fee_pair.fee_parameters.base_factor = 100;
        registry.upsert_meteora(lower_fee_pair, 1_001);
        registry.upsert_bin_array(BinArraySnapshot {
            address: address(24),
            slot: 12,
            local_sequence: 1,
            index: 0,
            lb_pair: address(20),
        });

        let candidates = registry.candidates();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].key.meteora_pool, address(20));
    }

    #[test]
    fn primary_pump_pool_uses_real_rolling_swap_activity() {
        let mut registry = normalized_replay_fixture(false);
        let mut active_pump = registry.pump_pools[&address(5)].clone();
        active_pump.address = address(30);
        active_pump.base_vault = address(31);
        active_pump.quote_vault = address(32);
        registry.upsert_pump(active_pump, 1_001);
        let now = Instant::now();
        for (signature, quote) in [("first", 100_u64), ("second", 110_u64)] {
            registry.observe_swap(pump_observation(
                now,
                signature.to_owned(),
                0,
                address(30),
                quote,
            ));
        }

        let candidates = registry.candidates();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].key.pump_pool, address(30));
        assert_eq!(candidates[0].pump_swap_count_1m, 2);
        assert_eq!(candidates[0].pump_amplitude_1m_bps, 1_000);
    }

    #[test]
    fn swap_observation_result_distinguishes_mapped_unmapped_and_rejected_events() {
        let mut registry = normalized_replay_fixture(false);
        let now = Instant::now();
        let mapped = pump_observation(now, "mapped".to_owned(), 0, address(5), 100);
        assert_eq!(
            registry.observe_swap(mapped.clone()),
            SwapObservationResult::Mapped(address(1))
        );
        assert_eq!(
            registry.observe_swap(mapped),
            SwapObservationResult::Rejected
        );
        assert_eq!(
            registry.observe_swap(pump_observation(
                now,
                "unmapped".to_owned(),
                0,
                address(99),
                100,
            )),
            SwapObservationResult::Unmapped
        );
    }

    #[test]
    fn material_event_mode_selects_an_anchored_route_without_trade_history_or_warmup() {
        let mut registry = normalized_replay_fixture_for_mode(false, SelectionMode::MaterialEvent);
        registry
            .universe
            .insert_meteora_with_side(address(10), address(1), true, 100);
        let now = Instant::now();
        assert!(registry.rolling_metrics.is_none());
        assert_eq!(
            registry.rolling_warmup_remaining(now),
            std::time::Duration::ZERO
        );
        assert!(registry
            .evaluate_warm_routes(now, &BTreeSet::new(), 10)
            .routes
            .is_empty());

        let selected = registry
            .evaluate_material_route_for_event(address(1), TriggerVenue::Pump, address(5))
            .selection
            .expect("structural route must not require either venue's trade history");
        assert_eq!(selected.key.pump_pool, address(5));
        assert_eq!(selected.key.meteora_pool, address(9));
        assert_eq!(
            selected.scope,
            MaterializationScope::PumpAnchored {
                target_mint: address(1),
                pump_pool: address(5),
            }
        );
        let pump_request = registry
            .materialization_request(selected.scope)
            .expect("Pump event must preflight every compatible Meteora pool");
        assert_eq!(pump_request.meteora_pairs.len(), 2);
        let meteora_triggered = registry
            .evaluate_material_route_for_event(address(1), TriggerVenue::Meteora, address(9))
            .selection
            .expect("Meteora-triggered structural route must remain anchored");
        assert_eq!(meteora_triggered.key.meteora_pool, address(9));
        assert_eq!(
            meteora_triggered.scope,
            MaterializationScope::Exact(meteora_triggered.key)
        );
        let meteora_request = registry
            .materialization_request(meteora_triggered.scope)
            .expect("Meteora event must retain its exact triggering pool");
        assert_eq!(meteora_request.meteora_pairs.len(), 1);
        assert_eq!(meteora_request.meteora_pairs[0].address, address(9));
        let invalid_trigger =
            registry.evaluate_material_route_for_event(address(1), TriggerVenue::Pump, address(99));
        assert_eq!(invalid_trigger.selection, None);
        assert_eq!(
            invalid_trigger.rejections[0].reason,
            MaterialRouteRejectionReason::MissingPumpPool
        );
        let historical = registry.evaluate_material_route(address(1), Some(address(5)), 0, 0, now);
        assert_eq!(historical.selection, None);
        assert_eq!(historical.rejections.len(), 2);
        assert!(historical.rejections.iter().all(|rejection| {
            rejection.pump_pool == Some(address(5))
                && rejection.reason == MaterialRouteRejectionReason::MissingBothTrades
        }));
        assert!(registry.opportunities.is_empty());
    }

    #[test]
    fn material_route_requires_fresh_gap_above_both_fees_and_buffer() {
        let mut registry = normalized_replay_fixture(false);
        let now = Instant::now();
        assert_eq!(
            registry.observe_swap(pump_observation(
                now,
                "pump-material".to_owned(),
                0,
                address(5),
                100,
            )),
            SwapObservationResult::Mapped(address(1))
        );
        assert_eq!(
            registry.observe_swap(SwapObservation::Meteora {
                slot: 101,
                ingress_observed_at: now,
                id: SwapEventId {
                    signature: "meteora-material".to_owned(),
                    transaction_index: 0,
                    event_ordinal: 0,
                },
                pool: address(9),
                kind: arb_protocol_adapters::meteora::MeteoraSwapKind::Swap2,
                start_bin_id: 0,
                end_bin_id: 0,
                swap_for_y: true,
                consumed_amount_in: 10,
                amount_out: 11,
                fee_bps: 0,
                mm_fee: 0,
                protocol_fee: 0,
                limit_order_fee: 0,
                host_fee: 0,
                fees_on_input: Some(true),
                fees_on_token_x: Some(true),
            }),
            SwapObservationResult::Mapped(address(1))
        );

        let selection = registry
            .material_route(address(1), Some(address(5)), 20, 0, now)
            .expect("fresh ten-percent gap must cover fixture fees");
        assert_eq!(selection.key.pump_pool, address(5));
        assert_eq!(selection.key.meteora_pool, address(9));
        let excessive_buffer = 10_000;
        let rejected = registry.evaluate_material_route(
            address(1),
            Some(address(5)),
            excessive_buffer,
            0,
            now,
        );
        assert_eq!(rejected.selection, None);
        assert_eq!(rejected.rejections.len(), 1);
        assert_eq!(
            rejected.rejections[0],
            MaterialRouteRejection {
                pump_pool: Some(address(5)),
                meteora_pool: Some(address(9)),
                reason: MaterialRouteRejectionReason::InsufficientObservedGap,
            }
        );
        assert!(registry
            .material_route(address(1), Some(address(5)), excessive_buffer, 0, now)
            .is_none());
        assert!(registry
            .material_route(
                address(1),
                Some(address(5)),
                0,
                0,
                now + std::time::Duration::from_secs(3),
            )
            .is_none());
    }

    #[test]
    #[allow(clippy::too_many_lines)] // End-to-end ranking fixture is clearer as one scenario.
    fn warm_set_requires_cross_venue_opportunity_and_ranks_recent_activity() {
        let wsol = wsol_address();
        let first_target = address(40);
        let second_target = address(41);
        let first_pool = address(42);
        let second_pool = address(43);
        let pumps = vec![
            pump::PumpPoolDirectorySnapshot {
                address: first_pool,
                base_mint: first_target,
                quote_mint: wsol,
            },
            pump::PumpPoolDirectorySnapshot {
                address: second_pool,
                base_mint: second_target,
                quote_mint: wsol,
            },
        ];
        let pairs = vec![
            meteora::MeteoraPairDirectorySnapshot {
                address: address(44),
                token_x_mint: first_target,
                token_y_mint: wsol,
                bin_step: 100,
            },
            meteora::MeteoraPairDirectorySnapshot {
                address: address(45),
                token_x_mint: second_target,
                token_y_mint: wsol,
                bin_step: 100,
            },
        ];
        let now = Instant::now();
        let policy = OpportunitySelectionPolicy {
            minimum_pump_trades_10s: 1,
            minimum_pump_trades_60s: 1,
            minimum_average_started_duration: std::time::Duration::ZERO,
            ..OpportunitySelectionPolicy::default()
        };
        let mut registry =
            PoolRegistry::new_with_selection(CoveragePolicy::default(), 0, now, policy);
        registry.replace_universe(MarketUniverse::from_directories(&pumps, &pairs, wsol));
        for (pool, target_offset, swaps) in
            [(first_pool, 0_u64, 3_u64), (second_pool, 1_u64, 2_u64)]
        {
            for sequence in 0..swaps {
                registry.observe_swap(pump_observation(
                    now,
                    format!("{target_offset}-{sequence}"),
                    sequence.try_into().unwrap(),
                    pool,
                    100 + sequence * 10,
                ));
            }
        }
        for (pair, ordinal) in [(address(44), 10_u32), (address(45), 11_u32)] {
            registry.observe_swap(SwapObservation::Meteora {
                slot: 1,
                ingress_observed_at: now,
                id: SwapEventId {
                    signature: format!("meteora-{ordinal}"),
                    transaction_index: 0,
                    event_ordinal: ordinal,
                },
                pool: pair,
                kind: arb_protocol_adapters::meteora::MeteoraSwapKind::Swap2,
                start_bin_id: 0,
                end_bin_id: 0,
                swap_for_y: true,
                consumed_amount_in: 10,
                amount_out: 11,
                fee_bps: 0,
                mm_fee: 0,
                protocol_fee: 0,
                limit_order_fee: 0,
                host_fee: 0,
                fees_on_input: Some(true),
                fees_on_token_x: Some(true),
            });
        }
        let evaluation = registry.evaluate_warm_routes(now, &BTreeSet::new(), 2);
        let routes = evaluation.routes;
        assert_eq!(
            routes
                .iter()
                .map(|route| route.target_mint)
                .collect::<Vec<_>>(),
            vec![first_target, second_target],
        );
        assert_eq!(evaluation.diagnostics.universe_mints, 2);
        assert_eq!(evaluation.diagnostics.universe_routes, 2);
        assert_eq!(evaluation.diagnostics.pump_trades_10s_pass_mints, 2);
        assert_eq!(evaluation.diagnostics.pump_trades_60s_pass_mints, 2);
        assert_eq!(evaluation.diagnostics.pump_last_trade_fresh_pass_mints, 2);
        assert_eq!(evaluation.diagnostics.both_prices_present_routes, 2);
        assert_eq!(evaluation.diagnostics.both_prices_fresh_routes, 2);
        assert_eq!(evaluation.diagnostics.comparable_notional_routes, 2);
        assert_eq!(
            evaluation.diagnostics.current_gap_at_or_above_start_routes,
            2
        );
        assert_eq!(evaluation.diagnostics.opportunity_eligible_routes, 2);
        assert_eq!(evaluation.diagnostics.warm_eligible_mints, 2);
        assert_eq!(evaluation.diagnostics.warm_routes_returned, 2);

        let held_at = now + std::time::Duration::from_secs(3);
        registry.expire_rolling_metrics(held_at);
        let held = registry.evaluate_warm_routes(held_at, &BTreeSet::new(), 2);
        assert_eq!(held.routes.len(), 2);
        assert_eq!(held.diagnostics.pump_last_trade_fresh_pass_mints, 0);
        assert_eq!(held.diagnostics.pump_last_trade_hold_pass_mints, 2);
        assert_eq!(held.diagnostics.both_prices_fresh_routes, 0);
        assert_eq!(held.diagnostics.opportunity_retained_by_hold_routes, 2);
    }
}

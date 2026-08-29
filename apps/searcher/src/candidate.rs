//! Produces eligible execution requests without exposing private ranking policy.

use std::collections::{BTreeSet, HashMap};

use arb_contracts::{Address, CandidateId, CandidateUpdate, ExecutionProfileId, SnapshotRef};

use crate::{opportunity::OpportunitySelectionPolicy, pool_registry::CandidateContext};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RankKey {
    opportunity_start_count_60s: u64,
    current_opportunity: bool,
    pump_swap_count_10s: u64,
    pump_swap_count_1m: u64,
    pump_amplitude_1m_bps: u32,
    meteora_fee_rate: u128,
    target_mint: Address,
}

impl Ord for RankKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.opportunity_start_count_60s
            .cmp(&other.opportunity_start_count_60s)
            .then_with(|| self.current_opportunity.cmp(&other.current_opportunity))
            .then_with(|| self.pump_swap_count_10s.cmp(&other.pump_swap_count_10s))
            .then_with(|| self.pump_swap_count_1m.cmp(&other.pump_swap_count_1m))
            .then_with(|| self.pump_amplitude_1m_bps.cmp(&other.pump_amplitude_1m_bps))
            .then_with(|| other.meteora_fee_rate.cmp(&self.meteora_fee_rate))
            .then_with(|| other.target_mint.cmp(&self.target_mint))
    }
}

impl PartialOrd for RankKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl From<&CandidateContext> for RankKey {
    fn from(context: &CandidateContext) -> Self {
        Self {
            opportunity_start_count_60s: context.opportunity.opportunity_start_count_60s,
            current_opportunity: context.opportunity.current_opportunity,
            pump_swap_count_10s: context.pump_swap_count_10s,
            pump_swap_count_1m: context.pump_swap_count_1m,
            pump_amplitude_1m_bps: context.pump_amplitude_1m_bps,
            meteora_fee_rate: context.meteora_fee_rate,
            target_mint: context.key.target_mint,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct RankedIndexEntry {
    key: RankKey,
    candidate_id: CandidateId,
}

pub struct RankedCandidateSet {
    entries: HashMap<CandidateId, RankedEntry>,
    index: BTreeSet<RankedIndexEntry>,
    next_version: u64,
    profile_id: ExecutionProfileId,
    ttl_slots: u64,
    max_total_fee_bps: u32,
    execution_gate: Option<ExecutionGatePolicy>,
    excluded_target_mints: BTreeSet<Address>,
    policy: OpportunitySelectionPolicy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExecutionGatePolicy {
    pub minimum_profit_bps: u32,
    pub safety_margin_bps: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RankingDiagnostics {
    pub input_candidates: usize,
    pub target_filtered: usize,
    pub fee_filtered: usize,
    pub activity_filtered: usize,
    pub opportunity_filtered: usize,
    pub execution_state_filtered: usize,
    pub edge_filtered: usize,
    pub eligible_candidates: usize,
}

#[derive(Clone)]
struct RankedEntry {
    context: CandidateContext,
    rank_key: RankKey,
    version: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ExecutionGateResult {
    Eligible,
    StateFiltered,
    EdgeFiltered,
}

impl RankedCandidateSet {
    #[must_use]
    pub fn new(
        profile_id: ExecutionProfileId,
        ttl_slots: u64,
        max_total_fee_bps: u32,
        execution_gate: Option<ExecutionGatePolicy>,
        excluded_target_mints: BTreeSet<Address>,
        policy: OpportunitySelectionPolicy,
    ) -> Self {
        Self {
            entries: HashMap::new(),
            index: BTreeSet::new(),
            next_version: 1,
            profile_id,
            ttl_slots,
            max_total_fee_bps,
            execution_gate,
            excluded_target_mints,
            policy,
        }
    }

    pub fn replace(&mut self, candidates: Vec<CandidateContext>) -> RankingDiagnostics {
        let previous = std::mem::take(&mut self.entries);
        self.index.clear();
        let diagnostics = self.insert_candidates(candidates, &previous);
        debug_assert_eq!(self.entries.len(), self.index.len());
        diagnostics
    }

    pub fn replace_targets(
        &mut self,
        targets: &BTreeSet<Address>,
        candidates: Vec<CandidateContext>,
    ) -> RankingDiagnostics {
        let mut previous = HashMap::new();
        let removed_ids: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| targets.contains(&entry.context.key.target_mint))
            .map(|(id, _)| *id)
            .collect();
        for id in removed_ids {
            if let Some(entry) = self.entries.remove(&id) {
                self.index.remove(&RankedIndexEntry {
                    key: entry.rank_key,
                    candidate_id: id,
                });
                previous.insert(id, entry);
            }
        }
        let diagnostics = self.insert_candidates(candidates, &previous);
        debug_assert_eq!(self.entries.len(), self.index.len());
        diagnostics
    }

    /// Refreshes the publication TTL without rescanning pools or changing rank.
    ///
    /// Returns `true` when at least one eligible entry advanced. A new version
    /// makes the latest-state publisher deliver the refreshed validity window.
    pub fn refresh_source_slot(&mut self, source_slot: u64) -> bool {
        let mut changed = false;
        let mut next_version = self.next_version;
        for entry in self.entries.values_mut() {
            if entry.context.source_slot < source_slot {
                entry.context.source_slot = source_slot;
                entry.version = next_version;
                next_version = next_version.saturating_add(1);
                changed = true;
            }
        }
        self.next_version = next_version;
        changed
    }

    fn insert_candidates(
        &mut self,
        candidates: Vec<CandidateContext>,
        previous: &HashMap<CandidateId, RankedEntry>,
    ) -> RankingDiagnostics {
        let input_candidates = candidates.len();
        let mut target_filtered = 0_usize;
        let mut fee_filtered = 0_usize;
        let mut activity_filtered = 0_usize;
        let mut opportunity_filtered = 0_usize;
        let mut execution_state_filtered = 0_usize;
        let mut edge_filtered = 0_usize;
        for context in candidates {
            if self
                .excluded_target_mints
                .contains(&context.key.target_mint)
            {
                target_filtered = target_filtered.saturating_add(1);
                continue;
            }
            let total_fee = context.pump_fee_bps.saturating_add(context.meteora_fee_bps);
            if total_fee > self.max_total_fee_bps {
                fee_filtered = fee_filtered.saturating_add(1);
                continue;
            }
            if context.pump_swap_count_10s < self.policy.minimum_pump_trades_10s
                || context.pump_swap_count_1m < self.policy.minimum_pump_trades_60s
            {
                activity_filtered = activity_filtered.saturating_add(1);
                continue;
            }
            let minimum_average_ms = self
                .policy
                .minimum_average_started_duration
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX);
            if self.policy.minimum_opportunity_starts_60s > 0
                && (!self.policy.retains_opportunity(context.opportunity)
                    || context.opportunity.opportunity_start_count_60s
                        < self.policy.minimum_opportunity_starts_60s
                    || context
                        .opportunity
                        .average_started_opportunity_duration_ms_60s
                        < minimum_average_ms)
            {
                opportunity_filtered = opportunity_filtered.saturating_add(1);
                continue;
            }
            let gate_result = self.execution_gate_result(&context, total_fee);
            execution_state_filtered = execution_state_filtered.saturating_add(usize::from(
                gate_result == ExecutionGateResult::StateFiltered,
            ));
            edge_filtered = edge_filtered.saturating_add(usize::from(
                gate_result == ExecutionGateResult::EdgeFiltered,
            ));
            if gate_result != ExecutionGateResult::Eligible {
                continue;
            }
            let id = context.key.id();
            let rank_key = RankKey::from(&context);
            let version = previous
                .get(&id)
                .filter(|entry| {
                    entry.rank_key == rank_key && same_publishable_context(&entry.context, &context)
                })
                .map_or_else(
                    || {
                        let version = self.next_version;
                        self.next_version = self.next_version.saturating_add(1);
                        version
                    },
                    |entry| entry.version,
                );
            let entry = RankedEntry {
                context,
                rank_key,
                version,
            };
            if let Some(displaced) = self.entries.insert(id, entry.clone()) {
                self.index.remove(&RankedIndexEntry {
                    key: displaced.rank_key,
                    candidate_id: id,
                });
            }
            self.index.insert(RankedIndexEntry {
                key: rank_key,
                candidate_id: id,
            });
        }
        RankingDiagnostics {
            input_candidates,
            target_filtered,
            fee_filtered,
            activity_filtered,
            opportunity_filtered,
            execution_state_filtered,
            edge_filtered,
            eligible_candidates: self.entries.len(),
        }
    }

    fn execution_gate_result(
        &self,
        context: &CandidateContext,
        total_fee_bps: u32,
    ) -> ExecutionGateResult {
        let Some(gate) = self.execution_gate else {
            return ExecutionGateResult::Eligible;
        };
        if !context.opportunity.price_gap_valid || !context.opportunity.current_opportunity {
            return ExecutionGateResult::StateFiltered;
        }
        let required_gap_bps = total_fee_bps
            .saturating_add(gate.minimum_profit_bps)
            .saturating_add(gate.safety_margin_bps);
        if context.opportunity.observed_gap_bps < required_gap_bps {
            ExecutionGateResult::EdgeFiltered
        } else {
            ExecutionGateResult::Eligible
        }
    }

    #[must_use]
    pub fn fresh_count(&self, observed_slot: u64) -> usize {
        self.entries
            .values()
            .filter(|entry| {
                entry.context.source_slot.saturating_add(self.ttl_slots) >= observed_slot
            })
            .count()
    }

    #[must_use]
    pub fn best(&self, now_unix_ms: u64, observed_slot: u64) -> Option<CandidateUpdate> {
        self.top(now_unix_ms, observed_slot, 1).into_iter().next()
    }

    #[must_use]
    pub fn top(&self, now_unix_ms: u64, observed_slot: u64, limit: usize) -> Vec<CandidateUpdate> {
        self.index
            .iter()
            .rev()
            .filter_map(|index| {
                let entry = self.entries.get(&index.candidate_id)?;
                (entry.context.source_slot.saturating_add(self.ttl_slots) >= observed_slot)
                    .then_some((index.candidate_id, entry))
            })
            .take(limit)
            .map(|(candidate_id, entry)| CandidateUpdate {
                candidate_id,
                candidate_version: entry.version,
                execution_profile_id: self.profile_id,
                key: entry.context.key,
                snapshot: SnapshotRef {
                    source_slot: entry.context.source_slot,
                    version: entry.version,
                    observed_at_unix_ms: now_unix_ms,
                },
                valid_until_slot: entry.context.source_slot.saturating_add(self.ttl_slots),
                market: entry.context.market.clone(),
            })
            .collect()
    }
}

fn same_publishable_context(left: &CandidateContext, right: &CandidateContext) -> bool {
    left.key == right.key
        && left.source_slot == right.source_slot
        && left.pump_fee_bps == right.pump_fee_bps
        && left.meteora_fee_bps == right.meteora_fee_bps
        && left.market == right.market
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opportunity::{OpportunityPolicy, OpportunitySummary};
    use arb_contracts::{CandidateKey, MarketExecutionContext};

    fn context(
        target: u8,
        route: u8,
        swaps: u64,
        amplitude: u32,
        fee_bps: u32,
        fee_rate: u128,
        opportunities: u64,
    ) -> CandidateContext {
        CandidateContext {
            key: CandidateKey {
                target_mint: Address::new([target; 32]),
                pump_pool: Address::new([route.saturating_add(1); 32]),
                meteora_pool: Address::new([route.saturating_add(2); 32]),
            },
            source_slot: 100,
            pump_fee_bps: 0,
            meteora_fee_bps: fee_bps,
            meteora_fee_rate: fee_rate,
            pump_swap_count_10s: swaps,
            pump_swap_count_1m: swaps,
            pump_amplitude_1m_bps: amplitude,
            opportunity: OpportunitySummary {
                price_gap_valid: true,
                current_opportunity: true,
                observed_gap_bps: 1_000,
                opportunity_start_count_60s: opportunities,
                opportunity_occupied_time_ms_60s: 100,
                average_started_opportunity_duration_ms_60s: 100,
                ..OpportunitySummary::default()
            },
            market: MarketExecutionContext {
                target_token_program: Address::new([10; 32]),
                pump_is_cashback_coin: false,
                pump_global_config: Address::new([11; 32]),
                pump_base_vault: Address::new([12; 32]),
                pump_quote_vault: Address::new([13; 32]),
                pump_protocol_fee_recipient: Address::new([14; 32]),
                pump_buyback_fee_recipient: Address::new([15; 32]),
                pump_coin_creator: Address::new([16; 32]),
                meteora_bitmap_extension: None,
                meteora_reserve_x: Address::new([17; 32]),
                meteora_reserve_y: Address::new([18; 32]),
                meteora_oracle: Address::new([19; 32]),
                meteora_bin_arrays: vec![Address::new([20; 32])],
            },
        }
    }

    fn set() -> RankedCandidateSet {
        RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            Some(ExecutionGatePolicy {
                minimum_profit_bps: 20,
                safety_margin_bps: 10,
            }),
            BTreeSet::new(),
            OpportunitySelectionPolicy {
                tracker: OpportunityPolicy::default(),
                minimum_pump_trades_10s: 2,
                minimum_pump_trades_60s: 2,
                maximum_pump_last_trade_age: std::time::Duration::from_secs(2),
                candidate_hold_duration: std::time::Duration::from_secs(15),
                minimum_opportunity_starts_60s: 1,
                minimum_average_started_duration: std::time::Duration::from_millis(50),
            },
        )
    }

    #[test]
    fn filters_fee_activity_and_opportunity_quality_before_ranking() {
        let mut ranked = set();
        let mut invalid_opportunity = context(3, 3, 10, 50, 20, 20, 1);
        invalid_opportunity.opportunity.price_gap_valid = false;
        let diagnostics = ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 20, 1),
            context(2, 2, 1, 1_000, 20, 20, 1),
            invalid_opportunity,
            context(4, 4, 10, 1_000, 600, 600, 1),
        ]);
        assert_eq!(diagnostics.eligible_candidates, 1);
        assert_eq!(diagnostics.activity_filtered, 1);
        assert_eq!(diagnostics.opportunity_filtered, 1);
        assert_eq!(diagnostics.fee_filtered, 1);
    }

    #[test]
    fn held_candidate_is_retained_by_observation_policy_but_not_published() {
        let mut ranked = set();
        let mut held = context(1, 1, 10, 1_000, 20, 20, 1);
        held.opportunity.price_gap_valid = false;
        held.opportunity.current_opportunity = false;
        held.opportunity.last_valid_gap_age_ms = 3_000;
        let diagnostics = ranked.replace(vec![held.clone()]);
        assert_eq!(diagnostics.eligible_candidates, 0);
        assert_eq!(diagnostics.execution_state_filtered, 1);

        held.opportunity.last_valid_gap_age_ms = 15_001;
        let diagnostics = ranked.replace(vec![held]);
        assert_eq!(diagnostics.eligible_candidates, 0);
        assert_eq!(diagnostics.opportunity_filtered, 1);
    }

    #[test]
    fn observed_gap_must_cover_fees_profit_and_safety_margin() {
        let mut ranked = set();
        let mut below = context(1, 1, 10, 1_000, 20, 20, 1);
        below.opportunity.observed_gap_bps = 49;
        let mut boundary = context(2, 2, 10, 1_000, 20, 20, 1);
        boundary.opportunity.observed_gap_bps = 50;
        let diagnostics = ranked.replace(vec![below, boundary]);
        assert_eq!(diagnostics.edge_filtered, 1);
        assert_eq!(diagnostics.eligible_candidates, 1);
        assert_eq!(
            ranked.best(1, 100).unwrap().key.target_mint,
            Address::new([2; 32])
        );
    }

    #[test]
    fn opportunity_count_precedes_current_activity_and_amplitude() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 100, 900, 20, 20, 1),
            context(2, 2, 2, 1_000, 20, 20, 2),
            context(3, 3, 3, 1_000, 20, 20, 2),
        ]);
        let top = ranked.top(1, 100, 3);
        assert_eq!(top[0].key.target_mint, Address::new([3; 32]));
        assert_eq!(top[1].key.target_mint, Address::new([2; 32]));
        assert_eq!(top[2].key.target_mint, Address::new([1; 32]));
    }

    #[test]
    fn lower_meteora_fee_wins_after_market_metrics_tie() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 30, 1),
            context(2, 2, 10, 1_000, 20, 20, 1),
        ]);
        assert_eq!(
            ranked.best(1, 100).unwrap().key.target_mint,
            Address::new([2; 32])
        );
    }

    #[test]
    fn stale_candidate_is_not_published() {
        let mut ranked = set();
        ranked.replace(vec![context(1, 1, 10, 1_000, 20, 20, 1)]);
        assert!(ranked.best(1, 133).is_none());
    }

    #[test]
    fn targeted_replace_preserves_unrelated_candidate_and_removes_target() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 20, 1),
            context(2, 2, 10, 1_000, 20, 20, 1),
        ]);
        ranked.replace_targets(&BTreeSet::from([Address::new([1; 32])]), Vec::new());
        let top = ranked.top(1, 100, 10);
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].key.target_mint, Address::new([2; 32]));
    }

    #[test]
    fn publication_is_bounded_to_requested_top_ten() {
        let mut ranked = set();
        ranked.replace(
            (2..=21)
                .map(|value| context(value, value, u64::from(value), 1_000, 20, 20, 1))
                .collect(),
        );
        assert_eq!(ranked.top(1, 100, 10).len(), 10);
        assert_eq!(ranked.fresh_count(100), 20);
    }

    #[test]
    fn publication_freshness_advances_without_changing_rank() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 20, 1),
            context(2, 2, 20, 1_000, 20, 20, 1),
        ]);
        let before = ranked.top(1, 100, 2);
        assert!(ranked.refresh_source_slot(110));
        assert!(!ranked.refresh_source_slot(110));
        let after = ranked.top(2, 141, 2);
        assert_eq!(after.len(), 2);
        assert_eq!(before[0].candidate_id, after[0].candidate_id);
        assert_ne!(before[0].candidate_version, after[0].candidate_version);
        assert_eq!(after[0].snapshot.source_slot, 110);
        assert_eq!(after[0].valid_until_slot, 142);
    }
}

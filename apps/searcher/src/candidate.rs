//! Produces eligible execution requests without exposing private ranking policy.

use std::collections::{BTreeSet, HashMap};

use arb_contracts::{Address, CandidateId, CandidateUpdate, ExecutionProfileId, SnapshotRef};

use crate::pool_registry::CandidateContext;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RankingPolicy {
    pub min_pump_swaps_1m: u64,
    pub min_pump_amplitude_1m_bps: u32,
    pub volatility_bucket_bps: [u32; 4],
}

impl RankingPolicy {
    #[must_use]
    pub fn volatility_bucket(self, amplitude_bps: u32) -> u8 {
        match self
            .volatility_bucket_bps
            .iter()
            .take_while(|boundary| amplitude_bps >= **boundary)
            .count()
        {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 3,
            _ => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RankKey {
    volatility_bucket: u8,
    pump_swap_count_1m: u64,
    pump_amplitude_1m_bps: u32,
    meteora_fee_rate: u128,
    target_mint: Address,
}

impl Ord for RankKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.volatility_bucket
            .cmp(&other.volatility_bucket)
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
    excluded_target_mints: BTreeSet<Address>,
    policy: RankingPolicy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RankingDiagnostics {
    pub input_candidates: usize,
    pub target_filtered: usize,
    pub fee_filtered: usize,
    pub activity_filtered: usize,
    pub amplitude_filtered: usize,
    pub eligible_candidates: usize,
}

#[derive(Clone)]
struct RankedEntry {
    context: CandidateContext,
    rank_key: RankKey,
    version: u64,
}

impl RankedCandidateSet {
    #[must_use]
    pub fn new(
        profile_id: ExecutionProfileId,
        ttl_slots: u64,
        max_total_fee_bps: u32,
        excluded_target_mints: BTreeSet<Address>,
        policy: RankingPolicy,
    ) -> Self {
        Self {
            entries: HashMap::new(),
            index: BTreeSet::new(),
            next_version: 1,
            profile_id,
            ttl_slots,
            max_total_fee_bps,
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
        let mut amplitude_filtered = 0_usize;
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
            if context.pump_swap_count_1m < self.policy.min_pump_swaps_1m {
                activity_filtered = activity_filtered.saturating_add(1);
                continue;
            }
            if context.pump_amplitude_1m_bps < self.policy.min_pump_amplitude_1m_bps {
                amplitude_filtered = amplitude_filtered.saturating_add(1);
                continue;
            }
            let id = context.key.id();
            let rank_key = RankKey {
                volatility_bucket: self.policy.volatility_bucket(context.pump_amplitude_1m_bps),
                pump_swap_count_1m: context.pump_swap_count_1m,
                pump_amplitude_1m_bps: context.pump_amplitude_1m_bps,
                meteora_fee_rate: context.meteora_fee_rate,
                target_mint: context.key.target_mint,
            };
            let version = previous
                .get(&id)
                .filter(|entry| entry.rank_key == rank_key && entry.context == context)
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
            amplitude_filtered,
            eligible_candidates: self.entries.len(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use arb_contracts::{CandidateKey, MarketExecutionContext};

    fn context(
        target: u8,
        route: u8,
        swaps: u64,
        amplitude: u32,
        fee_bps: u32,
        fee_rate: u128,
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
            pump_swap_count_1m: swaps,
            pump_amplitude_1m_bps: amplitude,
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
            BTreeSet::new(),
            RankingPolicy {
                min_pump_swaps_1m: 2,
                min_pump_amplitude_1m_bps: 100,
                volatility_bucket_bps: [200, 500, 1_000, 2_000],
            },
        )
    }

    #[test]
    fn filters_fee_activity_and_amplitude_before_ranking() {
        let mut ranked = set();
        let diagnostics = ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 20),
            context(2, 2, 1, 1_000, 20, 20),
            context(3, 3, 10, 50, 20, 20),
            context(4, 4, 10, 1_000, 600, 600),
        ]);
        assert_eq!(diagnostics.eligible_candidates, 1);
        assert_eq!(diagnostics.activity_filtered, 1);
        assert_eq!(diagnostics.amplitude_filtered, 1);
        assert_eq!(diagnostics.fee_filtered, 1);
    }

    #[test]
    fn bucket_precedes_swap_count_and_exact_amplitude() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 100, 900, 20, 20),
            context(2, 2, 2, 1_000, 20, 20),
            context(3, 3, 3, 1_000, 20, 20),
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
            context(1, 1, 10, 1_000, 20, 30),
            context(2, 2, 10, 1_000, 20, 20),
        ]);
        assert_eq!(
            ranked.best(1, 100).unwrap().key.target_mint,
            Address::new([2; 32])
        );
    }

    #[test]
    fn stale_candidate_is_not_published() {
        let mut ranked = set();
        ranked.replace(vec![context(1, 1, 10, 1_000, 20, 20)]);
        assert!(ranked.best(1, 133).is_none());
    }

    #[test]
    fn targeted_replace_preserves_unrelated_candidate_and_removes_target() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 20),
            context(2, 2, 10, 1_000, 20, 20),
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
                .map(|value| context(value, value, u64::from(value), 1_000, 20, 20))
                .collect(),
        );
        assert_eq!(ranked.top(1, 100, 10).len(), 10);
        assert_eq!(ranked.fresh_count(100), 20);
    }

    #[test]
    fn publication_freshness_advances_without_changing_rank() {
        let mut ranked = set();
        ranked.replace(vec![
            context(1, 1, 10, 1_000, 20, 20),
            context(2, 2, 20, 1_000, 20, 20),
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

//! Produces eligible execution requests without exposing private ranking policy.

use std::collections::{BTreeSet, HashMap};

use arb_contracts::{CandidateId, CandidateUpdate, ExecutionProfileId, SnapshotRef};

use crate::pool_registry::CandidateContext;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Priority(i128);

pub struct RankedCandidateSet {
    entries: HashMap<CandidateId, RankedEntry>,
    next_version: u64,
    profile_id: ExecutionProfileId,
    ttl_slots: u64,
    max_total_fee_bps: u32,
    excluded_target_mints: BTreeSet<arb_contracts::Address>,
    max_routes_per_target: usize,
    weights: ScoreWeights,
}

#[derive(Clone, Copy, Debug)]
pub struct ScoreWeights {
    pub activity: i128,
    pub movement: i128,
    pub fees: i128,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RankingDiagnostics {
    pub input_candidates: usize,
    pub target_filtered: usize,
    pub fee_filtered: usize,
    pub eligible_candidates: usize,
}

#[derive(Clone)]
struct RankedEntry {
    context: CandidateContext,
    priority: Priority,
    version: u64,
}

impl RankedCandidateSet {
    #[must_use]
    pub fn new(
        profile_id: ExecutionProfileId,
        ttl_slots: u64,
        max_total_fee_bps: u32,
        excluded_target_mints: BTreeSet<arb_contracts::Address>,
        max_routes_per_target: usize,
        weights: ScoreWeights,
    ) -> Self {
        Self {
            entries: HashMap::new(),
            next_version: 1,
            profile_id,
            ttl_slots,
            max_total_fee_bps,
            excluded_target_mints,
            max_routes_per_target,
            weights,
        }
    }

    pub fn replace(&mut self, candidates: Vec<CandidateContext>) -> RankingDiagnostics {
        let input_candidates = candidates.len();
        let mut target_filtered = 0_usize;
        let mut fee_filtered = 0_usize;
        let mut next = HashMap::with_capacity(candidates.len());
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
            let id = context.key.id();
            let priority = score(&context, self.weights);
            let version = self
                .entries
                .get(&id)
                .filter(|entry| {
                    entry.priority == priority && entry.context.source_slot == context.source_slot
                })
                .map_or_else(
                    || {
                        let version = self.next_version;
                        self.next_version = self.next_version.saturating_add(1);
                        version
                    },
                    |entry| entry.version,
                );
            next.insert(
                id,
                RankedEntry {
                    context,
                    priority,
                    version,
                },
            );
        }
        self.entries = next;
        RankingDiagnostics {
            input_candidates,
            target_filtered,
            fee_filtered,
            eligible_candidates: self.entries.len(),
        }
    }

    /// Replaces candidates for dirty target mints while preserving unrelated routes.
    pub fn replace_targets(
        &mut self,
        targets: &BTreeSet<arb_contracts::Address>,
        candidates: Vec<CandidateContext>,
    ) -> RankingDiagnostics {
        let input_candidates = candidates.len();
        let mut previous = HashMap::new();
        self.entries.retain(|id, entry| {
            if targets.contains(&entry.context.key.target_mint) {
                previous.insert(*id, entry.clone());
                false
            } else {
                true
            }
        });
        let mut target_filtered = 0_usize;
        let mut fee_filtered = 0_usize;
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
            let id = context.key.id();
            let priority = score(&context, self.weights);
            let version = previous
                .get(&id)
                .filter(|entry| {
                    entry.priority == priority && entry.context.source_slot == context.source_slot
                })
                .map_or_else(
                    || {
                        let version = self.next_version;
                        self.next_version = self.next_version.saturating_add(1);
                        version
                    },
                    |entry| entry.version,
                );
            self.entries.insert(
                id,
                RankedEntry {
                    context,
                    priority,
                    version,
                },
            );
        }
        RankingDiagnostics {
            input_candidates,
            target_filtered,
            fee_filtered,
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
        let mut entries: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                entry.context.source_slot.saturating_add(self.ttl_slots) >= observed_slot
            })
            .collect();
        entries.sort_unstable_by(|(left_id, left), (right_id, right)| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left_id.0.cmp(&right_id.0))
        });
        let mut routes_per_target = HashMap::new();
        let mut output = Vec::with_capacity(limit.min(entries.len()));
        for (candidate_id, entry) in entries {
            let target_count = routes_per_target
                .entry(entry.context.key.target_mint)
                .or_insert(0_usize);
            if *target_count >= self.max_routes_per_target {
                continue;
            }
            *target_count = target_count.saturating_add(1);
            output.push(CandidateUpdate {
                candidate_id: *candidate_id,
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
            });
            if output.len() == limit {
                break;
            }
        }
        output
    }
}

fn score(context: &CandidateContext, weights: ScoreWeights) -> Priority {
    let activity = i128::from(context.activity_count).saturating_mul(weights.activity);
    let movement = i128::from(context.active_bin_delta).saturating_mul(weights.movement);
    let fees = i128::from(context.pump_fee_bps.saturating_add(context.meteora_fee_bps))
        .saturating_mul(weights.fees);
    Priority(activity.saturating_add(movement).saturating_sub(fees))
}

#[cfg(test)]
mod tests {
    use arb_contracts::{Address, CandidateKey, MarketExecutionContext};

    use super::*;

    fn candidate(byte: u8, activity: u64, fee: u32) -> CandidateContext {
        candidate_route(byte, byte, activity, fee)
    }

    fn candidate_route(
        target_byte: u8,
        route_byte: u8,
        activity: u64,
        fee: u32,
    ) -> CandidateContext {
        CandidateContext {
            key: CandidateKey {
                target_mint: Address::new([target_byte; 32]),
                pump_pool: Address::new([route_byte.saturating_add(1); 32]),
                meteora_pool: Address::new([route_byte.saturating_add(2); 32]),
            },
            source_slot: 100,
            pump_fee_bps: fee,
            meteora_fee_bps: 0,
            activity_count: activity,
            active_bin_delta: 0,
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

    #[test]
    fn chooses_active_low_fee_candidate_and_filters_excessive_fee() {
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::new(),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        let diagnostics = set.replace(vec![candidate(1, 5, 20), candidate(30, 8, 600)]);
        assert_eq!(diagnostics.input_candidates, 2);
        assert_eq!(diagnostics.target_filtered, 0);
        assert_eq!(diagnostics.fee_filtered, 1);
        assert_eq!(diagnostics.eligible_candidates, 1);
        assert_eq!(
            set.best(10, 100).unwrap().key.target_mint,
            Address::new([1; 32])
        );
    }

    #[test]
    fn stable_input_keeps_candidate_version() {
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::new(),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        set.replace(vec![candidate(1, 5, 20)]);
        let first = set.best(10, 100).unwrap().candidate_version;
        set.replace(vec![candidate(1, 5, 20)]);
        assert_eq!(set.best(11, 100).unwrap().candidate_version, first);
    }

    #[test]
    fn stale_candidate_is_not_published() {
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::new(),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        set.replace(vec![candidate(1, 5, 20)]);
        assert!(set.best(10, 133).is_none());
        assert_eq!(set.fresh_count(133), 0);
    }

    #[test]
    fn targeted_replace_preserves_unrelated_routes_and_removes_stale_target() {
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::new(),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        set.replace(vec![candidate(1, 5, 20), candidate(30, 7, 20)]);
        let targets = BTreeSet::from([Address::new([1; 32])]);
        let diagnostics = set.replace_targets(&targets, Vec::new());
        assert_eq!(diagnostics.eligible_candidates, 1);
        assert_eq!(
            set.best(10, 100).unwrap().key.target_mint,
            Address::new([30; 32])
        );
    }

    #[test]
    fn top_candidates_are_ordered_and_bounded() {
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::new(),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        set.replace(vec![
            candidate(1, 5, 20),
            candidate(30, 9, 20),
            candidate(60, 7, 20),
        ]);
        let top = set.top(10, 100, 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].key.target_mint, Address::new([30; 32]));
        assert_eq!(top[1].key.target_mint, Address::new([60; 32]));
    }

    #[test]
    fn filters_excluded_target_before_ranking() {
        let excluded = Address::new([1; 32]);
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::from([excluded]),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        let diagnostics = set.replace(vec![candidate(1, 100, 1), candidate(30, 5, 20)]);
        assert_eq!(diagnostics.input_candidates, 2);
        assert_eq!(diagnostics.target_filtered, 1);
        assert_eq!(diagnostics.eligible_candidates, 1);
        assert_eq!(
            set.best(10, 100).unwrap().key.target_mint,
            Address::new([30; 32])
        );
    }

    #[test]
    fn limits_published_routes_per_target_without_reducing_global_limit() {
        let mut set = RankedCandidateSet::new(
            ExecutionProfileId(1),
            32,
            500,
            BTreeSet::new(),
            1,
            ScoreWeights {
                activity: 10,
                movement: 2,
                fees: 1,
            },
        );
        set.replace(vec![
            candidate_route(1, 1, 10, 20),
            candidate_route(1, 2, 9, 20),
            candidate_route(30, 30, 8, 20),
        ]);

        let top = set.top(10, 100, 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].key.target_mint, Address::new([1; 32]));
        assert_eq!(top[1].key.target_mint, Address::new([30; 32]));
    }
}

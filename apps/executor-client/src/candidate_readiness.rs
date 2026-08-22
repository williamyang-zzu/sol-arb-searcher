//! Identifies the account prerequisites shared by successive candidate versions.

use arb_contracts::{Address, CandidateUpdate};

/// The subset of a candidate that changes the trader-side readiness checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateReadinessKey {
    target_mint: Address,
    target_token_program: Address,
    pump_is_cashback_coin: bool,
}

impl CandidateReadinessKey {
    #[must_use]
    pub fn from_candidate(candidate: &CandidateUpdate) -> Self {
        Self {
            target_mint: candidate.key.target_mint,
            target_token_program: candidate.market.target_token_program,
            pump_is_cashback_coin: candidate.market.pump_is_cashback_coin,
        }
    }
}

/// Returns the newest candidate only when it has the prerequisites that were
/// just verified. This deliberately ignores candidate version and pool state:
/// those are consumed by transaction construction, not ATA readiness.
#[must_use]
pub fn latest_with_key(
    receiver: &tokio::sync::watch::Receiver<Option<CandidateUpdate>>,
    key: CandidateReadinessKey,
) -> Option<CandidateUpdate> {
    receiver
        .borrow()
        .as_ref()
        .filter(|candidate| CandidateReadinessKey::from_candidate(candidate) == key)
        .cloned()
}

#[cfg(test)]
mod tests {
    use arb_contracts::{CandidateKey, ExecutionProfileId, MarketExecutionContext, SnapshotRef};

    use super::*;

    fn candidate() -> CandidateUpdate {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 1,
                observed_at_unix_ms: 1,
            },
            valid_until_slot: 132,
            market: MarketExecutionContext {
                target_token_program: Address::new([4; 32]),
                pump_is_cashback_coin: false,
                pump_global_config: Address::new([5; 32]),
                pump_base_vault: Address::new([6; 32]),
                pump_quote_vault: Address::new([7; 32]),
                pump_protocol_fee_recipient: Address::new([8; 32]),
                pump_buyback_fee_recipient: Address::new([9; 32]),
                pump_coin_creator: Address::new([10; 32]),
                meteora_bitmap_extension: None,
                meteora_reserve_x: Address::new([11; 32]),
                meteora_reserve_y: Address::new([12; 32]),
                meteora_oracle: Address::new([13; 32]),
                meteora_bin_arrays: vec![Address::new([14; 32])],
            },
        }
    }

    #[test]
    fn slot_version_changes_reuse_readiness_but_dependency_changes_do_not() {
        let first = candidate();
        let key = CandidateReadinessKey::from_candidate(&first);

        let mut refreshed = first.clone();
        refreshed.candidate_version = 2;
        refreshed.snapshot.source_slot = 101;
        refreshed.snapshot.version = 2;
        refreshed.valid_until_slot = 133;
        assert_eq!(CandidateReadinessKey::from_candidate(&refreshed), key);

        refreshed.market.pump_is_cashback_coin = true;
        assert_ne!(CandidateReadinessKey::from_candidate(&refreshed), key);
    }

    #[test]
    fn returns_latest_version_only_for_the_verified_key() {
        let first = candidate();
        let key = CandidateReadinessKey::from_candidate(&first);
        let (_sender, receiver) = tokio::sync::watch::channel(Some(first.clone()));
        assert_eq!(latest_with_key(&receiver, key), Some(first));

        let different = CandidateReadinessKey {
            target_mint: Address::new([99; 32]),
            ..key
        };
        assert!(latest_with_key(&receiver, different).is_none());
    }
}

//! Selects the highest-ranked executable candidate after local feedback.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use arb_contracts::{Address, CandidateId, CandidateUpdate};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

pub const QUOTE_INCOMPLETE_COOLDOWN: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CandidateQuoteKey {
    pub id: CandidateId,
    pub bitmap_extension: Option<Address>,
    pub bin_arrays: Vec<Address>,
}

impl From<&CandidateUpdate> for CandidateQuoteKey {
    fn from(candidate: &CandidateUpdate) -> Self {
        Self {
            id: candidate.candidate_id,
            bitmap_extension: candidate.market.meteora_bitmap_extension,
            bin_arrays: candidate.market.meteora_bin_arrays.clone(),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CandidateStateKey {
    pub id: CandidateId,
    pub candidate_version: u64,
}

impl From<&CandidateUpdate> for CandidateStateKey {
    fn from(candidate: &CandidateUpdate) -> Self {
        Self {
            id: candidate.candidate_id,
            candidate_version: candidate.candidate_version,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CandidateRejection {
    QuoteIncomplete(CandidateQuoteKey),
    NoProfitableDirection(CandidateStateKey),
}

#[derive(Default)]
struct CandidateSelector {
    candidates: Vec<CandidateUpdate>,
    quote_rejected_until: HashMap<CandidateQuoteKey, Instant>,
    no_profit_rejected: HashSet<CandidateStateKey>,
}

impl CandidateSelector {
    fn replace(&mut self, candidates: Vec<CandidateUpdate>, now: Instant) {
        self.prune(now);
        self.candidates = candidates;
        self.no_profit_rejected.retain(|key| {
            self.candidates
                .iter()
                .any(|candidate| CandidateStateKey::from(candidate) == *key)
        });
    }

    fn reject(&mut self, rejection: CandidateRejection, now: Instant) -> bool {
        match rejection {
            CandidateRejection::QuoteIncomplete(key)
                if self
                    .candidates
                    .iter()
                    .any(|candidate| CandidateQuoteKey::from(candidate) == key) =>
            {
                self.quote_rejected_until
                    .insert(key, now + QUOTE_INCOMPLETE_COOLDOWN)
                    .is_none()
            }
            CandidateRejection::NoProfitableDirection(key)
                if self
                    .candidates
                    .iter()
                    .any(|candidate| CandidateStateKey::from(candidate) == key) =>
            {
                self.no_profit_rejected.insert(key)
            }
            CandidateRejection::QuoteIncomplete(_)
            | CandidateRejection::NoProfitableDirection(_) => false,
        }
    }

    fn selected(&mut self, now: Instant) -> Option<CandidateUpdate> {
        self.prune(now);
        self.candidates
            .iter()
            .find(|candidate| {
                !self
                    .quote_rejected_until
                    .contains_key(&CandidateQuoteKey::from(*candidate))
                    && !self
                        .no_profit_rejected
                        .contains(&CandidateStateKey::from(*candidate))
            })
            .cloned()
    }

    fn next_expiry(&self) -> Option<Instant> {
        self.quote_rejected_until.values().copied().min()
    }

    fn prune(&mut self, now: Instant) {
        self.quote_rejected_until.retain(|_, expiry| *expiry > now);
    }
}

pub async fn run(
    mut candidates: watch::Receiver<Vec<CandidateUpdate>>,
    mut rejections: mpsc::Receiver<CandidateRejection>,
    selected: watch::Sender<Option<CandidateUpdate>>,
) {
    let mut selector = CandidateSelector::default();
    selector.replace(candidates.borrow_and_update().clone(), Instant::now());
    loop {
        selected.send_replace(selector.selected(Instant::now()));
        let wake_at = selector
            .next_expiry()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(86_400));
        tokio::select! {
            changed = candidates.changed() => {
                if changed.is_err() {
                    break;
                }
                selector.replace(candidates.borrow_and_update().clone(), Instant::now());
            }
            rejection = rejections.recv() => {
                let Some(key) = rejection else {
                    break;
                };
                if selector.reject(key.clone(), Instant::now()) {
                    match key {
                        CandidateRejection::QuoteIncomplete(_) => tracing::info!(
                            cooldown_secs = QUOTE_INCOMPLETE_COOLDOWN.as_secs(),
                            "quote-incomplete candidate shape cooled"
                        ),
                        CandidateRejection::NoProfitableDirection(_) => tracing::info!(
                            "unprofitable candidate revision suppressed until state advances"
                        ),
                    }
                }
            }
            () = tokio::time::sleep_until(wake_at) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use arb_contracts::{
        Address, CandidateKey, ExecutionProfileId, MarketExecutionContext, SnapshotRef,
    };

    use super::*;

    fn candidate(byte: u8, version: u64) -> CandidateUpdate {
        let key = CandidateKey {
            target_mint: Address::new([byte; 32]),
            pump_pool: Address::new([byte.saturating_add(1); 32]),
            meteora_pool: Address::new([byte.saturating_add(2); 32]),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: version,
            execution_profile_id: ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version,
                observed_at_unix_ms: 1,
            },
            valid_until_slot: 110,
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
    fn rejects_one_revision_and_falls_back_in_rank_order() {
        let first = candidate(1, 1);
        let second = candidate(30, 1);
        let mut selector = CandidateSelector::default();
        let now = Instant::now();
        selector.replace(vec![first.clone(), second.clone()], now);
        assert_eq!(selector.selected(now), Some(first.clone()));
        assert!(selector.reject(
            CandidateRejection::QuoteIncomplete(CandidateQuoteKey::from(&first)),
            now
        ));
        assert_eq!(selector.selected(now), Some(second));
    }

    #[test]
    fn version_churn_does_not_bypass_quote_cooldown() {
        let first = candidate(1, 1);
        let mut selector = CandidateSelector::default();
        let now = Instant::now();
        selector.replace(vec![first.clone()], now);
        assert!(selector.reject(
            CandidateRejection::QuoteIncomplete(CandidateQuoteKey::from(&first)),
            now
        ));
        assert_eq!(selector.selected(now), None);

        let refreshed = candidate(1, 2);
        selector.replace(vec![refreshed], now);
        assert_eq!(selector.selected(now), None);
    }

    #[test]
    fn support_shape_change_or_expiry_restores_eligibility() {
        let first = candidate(1, 1);
        let mut selector = CandidateSelector::default();
        let now = Instant::now();
        selector.replace(vec![first.clone()], now);
        assert!(selector.reject(
            CandidateRejection::QuoteIncomplete(CandidateQuoteKey::from(&first)),
            now
        ));

        let mut changed = candidate(1, 2);
        changed.market.meteora_bin_arrays = vec![Address::new([99; 32])];
        selector.replace(vec![changed.clone()], now);
        assert_eq!(selector.selected(now), Some(changed));

        selector.replace(vec![first.clone()], now);
        assert_eq!(
            selector.selected(now + QUOTE_INCOMPLETE_COOLDOWN),
            Some(first)
        );
    }

    #[test]
    fn no_profit_rejection_blocks_only_the_exact_candidate_revision() {
        let first = candidate(1, 1);
        let mut selector = CandidateSelector::default();
        let now = Instant::now();
        selector.replace(vec![first.clone()], now);
        assert!(selector.reject(
            CandidateRejection::NoProfitableDirection(CandidateStateKey::from(&first)),
            now
        ));
        assert_eq!(selector.selected(now), None);

        let refreshed = candidate(1, 2);
        selector.replace(vec![refreshed.clone()], now);
        assert_eq!(selector.selected(now), Some(refreshed));
    }
}

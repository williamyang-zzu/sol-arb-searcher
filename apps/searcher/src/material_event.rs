//! Detects short-lived material market events without quoting an executable swap.

use std::{
    collections::HashMap,
    str::FromStr,
    time::{Duration, Instant},
};

use anyhow::{bail, Result};
use arb_contracts::{Address, TriggerId, TriggerVenue};
use arb_protocol_adapters::pump::PumpSwapKind;
use sha2::{Digest, Sha256};

use crate::swap_observation::{SwapEventId, SwapObservation};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionMode {
    MaterialEvent,
    HistoricalSpam,
}

impl FromStr for SelectionMode {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "material-event" => Ok(Self::MaterialEvent),
            "historical-spam" => Ok(Self::HistoricalSpam),
            _ => bail!("SEARCHER_SELECTION_MODE must be material-event or historical-spam"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MaterialEventPolicy {
    pub minimum_quote_lamports: u64,
    pub minimum_price_move_bps: u32,
    pub maximum_baseline_age: Duration,
    pub maximum_notional_ratio_bps: u32,
    /// Maximum age of each venue's observed trade during route admission.
    pub maximum_route_price_age: Duration,
    /// Maximum larger/smaller WSOL notional ratio across the two venues.
    pub maximum_route_notional_ratio_bps: u32,
    /// Extra headroom above both venue fees before a one-shot event is emitted.
    pub safety_buffer_bps: u32,
    /// Optional minimum net observed gap after fees and the safety buffer.
    pub minimum_net_gap_bps: u32,
    pub ttl: Duration,
    pub ttl_slots: u64,
}

impl MaterialEventPolicy {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.minimum_quote_lamports > 0
            && self.minimum_price_move_bps > 0
            && !self.maximum_baseline_age.is_zero()
            && self.maximum_notional_ratio_bps >= 10_000
            && !self.maximum_route_price_age.is_zero()
            && self.maximum_route_notional_ratio_bps >= 10_000
            && self.safety_buffer_bps <= 10_000
            && self.minimum_net_gap_bps <= 10_000
            && !self.ttl.is_zero()
            && self.ttl_slots > 0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MaterialTradeSide {
    Buy,
    Sell,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct BaselineKey {
    pool: Address,
    side: MaterialTradeSide,
}

#[derive(Clone, Copy, Debug)]
struct Baseline {
    price: RationalPrice,
    quote_lamports: u64,
    observed_at: Instant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RationalPrice {
    quote_atoms: u64,
    base_atoms: u64,
}

impl RationalPrice {
    const fn new(quote_atoms: u64, base_atoms: u64) -> Option<Self> {
        if quote_atoms == 0 || base_atoms == 0 {
            None
        } else {
            Some(Self {
                quote_atoms,
                base_atoms,
            })
        }
    }
}

#[derive(Clone, Debug)]
pub struct MaterialSignal {
    pub trigger_id: TriggerId,
    pub trigger_venue: TriggerVenue,
    pub target_mint: Address,
    pub trigger_pool: Address,
    pub trigger_slot: u64,
    pub observed_at: Instant,
    pub observed_at_unix_ms: u64,
    pub trigger_signature: String,
    pub trigger_trade_quote_lamports: u64,
    pub trigger_trade_side: MaterialTradeSide,
    pub price_move_bps: u32,
}

impl MaterialSignal {
    #[must_use]
    pub fn expired(&self, now: Instant, current_slot: u64, policy: MaterialEventPolicy) -> bool {
        now.saturating_duration_since(self.observed_at) >= policy.ttl
            || current_slot > self.trigger_slot.saturating_add(policy.ttl_slots)
    }
}

#[derive(Default)]
pub struct MaterialEventDetector {
    baselines: HashMap<BaselineKey, Baseline>,
}

#[derive(Debug, Default)]
pub struct MaterialEventEvaluation {
    pub amount_pass: bool,
    pub price_move_pass: bool,
    pub signal: Option<MaterialSignal>,
}

impl MaterialEventDetector {
    /// Observes one universe-mapped successful Swap and returns a material signal.
    ///
    /// The baseline is updated even when the event does not trigger. Pump uses
    /// its post-swap reserve ratio; Meteora uses same-direction user-effective
    /// execution price because the pinned event does not expose post-swap bins.
    pub fn observe(
        &mut self,
        target_mint: Address,
        observation: &SwapObservation,
        meteora_target_is_x: Option<bool>,
        observed_at_unix_ms: u64,
        policy: MaterialEventPolicy,
    ) -> Option<MaterialSignal> {
        self.evaluate(
            target_mint,
            observation,
            meteora_target_is_x,
            observed_at_unix_ms,
            policy,
        )
        .signal
    }

    pub fn evaluate(
        &mut self,
        target_mint: Address,
        observation: &SwapObservation,
        meteora_target_is_x: Option<bool>,
        observed_at_unix_ms: u64,
        policy: MaterialEventPolicy,
    ) -> MaterialEventEvaluation {
        debug_assert!(policy.is_valid());
        let Some(event) = normalized_event(observation, meteora_target_is_x) else {
            return MaterialEventEvaluation::default();
        };
        let amount_pass = event.quote_lamports >= policy.minimum_quote_lamports;
        let key = BaselineKey {
            pool: observation.pool(),
            side: event.side,
        };
        let Some(previous) = self.baselines.insert(
            key,
            Baseline {
                price: event.price,
                quote_lamports: event.quote_lamports,
                observed_at: observation.ingress_observed_at(),
            },
        ) else {
            return MaterialEventEvaluation {
                amount_pass,
                ..MaterialEventEvaluation::default()
            };
        };
        let baseline_is_comparable = observation
            .ingress_observed_at()
            .saturating_duration_since(previous.observed_at)
            <= policy.maximum_baseline_age
            && comparable_notional(
                previous.quote_lamports,
                event.quote_lamports,
                policy.maximum_notional_ratio_bps,
            );
        let price_move_bps = if baseline_is_comparable {
            relative_movement_bps(previous.price, event.price)
        } else {
            0
        };
        let price_move_pass =
            baseline_is_comparable && price_move_bps >= policy.minimum_price_move_bps;
        let signal = (amount_pass && price_move_pass).then(|| MaterialSignal {
            trigger_id: trigger_id(target_mint, observation.pool(), event.id),
            trigger_venue: event.venue,
            target_mint,
            trigger_pool: observation.pool(),
            trigger_slot: observation.slot(),
            observed_at: observation.ingress_observed_at(),
            observed_at_unix_ms,
            trigger_signature: event.id.signature.clone(),
            trigger_trade_quote_lamports: event.quote_lamports,
            trigger_trade_side: event.side,
            price_move_bps,
        });
        MaterialEventEvaluation {
            amount_pass,
            price_move_pass,
            signal,
        }
    }

    pub fn clear(&mut self) {
        self.baselines.clear();
    }
}

struct NormalizedEvent<'a> {
    id: &'a SwapEventId,
    venue: TriggerVenue,
    side: MaterialTradeSide,
    quote_lamports: u64,
    price: RationalPrice,
}

fn normalized_event(
    observation: &SwapObservation,
    meteora_target_is_x: Option<bool>,
) -> Option<NormalizedEvent<'_>> {
    match observation {
        SwapObservation::Pump {
            id,
            kind,
            quote_amount,
            pool_base_token_reserves,
            pool_quote_token_reserves,
            ..
        } => Some(NormalizedEvent {
            id,
            venue: TriggerVenue::Pump,
            side: match kind {
                PumpSwapKind::Buy => MaterialTradeSide::Buy,
                PumpSwapKind::Sell => MaterialTradeSide::Sell,
            },
            quote_lamports: *quote_amount,
            price: RationalPrice::new(*pool_quote_token_reserves, *pool_base_token_reserves)?,
        }),
        SwapObservation::Meteora {
            id,
            swap_for_y,
            consumed_amount_in,
            amount_out,
            ..
        } => {
            let target_is_x = meteora_target_is_x?;
            let (side, quote_atoms, base_atoms) = match (*swap_for_y, target_is_x) {
                (true, true) | (false, false) => {
                    (MaterialTradeSide::Sell, *amount_out, *consumed_amount_in)
                }
                (true, false) | (false, true) => {
                    (MaterialTradeSide::Buy, *consumed_amount_in, *amount_out)
                }
            };
            Some(NormalizedEvent {
                id,
                venue: TriggerVenue::Meteora,
                side,
                quote_lamports: quote_atoms,
                price: RationalPrice::new(quote_atoms, base_atoms)?,
            })
        }
    }
}

fn trigger_id(target: Address, pool: Address, id: &SwapEventId) -> TriggerId {
    let mut hasher = Sha256::new();
    hasher.update(target.to_bytes());
    hasher.update(pool.to_bytes());
    hasher.update(id.signature.as_bytes());
    hasher.update(id.transaction_index.to_le_bytes());
    hasher.update(id.event_ordinal.to_le_bytes());
    TriggerId(hasher.finalize().into())
}

fn comparable_notional(left: u64, right: u64, maximum_ratio_bps: u32) -> bool {
    let smaller = left.min(right);
    let larger = left.max(right);
    smaller > 0
        && u128::from(larger).saturating_mul(10_000)
            <= u128::from(smaller).saturating_mul(u128::from(maximum_ratio_bps))
}

fn relative_movement_bps(left: RationalPrice, right: RationalPrice) -> u32 {
    let left_cross = u128::from(left.quote_atoms).saturating_mul(u128::from(right.base_atoms));
    let right_cross = u128::from(right.quote_atoms).saturating_mul(u128::from(left.base_atoms));
    let (higher, lower) = if left_cross >= right_cross {
        (left_cross, right_cross)
    } else {
        (right_cross, left_cross)
    };
    if lower == 0 {
        return u32::MAX;
    }
    let value = higher.saturating_sub(lower);
    let bps = value
        .saturating_mul(10_000)
        .checked_div(lower)
        .unwrap_or(u128::MAX);
    u32::try_from(bps).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> MaterialEventPolicy {
        MaterialEventPolicy {
            minimum_quote_lamports: 50,
            minimum_price_move_bps: 700,
            maximum_baseline_age: Duration::from_secs(30),
            maximum_notional_ratio_bps: 20_000,
            maximum_route_price_age: Duration::from_secs(2),
            maximum_route_notional_ratio_bps: 20_000,
            safety_buffer_bps: 20,
            minimum_net_gap_bps: 0,
            ttl: Duration::from_secs(2),
            ttl_slots: 5,
        }
    }

    fn pump(now: Instant, ordinal: u32, quote: u64, quote_reserve: u64) -> SwapObservation {
        SwapObservation::Pump {
            slot: 100 + u64::from(ordinal),
            ingress_observed_at: now,
            id: SwapEventId {
                signature: format!("signature-{ordinal}"),
                transaction_index: u64::from(ordinal),
                event_ordinal: ordinal,
            },
            pool: Address::new([2; 32]),
            kind: PumpSwapKind::Buy,
            base_amount: 100,
            quote_amount: quote,
            pool_base_token_reserves: 1_000,
            pool_quote_token_reserves: quote_reserve,
        }
    }

    fn meteora(
        now: Instant,
        ordinal: u32,
        swap_for_y: bool,
        amount_in: u64,
        amount_out: u64,
    ) -> SwapObservation {
        SwapObservation::Meteora {
            slot: 200 + u64::from(ordinal),
            ingress_observed_at: now,
            id: SwapEventId {
                signature: format!("meteora-signature-{ordinal}"),
                transaction_index: u64::from(ordinal),
                event_ordinal: ordinal,
            },
            pool: Address::new([3; 32]),
            swap_for_y,
            consumed_amount_in: amount_in,
            amount_out,
        }
    }

    #[test]
    fn first_trade_establishes_baseline_and_large_followup_triggers() {
        let now = Instant::now();
        let mut detector = MaterialEventDetector::default();
        assert!(detector
            .observe(
                Address::new([1; 32]),
                &pump(now, 1, 50, 1_000),
                None,
                1,
                policy()
            )
            .is_none());
        let signal = detector
            .observe(
                Address::new([1; 32]),
                &pump(now + Duration::from_millis(1), 2, 60, 1_080),
                None,
                2,
                policy(),
            )
            .unwrap();
        assert_eq!(signal.trigger_venue, TriggerVenue::Pump);
        assert_eq!(signal.price_move_bps, 800);
    }

    #[test]
    fn rejects_small_stale_and_incomparable_followups() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        assert!(detector
            .observe(target, &pump(now, 1, 50, 1_000), None, 1, policy())
            .is_none());
        assert!(detector
            .observe(target, &pump(now, 2, 49, 1_100), None, 2, policy())
            .is_none());
        assert!(detector
            .observe(target, &pump(now, 3, 200, 1_200), None, 3, policy())
            .is_none());
        assert!(detector
            .observe(
                target,
                &pump(now + Duration::from_secs(31), 4, 100, 1_400),
                None,
                4,
                policy(),
            )
            .is_none());
    }

    #[test]
    fn amount_and_price_move_must_both_pass() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        detector.evaluate(target, &pump(now, 1, 50, 1_000), None, 1, policy());

        let small = detector.evaluate(target, &pump(now, 2, 49, 1_080), None, 2, policy());
        assert!(!small.amount_pass);
        assert!(small.price_move_pass);
        assert!(small.signal.is_none());

        let weak = detector.evaluate(target, &pump(now, 3, 50, 1_100), None, 3, policy());
        assert!(weak.amount_pass);
        assert!(!weak.price_move_pass);
        assert!(weak.signal.is_none());
    }

    #[test]
    fn meteora_buy_and_sell_use_wsol_per_token_without_reciprocal_inversion() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();

        assert!(detector
            .observe(
                target,
                &meteora(now, 1, true, 100, 100),
                Some(true),
                1,
                policy()
            )
            .is_none());
        let sell = detector
            .observe(
                target,
                &meteora(now, 2, true, 100, 108),
                Some(true),
                2,
                policy(),
            )
            .unwrap();
        assert_eq!(sell.trigger_venue, TriggerVenue::Meteora);
        assert_eq!(sell.price_move_bps, 800);

        assert!(detector
            .observe(
                target,
                &meteora(now, 3, false, 100, 100),
                Some(true),
                3,
                policy()
            )
            .is_none());
        let buy = detector
            .observe(
                target,
                &meteora(now, 4, false, 108, 100),
                Some(true),
                4,
                policy(),
            )
            .unwrap();
        assert_eq!(buy.trigger_venue, TriggerVenue::Meteora);
        assert_eq!(buy.price_move_bps, 800);
    }

    #[test]
    fn distinct_events_for_one_token_receive_distinct_trigger_ids() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        detector.observe(target, &pump(now, 1, 50, 1_000), None, 1, policy());
        let first = detector
            .observe(target, &pump(now, 2, 50, 1_080), None, 2, policy())
            .unwrap();
        let second = detector
            .observe(target, &pump(now, 3, 50, 1_160), None, 3, policy())
            .unwrap();
        assert_ne!(first.trigger_id, second.trigger_id);
    }

    #[test]
    fn signal_expires_by_time_or_slot() {
        let now = Instant::now();
        let signal = MaterialSignal {
            trigger_id: TriggerId([1; 32]),
            trigger_venue: TriggerVenue::Pump,
            target_mint: Address::new([2; 32]),
            trigger_pool: Address::new([3; 32]),
            trigger_slot: 10,
            observed_at: now,
            observed_at_unix_ms: 1,
            trigger_signature: "signature".to_owned(),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_trade_side: MaterialTradeSide::Buy,
            price_move_bps: 700,
        };
        assert!(!signal.expired(now + Duration::from_millis(1_999), 15, policy()));
        assert!(signal.expired(now + Duration::from_secs(2), 15, policy()));
        assert!(signal.expired(now, 16, policy()));
    }
}

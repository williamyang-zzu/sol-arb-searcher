//! Detects short-lived material market events without quoting an executable swap.

use std::{str::FromStr, time::Instant};

use anyhow::{bail, Result};
use arb_contracts::{Address, TriggerId, TriggerVenue};
use arb_protocol_adapters::pump::PumpSwapKind;
use sha2::{Digest, Sha256};

use crate::swap_observation::{SwapEventId, SwapObservation};

const BASIS_POINTS: u128 = 10_000;
const METEORA_PRICE_SCALE: u128 = 1_u128 << 64;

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
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeteoraMaterialContext {
    pub target_is_x: bool,
    pub bin_step: u16,
}

impl MaterialEventPolicy {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.minimum_quote_lamports > 0 && self.minimum_price_move_bps > 0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MaterialTradeSide {
    Buy,
    Sell,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RationalPrice {
    quote_atoms: u128,
    base_atoms: u128,
}

impl RationalPrice {
    const fn new(quote_atoms: u128, base_atoms: u128) -> Option<Self> {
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
    pub ready_at: Instant,
    pub reason: arb_contracts::TriggerReason,
    pub evidence: arb_contracts::TriggerEvidence,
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
    pub price_move_bps: Option<u32>,
}

impl MaterialSignal {
    #[must_use]
    pub fn priority(&self) -> (u8, u64) {
        self.reason
            .priority(self.trigger_trade_quote_lamports, self.price_move_bps)
    }
}

#[derive(Default)]
pub struct MaterialEventDetector {
    _stateless: (),
}

#[derive(Debug, Default)]
pub struct MaterialEventEvaluation {
    pub quote_lamports: Option<u64>,
    pub amount_pass: bool,
    /// Price movement derived from this one event. `None` means the event did
    /// not carry enough valid protocol state to reconstruct a movement.
    pub price_move_bps: Option<u32>,
    pub price_move_pass: bool,
    pub signal: Option<MaterialSignal>,
}

impl MaterialEventDetector {
    /// Observes one universe-mapped successful Swap and returns a material signal.
    ///
    /// Pump reconstructs the pre/post effective reserve prices from the current
    /// event. Meteora measures the price range crossed inside the current swap
    /// from its emitted start/end bin IDs. Neither path compares fee-bearing
    /// user averages from two separate trades.
    pub fn observe(
        &mut self,
        target_mint: Address,
        observation: &SwapObservation,
        meteora_context: Option<MeteoraMaterialContext>,
        observed_at_unix_ms: u64,
        policy: MaterialEventPolicy,
    ) -> Option<MaterialSignal> {
        self.evaluate(
            target_mint,
            observation,
            meteora_context,
            observed_at_unix_ms,
            policy,
        )
        .signal
    }

    pub fn evaluate(
        &mut self,
        target_mint: Address,
        observation: &SwapObservation,
        meteora_context: Option<MeteoraMaterialContext>,
        observed_at_unix_ms: u64,
        policy: MaterialEventPolicy,
    ) -> MaterialEventEvaluation {
        debug_assert!(policy.is_valid());
        let Some(event) = normalized_event(observation, meteora_context) else {
            return MaterialEventEvaluation::default();
        };
        let amount_pass = event.quote_lamports >= policy.minimum_quote_lamports;
        let price_move_bps = match event.movement {
            MaterialMovement::PumpReserveRange {
                kind,
                base_amount,
                pool_quote_reserve_delta,
                pre_base_reserve,
                pre_quote_reserve,
                virtual_quote_reserves,
            } => pump_reserve_movement_bps(
                kind,
                base_amount,
                pool_quote_reserve_delta,
                pre_base_reserve,
                pre_quote_reserve,
                virtual_quote_reserves,
            ),
            MaterialMovement::MeteoraBinRange {
                start_bin_id,
                end_bin_id,
                bin_step,
            } => Some(meteora_bin_movement_bps(start_bin_id, end_bin_id, bin_step)),
        };
        let price_move_pass =
            price_move_bps.is_some_and(|movement| movement >= policy.minimum_price_move_bps);
        let signal = if amount_pass && price_move_pass {
            price_move_bps.map(|movement| MaterialSignal {
                ready_at: Instant::now(),
                reason: arb_contracts::TriggerReason::PriceMovement,
                evidence: arb_contracts::TriggerEvidence::Executed,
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
                price_move_bps: Some(movement),
            })
        } else {
            None
        };
        MaterialEventEvaluation {
            quote_lamports: Some(event.quote_lamports),
            amount_pass,
            price_move_bps,
            price_move_pass,
            signal,
        }
    }

    pub fn clear(&mut self) {
        // The detector is intentionally stateless: both venues derive material
        // movement from one concrete Swap event.
    }
}

struct NormalizedEvent<'a> {
    id: &'a SwapEventId,
    venue: TriggerVenue,
    side: MaterialTradeSide,
    quote_lamports: u64,
    movement: MaterialMovement,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MaterialMovement {
    PumpReserveRange {
        kind: PumpSwapKind,
        base_amount: u64,
        pool_quote_reserve_delta: u64,
        pre_base_reserve: u64,
        pre_quote_reserve: u64,
        virtual_quote_reserves: Option<i128>,
    },
    MeteoraBinRange {
        start_bin_id: i32,
        end_bin_id: i32,
        bin_step: u16,
    },
}

fn normalized_event(
    observation: &SwapObservation,
    meteora_context: Option<MeteoraMaterialContext>,
) -> Option<NormalizedEvent<'_>> {
    match observation {
        SwapObservation::Pump {
            id,
            kind,
            base_amount,
            quote_amount,
            pool_quote_reserve_delta,
            pool_base_token_reserves,
            pool_quote_token_reserves,
            virtual_quote_reserves,
            ..
        } => Some(NormalizedEvent {
            id,
            venue: TriggerVenue::Pump,
            side: match kind {
                PumpSwapKind::Buy => MaterialTradeSide::Buy,
                PumpSwapKind::Sell => MaterialTradeSide::Sell,
            },
            quote_lamports: *quote_amount,
            movement: MaterialMovement::PumpReserveRange {
                kind: *kind,
                base_amount: *base_amount,
                pool_quote_reserve_delta: *pool_quote_reserve_delta,
                pre_base_reserve: *pool_base_token_reserves,
                pre_quote_reserve: *pool_quote_token_reserves,
                virtual_quote_reserves: *virtual_quote_reserves,
            },
        }),
        SwapObservation::Meteora {
            id,
            start_bin_id,
            end_bin_id,
            swap_for_y,
            consumed_amount_in,
            amount_out,
            ..
        } => {
            let context = meteora_context?;
            let (side, quote_atoms) = match (*swap_for_y, context.target_is_x) {
                (true, true) | (false, false) => (MaterialTradeSide::Sell, *amount_out),
                (true, false) | (false, true) => (MaterialTradeSide::Buy, *consumed_amount_in),
            };
            Some(NormalizedEvent {
                id,
                venue: TriggerVenue::Meteora,
                side,
                quote_lamports: quote_atoms,
                movement: MaterialMovement::MeteoraBinRange {
                    start_bin_id: *start_bin_id,
                    end_bin_id: *end_bin_id,
                    bin_step: context.bin_step,
                },
            })
        }
    }
}

pub(crate) fn meteora_bin_movement_bps(start_bin_id: i32, end_bin_id: i32, bin_step: u16) -> u32 {
    if bin_step == 0 || start_bin_id == end_bin_id {
        return 0;
    }
    let steps = (i64::from(end_bin_id) - i64::from(start_bin_id)).unsigned_abs();
    let base = BASIS_POINTS + u128::from(bin_step);
    let maximum_ratio = METEORA_PRICE_SCALE
        .saturating_add(METEORA_PRICE_SCALE.saturating_mul(u128::from(u32::MAX)) / BASIS_POINTS);
    let mut ratio = METEORA_PRICE_SCALE;
    for _ in 0..steps {
        let Some(product) = ratio.checked_mul(base) else {
            return u32::MAX;
        };
        ratio = product / BASIS_POINTS;
        if ratio >= maximum_ratio {
            return u32::MAX;
        }
    }
    let bps = ratio
        .saturating_sub(METEORA_PRICE_SCALE)
        .saturating_mul(BASIS_POINTS)
        / METEORA_PRICE_SCALE;
    u32::try_from(bps).unwrap_or(u32::MAX)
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

pub(crate) fn pump_reserve_movement_bps(
    kind: PumpSwapKind,
    base_amount: u64,
    pool_quote_reserve_delta: u64,
    pre_base_reserve: u64,
    pre_quote_reserve: u64,
    virtual_quote_reserves: Option<i128>,
) -> Option<u32> {
    let virtual_quote_reserves = virtual_quote_reserves?;
    let (post_base_reserve, post_quote_reserve) = match kind {
        PumpSwapKind::Buy => (
            pre_base_reserve.checked_sub(base_amount)?,
            pre_quote_reserve.checked_add(pool_quote_reserve_delta)?,
        ),
        PumpSwapKind::Sell => (
            pre_base_reserve.checked_add(base_amount)?,
            pre_quote_reserve.checked_sub(pool_quote_reserve_delta)?,
        ),
    };
    let pre_effective_quote = effective_quote_reserve(pre_quote_reserve, virtual_quote_reserves)?;
    let post_effective_quote = effective_quote_reserve(post_quote_reserve, virtual_quote_reserves)?;
    relative_movement_bps(
        RationalPrice::new(pre_effective_quote, u128::from(pre_base_reserve))?,
        RationalPrice::new(post_effective_quote, u128::from(post_base_reserve))?,
    )
}

fn effective_quote_reserve(raw_quote_reserve: u64, virtual_quote_reserves: i128) -> Option<u128> {
    let value = i128::from(raw_quote_reserve).checked_add(virtual_quote_reserves)?;
    let value = u128::try_from(value).ok()?;
    (value > 0).then_some(value)
}

fn relative_movement_bps(left: RationalPrice, right: RationalPrice) -> Option<u32> {
    let left_cross = left.quote_atoms.checked_mul(right.base_atoms)?;
    let right_cross = right.quote_atoms.checked_mul(left.base_atoms)?;
    let (higher, lower) = if left_cross >= right_cross {
        (left_cross, right_cross)
    } else {
        (right_cross, left_cross)
    };
    if lower == 0 {
        return None;
    }
    let value = higher.checked_sub(lower)?;
    let bps = value.checked_mul(BASIS_POINTS)?.checked_div(lower)?;
    Some(u32::try_from(bps).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> MaterialEventPolicy {
        MaterialEventPolicy {
            minimum_quote_lamports: 50,
            minimum_price_move_bps: 700,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pump(
        now: Instant,
        ordinal: u32,
        kind: PumpSwapKind,
        user_quote: u64,
        base_amount: u64,
        pool_quote_reserve_delta: u64,
        pre_base_reserve: u64,
        pre_quote_reserve: u64,
        virtual_quote_reserves: Option<i128>,
    ) -> SwapObservation {
        SwapObservation::Pump {
            slot: 100 + u64::from(ordinal),
            ingress_observed_at: now,
            id: SwapEventId {
                signature: format!("signature-{ordinal}"),
                transaction_index: u64::from(ordinal),
                event_ordinal: ordinal,
            },
            pool: Address::new([2; 32]),
            kind,
            base_amount,
            quote_amount: user_quote,
            pool_quote_reserve_delta,
            pool_base_token_reserves: pre_base_reserve,
            pool_quote_token_reserves: pre_quote_reserve,
            virtual_quote_reserves,
        }
    }

    fn meteora(
        now: Instant,
        ordinal: u32,
        swap_for_y: bool,
        amount_in: u64,
        amount_out: u64,
        start_bin_id: i32,
        end_bin_id: i32,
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
            kind: arb_protocol_adapters::meteora::MeteoraSwapKind::Swap2,
            start_bin_id,
            end_bin_id,
            swap_for_y,
            consumed_amount_in: amount_in,
            amount_out,
            fee_bps: 0,
            mm_fee: 0,
            protocol_fee: 0,
            limit_order_fee: 0,
            host_fee: 0,
            fees_on_input: Some(true),
            fees_on_token_x: Some(true),
        }
    }

    fn meteora_context(bin_step: u16) -> MeteoraMaterialContext {
        MeteoraMaterialContext {
            target_is_x: true,
            bin_step,
        }
    }

    #[test]
    fn one_pump_buy_event_reconstructs_pre_and_post_prices() {
        let now = Instant::now();
        let mut detector = MaterialEventDetector::default();
        let signal = detector
            .observe(
                Address::new([1; 32]),
                &pump(now, 1, PumpSwapKind::Buy, 50, 40, 40, 1_040, 1_000, Some(0)),
                None,
                1,
                policy(),
            )
            .unwrap();
        assert_eq!(signal.trigger_venue, TriggerVenue::Pump);
        assert_eq!(signal.price_move_bps, Some(816));
    }

    #[test]
    fn pump_reserve_movement_is_direction_neutral_and_uses_virtual_reserves() {
        let buy = pump_reserve_movement_bps(PumpSwapKind::Buy, 40, 40, 1_040, 900, Some(100));
        let sell = pump_reserve_movement_bps(PumpSwapKind::Sell, 40, 40, 1_000, 940, Some(100));
        assert_eq!(buy, Some(816));
        assert_eq!(sell, Some(816));
    }

    #[test]
    fn public_pump_buy_regression_treats_event_reserves_as_pre_swap_state() {
        // Public transaction:
        // 5Wop3iLfNCW3s4Lzu6GqNDED9vbRfQLbBJKe2ViTgNA1tPAy446YvQ1jBNaZxCWoiPR6BWwvNwSuhgsDHu6iZBXh
        // The event reserves equal the transaction's pre-token balances. The
        // post-token balances are obtained by applying this swap's pool deltas.
        let movement = pump_reserve_movement_bps(
            PumpSwapKind::Buy,
            18_110_368_794_667,
            36_285_445_910,
            126_664_855_034_386,
            217_062_712_071,
            Some(0),
        );

        assert_eq!(movement, Some(3_618));
    }

    #[test]
    fn amount_and_price_move_must_both_pass() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        let small = detector.evaluate(
            target,
            &pump(now, 1, PumpSwapKind::Buy, 49, 40, 40, 1_040, 1_000, Some(0)),
            None,
            1,
            policy(),
        );
        assert!(!small.amount_pass);
        assert!(small.price_move_pass);
        assert!(small.signal.is_none());

        let weak = detector.evaluate(
            target,
            &pump(now, 2, PumpSwapKind::Buy, 50, 10, 10, 1_000, 1_000, Some(0)),
            None,
            2,
            policy(),
        );
        assert!(weak.amount_pass);
        assert!(!weak.price_move_pass);
        assert!(weak.signal.is_none());
    }

    #[test]
    fn pump_user_fee_wedge_does_not_become_material_movement() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        let buy = detector.evaluate(
            target,
            &pump(
                now,
                1,
                PumpSwapKind::Buy,
                10_000,
                1,
                1,
                1_000_000,
                1_000_000,
                Some(0),
            ),
            None,
            1,
            policy(),
        );
        let sell = detector.evaluate(
            target,
            &pump(
                now,
                2,
                PumpSwapKind::Sell,
                50,
                1,
                1,
                1_000_000,
                1_000_000,
                Some(0),
            ),
            None,
            2,
            policy(),
        );
        assert!(buy.amount_pass);
        assert!(sell.amount_pass);
        assert!(!buy.price_move_pass);
        assert!(!sell.price_move_pass);
        assert!(buy.signal.is_none());
        assert!(sell.signal.is_none());
    }

    #[test]
    fn pump_event_without_virtual_reserve_extension_fails_closed() {
        assert_eq!(
            pump_reserve_movement_bps(PumpSwapKind::Buy, 40, 40, 1_000, 1_040, None),
            None
        );
    }

    #[test]
    fn meteora_uses_current_swap_bin_range_instead_of_prior_trade_price() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        let weak = detector.evaluate(
            target,
            &meteora(now, 1, true, 100, 100, -351, -345),
            Some(meteora_context(100)),
            1,
            policy(),
        );
        assert!(weak.amount_pass);
        assert_eq!(meteora_bin_movement_bps(-351, -345, 100), 615);
        assert!(!weak.price_move_pass);

        let strong = detector
            .observe(
                target,
                &meteora(now, 2, false, 100, 100, -351, -344),
                Some(meteora_context(100)),
                2,
                policy(),
            )
            .unwrap();
        assert_eq!(strong.trigger_venue, TriggerVenue::Meteora);
        assert_eq!(strong.price_move_bps, Some(721));
    }

    #[test]
    fn real_fee_direction_regression_does_not_create_a_material_move() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        let prior = detector.evaluate(
            target,
            &meteora(now, 1, false, 3_679_055_574, 115_262_598_650, -351, -351),
            Some(meteora_context(100)),
            1,
            policy(),
        );
        let trigger = detector.evaluate(
            target,
            &meteora(now, 2, true, 89_529_684_249, 2_596_059_943, -351, -351),
            Some(meteora_context(100)),
            2,
            policy(),
        );
        assert!(prior.amount_pass);
        assert!(trigger.amount_pass);
        assert!(!prior.price_move_pass);
        assert!(!trigger.price_move_pass);
        assert!(prior.signal.is_none());
        assert!(trigger.signal.is_none());
    }

    #[test]
    fn meteora_bin_movement_is_direction_neutral() {
        assert_eq!(
            meteora_bin_movement_bps(-351, -344, 100),
            meteora_bin_movement_bps(-344, -351, 100)
        );
        assert_eq!(meteora_bin_movement_bps(-351, -351, 100), 0);
    }

    #[test]
    fn distinct_events_for_one_token_receive_distinct_trigger_ids() {
        let now = Instant::now();
        let target = Address::new([1; 32]);
        let mut detector = MaterialEventDetector::default();
        let first = detector
            .observe(
                target,
                &pump(now, 1, PumpSwapKind::Buy, 50, 40, 40, 1_040, 1_000, Some(0)),
                None,
                1,
                policy(),
            )
            .unwrap();
        let second = detector
            .observe(
                target,
                &pump(
                    now,
                    2,
                    PumpSwapKind::Sell,
                    50,
                    40,
                    40,
                    1_000,
                    1_040,
                    Some(0),
                ),
                None,
                2,
                policy(),
            )
            .unwrap();
        assert_ne!(first.trigger_id, second.trigger_id);
    }
}

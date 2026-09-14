//! Exact rolling activity plus user-effective observed trade prices.

use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

use arb_contracts::Address;
use arb_protocol_adapters::pump::PumpSwapKind;

use crate::{
    opportunity::{TimedTradePrice, TradePrice, VenuePrices},
    swap_observation::{SwapEventId, SwapObservation},
};

pub const ROLLING_WINDOW: Duration = Duration::from_secs(60);
pub const RECENT_ACTIVITY_WINDOW: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
struct ObservedEvent {
    observed_at: Instant,
    id: SwapEventId,
}

#[derive(Default)]
struct RecentVenueTrades {
    events: VecDeque<ObservedEvent>,
    event_ids: HashSet<SwapEventId>,
    prices: VenuePrices,
}

impl RecentVenueTrades {
    fn observe(&mut self, id: SwapEventId, trade: TimedTradePrice, is_buy: bool) -> bool {
        if !self.event_ids.insert(id.clone()) {
            return false;
        }
        if is_buy {
            self.prices.observe_buy(trade);
        } else {
            self.prices.observe_sell(trade);
        }
        self.events.push_back(ObservedEvent {
            observed_at: trade.observed_at,
            id,
        });
        true
    }

    fn expire(&mut self, now: Instant) {
        while self
            .events
            .front()
            .is_some_and(|event| now.saturating_duration_since(event.observed_at) > ROLLING_WINDOW)
        {
            let event = self.events.pop_front().expect("front event must exist");
            self.event_ids.remove(&event.id);
        }
    }
}

/// Bounded latest-trade state shared by both scheduling modes.
///
/// This is deliberately separate from minute-level activity and Opportunity
/// statistics: Material Event admission needs fresh prices and deduplication,
/// but must not inherit historical candidate-ranking semantics.
#[derive(Default)]
pub struct RecentTradeBook {
    pump: HashMap<Address, RecentVenueTrades>,
    meteora: HashMap<Address, RecentVenueTrades>,
}

impl RecentTradeBook {
    pub fn observe(
        &mut self,
        observation: &SwapObservation,
        meteora_target_is_x: Option<bool>,
    ) -> Option<Address> {
        match observation {
            SwapObservation::Pump {
                slot,
                ingress_observed_at,
                id,
                pool,
                kind,
                base_amount,
                quote_amount,
                pool_base_token_reserves,
                pool_quote_token_reserves,
                ..
            } => {
                if *pool_base_token_reserves == 0 || *pool_quote_token_reserves == 0 {
                    return None;
                }
                let price = TradePrice::new(*quote_amount, *base_amount)?;
                self.pump
                    .entry(*pool)
                    .or_default()
                    .observe(
                        id.clone(),
                        TimedTradePrice {
                            price,
                            observed_at: *ingress_observed_at,
                            slot: *slot,
                        },
                        *kind == PumpSwapKind::Buy,
                    )
                    .then_some(*pool)
            }
            SwapObservation::Meteora {
                slot,
                ingress_observed_at,
                id,
                pool,
                swap_for_y,
                consumed_amount_in,
                amount_out,
                ..
            } => {
                let target_is_x = meteora_target_is_x?;
                let (is_buy, quote_atoms, base_atoms) = match (*swap_for_y, target_is_x) {
                    (true, true) | (false, false) => (false, *amount_out, *consumed_amount_in),
                    (true, false) | (false, true) => (true, *consumed_amount_in, *amount_out),
                };
                let price = TradePrice::new(quote_atoms, base_atoms)?;
                self.meteora
                    .entry(*pool)
                    .or_default()
                    .observe(
                        id.clone(),
                        TimedTradePrice {
                            price,
                            observed_at: *ingress_observed_at,
                            slot: *slot,
                        },
                        is_buy,
                    )
                    .then_some(*pool)
            }
        }
    }

    pub fn expire(&mut self, now: Instant) {
        for trades in self.pump.values_mut() {
            trades.expire(now);
        }
        for trades in self.meteora.values_mut() {
            trades.expire(now);
        }
    }

    #[must_use]
    pub fn pump_prices(&self, pool: Address) -> VenuePrices {
        self.pump
            .get(&pool)
            .map_or(VenuePrices::default(), |trades| trades.prices)
    }

    #[must_use]
    pub fn meteora_prices(&self, pool: Address) -> VenuePrices {
        self.meteora
            .get(&pool)
            .map_or(VenuePrices::default(), |trades| trades.prices)
    }

    pub fn reset(&mut self) {
        self.pump.clear();
        self.meteora.clear();
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ReservePrice {
    base: u64,
    quote: u64,
}

impl Ord for ReservePrice {
    fn cmp(&self, other: &Self) -> Ordering {
        u128::from(self.quote)
            .saturating_mul(u128::from(other.base))
            .cmp(&u128::from(other.quote).saturating_mul(u128::from(self.base)))
    }
}

impl PartialOrd for ReservePrice {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
struct PumpSample {
    observed_at: Instant,
    sequence: u64,
    id: SwapEventId,
    counted_activity: bool,
    quote_amount: u64,
    quote_reserve: u64,
}

#[derive(Default)]
struct PumpWindow {
    samples: VecDeque<PumpSample>,
    minimums: VecDeque<(u64, ReservePrice)>,
    maximums: VecDeque<(u64, ReservePrice)>,
    event_ids: HashSet<SwapEventId>,
    next_sequence: u64,
    swap_count: u64,
    quote_volume: u128,
    prices: VenuePrices,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PumpMetrics {
    pub amplitude_bps: u32,
    pub swap_count_10s: u64,
    pub swap_count_60s: u64,
    pub quote_volume: u128,
    pub latest_quote_reserve: u64,
    pub last_trade_age_ms: u64,
}

#[derive(Clone, Debug)]
struct MeteoraSample {
    observed_at: Instant,
    id: SwapEventId,
}

#[derive(Default)]
struct MeteoraWindow {
    samples: VecDeque<MeteoraSample>,
    event_ids: HashSet<SwapEventId>,
    prices: VenuePrices,
}

impl PumpWindow {
    #[allow(clippy::too_many_arguments)]
    fn observe(
        &mut self,
        observed_at: Instant,
        slot: u64,
        id: SwapEventId,
        kind: PumpSwapKind,
        base_amount: u64,
        quote_amount: u64,
        base_reserve: u64,
        quote_reserve: u64,
        minimum_quote_amount: u64,
    ) -> bool {
        if base_reserve == 0 || quote_reserve == 0 || !self.event_ids.insert(id.clone()) {
            return false;
        }
        let Some(price) = TradePrice::new(quote_amount, base_amount) else {
            return false;
        };
        let timed_price = TimedTradePrice {
            price,
            observed_at,
            slot,
        };
        match kind {
            PumpSwapKind::Buy => self.prices.observe_buy(timed_price),
            PumpSwapKind::Sell => self.prices.observe_sell(timed_price),
        }
        self.next_sequence = self.next_sequence.saturating_add(1);
        let sequence = self.next_sequence;
        let reserve_price = ReservePrice {
            base: base_reserve,
            quote: quote_reserve,
        };
        while self
            .minimums
            .back()
            .is_some_and(|(_, current)| *current >= reserve_price)
        {
            self.minimums.pop_back();
        }
        self.minimums.push_back((sequence, reserve_price));
        while self
            .maximums
            .back()
            .is_some_and(|(_, current)| *current <= reserve_price)
        {
            self.maximums.pop_back();
        }
        self.maximums.push_back((sequence, reserve_price));
        let counted_activity = quote_amount >= minimum_quote_amount;
        if counted_activity {
            self.swap_count = self.swap_count.saturating_add(1);
            self.quote_volume = self.quote_volume.saturating_add(u128::from(quote_amount));
        }
        self.samples.push_back(PumpSample {
            observed_at,
            sequence,
            id,
            counted_activity,
            quote_amount,
            quote_reserve,
        });
        true
    }

    fn expire(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while self.samples.front().is_some_and(|sample| {
            now.saturating_duration_since(sample.observed_at) > ROLLING_WINDOW
        }) {
            let sample = self.samples.pop_front().expect("front sample must exist");
            changed = true;
            self.event_ids.remove(&sample.id);
            if sample.counted_activity {
                self.swap_count = self.swap_count.saturating_sub(1);
                self.quote_volume = self
                    .quote_volume
                    .saturating_sub(u128::from(sample.quote_amount));
            }
            if self
                .minimums
                .front()
                .is_some_and(|(sequence, _)| *sequence == sample.sequence)
            {
                self.minimums.pop_front();
            }
            if self
                .maximums
                .front()
                .is_some_and(|(sequence, _)| *sequence == sample.sequence)
            {
                self.maximums.pop_front();
            }
        }
        changed
    }

    fn summarize(&self, now: Instant) -> PumpMetrics {
        let amplitude_bps = self
            .minimums
            .front()
            .zip(self.maximums.front())
            .map_or(0, |((_, minimum), (_, maximum))| {
                relative_movement_bps(*minimum, *maximum)
            });
        let swap_count_10s = self
            .samples
            .iter()
            .rev()
            .take_while(|sample| {
                now.saturating_duration_since(sample.observed_at) <= RECENT_ACTIVITY_WINDOW
            })
            .filter(|sample| sample.counted_activity)
            .count()
            .try_into()
            .unwrap_or(u64::MAX);
        PumpMetrics {
            amplitude_bps,
            swap_count_10s,
            swap_count_60s: self.swap_count,
            quote_volume: self.quote_volume,
            latest_quote_reserve: self.samples.back().map_or(0, |sample| sample.quote_reserve),
            last_trade_age_ms: self.samples.back().map_or(u64::MAX, |sample| {
                now.saturating_duration_since(sample.observed_at)
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX)
            }),
        }
    }
}

impl MeteoraWindow {
    #[allow(clippy::too_many_arguments)]
    fn observe(
        &mut self,
        observed_at: Instant,
        slot: u64,
        id: SwapEventId,
        swap_for_y: bool,
        consumed_amount_in: u64,
        amount_out: u64,
        target_is_x: bool,
    ) -> bool {
        if !self.event_ids.insert(id.clone()) {
            return false;
        }
        let (is_target_sell, quote_atoms, base_atoms) = match (swap_for_y, target_is_x) {
            (true, true) | (false, false) => (true, amount_out, consumed_amount_in),
            (true, false) | (false, true) => (false, consumed_amount_in, amount_out),
        };
        let Some(price) = TradePrice::new(quote_atoms, base_atoms) else {
            self.event_ids.remove(&id);
            return false;
        };
        let timed_price = TimedTradePrice {
            price,
            observed_at,
            slot,
        };
        if is_target_sell {
            self.prices.observe_sell(timed_price);
        } else {
            self.prices.observe_buy(timed_price);
        }
        self.samples.push_back(MeteoraSample { observed_at, id });
        true
    }

    fn expire(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while self.samples.front().is_some_and(|sample| {
            now.saturating_duration_since(sample.observed_at) > ROLLING_WINDOW
        }) {
            let sample = self.samples.pop_front().expect("front sample must exist");
            self.event_ids.remove(&sample.id);
            changed = true;
        }
        changed
    }
}

pub struct RollingMetrics {
    started_at: Instant,
    minimum_pump_quote_amount: u64,
    pump: HashMap<Address, PumpWindow>,
    meteora: HashMap<Address, MeteoraWindow>,
}

impl RollingMetrics {
    #[must_use]
    pub fn new(started_at: Instant, minimum_pump_quote_amount: u64) -> Self {
        Self {
            started_at,
            minimum_pump_quote_amount,
            pump: HashMap::new(),
            meteora: HashMap::new(),
        }
    }

    pub fn reset(&mut self, now: Instant) {
        self.started_at = now;
        self.pump.clear();
        self.meteora.clear();
    }

    #[must_use]
    pub fn is_warm(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) >= ROLLING_WINDOW
    }

    #[must_use]
    pub fn warmup_remaining(&self, now: Instant) -> Duration {
        ROLLING_WINDOW.saturating_sub(now.saturating_duration_since(self.started_at))
    }

    pub fn observe(
        &mut self,
        observation: SwapObservation,
        meteora_target_is_x: Option<bool>,
    ) -> Option<Address> {
        match observation {
            SwapObservation::Pump {
                slot,
                ingress_observed_at,
                id,
                pool,
                kind,
                base_amount,
                quote_amount,
                pool_base_token_reserves,
                pool_quote_token_reserves,
                ..
            } => self
                .pump
                .entry(pool)
                .or_default()
                .observe(
                    ingress_observed_at,
                    slot,
                    id,
                    kind,
                    base_amount,
                    quote_amount,
                    pool_base_token_reserves,
                    pool_quote_token_reserves,
                    self.minimum_pump_quote_amount,
                )
                .then_some(pool),
            SwapObservation::Meteora {
                slot,
                ingress_observed_at,
                id,
                pool,
                swap_for_y,
                consumed_amount_in,
                amount_out,
                ..
            } => self
                .meteora
                .entry(pool)
                .or_default()
                .observe(
                    ingress_observed_at,
                    slot,
                    id,
                    swap_for_y,
                    consumed_amount_in,
                    amount_out,
                    meteora_target_is_x?,
                )
                .then_some(pool),
        }
    }

    pub fn expire(&mut self, now: Instant) -> BTreeSet<Address> {
        let mut changed = BTreeSet::new();
        for (pool, window) in &mut self.pump {
            if window.expire(now) {
                changed.insert(*pool);
            }
        }
        for (pool, window) in &mut self.meteora {
            if window.expire(now) {
                changed.insert(*pool);
            }
        }
        changed
    }

    #[must_use]
    pub fn pump(&self, pool: Address, now: Instant) -> PumpMetrics {
        self.pump
            .get(&pool)
            .map_or_else(PumpMetrics::default, |window| window.summarize(now))
    }

    #[must_use]
    pub fn pump_prices(&self, pool: Address) -> VenuePrices {
        self.pump
            .get(&pool)
            .map_or(VenuePrices::default(), |window| window.prices)
    }

    #[must_use]
    pub fn meteora_prices(&self, pool: Address) -> VenuePrices {
        self.meteora
            .get(&pool)
            .map_or(VenuePrices::default(), |window| window.prices)
    }

    #[must_use]
    pub fn meteora_swap_count(&self, pool: Address) -> u64 {
        self.meteora.get(&pool).map_or(0, |window| {
            window.samples.len().try_into().unwrap_or(u64::MAX)
        })
    }
}

fn relative_movement_bps(minimum: ReservePrice, maximum: ReservePrice) -> u32 {
    let maximum_cross = u128::from(maximum.quote).saturating_mul(u128::from(minimum.base));
    let minimum_cross = u128::from(minimum.quote).saturating_mul(u128::from(maximum.base));
    if maximum_cross <= minimum_cross || minimum_cross == 0 {
        return 0;
    }
    mul_div_small(maximum_cross - minimum_cross, 10_000, minimum_cross)
}

fn mul_div_small(value: u128, multiplier: u32, divisor: u128) -> u32 {
    let whole = value / divisor;
    let whole_bps = whole.saturating_mul(u128::from(multiplier));
    if whole_bps > u128::from(u32::MAX) {
        return u32::MAX;
    }
    let value = value % divisor;
    let mut quotient = 0_u32;
    let mut remainder = 0_u128;
    for bit in (0..u32::BITS - multiplier.leading_zeros()).rev() {
        let (doubled_remainder, carry) = add_mod(remainder, remainder, divisor);
        remainder = doubled_remainder;
        quotient = quotient.saturating_mul(2).saturating_add(u32::from(carry));
        if multiplier & (1_u32 << bit) != 0 {
            let (next_remainder, carry) = add_mod(remainder, value, divisor);
            remainder = next_remainder;
            quotient = quotient.saturating_add(u32::from(carry));
        }
    }
    whole_bps
        .saturating_add(u128::from(quotient))
        .try_into()
        .unwrap_or(u32::MAX)
}

fn add_mod(left: u128, right: u128, modulus: u128) -> (u128, bool) {
    if left >= modulus - right {
        (left - (modulus - right), true)
    } else {
        (left + right, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swap_observation::SwapEventId;

    fn id(signature: &str, ordinal: u32) -> SwapEventId {
        SwapEventId {
            signature: signature.to_owned(),
            transaction_index: 0,
            event_ordinal: ordinal,
        }
    }

    fn pump_observation(
        now: Instant,
        signature: &str,
        kind: PumpSwapKind,
        base: u64,
        quote: u64,
        reserve_quote: u64,
    ) -> SwapObservation {
        SwapObservation::Pump {
            slot: 1,
            ingress_observed_at: now,
            id: id(signature, 0),
            pool: Address::new([1; 32]),
            kind,
            base_amount: base,
            quote_amount: quote,
            pool_quote_reserve_delta: quote,
            pool_base_token_reserves: 100,
            pool_quote_token_reserves: reserve_quote,
            virtual_quote_reserves: Some(0),
        }
    }

    #[test]
    fn derives_exact_amplitude_and_recent_activity() {
        let started = Instant::now();
        let mut metrics = RollingMetrics::new(started, 5);
        metrics.observe(
            pump_observation(started, "a", PumpSwapKind::Buy, 10, 10, 100),
            None,
        );
        metrics.observe(
            pump_observation(
                started + Duration::from_secs(11),
                "b",
                PumpSwapKind::Sell,
                10,
                10,
                120,
            ),
            None,
        );
        let summary = metrics.pump(Address::new([1; 32]), started + Duration::from_secs(11));
        assert_eq!(summary.amplitude_bps, 2_000);
        assert_eq!(summary.swap_count_10s, 1);
        assert_eq!(summary.swap_count_60s, 2);
    }

    #[test]
    fn event_identity_preserves_real_multiple_swaps_but_rejects_duplicates() {
        let started = Instant::now();
        let mut metrics = RollingMetrics::new(started, 0);
        let first = pump_observation(started, "a", PumpSwapKind::Buy, 10, 10, 100);
        assert!(metrics.observe(first.clone(), None).is_some());
        assert!(metrics.observe(first, None).is_none());
        let mut second = pump_observation(started, "a", PumpSwapKind::Buy, 10, 10, 101);
        if let SwapObservation::Pump { id, .. } = &mut second {
            id.event_ordinal = 1;
        }
        assert!(metrics.observe(second, None).is_some());
        assert_eq!(
            metrics.pump(Address::new([1; 32]), started).swap_count_60s,
            2
        );
    }

    #[test]
    fn pump_buy_and_sell_update_ask_and_bid_without_reciprocal_inversion() {
        let started = Instant::now();
        let pool = Address::new([1; 32]);
        let mut metrics = RollingMetrics::new(started, 0);
        metrics.observe(
            pump_observation(started, "buy", PumpSwapKind::Buy, 50, 100, 100),
            None,
        );
        metrics.observe(
            pump_observation(started, "sell", PumpSwapKind::Sell, 50, 99, 100),
            None,
        );
        let prices = metrics.pump_prices(pool);
        assert_eq!(
            prices.buy_ask.unwrap().price,
            TradePrice::new(100, 50).unwrap()
        );
        assert_eq!(
            prices.sell_bid.unwrap().price,
            TradePrice::new(99, 50).unwrap()
        );
        assert_eq!(
            prices.latest_trade.unwrap().price,
            TradePrice::new(99, 50).unwrap()
        );
    }

    #[test]
    fn normalizes_meteora_x_y_direction_to_target_buy_and_sell() {
        let started = Instant::now();
        let pool = Address::new([2; 32]);
        let mut metrics = RollingMetrics::new(started, 0);
        metrics.observe(
            SwapObservation::Meteora {
                slot: 1,
                ingress_observed_at: started,
                id: id("a", 0),
                pool,
                kind: arb_protocol_adapters::meteora::MeteoraSwapKind::Swap2,
                start_bin_id: 0,
                end_bin_id: 0,
                swap_for_y: true,
                consumed_amount_in: 100,
                amount_out: 10,
                fee_bps: 0,
                mm_fee: 0,
                protocol_fee: 0,
                limit_order_fee: 0,
                host_fee: 0,
                fees_on_input: Some(true),
                fees_on_token_x: Some(true),
            },
            Some(false),
        );
        assert_eq!(
            metrics.meteora_prices(pool).buy_ask.unwrap().price,
            TradePrice::new(100, 10).unwrap()
        );
        metrics.observe(
            SwapObservation::Meteora {
                slot: 2,
                ingress_observed_at: started,
                id: id("b", 0),
                pool,
                kind: arb_protocol_adapters::meteora::MeteoraSwapKind::Swap2,
                start_bin_id: 0,
                end_bin_id: 0,
                swap_for_y: false,
                consumed_amount_in: 10,
                amount_out: 99,
                fee_bps: 0,
                mm_fee: 0,
                protocol_fee: 0,
                limit_order_fee: 0,
                host_fee: 0,
                fees_on_input: Some(true),
                fees_on_token_x: Some(true),
            },
            Some(false),
        );
        assert_eq!(
            metrics.meteora_prices(pool).sell_bid.unwrap().price,
            TradePrice::new(99, 10).unwrap()
        );
        assert_eq!(
            metrics.meteora_prices(pool).latest_trade.unwrap().price,
            TradePrice::new(99, 10).unwrap()
        );
    }

    #[test]
    fn expires_samples_outside_the_rolling_window() {
        let started = Instant::now();
        let mut metrics = RollingMetrics::new(started, 0);
        metrics.observe(
            pump_observation(started, "a", PumpSwapKind::Buy, 10, 10, 100),
            None,
        );
        metrics.expire(started + ROLLING_WINDOW + Duration::from_millis(1));
        assert_eq!(
            metrics
                .pump(Address::new([1; 32]), started + ROLLING_WINDOW)
                .swap_count_60s,
            0
        );
    }

    #[test]
    fn warmup_requires_a_full_window_and_reset_starts_a_new_window() {
        let start = Instant::now();
        let mut metrics = RollingMetrics::new(start, 0);
        assert!(!metrics.is_warm(start + ROLLING_WINDOW.saturating_sub(Duration::from_millis(1))));
        assert!(metrics.is_warm(start + ROLLING_WINDOW));
        metrics.reset(start + ROLLING_WINDOW);
        assert!(!metrics.is_warm(start + ROLLING_WINDOW));
    }
}

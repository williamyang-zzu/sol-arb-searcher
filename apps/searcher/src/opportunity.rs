//! Direction-aware observed-trade opportunity telemetry.
//!
//! This module compares recent user-effective trades. It is intentionally not
//! a pool quote engine and never decides the direction executed on-chain.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub const OPPORTUNITY_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TradePrice {
    /// WSOL atoms paid or received by the user.
    pub quote_atoms: u64,
    /// Target-token atoms paid or received by the user.
    pub base_atoms: u64,
}

impl TradePrice {
    #[must_use]
    pub const fn new(quote_atoms: u64, base_atoms: u64) -> Option<Self> {
        if quote_atoms == 0 || base_atoms == 0 {
            None
        } else {
            Some(Self {
                quote_atoms,
                base_atoms,
            })
        }
    }

    fn cmp(self, other: Self) -> std::cmp::Ordering {
        u128::from(self.quote_atoms)
            .saturating_mul(u128::from(other.base_atoms))
            .cmp(&u128::from(other.quote_atoms).saturating_mul(u128::from(self.base_atoms)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimedTradePrice {
    pub price: TradePrice,
    pub observed_at: Instant,
    pub slot: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VenuePrices {
    pub buy_ask: Option<TimedTradePrice>,
    pub sell_bid: Option<TimedTradePrice>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum GapDirection {
    PumpToMeteora,
    MeteoraToPump,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpportunityPolicy {
    pub maximum_price_age: Duration,
    /// Maximum larger/smaller WSOL notional ratio in basis points.
    pub maximum_notional_ratio_bps: u32,
    pub start_bps: u32,
    pub end_bps: u32,
}

impl OpportunityPolicy {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        !self.maximum_price_age.is_zero()
            && self.maximum_notional_ratio_bps >= 10_000
            && self.start_bps > self.end_bps
    }
}

impl Default for OpportunityPolicy {
    fn default() -> Self {
        Self {
            maximum_price_age: Duration::from_millis(2_000),
            maximum_notional_ratio_bps: 20_000,
            start_bps: 60,
            end_bps: 40,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpportunitySelectionPolicy {
    pub tracker: OpportunityPolicy,
    pub minimum_pump_trades_10s: u64,
    pub minimum_pump_trades_60s: u64,
    pub maximum_pump_last_trade_age: Duration,
    pub minimum_opportunity_starts_60s: u64,
    pub minimum_average_started_duration: Duration,
}

impl OpportunitySelectionPolicy {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.tracker.is_valid()
            && !self.maximum_pump_last_trade_age.is_zero()
            && self.minimum_opportunity_starts_60s > 0
    }
}

impl Default for OpportunitySelectionPolicy {
    fn default() -> Self {
        Self {
            tracker: OpportunityPolicy::default(),
            minimum_pump_trades_10s: 2,
            minimum_pump_trades_60s: 10,
            maximum_pump_last_trade_age: Duration::from_millis(2_000),
            minimum_opportunity_starts_60s: 1,
            minimum_average_started_duration: Duration::from_millis(50),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OpportunitySummary {
    pub price_gap_valid: bool,
    pub observed_gap_bps: u32,
    pub observed_direction: Option<GapDirection>,
    pub current_opportunity: bool,
    pub opportunity_start_count_60s: u64,
    pub opportunity_occupied_time_ms_60s: u64,
    pub average_started_opportunity_duration_ms_60s: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OpportunityState {
    Idle,
    Active(GapDirection),
    Suspended(GapDirection),
}

impl Default for OpportunityState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Clone, Copy, Debug)]
struct ActiveSegment {
    started_at: Instant,
    ended_at: Option<Instant>,
}

#[derive(Clone, Debug)]
struct Episode {
    started_at: Instant,
    segments: Vec<ActiveSegment>,
    closed_at: Option<Instant>,
}

impl Episode {
    fn new(now: Instant) -> Self {
        Self {
            started_at: now,
            segments: vec![ActiveSegment {
                started_at: now,
                ended_at: None,
            }],
            closed_at: None,
        }
    }

    fn pause(&mut self, now: Instant) {
        if let Some(segment) = self.segments.last_mut() {
            segment.ended_at.get_or_insert(now);
        }
    }

    fn resume(&mut self, now: Instant) {
        if self
            .segments
            .last()
            .is_none_or(|segment| segment.ended_at.is_some())
        {
            self.segments.push(ActiveSegment {
                started_at: now,
                ended_at: None,
            });
        }
    }

    fn close(&mut self, now: Instant) {
        self.pause(now);
        self.closed_at.get_or_insert(now);
    }
}

#[derive(Default)]
pub struct OpportunityWindow {
    state: OpportunityState,
    episodes: VecDeque<Episode>,
    latest_gap: Option<(u32, GapDirection)>,
}

impl OpportunityWindow {
    pub fn refresh(
        &mut self,
        pump: VenuePrices,
        meteora: VenuePrices,
        now: Instant,
        policy: OpportunityPolicy,
    ) {
        debug_assert!(policy.is_valid());
        let gap = best_fresh_gap(
            pump,
            meteora,
            now,
            policy.maximum_price_age,
            policy.maximum_notional_ratio_bps,
        );
        self.latest_gap = gap;
        match (self.state, gap) {
            (OpportunityState::Idle, Some((bps, direction))) if bps >= policy.start_bps => {
                self.start(now, direction);
            }
            (OpportunityState::Active(direction), None) => {
                self.pause(now);
                self.state = OpportunityState::Suspended(direction);
            }
            (OpportunityState::Active(direction), Some((bps, next_direction)))
                if direction != next_direction =>
            {
                self.close(now);
                self.state = OpportunityState::Idle;
                if bps >= policy.start_bps {
                    self.start(now, next_direction);
                }
            }
            (OpportunityState::Active(_), Some((bps, _))) if bps <= policy.end_bps => {
                self.close(now);
                self.state = OpportunityState::Idle;
            }
            (OpportunityState::Suspended(direction), Some((bps, next_direction)))
                if direction != next_direction =>
            {
                self.close(now);
                if bps >= policy.start_bps {
                    self.start(now, next_direction);
                } else {
                    self.state = OpportunityState::Idle;
                }
            }
            (OpportunityState::Suspended(_), Some((bps, _))) if bps <= policy.end_bps => {
                self.close(now);
                self.state = OpportunityState::Idle;
            }
            (OpportunityState::Suspended(direction), Some((_, _))) => {
                if let Some(episode) = self.episodes.back_mut() {
                    episode.resume(now);
                }
                self.state = OpportunityState::Active(direction);
            }
            _ => {}
        }
        self.expire(now);
    }

    #[must_use]
    pub fn summary(&self, now: Instant) -> OpportunitySummary {
        let window_start = now.checked_sub(OPPORTUNITY_WINDOW).unwrap_or(now);
        let mut occupied_ms = 0_u64;
        let mut started_duration_ms = 0_u64;
        let mut start_count = 0_u64;
        for episode in &self.episodes {
            let started_in_window = episode.started_at >= window_start;
            if started_in_window {
                start_count = start_count.saturating_add(1);
            }
            for segment in &episode.segments {
                let end = segment.ended_at.unwrap_or(now).min(now);
                let start = segment.started_at.max(window_start);
                if end > start {
                    let duration = millis(end.duration_since(start));
                    occupied_ms = occupied_ms.saturating_add(duration);
                    if started_in_window {
                        started_duration_ms = started_duration_ms.saturating_add(duration);
                    }
                }
            }
        }
        let (observed_gap_bps, observed_direction) = self
            .latest_gap
            .map_or((0, None), |(bps, direction)| (bps, Some(direction)));
        OpportunitySummary {
            price_gap_valid: self.latest_gap.is_some(),
            observed_gap_bps,
            observed_direction,
            current_opportunity: matches!(self.state, OpportunityState::Active(_)),
            opportunity_start_count_60s: start_count,
            opportunity_occupied_time_ms_60s: occupied_ms,
            average_started_opportunity_duration_ms_60s: started_duration_ms
                .checked_div(start_count)
                .unwrap_or_default(),
        }
    }

    fn start(&mut self, now: Instant, direction: GapDirection) {
        self.episodes.push_back(Episode::new(now));
        self.state = OpportunityState::Active(direction);
    }

    fn pause(&mut self, now: Instant) {
        if let Some(episode) = self.episodes.back_mut() {
            episode.pause(now);
        }
    }

    fn close(&mut self, now: Instant) {
        if let Some(episode) = self.episodes.back_mut() {
            episode.close(now);
        }
    }

    fn expire(&mut self, now: Instant) {
        let window_start = now.checked_sub(OPPORTUNITY_WINDOW).unwrap_or(now);
        while self.episodes.front().is_some_and(|episode| {
            episode
                .closed_at
                .is_some_and(|closed_at| closed_at <= window_start)
        }) {
            self.episodes.pop_front();
        }
    }
}

fn best_fresh_gap(
    pump: VenuePrices,
    meteora: VenuePrices,
    now: Instant,
    maximum_age: Duration,
    maximum_notional_ratio_bps: u32,
) -> Option<(u32, GapDirection)> {
    let pump_to_meteora = pump
        .buy_ask
        .zip(meteora.sell_bid)
        .filter(|(buy, sell)| {
            fresh(*buy, now, maximum_age)
                && fresh(*sell, now, maximum_age)
                && comparable_notional(*buy, *sell, maximum_notional_ratio_bps)
        })
        .map(|(buy, sell)| {
            (
                executable_spread_bps(sell.price, buy.price),
                GapDirection::PumpToMeteora,
            )
        });
    let meteora_to_pump = meteora
        .buy_ask
        .zip(pump.sell_bid)
        .filter(|(buy, sell)| {
            fresh(*buy, now, maximum_age)
                && fresh(*sell, now, maximum_age)
                && comparable_notional(*buy, *sell, maximum_notional_ratio_bps)
        })
        .map(|(buy, sell)| {
            (
                executable_spread_bps(sell.price, buy.price),
                GapDirection::MeteoraToPump,
            )
        });
    match (pump_to_meteora, meteora_to_pump) {
        (Some(left), Some(right)) => Some(if left.0 >= right.0 { left } else { right }),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

fn fresh(price: TimedTradePrice, now: Instant, maximum_age: Duration) -> bool {
    now.saturating_duration_since(price.observed_at) <= maximum_age
}

fn comparable_notional(
    left: TimedTradePrice,
    right: TimedTradePrice,
    maximum_ratio_bps: u32,
) -> bool {
    let smaller = left.price.quote_atoms.min(right.price.quote_atoms);
    let larger = left.price.quote_atoms.max(right.price.quote_atoms);
    u128::from(larger).saturating_mul(10_000)
        <= u128::from(smaller).saturating_mul(u128::from(maximum_ratio_bps))
}

fn executable_spread_bps(sell: TradePrice, buy: TradePrice) -> u32 {
    if sell.cmp(buy) != std::cmp::Ordering::Greater {
        return 0;
    }
    let sell_cross = u128::from(sell.quote_atoms).saturating_mul(u128::from(buy.base_atoms));
    let buy_cross = u128::from(buy.quote_atoms).saturating_mul(u128::from(sell.base_atoms));
    mul_div_small(sell_cross - buy_cross, 10_000, buy_cross)
}

fn mul_div_small(value: u128, multiplier: u32, divisor: u128) -> u32 {
    if divisor == 0 {
        return u32::MAX;
    }
    let whole = value / divisor;
    let whole_bps = whole.saturating_mul(u128::from(multiplier));
    if whole_bps > u128::from(u32::MAX) {
        return u32::MAX;
    }
    let mut quotient = 0_u32;
    let mut remainder = 0_u128;
    let value = value % divisor;
    for bit in (0..u32::BITS - multiplier.leading_zeros()).rev() {
        let (doubled, carry) = add_mod(remainder, remainder, divisor);
        remainder = doubled;
        quotient = quotient.saturating_mul(2).saturating_add(u32::from(carry));
        if multiplier & (1_u32 << bit) != 0 {
            let (next, carry) = add_mod(remainder, value, divisor);
            remainder = next;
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

fn millis(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(now: Instant, quote: u64, base: u64) -> TimedTradePrice {
        TimedTradePrice {
            price: TradePrice::new(quote, base).unwrap(),
            observed_at: now,
            slot: 1,
        }
    }

    fn prices(
        now: Instant,
        pump_ask: (u64, u64),
        meteora_bid: (u64, u64),
    ) -> (VenuePrices, VenuePrices) {
        (
            VenuePrices {
                buy_ask: Some(price(now, pump_ask.0, pump_ask.1)),
                sell_bid: None,
            },
            VenuePrices {
                buy_ask: None,
                sell_bid: Some(price(now, meteora_bid.0, meteora_bid.1)),
            },
        )
    }

    #[test]
    fn compares_user_effective_prices_without_decimals_or_floats() {
        let now = Instant::now();
        let (pump, meteora) = prices(now, (100, 100), (101, 100));
        assert_eq!(
            best_fresh_gap(pump, meteora, now, Duration::from_secs(1), 20_000),
            Some((100, GapDirection::PumpToMeteora))
        );
    }

    #[test]
    fn rejects_price_comparisons_from_incompatible_trade_sizes() {
        let now = Instant::now();
        let (pump, meteora) = prices(now, (100, 100), (1_010, 1_000));
        assert_eq!(
            best_fresh_gap(pump, meteora, now, Duration::from_secs(1), 20_000),
            None,
        );
    }

    #[test]
    fn stale_price_suspends_without_recounting_when_it_resumes() {
        let now = Instant::now();
        let policy = OpportunityPolicy::default();
        let (pump, meteora) = prices(now, (100, 100), (101, 100));
        let mut window = OpportunityWindow::default();
        window.refresh(pump, meteora, now, policy);
        window.refresh(pump, meteora, now + Duration::from_secs(3), policy);
        assert!(
            !window
                .summary(now + Duration::from_secs(3))
                .current_opportunity
        );
        let resumed_at = now + Duration::from_secs(4);
        let (pump, meteora) = prices(resumed_at, (100, 100), (101, 100));
        window.refresh(pump, meteora, resumed_at, policy);
        let summary = window.summary(resumed_at);
        assert!(summary.current_opportunity);
        assert_eq!(summary.opportunity_start_count_60s, 1);
    }

    #[test]
    fn hysteresis_counts_only_rearmed_opportunities() {
        let now = Instant::now();
        let policy = OpportunityPolicy::default();
        let mut window = OpportunityWindow::default();
        for (seconds, quote) in [(0, 1010), (1, 1005), (2, 1003), (3, 1010)] {
            let at = now + Duration::from_secs(seconds);
            let (pump, meteora) = prices(at, (1000, 1000), (quote, 1000));
            window.refresh(pump, meteora, at, policy);
        }
        assert_eq!(
            window
                .summary(now + Duration::from_secs(3))
                .opportunity_start_count_60s,
            2
        );
    }

    #[test]
    fn direction_reversal_starts_a_distinct_episode() {
        let now = Instant::now();
        let policy = OpportunityPolicy::default();
        let mut window = OpportunityWindow::default();
        let (pump, meteora) = prices(now, (100, 100), (101, 100));
        window.refresh(pump, meteora, now, policy);
        let at = now + Duration::from_millis(100);
        let pump = VenuePrices {
            buy_ask: None,
            sell_bid: Some(price(at, 101, 100)),
        };
        let meteora = VenuePrices {
            buy_ask: Some(price(at, 100, 100)),
            sell_bid: None,
        };
        window.refresh(pump, meteora, at, policy);
        let summary = window.summary(at);
        assert_eq!(summary.opportunity_start_count_60s, 2);
        assert_eq!(
            summary.observed_direction,
            Some(GapDirection::MeteoraToPump)
        );
    }

    #[test]
    fn weak_direction_reversal_closes_without_leaving_a_phantom_active_state() {
        let now = Instant::now();
        let policy = OpportunityPolicy::default();
        let mut window = OpportunityWindow::default();
        let (pump, meteora) = prices(now, (100, 100), (101, 100));
        window.refresh(pump, meteora, now, policy);
        let at = now + Duration::from_millis(100);
        let pump = VenuePrices {
            buy_ask: None,
            sell_bid: Some(price(at, 10_005, 10_000)),
        };
        let meteora = VenuePrices {
            buy_ask: Some(price(at, 10_000, 10_000)),
            sell_bid: None,
        };
        window.refresh(pump, meteora, at, policy);
        let summary = window.summary(at);
        assert!(!summary.current_opportunity);
        assert_eq!(summary.opportunity_start_count_60s, 1);
    }

    #[test]
    fn reports_window_intersection_time_separately_from_started_average() {
        let now = Instant::now();
        let policy = OpportunityPolicy::default();
        let mut window = OpportunityWindow::default();
        let (pump, meteora) = prices(now, (100, 100), (101, 100));
        window.refresh(pump, meteora, now, policy);
        let at = now + Duration::from_millis(750);
        let (pump, meteora) = prices(at, (100, 100), (100, 100));
        window.refresh(pump, meteora, at, policy);
        let summary = window.summary(at);
        assert_eq!(summary.opportunity_occupied_time_ms_60s, 750);
        assert_eq!(summary.average_started_opportunity_duration_ms_60s, 750);
    }

    #[test]
    fn rolling_window_evicts_expired_episode_starts() {
        let now = Instant::now();
        let policy = OpportunityPolicy::default();
        let mut window = OpportunityWindow::default();
        let (pump, meteora) = prices(now, (100, 100), (101, 100));
        window.refresh(pump, meteora, now, policy);

        let closed_at = now + Duration::from_secs(1);
        let (pump, meteora) = prices(closed_at, (100, 100), (100, 100));
        window.refresh(pump, meteora, closed_at, policy);

        let expired_at = now + OPPORTUNITY_WINDOW + Duration::from_millis(1);
        window.refresh(
            VenuePrices::default(),
            VenuePrices::default(),
            expired_at,
            policy,
        );
        let summary = window.summary(expired_at);
        assert_eq!(summary.opportunity_start_count_60s, 0);
        // The start has expired, while 999 ms of the closed episode still
        // intersects the exact trailing 60-second occupancy window.
        assert_eq!(summary.opportunity_occupied_time_ms_60s, 999);
        assert_eq!(summary.average_started_opportunity_duration_ms_60s, 0);
    }
}

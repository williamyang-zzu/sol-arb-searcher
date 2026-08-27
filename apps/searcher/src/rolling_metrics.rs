//! Maintains exact rolling swap activity and reserve-derived Pump price movement.

use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

use arb_contracts::Address;

use crate::swap_observation::SwapObservation;

pub const ROLLING_WINDOW: Duration = Duration::from_secs(60);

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
    signature: String,
    counted_activity: bool,
    quote_amount: u64,
    quote_reserve: u64,
}

#[derive(Default)]
struct PumpWindow {
    samples: VecDeque<PumpSample>,
    minimums: VecDeque<(u64, ReservePrice)>,
    maximums: VecDeque<(u64, ReservePrice)>,
    signatures: HashSet<String>,
    next_sequence: u64,
    swap_count: u64,
    quote_volume: u128,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PumpMetrics {
    pub amplitude_bps: u32,
    pub swap_count: u64,
    pub quote_volume: u128,
    pub latest_quote_reserve: u64,
}

impl PumpWindow {
    fn observe(
        &mut self,
        observed_at: Instant,
        signature: String,
        base_reserve: u64,
        quote_reserve: u64,
        quote_amount: u64,
        minimum_quote_amount: u64,
    ) -> bool {
        if base_reserve == 0 || quote_reserve == 0 || !self.signatures.insert(signature.clone()) {
            return false;
        }
        self.next_sequence = self.next_sequence.saturating_add(1);
        let sequence = self.next_sequence;
        let price = ReservePrice {
            base: base_reserve,
            quote: quote_reserve,
        };
        while self
            .minimums
            .back()
            .is_some_and(|(_, current)| *current >= price)
        {
            self.minimums.pop_back();
        }
        self.minimums.push_back((sequence, price));
        while self
            .maximums
            .back()
            .is_some_and(|(_, current)| *current <= price)
        {
            self.maximums.pop_back();
        }
        self.maximums.push_back((sequence, price));
        let counted_activity = quote_amount >= minimum_quote_amount;
        if counted_activity {
            self.swap_count = self.swap_count.saturating_add(1);
            self.quote_volume = self.quote_volume.saturating_add(u128::from(quote_amount));
        }
        self.samples.push_back(PumpSample {
            observed_at,
            sequence,
            signature,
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
            self.signatures.remove(&sample.signature);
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

    fn summarize(&self) -> PumpMetrics {
        let amplitude_bps = self
            .minimums
            .front()
            .zip(self.maximums.front())
            .map_or(0, |((_, minimum), (_, maximum))| {
                relative_movement_bps(*minimum, *maximum)
            });
        PumpMetrics {
            amplitude_bps,
            swap_count: self.swap_count,
            quote_volume: self.quote_volume,
            latest_quote_reserve: self.samples.back().map_or(0, |sample| sample.quote_reserve),
        }
    }
}

#[derive(Clone, Debug)]
struct ActivitySample {
    observed_at: Instant,
    signature: String,
}

#[derive(Default)]
struct ActivityWindow {
    samples: VecDeque<ActivitySample>,
    signatures: HashSet<String>,
}

impl ActivityWindow {
    fn observe(&mut self, observed_at: Instant, signature: String) -> bool {
        if !self.signatures.insert(signature.clone()) {
            return false;
        }
        self.samples.push_back(ActivitySample {
            observed_at,
            signature,
        });
        true
    }

    fn expire(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while self.samples.front().is_some_and(|sample| {
            now.saturating_duration_since(sample.observed_at) > ROLLING_WINDOW
        }) {
            let sample = self.samples.pop_front().expect("front sample must exist");
            self.signatures.remove(&sample.signature);
            changed = true;
        }
        changed
    }
}

pub struct RollingMetrics {
    started_at: Instant,
    minimum_pump_quote_amount: u64,
    pump: HashMap<Address, PumpWindow>,
    meteora: HashMap<Address, ActivityWindow>,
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
        observed_at: Instant,
    ) -> Option<Address> {
        match observation {
            SwapObservation::Pump {
                signature,
                pool,
                pool_base_token_reserves,
                pool_quote_token_reserves,
                user_quote_amount,
                ..
            } => self
                .pump
                .entry(pool)
                .or_default()
                .observe(
                    observed_at,
                    signature,
                    pool_base_token_reserves,
                    pool_quote_token_reserves,
                    user_quote_amount,
                    self.minimum_pump_quote_amount,
                )
                .then_some(pool),
            SwapObservation::Meteora {
                signature, pool, ..
            } => self
                .meteora
                .entry(pool)
                .or_default()
                .observe(observed_at, signature)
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
    pub fn pump(&self, pool: Address) -> PumpMetrics {
        self.pump
            .get(&pool)
            .map_or_else(PumpMetrics::default, PumpWindow::summarize)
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
    let delta = maximum_cross - minimum_cross;
    let whole = delta / minimum_cross;
    let Some(whole_bps) = whole.checked_mul(10_000) else {
        return u32::MAX;
    };
    if whole_bps > u128::from(u32::MAX) {
        return u32::MAX;
    }
    let fractional = mul_div_small(delta % minimum_cross, 10_000, minimum_cross);
    whole_bps
        .saturating_add(u128::from(fractional))
        .try_into()
        .unwrap_or(u32::MAX)
}

fn mul_div_small(value: u128, multiplier: u32, divisor: u128) -> u32 {
    debug_assert!(value < divisor);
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
    quotient
}

fn add_mod(left: u128, right: u128, modulus: u128) -> (u128, bool) {
    debug_assert!(left < modulus && right < modulus);
    if left >= modulus - right {
        (left - (modulus - right), true)
    } else {
        (left + right, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pump_observation(signature: &str, base: u64, quote: u64, amount: u64) -> SwapObservation {
        SwapObservation::Pump {
            slot: 1,
            signature: signature.to_owned(),
            pool: Address::new([1; 32]),
            pool_base_token_reserves: base,
            pool_quote_token_reserves: quote,
            user_quote_amount: amount,
        }
    }

    #[test]
    fn derives_exact_amplitude_from_post_swap_reserves() {
        let started = Instant::now();
        let mut metrics = RollingMetrics::new(started, 5);
        metrics.observe(pump_observation("a", 100, 100, 10), started);
        metrics.observe(
            pump_observation("b", 100, 120, 10),
            started + Duration::from_secs(1),
        );
        assert_eq!(metrics.pump(Address::new([1; 32])).amplitude_bps, 2_000);
    }

    #[test]
    fn deduplicates_signatures_and_filters_only_the_activity_count() {
        let started = Instant::now();
        let mut metrics = RollingMetrics::new(started, 5);
        assert!(metrics
            .observe(pump_observation("a", 100, 100, 1), started)
            .is_some());
        assert!(metrics
            .observe(pump_observation("a", 100, 120, 10), started)
            .is_none());
        let summary = metrics.pump(Address::new([1; 32]));
        assert_eq!(summary.swap_count, 0);
        assert_eq!(summary.amplitude_bps, 0);
    }

    #[test]
    fn expires_samples_outside_the_rolling_window() {
        let started = Instant::now();
        let mut metrics = RollingMetrics::new(started, 0);
        metrics.observe(pump_observation("a", 100, 100, 10), started);
        metrics.observe(
            pump_observation("b", 100, 120, 10),
            started + Duration::from_secs(1),
        );
        metrics.expire(started + ROLLING_WINDOW + Duration::from_millis(1));
        let summary = metrics.pump(Address::new([1; 32]));
        assert_eq!(summary.swap_count, 1);
        assert_eq!(summary.amplitude_bps, 0);
    }

    #[test]
    fn computes_fractional_bps_without_wide_integer_overflow() {
        assert_eq!(mul_div_small(1, 10_000, 3), 3_333);
        assert_eq!(mul_div_small(u128::MAX - 1, 10_000, u128::MAX), 9_999);
    }

    #[test]
    fn warmup_requires_a_full_window_and_reset_starts_a_new_window() {
        let start = Instant::now();
        let mut metrics = RollingMetrics::new(start, 0);
        assert!(!metrics.is_warm(start + ROLLING_WINDOW.saturating_sub(Duration::from_millis(1))));
        assert!(metrics.is_warm(start + ROLLING_WINDOW));

        let reset_at = start + ROLLING_WINDOW;
        metrics.reset(reset_at);
        assert!(!metrics.is_warm(reset_at));
        assert_eq!(metrics.warmup_remaining(reset_at), ROLLING_WINDOW);
        assert!(metrics.is_warm(reset_at + ROLLING_WINDOW));
    }
}

//! Schedules independent attempts without waiting for prior confirmation.

use std::time::Duration;

use tokio::time::{self, Instant, Interval, MissedTickBehavior};

pub struct AbsoluteScheduler {
    interval: Interval,
}

impl AbsoluteScheduler {
    #[must_use]
    pub fn new(period: Duration) -> Self {
        let mut interval = time::interval_at(Instant::now() + period, period);
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
        Self { interval }
    }

    pub async fn tick(&mut self) -> Instant {
        self.interval.tick().await
    }

    /// Sender-only alignment to its actual previous request-start boundary.
    pub fn pace_next_tick_at(&mut self, not_before: Instant) {
        self.interval.reset_at(not_before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn schedule_uses_absolute_intervals() {
        let start = Instant::now();
        let mut scheduler = AbsoluteScheduler::new(Duration::from_secs(1));
        let first = scheduler.tick().await;
        let second = scheduler.tick().await;
        assert_eq!(first.duration_since(start), Duration::from_secs(1));
        assert_eq!(second.duration_since(start), Duration::from_secs(2));
    }

    #[tokio::test(start_paused = true)]
    async fn sender_realigns_late_ticks_without_halving_rate_or_catch_up() {
        let mut scheduler = AbsoluteScheduler::new(Duration::from_millis(20));
        let start = Instant::now();
        scheduler.tick().await;
        tokio::time::advance(Duration::from_millis(14)).await;
        scheduler.pace_next_tick_at(Instant::now() + Duration::from_millis(20));
        assert_eq!(scheduler.tick().await - start, Duration::from_millis(54));
        scheduler.pace_next_tick_at(Instant::now() + Duration::from_millis(20));
        assert_eq!(scheduler.tick().await - start, Duration::from_millis(74));
        tokio::time::advance(Duration::from_secs(1)).await;
        scheduler.tick().await;
        scheduler.pace_next_tick_at(Instant::now() + Duration::from_millis(20));
        assert_eq!(scheduler.tick().await, Instant::now());
        assert_eq!(start.elapsed(), Duration::from_millis(1_094));
    }
}

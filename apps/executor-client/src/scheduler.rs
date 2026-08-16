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
}

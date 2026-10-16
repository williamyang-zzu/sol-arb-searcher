//! Operational liveness, separate from snapshot consistency and route TTL.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SourceHealth {
    pub ready: bool,
    /// FIFO-consumed stream position, never an RPC/materialization slot.
    pub observed_slot: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceFreshnessPolicy {
    pub max_lag_slots: u64,
    pub max_age: Duration,
}

impl Default for SourceFreshnessPolicy {
    fn default() -> Self {
        Self {
            max_lag_slots: 32,
            max_age: Duration::from_millis(5000),
        }
    }
}

impl SourceFreshnessPolicy {
    #[must_use]
    pub fn allows(
        self,
        health: SourceHealth,
        received_at: Instant,
        head_slot: u64,
        now: Instant,
    ) -> bool {
        health.ready
            && health.observed_slot > 0
            && head_slot > 0
            && now.saturating_duration_since(received_at) <= self.max_age
            && head_slot.saturating_sub(health.observed_slot) <= self.max_lag_slots
    }
}

/// Locally timestamped evidence; a remote timestamp cannot renew a local lease.
#[derive(Clone, Copy, Debug)]
pub struct SourceHealthSample {
    pub health: SourceHealth,
    pub received_at: Instant,
}

impl SourceHealthSample {
    #[must_use]
    pub fn is_fresh(self, policy: SourceFreshnessPolicy, head_slot: u64) -> bool {
        policy.allows(self.health, self.received_at, head_slot, Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_closed_and_exact_boundaries() {
        let policy = SourceFreshnessPolicy::default();
        let now = Instant::now();
        let ready = SourceHealth {
            ready: true,
            observed_slot: 100,
        };
        assert!(policy.allows(ready, now, 132, now + policy.max_age));
        assert!(!policy.allows(ready, now, 133, now));
        assert!(!policy.allows(ready, now, 1590, now));
        assert!(!policy.allows(
            ready,
            now,
            100,
            now + policy.max_age + Duration::from_millis(1)
        ));
        assert!(!policy.allows(SourceHealth::default(), now, 100, now));
        assert!(!policy.allows(ready, now, 0, now));
    }
}

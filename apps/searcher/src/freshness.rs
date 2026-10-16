//! Independent head evidence and FIFO consumer progress; neither replaces Synced.

use std::time::{Duration, Instant};

use arb_contracts::{SourceFreshnessPolicy, SourceHealth, SourceHealthSample};
use tokio::sync::watch;

use crate::rpc::RpcReconciler;

pub const HEALTH_INTERVAL: Duration = Duration::from_secs(1);

/// One bounded request at a time, independent of snapshot/materializer work.
#[must_use]
pub fn spawn_head_probe(
    rpc: RpcReconciler,
    max_age: Duration,
) -> watch::Receiver<Option<SourceHealthSample>> {
    let (sender, receiver) = watch::channel(None);
    tokio::spawn(async move {
        loop {
            let started = Instant::now();
            let result =
                tokio::time::timeout(max_age.min(Duration::from_secs(2)), rpc.live_slot()).await;
            let sample = match result {
                Ok(Ok(slot)) if slot > 0 => Some(SourceHealthSample {
                    health: SourceHealth {
                        ready: true,
                        observed_slot: slot,
                    },
                    received_at: started,
                }),
                _ => None, // No endpoint/body/error text crosses the diagnostic boundary.
            };
            if sender.send(sample).is_err() {
                break;
            }
            tokio::time::sleep(HEALTH_INTERVAL).await;
        }
    });
    receiver
}

#[derive(Default)]
pub struct StreamFreshness {
    progress: Option<(u64, Instant)>,
}

impl StreamFreshness {
    pub fn reset(&mut self) {
        self.progress = None;
    }

    pub fn observe(&mut self, slot: u64, now: Instant) {
        if slot > 0 && self.progress.is_none_or(|(previous, _)| slot > previous) {
            self.progress = Some((slot, now));
        }
    }

    #[must_use]
    pub fn evaluate(
        &self,
        policy: SourceFreshnessPolicy,
        consistent: bool,
        head: Option<SourceHealthSample>,
        now: Instant,
    ) -> (SourceHealth, &'static str) {
        let slot = self.progress.map_or(0, |(slot, _)| slot);
        let blocked = SourceHealth {
            ready: false,
            observed_slot: slot,
        };
        if !consistent {
            return (blocked, "recovering");
        }
        let Some(head) = head else {
            return (blocked, "rpc-head-unavailable");
        };
        if now.saturating_duration_since(head.received_at) > policy.max_age {
            return (blocked, "rpc-head-stale");
        }
        let Some((slot, advanced_at)) = self.progress else {
            return (blocked, "consumer-unknown");
        };
        if now.saturating_duration_since(advanced_at) > policy.max_age {
            return (blocked, "consumer-stalled");
        }
        let health = SourceHealth {
            ready: true,
            observed_slot: slot,
        };
        if !policy.allows(health, advanced_at, head.health.observed_slot, now) {
            return (blocked, "consumer-slot-lag");
        }
        (health, "ready")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_does_not_mean_live_and_duplicate_fences_do_not_renew() {
        let now = Instant::now();
        let policy = SourceFreshnessPolicy::default();
        let mut guard = StreamFreshness::default();
        guard.observe(100, now);
        let head = |slot, at| {
            Some(SourceHealthSample {
                health: SourceHealth {
                    ready: true,
                    observed_slot: slot,
                },
                received_at: at,
            })
        };
        assert_eq!(
            guard.evaluate(policy, true, head(1590, now), now).1,
            "consumer-slot-lag"
        );
        assert!(guard.evaluate(policy, true, head(132, now), now).0.ready);
        assert!(!guard.evaluate(policy, false, head(100, now), now).0.ready);
        assert!(!guard.evaluate(policy, true, None, now).0.ready);
        let later = now + policy.max_age + Duration::from_millis(1);
        guard.observe(100, later);
        assert_eq!(
            guard.evaluate(policy, true, head(100, later), later).1,
            "consumer-stalled"
        );
        assert_eq!(
            guard.evaluate(policy, true, head(100, now), later).1,
            "rpc-head-stale"
        );
        guard.observe(101, later);
        assert!(
            guard
                .evaluate(policy, true, head(101, later), later)
                .0
                .ready
        );
        guard.reset();
        assert_eq!(
            guard.evaluate(policy, true, head(101, later), later).1,
            "consumer-unknown"
        );
    }
}

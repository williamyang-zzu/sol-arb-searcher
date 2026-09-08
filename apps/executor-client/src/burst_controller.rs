//! Deterministic single-active-burst scheduling for Material Event activations.

use std::{collections::HashMap, time::Duration};

use arb_contracts::{ExecutionTrigger, TriggerId};
use tokio::time::Instant;

use crate::config::BurstPolicy;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BurstEndReason {
    Timeout,
    MaxTransactions,
    Preempted,
    ContextExpired,
    ExecutionContextFailure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OfferOutcome {
    Started,
    PendingStored,
    PendingReplaced,
    Duplicate,
    Expired,
    SameTargetIgnored,
    WeakerPendingIgnored,
}

#[derive(Clone, Debug)]
pub enum BurstAction {
    None,
    Send {
        trigger: Box<ExecutionTrigger>,
        send_index: u32,
        elapsed_ms: u64,
    },
    Ended {
        trigger: Box<ExecutionTrigger>,
        reason: BurstEndReason,
    },
    Switched {
        previous_trigger: Box<ExecutionTrigger>,
        previous_reason: BurstEndReason,
        next_trigger: Box<ExecutionTrigger>,
    },
}

struct ActiveBurst {
    trigger: ExecutionTrigger,
    started_at: Instant,
    deadline: Instant,
    next_send_at: Instant,
    submitted_count: u32,
    forced_end: Option<BurstEndReason>,
}

pub struct BurstController {
    policy: BurstPolicy,
    interval: Duration,
    active: Option<ActiveBurst>,
    pending: Option<ExecutionTrigger>,
    seen: HashMap<TriggerId, u64>,
}

impl BurstController {
    #[must_use]
    pub fn new(policy: BurstPolicy, interval: Duration) -> Self {
        Self {
            policy,
            interval,
            active: None,
            pending: None,
            seen: HashMap::new(),
        }
    }

    pub fn offer_ready(
        &mut self,
        trigger: ExecutionTrigger,
        now: Instant,
        now_unix_ms: u64,
        observed_slot: u64,
    ) -> OfferOutcome {
        self.prune_seen(observed_slot);
        if self.seen.contains_key(&trigger.trigger_id) {
            return OfferOutcome::Duplicate;
        }
        if trigger.validate(observed_slot).is_err()
            || trigger_age(now_unix_ms, trigger.observed_at_unix_ms)
                > self.policy.activation_max_age
        {
            return OfferOutcome::Expired;
        }
        self.seen
            .insert(trigger.trigger_id, trigger.valid_until_slot);
        if self.active.is_none() {
            self.active = Some(start_burst(trigger, now, now_unix_ms, self.policy.duration));
            return OfferOutcome::Started;
        }
        if self.active.as_ref().is_some_and(|active| {
            active.trigger.candidate.key.target_mint == trigger.candidate.key.target_mint
        }) {
            return OfferOutcome::SameTargetIgnored;
        }
        match self.pending.as_ref() {
            None => {
                self.pending = Some(trigger);
                OfferOutcome::PendingStored
            }
            Some(existing) if stronger_than(&trigger, existing) => {
                self.pending = Some(trigger);
                OfferOutcome::PendingReplaced
            }
            Some(_) => OfferOutcome::WeakerPendingIgnored,
        }
    }

    pub fn poll(&mut self, now: Instant, now_unix_ms: u64, observed_slot: u64) -> BurstAction {
        self.drop_expired_pending(now_unix_ms, observed_slot);
        let Some(active) = self.active.as_ref() else {
            return BurstAction::None;
        };

        let reason = active.forced_end.or_else(|| {
            (observed_slot > active.trigger.valid_until_slot)
                .then_some(BurstEndReason::ContextExpired)
                .or_else(|| (now >= active.deadline).then_some(BurstEndReason::Timeout))
                .or_else(|| {
                    (active.submitted_count >= self.policy.max_transactions)
                        .then_some(BurstEndReason::MaxTransactions)
                })
        });
        if let Some(reason) = reason {
            let Some(previous) = self.active.take() else {
                return BurstAction::None;
            };
            if let Some(next_trigger) = self.start_pending(now, now_unix_ms) {
                return BurstAction::Switched {
                    previous_trigger: Box::new(previous.trigger),
                    previous_reason: reason,
                    next_trigger: Box::new(next_trigger),
                };
            }
            return BurstAction::Ended {
                trigger: Box::new(previous.trigger),
                reason,
            };
        }

        let Some(active) = self.active.as_ref() else {
            return BurstAction::None;
        };
        if let Some(pending) = self.pending.as_ref() {
            if can_preempt(
                &active.trigger,
                pending,
                self.policy.preempt_price_move_margin_bps,
            ) {
                let previous_trigger = active.trigger.clone();
                let Some(next) = self.pending.take() else {
                    return BurstAction::None;
                };
                let next_trigger = next.clone();
                self.active = Some(start_burst(next, now, now_unix_ms, self.policy.duration));
                return BurstAction::Switched {
                    previous_trigger: Box::new(previous_trigger),
                    previous_reason: BurstEndReason::Preempted,
                    next_trigger: Box::new(next_trigger),
                };
            }
        }

        let Some(active) = self.active.as_mut() else {
            return BurstAction::None;
        };
        if now < active.next_send_at {
            return BurstAction::None;
        }
        while active.next_send_at <= now {
            active.next_send_at += self.interval;
        }
        BurstAction::Send {
            trigger: Box::new(active.trigger.clone()),
            send_index: active.submitted_count.saturating_add(1),
            elapsed_ms: now
                .saturating_duration_since(active.started_at)
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        }
    }

    pub fn mark_submitted(&mut self, burst_id: TriggerId) {
        if let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.trigger.trigger_id == burst_id)
        {
            active.submitted_count = active.submitted_count.saturating_add(1);
        }
    }

    pub fn mark_execution_context_failure(&mut self, burst_id: TriggerId) {
        if let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.trigger.trigger_id == burst_id)
        {
            active.forced_end = Some(BurstEndReason::ExecutionContextFailure);
        }
    }

    #[must_use]
    pub fn has_active(&self) -> bool {
        self.active.is_some()
    }

    #[must_use]
    pub fn active_id(&self) -> Option<TriggerId> {
        self.active.as_ref().map(|active| active.trigger.trigger_id)
    }

    #[must_use]
    pub fn active_trigger(&self) -> Option<&ExecutionTrigger> {
        self.active.as_ref().map(|active| &active.trigger)
    }

    #[must_use]
    pub fn next_wake_at(&self) -> Option<Instant> {
        self.active
            .as_ref()
            .map(|active| active.next_send_at.min(active.deadline))
    }

    fn start_pending(&mut self, now: Instant, now_unix_ms: u64) -> Option<ExecutionTrigger> {
        let next = self.pending.take()?;
        self.active = Some(start_burst(
            next.clone(),
            now,
            now_unix_ms,
            self.policy.duration,
        ));
        Some(next)
    }

    fn drop_expired_pending(&mut self, now_unix_ms: u64, observed_slot: u64) {
        if self.pending.as_ref().is_some_and(|pending| {
            pending.validate(observed_slot).is_err()
                || trigger_age(now_unix_ms, pending.observed_at_unix_ms)
                    > self.policy.activation_max_age
        }) {
            self.pending = None;
        }
    }

    fn prune_seen(&mut self, observed_slot: u64) {
        self.seen
            .retain(|_, valid_until_slot| *valid_until_slot >= observed_slot);
    }
}

fn start_burst(
    trigger: ExecutionTrigger,
    now: Instant,
    now_unix_ms: u64,
    duration: Duration,
) -> ActiveBurst {
    let age = trigger_age(now_unix_ms, trigger.observed_at_unix_ms);
    let remaining = duration.saturating_sub(age);
    ActiveBurst {
        trigger,
        started_at: now,
        deadline: now + remaining,
        next_send_at: now,
        submitted_count: 0,
        forced_end: None,
    }
}

fn trigger_age(now_unix_ms: u64, observed_at_unix_ms: u64) -> Duration {
    Duration::from_millis(now_unix_ms.saturating_sub(observed_at_unix_ms))
}

fn stronger_than(left: &ExecutionTrigger, right: &ExecutionTrigger) -> bool {
    (left.trigger_price_move_bps, left.observed_at_unix_ms)
        > (right.trigger_price_move_bps, right.observed_at_unix_ms)
}

fn can_preempt(active: &ExecutionTrigger, pending: &ExecutionTrigger, margin_bps: u32) -> bool {
    pending.trigger_price_move_bps >= active.trigger_price_move_bps.saturating_add(margin_bps)
}

#[cfg(test)]
mod tests {
    use arb_contracts::{
        Address, CandidateKey, CandidateUpdate, ExecutionProfileId, MarketExecutionContext,
        SnapshotRef, TriggerVenue,
    };

    use super::*;

    fn policy() -> BurstPolicy {
        BurstPolicy {
            duration: Duration::from_secs(20),
            max_transactions: 20,
            activation_max_age: Duration::from_secs(2),
            preempt_price_move_margin_bps: 200,
        }
    }

    fn trigger(id: u8, mint: u8, move_bps: u32, amount: u64, observed_ms: u64) -> ExecutionTrigger {
        let key = CandidateKey {
            target_mint: Address::new([mint; 32]),
            pump_pool: Address::new([mint.saturating_add(1); 32]),
            meteora_pool: Address::new([mint.saturating_add(2); 32]),
        };
        ExecutionTrigger {
            trigger_id: TriggerId([id; 32]),
            execution_profile_id: ExecutionProfileId(1),
            trigger_venue: TriggerVenue::Pump,
            trigger_slot: 100,
            observed_at_unix_ms: observed_ms,
            trigger_signature: format!("signature-{id}"),
            trigger_trade_quote_lamports: amount,
            trigger_price_move_bps: move_bps,
            observed_route: None,
            valid_until_slot: 200,
            candidate: CandidateUpdate {
                candidate_id: key.id(),
                candidate_version: u64::from(id),
                execution_profile_id: ExecutionProfileId(1),
                key,
                snapshot: SnapshotRef {
                    source_slot: 100,
                    version: u64::from(id),
                    observed_at_unix_ms: observed_ms,
                },
                valid_until_slot: 200,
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
            },
        }
    }

    #[tokio::test(start_paused = true)]
    async fn starts_immediately_and_uses_absolute_intervals() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        assert_eq!(
            controller.offer_ready(trigger(1, 1, 700, 50, 10_000), now, 10_000, 100),
            OfferOutcome::Started
        );
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::Send { send_index: 1, .. }
        ));
        controller.mark_submitted(TriggerId([1; 32]));
        assert!(matches!(
            controller.poll(now + Duration::from_millis(999), 10_999, 101),
            BurstAction::None
        ));
        assert!(matches!(
            controller.poll(now + Duration::from_secs(1), 11_000, 101),
            BurstAction::Send { send_index: 2, .. }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn retains_one_strongest_pending_and_preempts_only_by_margin() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        controller.offer_ready(trigger(1, 1, 800, 50, 10_000), now, 10_000, 100);
        assert_eq!(
            controller.offer_ready(trigger(2, 2, 850, 500, 10_100), now, 10_100, 100),
            OfferOutcome::PendingStored
        );
        assert_eq!(
            controller.offer_ready(trigger(3, 3, 900, 60, 10_200), now, 10_200, 100),
            OfferOutcome::PendingReplaced
        );
        assert!(matches!(
            controller.poll(now, 10_200, 100),
            BurstAction::Send { .. }
        ));
        assert_eq!(
            controller.offer_ready(trigger(4, 4, 1_100, 55, 10_300), now, 10_300, 100),
            OfferOutcome::PendingReplaced
        );
        assert!(matches!(
            controller.poll(now, 10_300, 100),
            BurstAction::Switched {
                previous_reason: BurstEndReason::Preempted,
                next_trigger,
                ..
            } if next_trigger.trigger_id == TriggerId([4; 32])
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn expires_pending_and_stops_on_limits_or_context_failure() {
        let now = Instant::now();
        let mut short = policy();
        short.max_transactions = 1;
        let mut controller = BurstController::new(short, Duration::from_secs(1));
        controller.offer_ready(trigger(1, 1, 700, 50, 10_000), now, 10_000, 100);
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::Send { .. }
        ));
        controller.mark_submitted(TriggerId([1; 32]));
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::Ended {
                reason: BurstEndReason::MaxTransactions,
                ..
            }
        ));

        controller.offer_ready(trigger(2, 2, 700, 50, 20_000), now, 20_000, 100);
        controller.mark_execution_context_failure(TriggerId([2; 32]));
        assert!(matches!(
            controller.poll(now, 20_000, 100),
            BurstAction::Ended {
                reason: BurstEndReason::ExecutionContextFailure,
                ..
            }
        ));

        assert_eq!(
            controller.offer_ready(trigger(3, 3, 700, 50, 10_000), now, 20_001, 100),
            OfferOutcome::Expired
        );
    }

    #[tokio::test(start_paused = true)]
    async fn ignores_duplicate_and_same_target_events() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        let first = trigger(1, 1, 700, 50, 10_000);
        assert_eq!(
            controller.offer_ready(first.clone(), now, 10_000, 100),
            OfferOutcome::Started
        );
        assert_eq!(
            controller.offer_ready(first, now, 10_000, 100),
            OfferOutcome::Duplicate
        );
        assert_eq!(
            controller.offer_ready(trigger(2, 1, 1_500, 100, 10_100), now, 10_100, 100),
            OfferOutcome::SameTargetIgnored
        );
    }
}

//! Deterministic single-active-burst scheduling for Material Event activations.

use std::{collections::HashMap, time::Duration};

use arb_contracts::{CandidateUpdate, ExecutionTrigger, TriggerId};
use tokio::time::Instant;

use crate::config::BurstPolicy;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BurstEndReason {
    Timeout,
    MaxTransactions,
    Preempted,
    ContextExpired,
    ExecutionContextFailure,
    TargetFailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OfferOutcome {
    Started,
    PendingStored,
    PendingReplaced,
    Duplicate,
    Expired,
    SameTargetContextRefreshed,
    SameTargetIgnored,
    WeakerPendingIgnored,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextRefreshOutcome {
    Refreshed,
    NoActiveBurst,
    DifferentTarget,
    Invalid,
    NotNewer,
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
    ContextUnavailable {
        trigger: Box<ExecutionTrigger>,
        send_index: u32,
        elapsed_ms: u64,
    },
}

struct ActiveBurst {
    trigger: ExecutionTrigger,
    started_at: Instant,
    deadline: Instant,
    next_send_at: Instant,
    submitted_count: u32,
    forced_end: Option<BurstEndReason>,
    context_refresh_retry_used: bool,
    context_failure_terminal: bool,
    latest_quote_incomplete_version: Option<(u64, u64)>,
}

pub struct BurstController {
    policy: BurstPolicy,
    interval: Duration,
    active: Option<ActiveBurst>,
    pending: Option<ExecutionTrigger>,
    seen: HashMap<TriggerId, u64>,
}

impl BurstController {
    pub fn revoke(&mut self, id: TriggerId) {
        if self.pending.as_ref().is_some_and(|p| p.trigger_id == id) {
            self.pending = None;
        }
        if let Some(active) = self
            .active
            .as_mut()
            .filter(|a| a.trigger.trigger_id == id && a.trigger.evidence.is_predicted())
        {
            active.forced_end = Some(BurstEndReason::TargetFailed);
        }
    }
    /// Stop queued activations on lost live evidence; preserve the active deadline.
    pub fn discard_pending(&mut self) {
        self.pending = None;
    }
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
        if let Some(active) = self.active.as_mut().filter(|active| {
            active.trigger.candidate.key.target_mint == trigger.candidate.key.target_mint
        }) {
            if replace_context_if_newer(active, trigger.candidate) {
                return OfferOutcome::SameTargetContextRefreshed;
            }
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

        let reason = active
            .forced_end
            .filter(|r| *r == BurstEndReason::TargetFailed)
            .or_else(|| {
                (now >= active.deadline)
                    .then_some(BurstEndReason::Timeout)
                    .or_else(|| {
                        (active.submitted_count >= self.policy.max_transactions)
                            .then_some(BurstEndReason::MaxTransactions)
                    })
                    .or_else(|| {
                        active
                            .context_failure_terminal
                            .then_some(BurstEndReason::ExecutionContextFailure)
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
        let elapsed_ms = now
            .saturating_duration_since(active.started_at)
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX);
        if observed_slot > active.trigger.valid_until_slot
            || active.forced_end == Some(BurstEndReason::ExecutionContextFailure)
        {
            return BurstAction::ContextUnavailable {
                trigger: Box::new(active.trigger.clone()),
                send_index: active.submitted_count.saturating_add(1),
                elapsed_ms,
            };
        }
        BurstAction::Send {
            trigger: Box::new(active.trigger.clone()),
            send_index: active.submitted_count.saturating_add(1),
            elapsed_ms,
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

    /// Sender-only wake alignment after a real request start or denied tick.
    /// Replaces the speculative absolute tick with the shared pacing deadline;
    /// never changes the burst lifetime, counter, trigger or preemption policy.
    pub fn pace_next_send_at(&mut self, not_before: Instant) {
        if let Some(active) = self.active.as_mut() {
            active.next_send_at = not_before;
        }
    }

    pub fn mark_execution_context_failure(&mut self, burst_id: TriggerId) {
        let Some(version) = self.active.as_ref().and_then(|active| {
            (active.trigger.trigger_id == burst_id).then_some((
                active.trigger.candidate.snapshot.source_slot,
                active.trigger.candidate.candidate_version,
            ))
        }) else {
            return;
        };
        self.mark_execution_context_failure_for_version(burst_id, version.0, version.1);
    }

    pub fn mark_execution_context_failure_for_version(
        &mut self,
        burst_id: TriggerId,
        candidate_source_slot: u64,
        candidate_version: u64,
    ) {
        if let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.trigger.trigger_id == burst_id)
        {
            let failed_version = (candidate_source_slot, candidate_version);
            if active
                .latest_quote_incomplete_version
                .is_some_and(|latest| failed_version <= latest)
            {
                return;
            }
            active.latest_quote_incomplete_version = Some(failed_version);
            if active.context_refresh_retry_used {
                active.context_failure_terminal = true;
            } else {
                let active_version = (
                    active.trigger.candidate.snapshot.source_slot,
                    active.trigger.candidate.candidate_version,
                );
                if active_version > failed_version {
                    // A newer context was already installed before this
                    // asynchronous failure arrived. Count that context as the
                    // one permitted retry so continuously refreshed versions
                    // cannot make every failure look stale forever.
                    active.context_refresh_retry_used = true;
                    return;
                }
            }
            active.forced_end = Some(BurstEndReason::ExecutionContextFailure);
        }
    }

    pub fn refresh_context(
        &mut self,
        candidate: CandidateUpdate,
        observed_slot: u64,
    ) -> ContextRefreshOutcome {
        if candidate.validate(observed_slot).is_err() {
            return ContextRefreshOutcome::Invalid;
        }
        let Some(active) = self.active.as_mut() else {
            return ContextRefreshOutcome::NoActiveBurst;
        };
        if active.trigger.candidate.key.target_mint != candidate.key.target_mint {
            return ContextRefreshOutcome::DifferentTarget;
        }
        if replace_context_if_newer(active, candidate) {
            ContextRefreshOutcome::Refreshed
        } else {
            ContextRefreshOutcome::NotNewer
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

    /// Wallet references are independent of whether this tick is sendable.
    #[must_use]
    pub fn wallet_references(&self) -> Vec<&arb_contracts::CandidateUpdate> {
        self.active
            .iter()
            .map(|a| &a.trigger.candidate)
            .chain(self.pending.iter().map(|p| &p.candidate))
            .collect()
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

fn replace_context_if_newer(active: &mut ActiveBurst, candidate: CandidateUpdate) -> bool {
    if active.context_failure_terminal {
        return false;
    }
    let current_context_version = (
        active.trigger.candidate.snapshot.source_slot,
        active.trigger.candidate.candidate_version,
    );
    let incoming_context_version = (candidate.snapshot.source_slot, candidate.candidate_version);
    if incoming_context_version <= current_context_version {
        return false;
    }
    // Preserve the original Material Event identity, preemption baseline,
    // deadline, cadence and send count. Only the fully prepared execution
    // context is replaced for future builds; already built or submitted
    // transactions own their clone.
    active.trigger.valid_until_slot = candidate.valid_until_slot;
    active.trigger.candidate = candidate;
    if active.forced_end == Some(BurstEndReason::ExecutionContextFailure) {
        active.context_refresh_retry_used = true;
    }
    active.forced_end = None;
    true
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
        context_refresh_retry_used: false,
        context_failure_terminal: false,
        latest_quote_incomplete_version: None,
    }
}

fn trigger_age(now_unix_ms: u64, observed_at_unix_ms: u64) -> Duration {
    Duration::from_millis(now_unix_ms.saturating_sub(observed_at_unix_ms))
}

fn stronger_than(left: &ExecutionTrigger, right: &ExecutionTrigger) -> bool {
    (
        left.reason.priority(
            left.trigger_trade_quote_lamports,
            left.trigger_price_move_bps,
        ),
        left.observed_at_unix_ms,
    ) > (
        right.reason.priority(
            right.trigger_trade_quote_lamports,
            right.trigger_price_move_bps,
        ),
        right.observed_at_unix_ms,
    )
}

fn can_preempt(active: &ExecutionTrigger, pending: &ExecutionTrigger, margin_bps: u32) -> bool {
    if active.reason.is_large_trade() || pending.reason.is_large_trade() {
        return false;
    }
    match (
        active.trigger_price_move_bps,
        pending.trigger_price_move_bps,
    ) {
        (Some(active), Some(pending)) => pending >= active.saturating_add(margin_bps),
        _ => false,
    }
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

    #[tokio::test(start_paused = true)]
    async fn known_target_failure_stops_only_its_predicted_burst_without_undoing_submitted_work() {
        let mut controller = BurstController::new(policy(), Duration::from_millis(200));
        let now = Instant::now();
        let mut first = trigger(1, 1, 800, 50, 1000);
        first.evidence = arb_contracts::TriggerEvidence::Predicted {
            state_slot: 99,
            state_version: 1,
            instruction_index: 0,
        };
        assert_eq!(
            controller.offer_ready(first, now, 1000, 100),
            OfferOutcome::Started
        );
        assert!(matches!(
            controller.poll(now, 1000, 100),
            BurstAction::Send { .. }
        ));
        controller.mark_submitted(TriggerId([1; 32]));
        controller.revoke(TriggerId([7; 32]));
        assert_eq!(controller.active_id(), Some(TriggerId([1; 32])));
        controller.revoke(TriggerId([1; 32]));
        assert!(matches!(
            controller.poll(now, 1000, 100),
            BurstAction::Ended {
                reason: BurstEndReason::TargetFailed,
                ..
            }
        ));
        assert!(matches!(controller.poll(now, 1000, 100), BurstAction::None));
        // A later distinct event on the same token remains eligible; no token cooldown.
        assert_eq!(
            controller.offer_ready(trigger(2, 1, 900, 50, 1000), now, 1000, 100),
            OfferOutcome::Started
        );
    }

    #[tokio::test(start_paused = true)]
    async fn freshness_pause_drops_pending_without_restarting_active_lifetime() {
        let mut controller = BurstController::new(policy(), Duration::from_millis(200));
        let start = Instant::now();
        controller.offer_ready(trigger(1, 1, 800, 50_000_000, 1000), start, 1000, 100);
        let original_deadline = controller.active.as_ref().unwrap().deadline;
        controller.offer_ready(trigger(2, 2, 1200, 50_000_000, 1001), start, 1001, 100);
        controller.discard_pending();
        assert!(controller.pending.is_none());
        // A skipped send is not a submission, and the original session survives.
        assert!(matches!(
            controller.poll(start, 1001, 100),
            BurstAction::Send { .. }
        ));
        tokio::time::advance(Duration::from_secs(2)).await;
        assert!(matches!(
            controller.poll(Instant::now(), 3000, 100),
            BurstAction::Send { .. }
        ));
        assert_eq!(controller.active_id(), Some(TriggerId([1; 32])));
        assert_eq!(controller.active.as_ref().unwrap().submitted_count, 0);
        assert_eq!(
            controller.active.as_ref().unwrap().deadline,
            original_deadline
        );
        tokio::time::sleep_until(original_deadline).await;
        assert!(matches!(
            controller.poll(Instant::now(), 21000, 100),
            BurstAction::Ended {
                reason: BurstEndReason::Timeout,
                ..
            }
        ));
        assert!(controller.active_id().is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn sender_late_start_realigns_next_wake_without_changing_lifetime() {
        let mut controller = BurstController::new(policy(), Duration::from_millis(20));
        let start = Instant::now();
        controller.offer_ready(trigger(1, 1, 800, 50_000_000, 1000), start, 1000, 100);
        assert!(matches!(
            controller.poll(start, 1000, 100),
            BurstAction::Send { .. }
        ));
        controller.mark_submitted(TriggerId([1; 32]));
        controller.pace_next_send_at(start + Duration::from_millis(20));
        tokio::time::advance(Duration::from_millis(34)).await;
        assert!(matches!(
            controller.poll(Instant::now(), 1034, 100),
            BurstAction::Send { .. }
        ));
        controller.mark_submitted(TriggerId([1; 32]));
        controller.pace_next_send_at(Instant::now() + Duration::from_millis(20));
        assert_eq!(
            controller.next_wake_at(),
            Some(start + Duration::from_millis(54))
        );
        assert_eq!(controller.active.as_ref().unwrap().submitted_count, 2);
        assert_eq!(
            controller.active.as_ref().unwrap().deadline,
            start + policy().duration
        );
        tokio::time::advance(Duration::from_millis(6)).await;
        assert!(matches!(
            controller.poll(Instant::now(), 1040, 100),
            BurstAction::None
        ));
        tokio::time::advance(Duration::from_millis(14)).await;
        assert!(matches!(
            controller.poll(Instant::now(), 1054, 100),
            BurstAction::Send { .. }
        ));
        controller.pace_next_send_at(start + Duration::from_secs(30));
        assert_eq!(controller.next_wake_at(), Some(start + policy().duration));
        tokio::time::sleep_until(start + policy().duration).await;
        assert!(matches!(
            controller.poll(Instant::now(), 21_000, 100),
            BurstAction::Ended {
                reason: BurstEndReason::Timeout,
                ..
            }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn sender_preemption_waits_for_shared_clock_not_an_extra_absolute_tick() {
        use crate::sender::CadenceGate;
        let mut controller = BurstController::new(policy(), Duration::from_millis(20));
        let mut gate = CadenceGate::new(Duration::from_millis(20)).unwrap();
        controller.offer_ready(
            trigger(1, 1, 800, 50_000_000, 1000),
            Instant::now(),
            1000,
            100,
        );
        assert!(matches!(
            controller.poll(Instant::now(), 1000, 100),
            BurstAction::Send { .. }
        ));
        let first = CadenceGate::start(Some(&mut gate), async {
            tokio::time::sleep(Duration::from_millis(450)).await;
        })
        .await
        .unwrap();
        let first = tokio::spawn(first);
        controller.mark_submitted(TriggerId([1; 32]));
        controller.pace_next_send_at(gate.next_start());
        tokio::time::advance(Duration::from_millis(6)).await;
        controller.offer_ready(
            trigger(2, 2, 1200, 50_000_000, 1006),
            Instant::now(),
            1006,
            100,
        );
        assert!(matches!(
            controller.poll(Instant::now(), 1006, 100),
            BurstAction::Switched {
                previous_reason: BurstEndReason::Preempted,
                ..
            }
        ));
        assert!(matches!(
            controller.poll(Instant::now(), 1006, 100),
            BurstAction::Send { .. }
        ));
        assert!(!gate.allows(Instant::now()));
        controller.pace_next_send_at(gate.next_start());
        assert_eq!(controller.next_wake_at(), Some(gate.next_start()));
        tokio::time::sleep_until(gate.next_start()).await;
        assert!(
            !first.is_finished(),
            "preemption must not cancel the old ACK"
        );
        assert!(
            matches!(controller.poll(Instant::now(), 1020, 100), BurstAction::Send { trigger, .. }
            if trigger.trigger_id == TriggerId([2; 32]))
        );
        first.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn supported_cadences_stop_at_the_explicit_submission_count() {
        for (interval_ms, duration_secs, count) in [(100_u64, 20, 200_u32), (20, 60, 3_000)] {
            let mut policy = policy();
            policy.duration = Duration::from_secs(duration_secs);
            policy.max_transactions = count;
            let mut controller = BurstController::new(policy, Duration::from_millis(interval_ms));
            let start = Instant::now();
            assert_eq!(
                controller.offer_ready(trigger(1, 1, 800, 50_000_000, 1000), start, 1000, 100),
                OfferOutcome::Started
            );
            for index in 0..u64::from(count) {
                match controller.poll(Instant::now(), 1000 + index * interval_ms, 100) {
                    BurstAction::Send {
                        trigger,
                        elapsed_ms,
                        ..
                    } => {
                        assert_eq!(elapsed_ms, index * interval_ms);
                        controller.mark_submitted(trigger.trigger_id);
                    }
                    _ => panic!("expected one tick"),
                }
                assert!(matches!(
                    controller.poll(Instant::now(), 1000 + index * interval_ms, 100),
                    BurstAction::None
                        | BurstAction::Ended {
                            reason: BurstEndReason::MaxTransactions,
                            ..
                        }
                ));
                if index + 1 < u64::from(count) {
                    tokio::time::advance(Duration::from_millis(interval_ms)).await;
                }
            }
            assert!(controller.active_id().is_none());
        }
    }

    fn trigger(id: u8, mint: u8, move_bps: u32, amount: u64, observed_ms: u64) -> ExecutionTrigger {
        let key = CandidateKey {
            target_mint: Address::new([mint; 32]),
            pump_pool: Address::new([mint.saturating_add(1); 32]),
            meteora_pool: Address::new([mint.saturating_add(2); 32]),
        };
        ExecutionTrigger {
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([id; 32]),
            execution_profile_id: ExecutionProfileId(1),
            trigger_venue: TriggerVenue::Pump,
            trigger_slot: 100,
            observed_at_unix_ms: observed_ms,
            trigger_signature: format!("signature-{id}"),
            trigger_trade_quote_lamports: amount,
            trigger_price_move_bps: Some(move_bps),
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
    async fn expires_pending_stops_on_transaction_limit_and_pauses_on_context_failure() {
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
            BurstAction::ContextUnavailable { send_index: 1, .. }
        ));

        assert_eq!(
            controller.offer_ready(trigger(3, 3, 700, 50, 10_000), now, 20_001, 100),
            OfferOutcome::Expired
        );
    }

    #[tokio::test(start_paused = true)]
    async fn refreshes_newer_same_target_context_without_restarting_burst() {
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
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::Send { send_index: 1, .. }
        ));
        controller.mark_submitted(TriggerId([1; 32]));

        let mut refreshed = trigger(2, 1, 1_500, 100, 10_100);
        refreshed.candidate.snapshot.source_slot = 110;
        refreshed.candidate.valid_until_slot = 240;
        refreshed.valid_until_slot = 240;
        refreshed.candidate.market.meteora_bin_arrays = vec![Address::new([99; 32])];
        assert_eq!(
            controller.offer_ready(refreshed, now + Duration::from_millis(100), 10_100, 110,),
            OfferOutcome::SameTargetContextRefreshed
        );
        let active = controller.active_trigger().unwrap();
        assert_eq!(active.trigger_id, TriggerId([1; 32]));
        assert_eq!(active.trigger_price_move_bps, Some(700));
        assert_eq!(active.candidate.snapshot.source_slot, 110);
        assert_eq!(active.valid_until_slot, 240);
        assert_eq!(
            active.candidate.market.meteora_bin_arrays,
            vec![Address::new([99; 32])]
        );

        assert!(matches!(
            controller.poll(now + Duration::from_millis(999), 10_999, 200),
            BurstAction::None
        ));
        assert!(matches!(
            controller.poll(now + Duration::from_secs(1), 11_000, 200),
            BurstAction::Send {
                trigger,
                send_index: 2,
                ..
            } if trigger.trigger_id == TriggerId([1; 32])
                && trigger.candidate.snapshot.source_slot == 110
        ));
        assert!(matches!(
            controller.poll(now + Duration::from_secs(20), 30_000, 200),
            BurstAction::Ended {
                reason: BurstEndReason::Timeout,
                ..
            }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn ignores_same_target_context_that_is_not_newer() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        let mut first = trigger(2, 1, 700, 50, 10_000);
        first.candidate.snapshot.source_slot = 110;
        assert_eq!(
            controller.offer_ready(first, now, 10_000, 110),
            OfferOutcome::Started
        );
        let stale = trigger(1, 1, 1_500, 100, 10_100);
        assert_eq!(
            controller.offer_ready(stale, now, 10_100, 110),
            OfferOutcome::SameTargetIgnored
        );
        assert_eq!(
            controller
                .active_trigger()
                .unwrap()
                .candidate
                .snapshot
                .source_slot,
            110
        );
    }

    #[tokio::test(start_paused = true)]
    async fn newer_context_recovers_a_burst_before_forced_failure_is_polled() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        controller.offer_ready(trigger(1, 1, 700, 50, 10_000), now, 10_000, 100);
        controller.mark_execution_context_failure(TriggerId([1; 32]));

        let mut refreshed = trigger(2, 1, 900, 50, 10_100);
        refreshed.candidate.snapshot.source_slot = 110;
        assert_eq!(
            controller.offer_ready(refreshed, now, 10_100, 110),
            OfferOutcome::SameTargetContextRefreshed
        );
        assert!(matches!(
            controller.poll(now, 10_100, 110),
            BurstAction::Send { .. }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn one_context_refresh_retry_is_allowed_then_the_burst_ends() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        let burst_id = TriggerId([1; 32]);
        controller.offer_ready(trigger(1, 1, 700, 50, 10_000), now, 10_000, 100);

        controller.mark_execution_context_failure(burst_id);
        // Duplicate outcomes from the same in-flight context do not consume
        // the single refresh retry.
        controller.mark_execution_context_failure(burst_id);
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::ContextUnavailable { .. }
        ));

        let mut refreshed = trigger(2, 1, 900, 50, 10_100).candidate;
        refreshed.snapshot.source_slot = 110;
        refreshed.valid_until_slot = 240;
        assert_eq!(
            controller.refresh_context(refreshed, 110),
            ContextRefreshOutcome::Refreshed
        );
        assert!(matches!(
            controller.poll(now + Duration::from_secs(1), 11_000, 110),
            BurstAction::Send { .. }
        ));

        controller.mark_execution_context_failure(burst_id);
        assert!(matches!(
            controller.poll(now + Duration::from_secs(1), 11_000, 110),
            BurstAction::Ended {
                reason: BurstEndReason::ExecutionContextFailure,
                ..
            }
        ));
        assert!(!controller.has_active());
    }

    #[tokio::test(start_paused = true)]
    async fn asynchronous_failures_cannot_be_hidden_by_continuous_context_refresh() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        let burst_id = TriggerId([1; 32]);
        controller.offer_ready(trigger(1, 1, 700, 50, 10_000), now, 10_000, 100);

        // The feed installs version 2 before version 1's landed failure is
        // observed. Version 2 is therefore the single permitted retry.
        let mut version_two = trigger(2, 1, 900, 50, 10_100).candidate;
        version_two.snapshot.source_slot = 110;
        version_two.valid_until_slot = 240;
        assert_eq!(
            controller.refresh_context(version_two, 110),
            ContextRefreshOutcome::Refreshed
        );
        controller.mark_execution_context_failure_for_version(burst_id, 100, 1);
        assert!(matches!(
            controller.poll(now + Duration::from_secs(1), 11_000, 110),
            BurstAction::Send { .. }
        ));

        // A later feed refresh cannot make version 2's failure stale forever.
        let mut version_three = trigger(3, 1, 900, 50, 10_200).candidate;
        version_three.snapshot.source_slot = 120;
        version_three.valid_until_slot = 250;
        assert_eq!(
            controller.refresh_context(version_three, 120),
            ContextRefreshOutcome::Refreshed
        );
        controller.mark_execution_context_failure_for_version(burst_id, 110, 2);
        assert!(matches!(
            controller.poll(now + Duration::from_secs(2), 12_000, 120),
            BurstAction::Ended {
                reason: BurstEndReason::ExecutionContextFailure,
                ..
            }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn latest_state_context_feed_refreshes_only_the_active_target() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        controller.offer_ready(trigger(1, 1, 700, 50, 10_000), now, 10_000, 100);

        let mut different_target = trigger(2, 2, 900, 50, 10_100).candidate;
        different_target.snapshot.source_slot = 110;
        assert_eq!(
            controller.refresh_context(different_target, 110),
            ContextRefreshOutcome::DifferentTarget
        );

        let mut refreshed = trigger(3, 1, 900, 50, 10_100).candidate;
        refreshed.snapshot.source_slot = 110;
        refreshed.valid_until_slot = 240;
        refreshed.market.meteora_bin_arrays = vec![Address::new([88; 32])];
        assert_eq!(
            controller.refresh_context(refreshed, 110),
            ContextRefreshOutcome::Refreshed
        );
        assert_eq!(
            controller
                .active_trigger()
                .unwrap()
                .candidate
                .market
                .meteora_bin_arrays,
            vec![Address::new([88; 32])]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn expired_context_skips_ticks_until_refresh_without_extending_deadline() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        let mut initial = trigger(1, 1, 700, 50, 10_000);
        initial.valid_until_slot = 101;
        initial.candidate.valid_until_slot = 101;
        controller.offer_ready(initial, now, 10_000, 100);

        assert!(matches!(
            controller.poll(now, 10_000, 102),
            BurstAction::ContextUnavailable { send_index: 1, .. }
        ));

        let mut refreshed = trigger(2, 1, 900, 50, 11_000);
        refreshed.candidate.snapshot.source_slot = 103;
        refreshed.valid_until_slot = 200;
        refreshed.candidate.valid_until_slot = 200;
        assert_eq!(
            controller.offer_ready(refreshed, now + Duration::from_secs(1), 11_000, 103,),
            OfferOutcome::SameTargetContextRefreshed
        );
        assert!(matches!(
            controller.poll(now + Duration::from_secs(1), 11_000, 103),
            BurstAction::Send { send_index: 1, .. }
        ));
        assert!(matches!(
            controller.poll(now + Duration::from_secs(20), 30_000, 150),
            BurstAction::Ended {
                reason: BurstEndReason::Timeout,
                ..
            }
        ));
    }
    fn amount_trigger(id: u8, mint: u8, amount: u64) -> ExecutionTrigger {
        let mut v = trigger(id, mint, 0, amount, 1000);
        v.reason = arb_contracts::TriggerReason::LargeTradeIntent {
            valuation: arb_contracts::TradeValuation::DeclaredWsolInput,
        };
        v.evidence = arb_contracts::TriggerEvidence::Predicted {
            state_slot: 99,
            state_version: 1,
            instruction_index: 0,
        };
        v.trigger_price_move_bps = None;
        v
    }
    #[tokio::test(start_paused = true)]
    async fn amount_candidates_are_ordered_without_preemption_or_unit_comparison() {
        let small = amount_trigger(1, 1, 5_000_000_000);
        let large = amount_trigger(2, 2, 10_000_000_000);
        let price = trigger(3, 3, u32::MAX, 50_000_000, 1000);
        assert!(stronger_than(&large, &small));
        assert!(stronger_than(&small, &price));
        assert!(!can_preempt(&small, &large, 0));
        assert!(!can_preempt(&price, &large, 0));
        assert!(!can_preempt(&large, &price, 0));
        let mut c = BurstController::new(policy(), Duration::from_millis(20));
        let now = Instant::now();
        assert_eq!(c.offer_ready(small, now, 1000, 100), OfferOutcome::Started);
        c.offer_ready(large, now, 1000, 100);
        assert!(
            matches!(c.poll(now,1000,100),BurstAction::Send{trigger,..} if trigger.trigger_id==TriggerId([1;32]))
        );
        assert_eq!(c.active_id(), Some(TriggerId([1; 32])));
        c.revoke(TriggerId([2; 32]));
        assert_eq!(c.active_id(), Some(TriggerId([1; 32])));
        c.revoke(TriggerId([1; 32]));
        assert!(matches!(
            c.poll(now, 1000, 100),
            BurstAction::Ended {
                reason: BurstEndReason::TargetFailed,
                ..
            }
        ));
    }
    #[tokio::test(start_paused = true)]
    async fn predicted_movement_uses_existing_bps_preemption_and_cross_source_id_dedup() {
        let now = Instant::now();
        let mut controller = BurstController::new(policy(), Duration::from_secs(1));
        controller.offer_ready(trigger(1, 1, 800, 5_000_000_000, 10_000), now, 10_000, 100);
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::Send { .. }
        ));
        let mut predicted = trigger(2, 2, 1100, 50_000_000, 10_000);
        predicted.evidence = arb_contracts::TriggerEvidence::Predicted {
            state_slot: 99,
            state_version: 1,
            instruction_index: 0,
        };
        assert_eq!(
            controller.offer_ready(predicted.clone(), now, 10_000, 100),
            OfferOutcome::PendingStored
        );
        assert!(matches!(
            controller.poll(now, 10_000, 100),
            BurstAction::Switched {
                previous_reason: BurstEndReason::Preempted,
                ..
            }
        ));
        predicted.evidence = arb_contracts::TriggerEvidence::Executed;
        assert_eq!(
            controller.offer_ready(predicted, now, 10_000, 100),
            OfferOutcome::Duplicate
        );
    }
}

//! Address-free readiness causes and bounded scope-retirement evidence.
use super::{
    cache::ReadinessGap, initial_keys, MaterializationRequest, MaterializationScope, PrewarmHandle,
    State,
};
use std::{collections::BTreeMap, time::Instant};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ViewMiss {
    Transport,
    Stale,
    ScopeAbsent,
    ScopeEvicted,
    ScopeExpired,
    AccountBudget,
    AdmissionPending,
    SubscriptionPending,
    BaselineMissing,
    BaselineAhead,
    BaselineAfterEvent,
    ValidationPending,
    ValidationFailed,
    PairCoverage,
    CohortTooLarge,
    EventFence,
    HeadLag,
    ViewUnavailable,
}
impl ViewMiss {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transport => "transport",
            Self::Stale => "stale",
            Self::ScopeAbsent => "scope-absent",
            Self::ScopeEvicted => "scope-evicted",
            Self::ScopeExpired => "scope-expired",
            Self::AccountBudget => "account-budget",
            Self::AdmissionPending => "admission-pending",
            Self::SubscriptionPending => "subscription-pending",
            Self::BaselineMissing => "baseline-missing",
            Self::BaselineAhead => "baseline-ahead",
            Self::BaselineAfterEvent => "baseline-after-event",
            Self::ValidationPending => "validation-pending",
            Self::ValidationFailed => "validation-failed",
            Self::PairCoverage => "pair-coverage",
            Self::CohortTooLarge => "cohort-too-large",
            Self::EventFence => "event-fence",
            Self::HeadLag => "head-lag",
            Self::ViewUnavailable => "view-unavailable",
        }
    }
    pub(super) const fn from_gap(gap: ReadinessGap) -> Self {
        match gap {
            ReadinessGap::Unsubscribed | ReadinessGap::Installation => Self::SubscriptionPending,
            ReadinessGap::Baseline => Self::BaselineMissing,
            ReadinessGap::BaselineAhead => Self::BaselineAhead,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) enum RetiredReason {
    Capacity,
    ReadyIdle,
    UnreadyDeadline,
}
/// Diagnostic snapshot of the exact retained scope, not proof for a shared view.
#[derive(Clone, Copy, Debug)]
pub struct ScopeSnapshot {
    pub retained: bool,
    pub prepared_before: Option<bool>,
    pub readmitted_after: Option<&'static str>,
    pub account_admitted: bool,
    pub required_accounts: usize,
    pub baseline_loaded_before: bool,
    pub last_check_failure: Option<super::materializer::MaterializationFailureClass>,
}
impl State {
    pub(super) fn remember_retirement(
        &mut self,
        scope: MaterializationScope,
        reason: RetiredReason,
        now: Instant,
    ) {
        self.retired.insert(scope, (now, reason));
        // Diagnostic history only; never authorizes admission or revives state.
        while self.retired.len() > 256 {
            let oldest = self
                .retired
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(scope, _)| *scope);
            if let Some(oldest) = oldest {
                self.retired.remove(&oldest);
            }
        }
    }
    pub(super) fn scope_miss(&self, request: &MaterializationRequest) -> ViewMiss {
        if initial_keys(request).len() > 100 {
            return ViewMiss::CohortTooLarge;
        }
        let Some(r) = self.recipes.get(&request.scope) else {
            return match self.retired.get(&request.scope).map(|(_, reason)| reason) {
                Some(RetiredReason::Capacity) => ViewMiss::ScopeEvicted,
                Some(RetiredReason::ReadyIdle | RetiredReason::UnreadyDeadline) => {
                    ViewMiss::ScopeExpired
                }
                None => ViewMiss::ScopeAbsent,
            };
        };
        if r.budget_blocked {
            return ViewMiss::AccountBudget;
        }
        if r.account_admitted_at.is_none() {
            return ViewMiss::AdmissionPending;
        }
        if let Some(gap) = self.cache.readiness_gap(&r.required) {
            return ViewMiss::from_gap(gap);
        }
        if r.last_check_failure.is_some() {
            ViewMiss::ValidationFailed
        } else {
            ViewMiss::ValidationPending
        }
    }
}
impl PrewarmHandle {
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    #[must_use]
    pub fn scope_snapshot(&self, scope: MaterializationScope) -> ScopeSnapshot {
        let s = self.state.read().expect("prewarm lock");
        let r = s.recipes.get(&scope);
        let retirement = r
            .and_then(|r| r.readmitted_after)
            .or_else(|| s.retired.get(&scope).map(|(_, reason)| *reason));
        ScopeSnapshot {
            retained: r.is_some(),
            prepared_before: r.map(|r| r.prepared_once || r.ready_since.is_some()),
            readmitted_after: retirement.map(|reason| match reason {
                RetiredReason::Capacity => "capacity",
                RetiredReason::ReadyIdle => "ready-idle",
                RetiredReason::UnreadyDeadline => "unready-deadline",
            }),
            account_admitted: r.is_some_and(|r| r.account_admitted_at.is_some()),
            required_accounts: r.map_or(0, |r| r.required.len()),
            baseline_loaded_before: r.is_some_and(|r| r.baseline_loaded_at.is_some()),
            last_check_failure: r.and_then(|r| r.last_check_failure),
        }
    }
    pub(super) fn readiness_diagnostics(s: &State) {
        let mut gaps = BTreeMap::<ViewMiss, usize>::new();
        let mut failures = BTreeMap::new();
        let mut previously_ready = 0_usize;
        for r in s.recipes.values() {
            previously_ready += usize::from(r.prepared_once || r.ready_since.is_some());
            if let Some(class) = r.last_check_failure {
                *failures.entry(class).or_insert(0_usize) += 1;
            }
            if r.ready_since.is_none() || s.cache.readiness_gap(&r.required).is_some() {
                *gaps.entry(s.scope_miss(&r.request)).or_default() += 1;
            }
        }
        tracing::info!(miss_reasons=?s.miss_reasons, unready_reasons=?gaps, last_check_failures=?failures,
            previously_ready, retirement_history=s.retired.len(), "prewarm readiness detail");
    }
}

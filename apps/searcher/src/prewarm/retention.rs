//! Scope retention and deduplicated account admission, independent of trading selection.
use super::{config::PrewarmConfig, Address, Recipe, State, MIN_ROUTE_RESIDENCE};
use std::{cmp::Reverse, collections::BTreeSet, time::Instant};

pub(super) fn baseline_priority(r: &Recipe, now: Instant) -> (u8, Reverse<bool>, Option<Instant>) {
    let tier = if r.pinned {
        0
    } else if r.recent_until.is_some_and(|until| until > now) {
        1
    } else if r.prepared_once || r.ready_since.is_some() {
        2
    } else {
        3
    };
    // Finish a successfully started finite cohort before opening more cold work.
    // A failed first read earns no progress priority; retry_at still bounds retries.
    (
        tier,
        Reverse(r.baseline_loaded_at.is_some()),
        r.baseline_started,
    )
}

pub(super) fn expire(s: &mut State, config: &PrewarmConfig, now: Instant) {
    let mut retired = Vec::new();
    s.recipes.retain(|scope, r| {
        if r.pinned {
            return true;
        }
        if r.ready_since.is_some() {
            let keep = config
                .ready_idle_ttl
                .is_none_or(|ttl| now.saturating_duration_since(r.touched) < ttl);
            if !keep {
                retired.push((*scope, super::diagnostics::RetiredReason::ReadyIdle));
                s.counters.ready_idle_expired = s.counters.ready_idle_expired.saturating_add(1);
            }
            keep
        } else {
            let keep = r
                .unready_since
                .is_some_and(|at| now.saturating_duration_since(at) < config.unready_timeout);
            if !keep {
                retired.push((*scope, super::diagnostics::RetiredReason::UnreadyDeadline));
                s.counters.unready_expired = s.counters.unready_expired.saturating_add(1);
            }
            keep
        }
    });
    for (scope, reason) in retired {
        s.remember_retirement(scope, reason, now);
    }
}

pub(super) fn allocate(s: &mut State, config: &PrewarmConfig, now: Instant) -> BTreeSet<Address> {
    let mut order = s
        .recipes
        .iter()
        .map(|(scope, r)| {
            let tier = if r.pinned {
                0
            } else if r.recent_until.is_some_and(|until| until > now) {
                1
            } else if r.account_admitted_at.is_some()
                && (r.prepared_once || r.ready_since.is_some())
            {
                2
            } else if r.account_admitted_at.is_some_and(|at| {
                now.saturating_duration_since(at) < MIN_ROUTE_RESIDENCE.min(config.unready_timeout)
            }) {
                3
            } else {
                4
            };
            // Existing protected cohorts take precedence over a new request at the
            // same protected tier. Ordinary scopes retain normal recent-use order.
            (
                *scope,
                (
                    tier,
                    Reverse(tier < 4 && r.account_admitted_at.is_some()),
                    Reverse(r.touched),
                ),
            )
        })
        .collect::<Vec<_>>();
    order.sort_by_key(|(scope, priority)| (*priority, *scope));
    let mut union = BTreeSet::new();
    for (scope, _) in &order {
        let r = s.recipes.get_mut(scope).expect("bounded scope order");
        let extra = r.required.difference(&union).count();
        if r.required.len() <= 100 && union.len().saturating_add(extra) <= config.max_accounts {
            union.extend(&r.required);
            r.account_admitted_at.get_or_insert(now);
            r.budget_blocked = false;
        } else {
            if !r.budget_blocked {
                s.counters.account_deferred = s.counters.account_deferred.saturating_add(1);
            }
            if r.account_admitted_at.take().is_some() {
                r.baseline_loaded_at = None;
                s.counters.account_evictions = s.counters.account_evictions.saturating_add(1);
                if r.ready_since.is_some() {
                    s.counters.ready_account_evictions =
                        s.counters.ready_account_evictions.saturating_add(1);
                }
            }
            r.budget_blocked = true;
            r.invalidate(now);
        }
    }
    // Executed preparation keeps first claim on the unchanged account budget.
    // A prediction cohort is subscribed whole or deferred; no partial READY.
    // Extra pricing keys retain the same pin/recent/established priority as
    // execution admission. Address ordering must not give a cold scope first
    // claim on the remaining capacity ahead of a pinned scope.
    for (scope, _) in &order {
        let r = &s.recipes[scope];
        if r.account_admitted_at.is_none() {
            continue;
        }
        let keys = r
            .required
            .union(&r.prediction_keys)
            .copied()
            .collect::<BTreeSet<_>>();
        if keys.len() <= 100 && union.union(&keys).count() <= config.max_accounts {
            union.extend(keys);
        }
    }
    union
}

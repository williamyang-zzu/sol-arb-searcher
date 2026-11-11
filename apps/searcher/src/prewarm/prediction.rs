//! Prior-slot selection and predicted materialization have no RPC reader.
use super::{
    cache::LocalView,
    event::{LocalPreparation, LocalProof},
    PrewarmHandle, ViewMiss,
};
use crate::{
    coverage::CoveragePolicy,
    materializer::{self, AccountReader, MaterializationFailureClass, MaterializationRequest},
};
use arb_contracts::Address;
use arb_protocol_adapters::{impact, meteora, pump};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

pub use super::history::HistoryMiss;

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum DependencyMiss {
    Busy,
    OutsideRetained,
    ExecutionUnadmitted,
    PredictionUnadmitted,
    PredictionAccountBudget,
    PlanPending,
    Installation,
    Baseline,
    BaselineAhead,
    HistoricalCoverage,
}
impl DependencyMiss {
    pub const ALL: [Self; 10] = [
        Self::Busy,
        Self::OutsideRetained,
        Self::ExecutionUnadmitted,
        Self::PredictionUnadmitted,
        Self::PredictionAccountBudget,
        Self::PlanPending,
        Self::Installation,
        Self::Baseline,
        Self::BaselineAhead,
        Self::HistoricalCoverage,
    ];
}

pub struct PredictionView {
    pub epoch: u64,
    pub version: u64,
    pub sealed_at: Instant,
    pub view: LocalView,
}
impl PrewarmHandle {
    /// Observational classification only. No account identities or repair work exported.
    #[must_use]
    pub fn dependency_miss(&self, pool: Address, keys: &BTreeSet<Address>) -> DependencyMiss {
        let Ok(s) = self.state.try_read() else {
            return DependencyMiss::Busy;
        };
        let retained = s
            .recipes
            .values()
            .filter(|r| {
                r.request.scope.pump_pool() == pool
                    || r.request.meteora_pairs.iter().any(|p| p.address == pool)
            })
            .collect::<Vec<_>>();
        if retained.is_empty() {
            return DependencyMiss::OutsideRetained;
        }
        if retained.iter().all(|r| r.account_admitted_at.is_none()) {
            return DependencyMiss::ExecutionUnadmitted;
        }
        match s.cache.readiness_gap(keys) {
            Some(super::cache::ReadinessGap::Unsubscribed) => {
                let covering = retained
                    .iter()
                    .filter(|r| {
                        keys.iter()
                            .all(|k| r.required.contains(k) || r.prediction_keys.contains(k))
                    })
                    .collect::<Vec<_>>();
                if covering.is_empty() {
                    DependencyMiss::PredictionUnadmitted
                } else if covering.iter().all(|r| {
                    s.cache
                        .plan
                        .accounts
                        .iter()
                        .chain(&r.required)
                        .chain(&r.prediction_keys)
                        .copied()
                        .collect::<BTreeSet<_>>()
                        .len()
                        > self.config.max_accounts
                }) {
                    DependencyMiss::PredictionAccountBudget
                } else {
                    DependencyMiss::PlanPending
                }
            }
            Some(super::cache::ReadinessGap::Installation) => DependencyMiss::Installation,
            Some(super::cache::ReadinessGap::Baseline) => DependencyMiss::Baseline,
            Some(super::cache::ReadinessGap::BaselineAhead) => DependencyMiss::BaselineAhead,
            None => DependencyMiss::HistoricalCoverage,
        }
    }
    /// Hints only extend already retained routes. No cold event can await this repair.
    pub fn hint_prediction(&self, pool: Address, keys: &[Address]) {
        let Ok(mut s) = self.state.try_write() else {
            return;
        };
        if s.cache.history.capacity == 0 || keys.len() > 100 {
            return;
        }
        for recipe in s.recipes.values_mut().filter(|r| {
            r.request.scope.pump_pool() == pool
                || r.request.meteora_pairs.iter().any(|p| p.address == pool)
        }) {
            let replacement = keys.iter().copied().collect::<BTreeSet<_>>();
            let desired = recipe
                .prediction_sets
                .iter()
                .filter(|(owner, _)| **owner != pool)
                .flat_map(|(_, keys)| keys.iter())
                .chain(&replacement)
                .chain(&recipe.prediction_base_keys)
                .copied()
                .collect::<BTreeSet<_>>();
            if recipe.required.union(&desired).count() > 100 {
                continue;
            }
            if recipe.prediction_sets.get(&pool) != Some(&replacement) {
                recipe.prediction_sets.insert(pool, replacement);
                recipe.prediction_keys = desired;
                recipe.retry_at = Instant::now();
            }
        }
    }
    /// Existing ordinary-swap scopes provide pricing dependencies before a Shred intent.
    pub(super) fn seed_prediction_dependencies(&self) {
        let hints = {
            let s = self.state.read().expect("prewarm lock");
            if s.cache.history.capacity == 0 {
                return;
            }
            s.recipes
                .values()
                .filter_map(|r| {
                    let keys = [r.request.scope.pump_pool()].into_iter().collect();
                    let view = s.cache.view(
                        &keys,
                        s.cache.completed,
                        self.max_lag,
                        self.max_age,
                        Instant::now(),
                    )?;
                    let pool = pump::parse_pool(
                        view.accounts.get(&r.request.scope.pump_pool())?.as_ref()?,
                    )
                    .ok()?;
                    let mut keys = impact::pump_prediction_dependencies(&pool);
                    // Mint ownership/extensions are part of the bounded DLMM estimator.
                    for pair in &r.request.meteora_pairs {
                        let set = [pair.address].into_iter().collect();
                        if let Some(view) = s.cache.view(
                            &set,
                            s.cache.completed,
                            self.max_lag,
                            self.max_age,
                            Instant::now(),
                        ) {
                            if let Some(account) =
                                view.accounts.get(&pair.address).and_then(Option::as_ref)
                            {
                                if let Ok(pair) = meteora::parse_pair(account) {
                                    keys.extend([pair.token_x_mint, pair.token_y_mint]);
                                }
                            }
                        }
                    }
                    Some((r.request.scope, keys.into_iter().collect::<BTreeSet<_>>()))
                })
                .collect::<Vec<_>>()
        };
        let Ok(mut s) = self.state.try_write() else {
            return;
        };
        for (scope, keys) in hints {
            let Some(recipe) = s.recipes.get_mut(&scope) else {
                continue;
            };
            let desired = recipe
                .prediction_sets
                .values()
                .flatten()
                .chain(&keys)
                .copied()
                .collect::<BTreeSet<_>>();
            if recipe.required.union(&desired).count() <= 100 && recipe.prediction_base_keys != keys
            {
                recipe.prediction_base_keys = keys;
                recipe.prediction_keys = desired;
                recipe.retry_at = Instant::now();
            }
        }
    }
    /// A view must have been sealed before original Entry ingress, not merely before parsing.
    #[must_use]
    pub fn prediction_view(
        &self,
        keys: &BTreeSet<Address>,
        version: Option<u64>,
        target: u64,
        received: Instant,
        max_age: Duration,
        max_lag: u64,
    ) -> Option<PredictionView> {
        self.prediction_view_result(keys, version, target, received, max_age, max_lag)
            .ok()
    }
    /// # Errors
    /// Returns an explicit Unknown cause; never waits or starts RPC.
    pub fn prediction_view_result(
        &self,
        keys: &BTreeSet<Address>,
        version: Option<u64>,
        target: u64,
        received: Instant,
        max_age: Duration,
        max_lag: u64,
    ) -> Result<PredictionView, HistoryMiss> {
        let s = self.state.try_read().map_err(|_| HistoryMiss::Busy)?;
        if !self.transport_current(&s) {
            return Err(HistoryMiss::Transport);
        }
        if s.cache
            .progress_at
            .is_none_or(|t| t.elapsed() > self.max_age)
        {
            return Err(HistoryMiss::Stale);
        }
        let age = max_age.min(self.max_age);
        let lag = max_lag.min(self.max_lag);
        let sealed = s
            .cache
            .historical(version, target, received, age, lag, keys)
            .ok_or_else(|| {
                s.cache
                    .historical_miss(version, target, received, age, lag, keys)
            })?;
        Ok(PredictionView {
            epoch: s.epoch,
            version: sealed.version,
            sealed_at: sealed.sealed_at,
            view: sealed.project(keys).ok_or(HistoryMiss::Dependencies)?,
        })
    }
    #[must_use]
    pub fn prediction_valid(
        &self,
        version: u64,
        target: u64,
        received: Instant,
        max_age: Duration,
        max_lag: u64,
    ) -> bool {
        self.prediction_view(
            &BTreeSet::new(),
            Some(version),
            target,
            received,
            max_age,
            max_lag,
        )
        .is_some()
    }
    /// Re-run ordinary route checks on the exact historical version that produced the signal.
    /// # Panics
    /// A poisoned internal read-trace mutex terminates fail closed.
    pub async fn prepare_prediction(
        &self,
        request: &MaterializationRequest,
        version: u64,
        target: u64,
        received: Instant,
        policy: CoveragePolicy,
        check_output: bool,
    ) -> LocalPreparation {
        if super::initial_keys(request).len() > 100 {
            return unavailable();
        }
        // Use dependencies present in the evidence version, not a newer recipe's
        // BinArray set. Validate only actual reads, so unrelated membership churn
        // cannot make a small complete historical route appear incomplete.
        let (epoch, sealed) = {
            let Ok(s) = self.state.try_read() else {
                return unavailable();
            };
            if !self.transport_current(&s) {
                return unavailable();
            }
            let Some(view) = s.cache.historical(
                Some(version),
                target,
                received,
                self.max_age,
                self.max_lag,
                &BTreeSet::new(),
            ) else {
                return unavailable();
            };
            (s.epoch, view.clone())
        };
        let Some(view) = sealed.project(&sealed.members.keys().copied().collect()) else {
            return unavailable();
        };
        let proof = LocalProof {
            epoch,
            context_slot: view.context_slot,
            captured_at: sealed.sealed_at,
        };
        let mut local = request.clone();
        local.min_context_slot = view.context_slot;
        let requested = std::sync::Mutex::new(BTreeSet::new());
        let result = materializer::materialize_from(
            AccountReader::TracingLocal {
                view: &view,
                requested: &requested,
            },
            &local,
            policy,
            check_output,
        )
        .await;
        if let Err(error) = &result {
            self.local_rejection(request.scope, error);
        }
        let used = requested.into_inner().expect("historical read trace");
        if used.len() > 100
            || !self.accepts_local_proof(proof)
            || self
                .prediction_view(
                    &used,
                    Some(version),
                    target,
                    received,
                    self.max_age,
                    self.max_lag,
                )
                .is_none_or(|checked| checked.epoch != epoch)
        {
            return unavailable();
        }
        LocalPreparation {
            proof: Some(proof),
            miss: None,
            result: result
                .map(|mut out| {
                    out.local_epoch = Some(epoch);
                    out
                })
                .map_err(|e| materializer::classify_failure(&e)),
        }
    }
}
fn unavailable() -> LocalPreparation {
    LocalPreparation {
        proof: None,
        miss: Some(ViewMiss::ViewUnavailable),
        result: Err(MaterializationFailureClass::LocalStateUnavailable),
    }
}

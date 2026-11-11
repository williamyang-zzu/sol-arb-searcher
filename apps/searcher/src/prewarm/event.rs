//! Executed-event preparation has no RPC client. Unknown state skips this event.
use super::{cache::LocalView, PrewarmHandle, ViewMiss, ViewUse};
use crate::{
    coverage::CoveragePolicy,
    materializer::{
        self, AccountReader, MaterializationFailureClass, MaterializationOutcome,
        MaterializationRequest,
    },
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct LocalProof {
    pub epoch: u64,
    pub context_slot: u64,
    pub(super) captured_at: Instant,
}
#[derive(Debug)]
pub struct LocalPreparation {
    pub proof: Option<LocalProof>,
    pub miss: Option<ViewMiss>,
    pub result: Result<MaterializationOutcome, MaterializationFailureClass>,
}
impl PrewarmHandle {
    /// Revalidates positive AND negative results before their owner consumes them.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    #[must_use]
    pub fn accepts_local_proof(&self, proof: LocalProof) -> bool {
        let s = self.state.read().expect("prewarm lock");
        self.transport_current(&s)
            && s.epoch == proof.epoch
            && proof.captured_at.elapsed() <= self.max_age
            && s.cache
                .progress_at
                .is_some_and(|at| at.elapsed() <= self.max_age)
            && s.cache.completed >= proof.context_slot
            && s.cache.completed.saturating_sub(proof.context_slot) <= self.max_lag
    }
    /// Uses only already acquired, continuously maintained account bytes. A fresh
    /// baseline acquired after receipt cannot rescue this event. Missing readers
    /// remain Unknown and only schedule bounded background work for later events.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub async fn prepare_event(
        &self,
        request: &MaterializationRequest,
        received: Instant,
        head: u64,
        policy: CoveragePolicy,
        check_output_liquidity: bool,
        catchup_budget: Duration,
    ) -> LocalPreparation {
        let selected = self
            .view_after_catchup_for(
                request,
                head,
                catchup_budget,
                ViewUse::EventCheck { received },
            )
            .await;
        let (epoch, view) = match selected {
            Ok(selected) => selected,
            Err(miss) => {
                let mut s = self.state.write().expect("prewarm lock");
                s.counters.local_deferred = s.counters.local_deferred.saturating_add(1);
                return LocalPreparation {
                    proof: None,
                    miss: Some(miss),
                    result: Err(MaterializationFailureClass::LocalStateUnavailable),
                };
            }
        };
        let proof = LocalProof {
            epoch,
            context_slot: view.context_slot,
            captured_at: Instant::now(),
        };
        let result = materializer::materialize_from(
            AccountReader::Local(&view),
            request,
            policy,
            check_output_liquidity,
        )
        .await;
        if !self.accepts_local_proof(proof) {
            let mut s = self.state.write().expect("prewarm lock");
            s.counters.local_deferred = s.counters.local_deferred.saturating_add(1);
            return LocalPreparation {
                proof: None,
                miss: Some(ViewMiss::Transport),
                result: Err(MaterializationFailureClass::LocalStateUnavailable),
            };
        }
        match &result {
            Ok(_) => self.local_result(true),
            Err(error) => self.local_rejection(request.scope, error),
        }
        LocalPreparation {
            proof: Some(proof),
            miss: None,
            result: result
                .map(|mut outcome| {
                    outcome.local_epoch = Some(epoch);
                    outcome
                })
                .map_err(|error| materializer::classify_failure(&error)),
        }
    }
    /// Gives an already complete READY cohort a bounded chance to cross the event fence.
    /// Cold, incomplete, stale or disconnected state never waits. No RPC is used here.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub async fn view_after_catchup(
        &self,
        request: &MaterializationRequest,
        head: u64,
        budget: Duration,
    ) -> Option<(u64, LocalView)> {
        self.view_after_catchup_result(request, head, budget)
            .await
            .ok()
    }
    /// Returns a counted address-free miss cause without changing readiness proofs.
    /// # Errors
    /// Rejects unavailable state or exhausted bounded catchup.
    /// # Panics
    /// A poisoned state lock terminates fail closed.
    pub async fn view_after_catchup_result(
        &self,
        request: &MaterializationRequest,
        head: u64,
        budget: Duration,
    ) -> Result<(u64, LocalView), ViewMiss> {
        self.view_after_catchup_for(request, head, budget, ViewUse::ReadyRoute)
            .await
    }
    async fn view_after_catchup_for(
        &self,
        request: &MaterializationRequest,
        head: u64,
        budget: Duration,
        purpose: ViewUse,
    ) -> Result<(u64, LocalView), ViewMiss> {
        let budget = budget.min(Duration::from_millis(500));
        let started = Instant::now();
        let mut waiting_epoch = None;
        loop {
            {
                let mut s = self.state.write().expect("prewarm lock");
                if waiting_epoch.is_some_and(|epoch| epoch != s.epoch) {
                    return Self::record_view(&mut s, Err(ViewMiss::Transport));
                }
                let selected = self.select_view_for(&s, request, head, purpose);
                if selected.is_ok() {
                    if waiting_epoch.is_some() {
                        s.counters.catchup_ready = s.counters.catchup_ready.saturating_add(1);
                    }
                    return Self::record_view(&mut s, selected);
                }
                let mut probe = request.clone();
                probe.min_context_slot = s.cache.completed;
                let can_wait = matches!(selected, Err(ViewMiss::EventFence))
                    && s.cache.completed < request.min_context_slot
                    && self.select_view_for(&s, &probe, head, purpose).is_ok();
                if !can_wait || started.elapsed() >= budget {
                    if can_wait && waiting_epoch.is_some() {
                        s.counters.catchup_timeout = s.counters.catchup_timeout.saturating_add(1);
                    }
                    return Self::record_view(&mut s, selected);
                }
                if waiting_epoch.is_none() {
                    waiting_epoch = Some(s.epoch);
                    s.counters.catchup_waits = s.counters.catchup_waits.saturating_add(1);
                }
            }
            tokio::time::sleep(
                budget
                    .saturating_sub(started.elapsed())
                    .min(Duration::from_millis(20)),
            )
            .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{config::PrewarmConfig, State};
    use super::*;
    use std::sync::{Arc, RwLock};
    use tokio::sync::watch;

    #[test]
    fn asynchronous_local_proof_expires_on_epoch_age_progress_and_context_gap() {
        let (_, health) = watch::channel(Some(1));
        let mut state = State {
            connected_epoch: Some(1),
            ..Default::default()
        };
        state.cache.completed = 100;
        state.cache.progress_at = Some(Instant::now());
        let warm = PrewarmHandle {
            state: Arc::new(RwLock::new(state)),
            transport_healthy: health,
            config: PrewarmConfig::default(),
            max_lag: 32,
            max_age: Duration::from_secs(5),
        };
        let proof = LocalProof {
            epoch: 0,
            context_slot: 100,
            captured_at: Instant::now(),
        };
        assert!(warm.accepts_local_proof(proof));
        assert!(!warm.accepts_local_proof(LocalProof {
            captured_at: Instant::now().checked_sub(Duration::from_secs(6)).unwrap(),
            ..proof
        }));
        assert!(!warm.accepts_local_proof(LocalProof { epoch: 1, ..proof }));
        warm.state.write().unwrap().cache.completed = 133;
        assert!(!warm.accepts_local_proof(proof));
        warm.state.write().unwrap().cache.completed = 100;
        warm.state.write().unwrap().cache.progress_at =
            Some(Instant::now().checked_sub(Duration::from_secs(6)).unwrap());
        assert!(!warm.accepts_local_proof(proof));
    }
}

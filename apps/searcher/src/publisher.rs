//! Publishes versioned execution requests through a replaceable process boundary.

use arb_contracts::{
    CandidateEnvelope, CandidateUpdate, FeedPayload, SourceHealth, CURRENT_SCHEMA_VERSION,
};
use tokio::sync::watch;

pub struct CandidatePublisher {
    epoch: u64,
    sequence: u64,
    sender: watch::Sender<CandidateEnvelope>,
    current: Vec<(arb_contracts::CandidateId, u64)>,
    source_health: SourceHealth,
}

impl CandidatePublisher {
    #[must_use]
    /// Creates a latest-state publisher for a non-zero process epoch.
    ///
    /// # Panics
    ///
    /// Panics if `epoch` is zero.
    pub fn new(epoch: u64) -> (Self, watch::Receiver<CandidateEnvelope>) {
        assert!(epoch > 0, "stream epoch must be non-zero");
        let initial = CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: epoch,
            sequence: 1,
            source_health: SourceHealth::default(),
            payload: FeedPayload::Clear,
        };
        let (sender, receiver) = watch::channel(initial);
        (
            Self {
                epoch,
                sequence: 1,
                sender,
                current: Vec::new(),
                source_health: SourceHealth::default(),
            },
            receiver,
        )
    }

    pub fn set(&mut self, candidates: Vec<CandidateUpdate>) {
        if !self.source_health.ready {
            self.clear();
            return;
        }
        let identity: Vec<_> = candidates
            .iter()
            .map(|candidate| (candidate.candidate_id, candidate.candidate_version))
            .collect();
        if self.current == identity {
            return;
        }
        self.current = identity;
        self.publish(FeedPayload::Set(candidates));
    }

    pub fn clear(&mut self) {
        if !self.current.is_empty() {
            self.current.clear();
            self.publish(FeedPayload::Clear);
        }
    }

    /// Refresh the liveness lease without replacing the latest full-state payload.
    pub fn refresh_health(&mut self, health: SourceHealth) {
        self.source_health = health;
        if !health.ready {
            self.current.clear();
        }
        let payload = if health.ready {
            self.sender.borrow().payload.clone()
        } else {
            FeedPayload::Clear
        };
        self.publish(payload);
    }

    fn publish(&mut self, payload: FeedPayload) {
        self.sequence = self.sequence.saturating_add(1);
        self.sender.send_replace(CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: self.epoch,
            sequence: self.sequence,
            source_health: self.source_health,
            payload,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> CandidateUpdate {
        use arb_contracts::{
            Address, CandidateKey, ExecutionProfileId, MarketExecutionContext, SnapshotRef,
        };
        let address = Address::new([1; 32]);
        let key = CandidateKey {
            target_mint: address,
            pump_pool: address,
            meteora_pool: address,
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 1,
                observed_at_unix_ms: 1,
            },
            valid_until_slot: 132,
            market: MarketExecutionContext {
                target_token_program: address,
                pump_is_cashback_coin: false,
                pump_global_config: address,
                pump_base_vault: address,
                pump_quote_vault: address,
                pump_protocol_fee_recipient: address,
                pump_buyback_fee_recipient: address,
                pump_coin_creator: address,
                meteora_bitmap_extension: None,
                meteora_reserve_x: address,
                meteora_reserve_y: address,
                meteora_oracle: address,
                meteora_bin_arrays: vec![address],
            },
        }
    }

    #[test]
    fn initial_state_is_clear() {
        let (_, receiver) = CandidatePublisher::new(7);
        assert!(matches!(receiver.borrow().payload, FeedPayload::Clear));
        assert!(!receiver.borrow().source_health.ready);
    }

    #[test]
    fn health_refresh_keeps_full_state_and_revokes_it_on_failure() {
        let (mut publisher, receiver) = CandidatePublisher::new(7);
        let ready = SourceHealth {
            ready: true,
            observed_slot: 100,
        };
        publisher.refresh_health(ready);
        publisher.set(vec![candidate()]);
        let sequence = receiver.borrow().sequence;
        publisher.refresh_health(ready);
        assert_eq!(receiver.borrow().sequence, sequence + 1);
        assert!(matches!(receiver.borrow().payload, FeedPayload::Set(_)));
        assert!(receiver.borrow().validate_version().is_ok());
        publisher.refresh_health(SourceHealth::default());
        assert!(matches!(receiver.borrow().payload, FeedPayload::Clear));
        publisher.refresh_health(ready);
        assert!(matches!(receiver.borrow().payload, FeedPayload::Clear));
    }
}

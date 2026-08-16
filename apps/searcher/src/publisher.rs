//! Publishes versioned execution requests through a replaceable process boundary.

use arb_contracts::{CandidateEnvelope, CandidateUpdate, FeedPayload, CURRENT_SCHEMA_VERSION};
use tokio::sync::watch;

pub struct CandidatePublisher {
    epoch: u64,
    sequence: u64,
    sender: watch::Sender<CandidateEnvelope>,
    current: Option<(arb_contracts::CandidateId, u64)>,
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
            payload: FeedPayload::Clear,
        };
        let (sender, receiver) = watch::channel(initial);
        (
            Self {
                epoch,
                sequence: 1,
                sender,
                current: None,
            },
            receiver,
        )
    }

    pub fn set(&mut self, candidate: CandidateUpdate) {
        let identity = (candidate.candidate_id, candidate.candidate_version);
        if self.current == Some(identity) {
            return;
        }
        self.current = Some(identity);
        self.publish(FeedPayload::Set(Box::new(candidate)));
    }

    pub fn clear(&mut self) {
        if self.current.take().is_some() {
            self.publish(FeedPayload::Clear);
        }
    }

    fn publish(&mut self, payload: FeedPayload) {
        self.sequence = self.sequence.saturating_add(1);
        self.sender.send_replace(CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: self.epoch,
            sequence: self.sequence,
            payload,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_is_clear() {
        let (_, receiver) = CandidatePublisher::new(7);
        assert!(matches!(receiver.borrow().payload, FeedPayload::Clear));
    }
}

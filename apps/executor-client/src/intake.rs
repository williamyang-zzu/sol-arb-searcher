//! Validates and deduplicates versioned execution requests.

use std::time::Duration;

use anyhow::Result;
use arb_candidate_feed::pb::{candidate_feed_client::CandidateFeedClient, SubscribeRequest};
use arb_contracts::{
    CandidateEnvelope, CandidateUpdate, ExecutionProfileId, FeedPayload, CURRENT_SCHEMA_VERSION,
};
use tokio::{sync::watch, time::sleep};

pub struct CandidateIntake {
    endpoint: String,
    profile_id: ExecutionProfileId,
}

impl CandidateIntake {
    #[must_use]
    pub fn new(endpoint: String, profile_id: ExecutionProfileId) -> Self {
        Self {
            endpoint,
            profile_id,
        }
    }

    pub async fn run(self, sender: watch::Sender<Option<CandidateUpdate>>) {
        let mut state = StreamState::default();
        loop {
            if let Err(error) = self.consume_once(&sender, &mut state).await {
                tracing::warn!(error = %redact_transport_error(&error), "candidate feed disconnected");
                sender.send_replace(None);
                sleep(Duration::from_millis(250)).await;
            }
        }
    }

    async fn consume_once(
        &self,
        sender: &watch::Sender<Option<CandidateUpdate>>,
        state: &mut StreamState,
    ) -> Result<()> {
        let mut client = CandidateFeedClient::connect(self.endpoint.clone()).await?;
        let mut stream = client
            .subscribe(SubscribeRequest {
                supported_schema_version: u32::from(CURRENT_SCHEMA_VERSION),
                execution_profile_id: self.profile_id.0,
            })
            .await?
            .into_inner();
        while let Some(message) = stream.message().await? {
            let envelope = CandidateEnvelope::try_from(message)?;
            envelope.validate_version()?;
            if !state.accepts(envelope.stream_epoch, envelope.sequence) {
                continue;
            }
            match envelope.payload {
                FeedPayload::Set(candidate)
                    if candidate.execution_profile_id == self.profile_id =>
                {
                    tracing::debug!(
                        source_slot = candidate.snapshot.source_slot,
                        valid_until_slot = candidate.valid_until_slot,
                        candidate_version = candidate.candidate_version,
                        "candidate update accepted"
                    );
                    sender.send_replace(Some(*candidate));
                }
                FeedPayload::Set(_) | FeedPayload::Clear => {
                    sender.send_replace(None);
                }
                FeedPayload::Heartbeat { .. } => {}
            }
        }
        anyhow::bail!("candidate feed ended")
    }
}

#[derive(Default)]
struct StreamState {
    epoch: u64,
    sequence: u64,
}

impl StreamState {
    fn accepts(&mut self, epoch: u64, sequence: u64) -> bool {
        if epoch < self.epoch || (epoch == self.epoch && sequence <= self.sequence) {
            return false;
        }
        self.epoch = epoch;
        self.sequence = sequence;
        true
    }
}

fn redact_transport_error(error: &anyhow::Error) -> &'static str {
    let _ = error;
    "candidate transport error [endpoint redacted]"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_state_rejects_replay_and_old_epoch() {
        let mut state = StreamState::default();
        assert!(state.accepts(2, 1));
        assert!(!state.accepts(2, 1));
        assert!(!state.accepts(1, 99));
        assert!(state.accepts(2, 2));
        assert!(state.accepts(3, 1));
    }
}

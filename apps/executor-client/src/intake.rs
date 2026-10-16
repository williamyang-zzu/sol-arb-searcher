//! Validates and deduplicates versioned execution requests.

use std::time::Duration;

use anyhow::Result;
use arb_candidate_feed::pb::{candidate_feed_client::CandidateFeedClient, SubscribeRequest};
use arb_contracts::{
    CandidateEnvelope, CandidateUpdate, ExecutionProfileId, FeedPayload, SourceFreshnessPolicy,
    SourceHealthSample, CURRENT_SCHEMA_VERSION,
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

    pub async fn run(self, sender: watch::Sender<Vec<CandidateUpdate>>) {
        let (health_sender, _health_receiver) = watch::channel(None);
        self.run_with_health(sender, health_sender, SourceFreshnessPolicy::default())
            .await;
    }

    pub async fn run_with_health(
        self,
        sender: watch::Sender<Vec<CandidateUpdate>>,
        health_sender: watch::Sender<Option<SourceHealthSample>>,
        policy: SourceFreshnessPolicy,
    ) {
        let mut state = StreamState::default();
        loop {
            if let Err(error) = self
                .consume_once(&sender, &health_sender, policy, &mut state)
                .await
            {
                tracing::warn!(error = %redact_transport_error(&error), "candidate feed disconnected");
                sender.send_replace(Vec::new());
                health_sender.send_replace(None);
                sleep(Duration::from_millis(250)).await;
            }
        }
    }

    async fn consume_once(
        &self,
        sender: &watch::Sender<Vec<CandidateUpdate>>,
        health_sender: &watch::Sender<Option<SourceHealthSample>>,
        policy: SourceFreshnessPolicy,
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
        let mut lease_deadline = tokio::time::Instant::now() + policy.max_age;
        while let Some(message) =
            tokio::time::timeout_at(lease_deadline, stream.message()).await??
        {
            let envelope = CandidateEnvelope::try_from(message)?;
            envelope.validate_version()?;
            if !state.accepts(envelope.stream_epoch, envelope.sequence) {
                continue;
            }
            if let FeedPayload::Set(candidates) = &envelope.payload {
                anyhow::ensure!(
                    candidates.iter().all(|candidate| {
                        candidate.execution_profile_id == self.profile_id
                            && candidate.validate(candidate.snapshot.source_slot).is_ok()
                    }),
                    "invalid candidate batch"
                );
            }
            lease_deadline = tokio::time::Instant::now() + policy.max_age;
            health_sender.send_replace(Some(SourceHealthSample {
                health: envelope.source_health,
                received_at: std::time::Instant::now(),
            }));
            if !envelope.source_health.ready || envelope.source_health.observed_slot == 0 {
                sender.send_replace(Vec::new());
                continue;
            }
            match envelope.payload {
                FeedPayload::Set(candidates) => {
                    tracing::debug!(candidates = candidates.len(), "candidate batch accepted");
                    sender.send_replace(candidates);
                }
                FeedPayload::Clear => {
                    sender.send_replace(Vec::new());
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

    #[tokio::test]
    async fn loopback_health_expires_on_replayed_frames_and_rejects_old_schema() {
        use arb_candidate_feed::{
            pb::candidate_feed_server::CandidateFeedServer, server::CandidateFeedService,
        };
        use arb_contracts::SourceHealth;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let envelope = |sequence, ready| CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: 1,
            sequence,
            source_health: SourceHealth {
                ready,
                observed_slot: 100,
            },
            payload: FeedPayload::Clear,
        };
        let (publisher, receiver) = watch::channel(envelope(1, true));
        let server = tokio::spawn(
            tonic::transport::Server::builder()
                .add_service(CandidateFeedServer::new(CandidateFeedService::new(
                    receiver,
                    ExecutionProfileId(1),
                )))
                .serve(address),
        );
        let policy = SourceFreshnessPolicy {
            max_age: Duration::from_millis(150),
            ..SourceFreshnessPolicy::default()
        };
        let (candidates, _) = watch::channel(Vec::new());
        let (health_sender, mut health) = watch::channel(None);
        let intake = tokio::spawn(
            CandidateIntake::new(format!("http://{address}"), ExecutionProfileId(1))
                .run_with_health(candidates, health_sender, policy),
        );
        tokio::time::timeout(Duration::from_secs(3), health.wait_for(Option::is_some))
            .await
            .unwrap()
            .unwrap();
        let first = health.borrow().unwrap();
        assert!(first.is_fresh(policy, 100));
        // Replayed sequences arrive continuously, but cannot renew evidence.
        for _ in 0..10 {
            publisher.send_replace(envelope(1, true));
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(!health
            .borrow()
            .is_some_and(|sample| sample.is_fresh(policy, 100)));
        publisher.send_replace(envelope(2, true));
        tokio::time::timeout(
            Duration::from_secs(3),
            health.wait_for(|value| {
                value.is_some_and(|sample| sample.received_at > first.received_at)
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(health.borrow().unwrap().is_fresh(policy, 100));
        publisher.send_replace(envelope(3, false));
        tokio::time::timeout(
            Duration::from_secs(3),
            health.wait_for(|value| value.is_some_and(|sample| !sample.health.ready)),
        )
        .await
        .unwrap()
        .unwrap();
        publisher.send_replace(CandidateEnvelope {
            schema_version: 3,
            ..envelope(4, true)
        });
        tokio::time::timeout(Duration::from_secs(3), health.wait_for(Option::is_none))
            .await
            .unwrap()
            .unwrap();
        intake.abort();
        server.abort();
    }
}

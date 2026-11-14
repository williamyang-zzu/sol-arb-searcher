//! Consumes the non-durable trigger stream without coalescing live events.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use anyhow::Result;
use arb_contracts::{
    ExecutionProfileId, TriggerEnvelope, TriggerId, CURRENT_TRIGGER_SCHEMA_VERSION,
};
use arb_trigger_feed::pb::{trigger_feed_client::TriggerFeedClient, SubscribeRequest};
use tokio::time::sleep;

use crate::trigger_queue::TriggerQueue;

pub struct TriggerIntake {
    endpoint: String,
    profile_id: ExecutionProfileId,
}

impl TriggerIntake {
    #[must_use]
    pub fn new(endpoint: String, profile_id: ExecutionProfileId) -> Self {
        Self {
            endpoint,
            profile_id,
        }
    }

    pub async fn run(self, queue: TriggerQueue) {
        let mut state = StreamState::default();
        loop {
            if let Err(error) = self.consume_once(&queue, &mut state).await {
                let cleared = queue.clear().await;
                tracing::warn!(
                    cleared_triggers = cleared,
                    error = %redact_transport_error(&error),
                    "execution trigger feed disconnected; pending events cleared"
                );
                sleep(Duration::from_millis(250)).await;
            }
        }
    }

    async fn consume_once(&self, queue: &TriggerQueue, state: &mut StreamState) -> Result<()> {
        let mut client = TriggerFeedClient::connect(self.endpoint.clone()).await?;
        let mut stream = client
            .subscribe(SubscribeRequest {
                supported_schema_version: u32::from(CURRENT_TRIGGER_SCHEMA_VERSION),
                execution_profile_id: self.profile_id.0,
            })
            .await?
            .into_inner();
        tracing::info!("execution trigger feed subscribed");
        while let Some(message) = stream.message().await? {
            let received = std::time::Instant::now();
            let envelope = TriggerEnvelope::try_from(message)?;
            if !state.accepts(envelope.stream_epoch, envelope.sequence) {
                continue;
            }
            if envelope.trigger.execution_profile_id != self.profile_id
                || envelope
                    .validate(envelope.trigger.candidate.snapshot.source_slot)
                    .is_err()
            {
                continue;
            }
            if envelope.target_failed {
                queue.revoke(envelope.trigger.trigger_id).await;
                continue;
            }
            let Some(received) = state.first_receipt(
                envelope.trigger.trigger_id,
                envelope.trigger.candidate.snapshot.source_slot,
                envelope.trigger.valid_until_slot,
                received,
            )?
            else {
                continue;
            };
            if queue.push_at(envelope.trigger, received).await {
                tracing::info!("oldest pending trigger evicted to preserve event freshness");
            }
        }
        anyhow::bail!("execution trigger feed ended")
    }
}

#[derive(Default)]
struct StreamState {
    epoch: u64,
    sequence: u64,
    head_slot: u64,
    receipts: BTreeMap<TriggerId, (Instant, u64)>,
}

impl StreamState {
    fn first_receipt(
        &mut self,
        id: TriggerId,
        source_slot: u64,
        valid_until: u64,
        received: Instant,
    ) -> Result<Option<Instant>> {
        self.head_slot = self.head_slot.max(source_slot);
        self.receipts
            .retain(|_, (_, until)| *until >= self.head_slot);
        if valid_until < self.head_slot {
            return Ok(None);
        }
        if let Some((first, _)) = self.receipts.get(&id) {
            return Ok(Some(*first));
        }
        anyhow::ensure!(
            self.receipts.len() < 4096,
            "trigger ingress history exhausted"
        );
        self.receipts.insert(id, (received, valid_until));
        Ok(Some(received))
    }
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
    "trigger transport error [endpoint redacted]"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_after_queue_eviction_keeps_original_ingress_and_expired_ids_do_not_revive() {
        let mut state = StreamState::default();
        let first = Instant::now();
        let id = TriggerId([1; 32]);
        assert_eq!(state.first_receipt(id, 10, 12, first).unwrap(), Some(first));
        let later = first + Duration::from_secs(1);
        assert_eq!(state.first_receipt(id, 11, 12, later).unwrap(), Some(first));
        state
            .first_receipt(TriggerId([2; 32]), 13, 15, later)
            .unwrap();
        assert!(state.first_receipt(id, 10, 12, later).unwrap().is_none());
    }

    #[test]
    fn stream_state_rejects_duplicates_and_old_epochs() {
        let mut state = StreamState::default();
        assert!(state.accepts(1, 1));
        assert!(!state.accepts(1, 1));
        assert!(!state.accepts(0, 2));
        assert!(state.accepts(1, 2));
        assert!(state.accepts(2, 1));
    }
}

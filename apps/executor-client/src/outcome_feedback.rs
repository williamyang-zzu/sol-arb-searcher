//! Converts asynchronous terminal outcomes into bounded candidate feedback.

use std::time::Duration;

use arb_contracts::TriggerId;
use solana_signature::Signature;
use tokio::sync::mpsc;

use crate::{
    broadcaster::{RpcTransport, SignatureOutcome},
    candidate_selector::CandidateQuoteKey,
    failure::is_best_direction_quote_incomplete,
    transaction_builder::PreparedTransaction,
};

const STATUS_POLL_INTERVAL: Duration = Duration::from_millis(500);
const STATUS_BATCH_SIZE: usize = 256;

#[derive(Clone)]
pub struct MonitoredAttempt {
    pub quote_key: CandidateQuoteKey,
    pub trigger_id: Option<TriggerId>,
    pub candidate_source_slot: u64,
    pub candidate_version: u64,
    pub signature: Signature,
    pub last_valid_block_height: u64,
}

impl MonitoredAttempt {
    #[must_use]
    pub fn from_prepared(
        quote_key: CandidateQuoteKey,
        trigger_id: Option<TriggerId>,
        candidate_source_slot: u64,
        candidate_version: u64,
        prepared: &PreparedTransaction,
    ) -> Self {
        Self {
            quote_key,
            trigger_id,
            candidate_source_slot,
            candidate_version,
            signature: prepared.signature,
            last_valid_block_height: prepared.last_valid_block_height,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuoteIncompleteFeedback {
    pub quote_key: CandidateQuoteKey,
    pub trigger_id: Option<TriggerId>,
    pub candidate_source_slot: u64,
    pub candidate_version: u64,
}

pub async fn run(
    transport: RpcTransport,
    mut attempts: mpsc::Receiver<MonitoredAttempt>,
    rejections: mpsc::Sender<QuoteIncompleteFeedback>,
) {
    let mut pending = Vec::new();
    let mut source_closed = false;
    let mut interval = tokio::time::interval(STATUS_POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        if source_closed && pending.is_empty() {
            break;
        }
        tokio::select! {
            attempt = attempts.recv(), if !source_closed => {
                if let Some(attempt) = attempt {
                    pending.push(attempt);
                } else {
                    source_closed = true;
                }
            }
            _ = interval.tick(), if !pending.is_empty() => {
                pending = poll_pending(&transport, pending, &rejections).await;
            }
        }
    }
}

async fn poll_pending(
    transport: &RpcTransport,
    pending: Vec<MonitoredAttempt>,
    rejections: &mpsc::Sender<QuoteIncompleteFeedback>,
) -> Vec<MonitoredAttempt> {
    let current_block_height = transport.current_block_height().await.ok();
    let mut next = Vec::with_capacity(pending.len());
    for chunk in pending.chunks(STATUS_BATCH_SIZE) {
        let signatures: Vec<_> = chunk.iter().map(|attempt| attempt.signature).collect();
        let Ok(outcomes) = transport.signature_outcomes(&signatures).await else {
            next.extend_from_slice(chunk);
            continue;
        };
        if outcomes.len() != chunk.len() {
            next.extend_from_slice(chunk);
            continue;
        }
        for (attempt, outcome) in chunk.iter().zip(outcomes) {
            if let Some(quote_key) = quote_rejection(attempt, &outcome) {
                let _ = rejections.send(quote_key).await;
            }
            match outcome {
                SignatureOutcome::Failed(_) | SignatureOutcome::Confirmed => {}
                SignatureOutcome::Pending
                    if current_block_height
                        .is_some_and(|height| height > attempt.last_valid_block_height) => {}
                SignatureOutcome::Pending => next.push(attempt.clone()),
            }
        }
    }
    next
}

fn quote_rejection(
    attempt: &MonitoredAttempt,
    outcome: &SignatureOutcome,
) -> Option<QuoteIncompleteFeedback> {
    match outcome {
        SignatureOutcome::Failed(error) if is_best_direction_quote_incomplete(error) => {
            Some(QuoteIncompleteFeedback {
                quote_key: attempt.quote_key.clone(),
                trigger_id: attempt.trigger_id,
                candidate_source_slot: attempt.candidate_source_slot,
                candidate_version: attempt.candidate_version,
            })
        }
        SignatureOutcome::Pending | SignatureOutcome::Confirmed | SignatureOutcome::Failed(_) => {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use arb_contracts::CandidateId;

    use super::*;
    use crate::failure::{
        classify_transaction_failure, BEST_DIRECTION_QUOTE_INCOMPLETE, NO_PROFITABLE_DIRECTION,
    };

    #[test]
    fn quote_incomplete_class_is_pinned_to_executor_error() {
        let error = r#"{"InstructionError":[2,{"Custom":6016}]}"#;
        assert_eq!(
            classify_transaction_failure(error),
            BEST_DIRECTION_QUOTE_INCOMPLETE
        );
        let quote_key = CandidateQuoteKey {
            id: CandidateId([1; 32]),
            bitmap_extension: None,
            bin_arrays: vec![arb_contracts::Address::new([2; 32])],
        };
        let attempt = MonitoredAttempt {
            quote_key: quote_key.clone(),
            trigger_id: Some(TriggerId([9; 32])),
            candidate_source_slot: 8,
            candidate_version: 7,
            signature: Signature::default(),
            last_valid_block_height: 10,
        };
        assert_eq!(attempt.quote_key, quote_key);
        assert_eq!(
            quote_rejection(&attempt, &SignatureOutcome::Failed(error.to_owned())),
            Some(QuoteIncompleteFeedback {
                quote_key,
                trigger_id: Some(TriggerId([9; 32])),
                candidate_source_slot: 8,
                candidate_version: 7,
            })
        );
        let no_profit_error = r#"{"InstructionError":[2,{"Custom":6017}]}"#;
        assert_eq!(
            classify_transaction_failure(no_profit_error),
            NO_PROFITABLE_DIRECTION
        );
        assert_eq!(
            quote_rejection(
                &attempt,
                &SignatureOutcome::Failed(no_profit_error.to_owned())
            ),
            None
        );
    }
}

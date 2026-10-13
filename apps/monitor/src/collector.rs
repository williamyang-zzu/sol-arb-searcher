//! Tracks each signature until a terminal state.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use arb_contracts::{
    MonitorEvent, MonitorEventPayload, MonitorProducer, MonitorStage,
    CURRENT_MONITOR_SCHEMA_VERSION,
};
use sol_arb_executor_client::broadcaster::{RpcTransport, SignatureOutcome};
use solana_signature::Signature;
use tokio::sync::mpsc;

use crate::{classifier, store};

#[allow(clippy::too_many_lines)] // Keep terminal-state transitions visible in one polling loop.
pub async fn run(
    database_path: PathBuf,
    writer: mpsc::Sender<store::WriteRequest>,
    transport: RpcTransport,
    poll_interval: Duration,
) {
    let boot_id = boot_id();
    let sequence = AtomicU64::new(0);
    let mut block_cache: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    let mut interval = tokio::time::interval(poll_interval);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        let path = database_path.clone();
        let pending =
            match tokio::task::spawn_blocking(move || store::pending_attempts(&path)).await {
                Ok(Ok(pending)) => pending,
                Ok(Err(error)) => {
                    tracing::warn!(error = %error, "Monitor pending-attempt query failed");
                    continue;
                }
                Err(error) => {
                    tracing::warn!(error = %error, "Monitor pending-attempt task failed");
                    continue;
                }
            };
        if pending.is_empty() {
            continue;
        }
        let current_block_height = transport.current_block_height().await.ok();
        let mut cursor = 0;
        while cursor < pending.len() {
            let end = (cursor + 256).min(pending.len());
            let chunk = &pending[cursor..end];
            let signatures: Result<Vec<_>, _> = chunk
                .iter()
                .map(|attempt| attempt.signature.parse::<Signature>())
                .collect();
            let Ok(signatures) = signatures else {
                cursor = end;
                continue;
            };
            let outcomes = match transport.signature_outcomes(&signatures).await {
                Ok(outcomes) if outcomes.len() == chunk.len() => outcomes,
                Ok(_) => {
                    tracing::warn!(
                        error_class = "rpc-response",
                        "Monitor signature status batch was malformed"
                    );
                    cursor = end;
                    continue;
                }
                Err(error) => {
                    let (_, label) = classifier::rpc_error(&error.to_string());
                    tracing::warn!(error_class = label, "Monitor signature status query failed");
                    cursor = end;
                    continue;
                }
            };
            for ((attempt, signature), outcome) in chunk.iter().zip(signatures).zip(outcomes) {
                match outcome {
                    SignatureOutcome::Pending
                        if current_block_height
                            .is_some_and(|height| height > attempt.last_valid_block_height) =>
                    {
                        let payload = terminal_payload(
                            attempt,
                            MonitorStage::TransactionExpired,
                            None,
                            None,
                            None,
                            None,
                        );
                        persist_internal(&writer, &boot_id, &sequence, payload).await;
                    }
                    SignatureOutcome::Pending => {}
                    SignatureOutcome::Confirmed | SignatureOutcome::Failed(_) => {
                        let Ok(Some(landed)) = transport.landed_transaction(&signature).await
                        else {
                            continue;
                        };
                        if let std::collections::btree_map::Entry::Vacant(entry) =
                            block_cache.entry(landed.landed_slot)
                        {
                            if let Ok(signatures) =
                                transport.block_signatures(landed.landed_slot).await
                            {
                                entry.insert(signatures);
                                while block_cache.len() > 128 {
                                    block_cache.pop_first();
                                }
                            }
                        }
                        let transaction_index = block_cache
                            .get(&landed.landed_slot)
                            .and_then(|signatures| {
                                signatures
                                    .iter()
                                    .position(|value| value == &signature.to_string())
                            })
                            .and_then(|index| u32::try_from(index).ok());
                        let (stage, error_class, normalized_error) = if landed.succeeded {
                            (MonitorStage::TransactionLanded, None, None)
                        } else {
                            let (class, normalized) = landed.program_error.as_deref().map_or_else(
                                || {
                                    (
                                        arb_contracts::MonitorErrorClass::ProgramRollback,
                                        "program-rollback".to_owned(),
                                    )
                                },
                                classifier::program_error,
                            );
                            (stage_for_failure(), Some(class), Some(normalized))
                        };
                        let payload = terminal_payload(
                            attempt,
                            stage,
                            Some(landed.landed_slot),
                            transaction_index,
                            landed.units_consumed,
                            landed.fee_lamports,
                        );
                        let mut payload = payload;
                        payload.gross_wsol_delta_lamports = landed.gross_wsol_delta_lamports;
                        payload.net_wsol_delta_after_tx_fee_lamports =
                            landed.net_wsol_delta_after_tx_fee_lamports;
                        payload.paid_tip_lamports = landed.paid_tip_lamports;
                        payload.net_wsol_delta_after_all_fees_lamports =
                            landed.net_wsol_delta_after_all_fees_lamports;
                        payload.error_class = error_class;
                        payload.normalized_error = normalized_error;
                        persist_internal(&writer, &boot_id, &sequence, payload).await;
                    }
                }
            }
            cursor = end;
        }
    }
}

const fn stage_for_failure() -> MonitorStage {
    MonitorStage::TransactionReverted
}

fn terminal_payload(
    attempt: &store::PendingAttempt,
    stage: MonitorStage,
    landed_slot: Option<u64>,
    transaction_index: Option<u32>,
    compute_units: Option<u64>,
    fee_lamports: Option<u64>,
) -> MonitorEventPayload {
    let mut payload = MonitorEventPayload::new(stage);
    payload.trigger_id = attempt.trigger_id;
    payload.attempt_id = attempt.attempt_id;
    payload.candidate_id = attempt.candidate_id;
    payload.target_mint = attempt.target_mint;
    payload.pump_pool = attempt.pump_pool;
    payload.meteora_pool = attempt.meteora_pool;
    payload.signature = Some(attempt.signature.clone());
    payload.last_valid_block_height = Some(attempt.last_valid_block_height);
    payload.landed_slot = landed_slot;
    payload.transaction_index = transaction_index;
    payload.compute_units_consumed = compute_units;
    payload.total_fee_lamports = fee_lamports;
    payload.burst_send_index = attempt.burst_send_index;
    payload
}

async fn persist_internal(
    writer: &mpsc::Sender<store::WriteRequest>,
    boot_id: &[u8; 16],
    sequence: &AtomicU64,
    payload: MonitorEventPayload,
) {
    let event = MonitorEvent {
        schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
        producer: MonitorProducer::Monitor,
        boot_id: *boot_id,
        sequence: sequence.fetch_add(1, Ordering::Relaxed) + 1,
        observed_at_unix_ms: unix_ms(),
        payload,
    };
    if let Err(error) = store::persist(writer, event).await {
        tracing::warn!(error = %error, "Monitor terminal event persistence failed");
    }
}

fn boot_id() -> [u8; 16] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |duration| duration.as_nanos());
    (nanos ^ (u128::from(std::process::id()) << 64)).to_le_bytes()
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| duration.as_millis().try_into().ok())
        .unwrap_or(1)
}

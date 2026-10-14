//! Status, metadata and slot-index collection share a bounded query budget.
use crate::{
    classifier,
    store::{self, CollectionPhase, CollectionUpdate, PendingAttempt, WriteMessage},
};

/// Query-only seam for deterministic pressure tests. There is no send method.
pub(crate) trait CollectionRpc: Clone + Send + Sync + 'static {
    fn current_block_height(&self) -> impl std::future::Future<Output = Result<u64>> + Send;
    fn signature_outcomes(
        &self,
        signatures: &[Signature],
    ) -> impl std::future::Future<Output = Result<Vec<SignatureOutcome>>> + Send;
    fn landed_transaction(
        &self,
        signature: &Signature,
    ) -> impl std::future::Future<Output = Result<Option<LandedTransaction>>> + Send;
    fn block_signatures(
        &self,
        slot: u64,
    ) -> impl std::future::Future<Output = Result<Vec<String>>> + Send;
}

impl CollectionRpc for RpcTransport {
    async fn current_block_height(&self) -> Result<u64> {
        self.current_block_height().await
    }
    async fn signature_outcomes(&self, signatures: &[Signature]) -> Result<Vec<SignatureOutcome>> {
        self.signature_outcomes(signatures).await
    }
    async fn landed_transaction(&self, signature: &Signature) -> Result<Option<LandedTransaction>> {
        self.landed_transaction(signature).await
    }
    async fn block_signatures(&self, slot: u64) -> Result<Vec<String>> {
        self.block_signatures(slot).await
    }
}
use anyhow::Result;
use arb_contracts::{
    MonitorEvent, MonitorEventPayload, MonitorProducer, MonitorStage,
    CURRENT_MONITOR_SCHEMA_VERSION,
};
use sol_arb_executor_client::{
    broadcaster::{LandedTransaction, RpcTransport, SignatureOutcome},
    query_budget::QueryBudget,
};
use solana_signature::Signature;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{sync::mpsc, task::JoinSet};

enum Completion {
    Height(Result<u64>),
    Status(Vec<PendingAttempt>, Result<Vec<SignatureOutcome>>),
    Details(Box<PendingAttempt>, Result<Option<LandedTransaction>>),
    Index(u64, Vec<(String, String, u32)>, Result<Vec<String>>),
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) async fn run<R: CollectionRpc>(
    database_path: PathBuf,
    writer: mpsc::Sender<WriteMessage>,
    transport: R,
    poll_interval: Duration,
    concurrency: usize,
    rate: u32,
    timeout: Duration,
) {
    let Ok(budget) = QueryBudget::new(concurrency, rate, timeout) else {
        return;
    };
    let boot_id = boot_id();
    let sequence = AtomicU64::new(0);
    let mut tasks = JoinSet::new();
    let mut detail_in_flight = BTreeSet::new();
    let mut index_in_flight = BTreeSet::new();
    let mut block_cache: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    let (mut status_in_flight, mut height_in_flight, mut height) = (false, false, None);
    // Refill freed detail slots promptly, independently of status polling cadence.
    let mut interval = tokio::time::interval(Duration::from_millis(50));
    let mut next_status_poll = tokio::time::Instant::now();
    let mut next_height_poll = tokio::time::Instant::now();
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_progress = tokio::time::Instant::now();
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let path = database_path.clone();
                let now = unix_ms();
                let Ok(Ok(work)) = tokio::task::spawn_blocking(move || store::collection_work(&path, now)).await else {
                    tracing::warn!(error_class="database", "Monitor work query failed"); continue;
                };
                if last_progress.elapsed() >= Duration::from_secs(30) {
                    let path=database_path.clone();
                    if let Ok(Ok((statuses,details,indexes,oldest)))=tokio::task::spawn_blocking(move||store::collection_progress(&path)).await {
                        tracing::info!(pending_status=statuses,pending_details=details,pending_indexes=indexes,oldest_pending_age_ms=oldest.map(|time|unix_ms().saturating_sub(time)),rpc_in_flight=tasks.len(),"Monitor collection progress");
                    }
                    last_progress = tokio::time::Instant::now();
                }
                if !work.statuses.is_empty() && !height_in_flight && tasks.len() < concurrency && tokio::time::Instant::now()>=next_height_poll {
                    let (rpc, gate) = (transport.clone(), budget.clone());
                    tasks.spawn(async move { Completion::Height(gate.call(None, rpc.current_block_height()).await) });
                    height_in_flight = true;
                    next_height_poll=tokio::time::Instant::now()+Duration::from_secs(1);
                }
                if !status_in_flight && !work.statuses.is_empty() && tasks.len() < concurrency && tokio::time::Instant::now()>=next_status_poll {
                    let (rpc, gate) = (transport.clone(), budget.clone());
                    let attempts = work.statuses;
                    tasks.spawn(async move {
                        let signatures = attempts.iter().map(|a|a.signature.parse::<Signature>()).collect::<std::result::Result<Vec<_>,_>>();
                        let result = match signatures { Ok(signatures) => gate.call(None,rpc.signature_outcomes(&signatures)).await, Err(_) => Err(anyhow::anyhow!("invalid public signature")) };
                        Completion::Status(attempts,result)
                    });
                    status_in_flight = true;
                    next_status_poll=tokio::time::Instant::now()+poll_interval;
                }
                for attempt in work.details {
                    if tasks.len() >= concurrency { break; }
                    if !detail_in_flight.insert(attempt.key.clone()) { continue; }
                    let (rpc, gate) = (transport.clone(), budget.clone());
                    tasks.spawn(async move {
                        let result = match attempt.signature.parse::<Signature>() { Ok(signature) => gate.call(None,rpc.landed_transaction(&signature)).await, Err(_) => Err(anyhow::anyhow!("invalid public signature")) };
                        Completion::Details(Box::new(attempt),result)
                    });
                }
                let mut slots: BTreeMap<u64,Vec<(String,String,u32)>> = BTreeMap::new();
                for (key,signature,slot,retries) in work.indexes { slots.entry(slot).or_default().push((key,signature,retries)); }
                for (slot,members) in slots {
                    if let Some(signatures) = block_cache.get(&slot) {
                        save_indexes(&writer,&members,signatures).await;
                    } else if tasks.len() < concurrency && index_in_flight.insert(slot) {
                        let (rpc, gate) = (transport.clone(), budget.clone());
                        tasks.spawn(async move { Completion::Index(slot,members,gate.call(None,rpc.block_signatures(slot)).await) });
                    }
                }
            }
            completion = tasks.join_next(), if !tasks.is_empty() => {
                let Some(Ok(completion)) = completion else {
                    tracing::error!(error_class="worker", "Monitor collection worker stopped; collector must restart");
                    return;
                };
                match completion {
                    Completion::Height(result) => { height_in_flight=false; if let Ok(value)=result { height=Some(value); } else { log_rpc(&result,"height"); } }
                    Completion::Status(attempts,result) => {
                        status_in_flight=false;
                        log_rpc(&result,"status");
                        match result {
                            Ok(outcomes) if outcomes.len()==attempts.len() => {
                                for (attempt,outcome) in attempts.into_iter().zip(outcomes) {
                                    let (stage,error) = match outcome {
                                        SignatureOutcome::Confirmed => (MonitorStage::TransactionLanded,None),
                                        SignatureOutcome::Failed(error) => (MonitorStage::TransactionReverted,Some(classifier::program_error(&error))),
                                        SignatureOutcome::Pending if height.is_some_and(|h|h>attempt.last_valid_block_height) => (MonitorStage::TransactionExpired,None),
                                        SignatureOutcome::Pending => { defer(&writer,&attempt.key,CollectionPhase::Status,0,poll_interval).await; continue; }
                                    };
                                    let mut payload = terminal_payload(&attempt,stage);
                                    if let Some((class,label))=error { payload.error_class=Some(class); payload.normalized_error=Some(label); }
                                    let event = MonitorEvent { schema_version:CURRENT_MONITOR_SCHEMA_VERSION,producer:MonitorProducer::Monitor,boot_id,sequence:sequence.fetch_add(1,Ordering::Relaxed)+1,observed_at_unix_ms:unix_ms(),payload };
                                    if store::persist(&writer,event).await.is_err() { tracing::warn!(error_class="database", "Monitor terminal persistence failed"); }
                                }
                            }
                            _ => for attempt in attempts { failed(&writer,&attempt.key,CollectionPhase::Status,attempt.retries,"status").await; }
                        }
                    }
                    Completion::Details(attempt,result) => {
                        detail_in_flight.remove(&attempt.key);
                        log_rpc(&result,"details");
                        match result {
                            Ok(Some(details)) => { if store::update(&writer,CollectionUpdate::Details {key:attempt.key,details}).await.is_err(){ tracing::warn!(error_class="database", "Monitor metadata persistence failed"); } }
                            _ => failed(&writer,&attempt.key,CollectionPhase::Details,attempt.retries,"details").await,
                        }
                    }
                    Completion::Index(slot,members,result) => {
                        index_in_flight.remove(&slot);
                        log_rpc(&result,"index");
                        match result {
                            Ok(signatures) => {
                                save_indexes(&writer,&members,&signatures).await;
                                block_cache.insert(slot,signatures);
                                while block_cache.len()>128 { block_cache.pop_first(); }
                            }
                            _ => for (key,_,retries) in members { failed(&writer,&key,CollectionPhase::Index,retries,"index").await; }
                        }
                    }
                }
            }
        }
    }
}

fn log_rpc<T>(result: &Result<T>, phase: &'static str) {
    if let Err(error) = result {
        let (_, label) = classifier::rpc_error(&error.to_string());
        tracing::warn!(phase, error_class = label, "Monitor RPC collection failed");
    }
}

fn terminal_payload(attempt: &PendingAttempt, stage: MonitorStage) -> MonitorEventPayload {
    let mut payload = MonitorEventPayload::new(stage);
    payload.trigger_id = attempt.trigger_id;
    payload.attempt_id = attempt.attempt_id;
    payload.candidate_id = attempt.candidate_id;
    payload.target_mint = attempt.target_mint;
    payload.pump_pool = attempt.pump_pool;
    payload.meteora_pool = attempt.meteora_pool;
    payload.signature = Some(attempt.signature.clone());
    payload.last_valid_block_height = Some(attempt.last_valid_block_height);
    payload.burst_send_index = attempt.burst_send_index;
    payload
}

async fn save_indexes(
    writer: &mpsc::Sender<WriteMessage>,
    members: &[(String, String, u32)],
    signatures: &[String],
) {
    let positions: BTreeMap<_, _> = signatures
        .iter()
        .enumerate()
        .filter_map(|(i, s)| u32::try_from(i).ok().map(|i| (s, i)))
        .collect();
    let mut found = Vec::new();
    for (key, signature, retries) in members {
        if let Some(index) = positions.get(signature) {
            found.push((key.clone(), *index));
        } else {
            failed(
                writer,
                key,
                CollectionPhase::Index,
                *retries,
                "index-signature-missing",
            )
            .await;
        }
    }
    if store::update(writer, CollectionUpdate::Index { positions: found })
        .await
        .is_err()
    {
        tracing::warn!(error_class = "database", "Monitor index persistence failed");
    }
}

async fn failed(
    writer: &mpsc::Sender<WriteMessage>,
    key: &str,
    phase: CollectionPhase,
    retries: u32,
    label: &'static str,
) {
    tracing::warn!(
        phase = label,
        error_class = "rpc-unavailable-or-incomplete",
        "Monitor collection deferred"
    );
    let retries = retries.saturating_add(1);
    defer(
        writer,
        key,
        phase,
        retries,
        Duration::from_millis(500_u64.saturating_mul(1_u64 << retries.min(6)).min(30_000)),
    )
    .await;
}

async fn defer(
    writer: &mpsc::Sender<WriteMessage>,
    key: &str,
    phase: CollectionPhase,
    retries: u32,
    delay: Duration,
) {
    let delay = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
    if store::update(
        writer,
        CollectionUpdate::Retry {
            key: key.to_owned(),
            phase,
            next_at_ms: unix_ms().saturating_add(delay),
            retry_count: retries,
        },
    )
    .await
    .is_err()
    {
        tracing::warn!(error_class = "database", "Monitor retry persistence failed");
    }
}

fn boot_id() -> [u8; 16] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos());
    (nanos ^ (u128::from(std::process::id()) << 64)).to_le_bytes()
}
fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| d.as_millis().try_into().ok())
        .unwrap_or(1)
}

#[cfg(test)]
#[path = "collector_tests.rs"]
mod tests;

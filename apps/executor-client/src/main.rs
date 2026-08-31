//! Latency-sensitive transaction-submission process entry point.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use arb_contracts::{
    AttemptId, ExecutionTrigger, MonitorErrorClass, MonitorEventPayload, MonitorProducer,
    MonitorStage, TriggerId,
};
use arb_executor_program_client::instruction::ExecutionArgs;
use arb_monitor_client::MonitorClient;
use serde::Serialize;
use sol_arb_executor_client::{
    account_preparer::{self, AccountPreparer, RpcAtaBackend, MAX_MANAGED_TARGET_ATAS},
    broadcaster::{LandedTransaction, RpcTransport, SignatureOutcome},
    candidate_selector::{self, CandidateQuoteKey},
    config::{ExecutorConfig, SchedulingMode, SmokeLimits, SubmissionMode},
    failure::classify_transaction_failure,
    intake::CandidateIntake,
    outcome_feedback::{self, MonitoredAttempt},
    readiness,
    scheduler::AbsoluteScheduler,
    signer::SigningKey,
    startup_retry,
    transaction_builder::{
        build_and_sign, BlockhashSnapshot, EnvelopeConfig, PreparedTransaction, SubmissionNonce,
        TransactionBuildError,
    },
    trigger_intake::TriggerIntake,
    trigger_queue::TriggerQueue,
};
use solana_hash::Hash;
use solana_message::AddressLookupTableAccount;
use solana_signature::Signature;
use tokio::{
    sync::{mpsc, watch, Semaphore},
    task::{JoinHandle, JoinSet},
    time::Instant,
};

const SMOKE_TERMINAL_TIMEOUT: Duration = Duration::from_secs(90);
const SMOKE_STATUS_POLL_INTERVAL: Duration = Duration::from_millis(500);
const SIGNATURE_STATUS_BATCH_SIZE: usize = 256;
const OUTCOME_FEEDBACK_CHANNEL_CAPACITY: usize = 4_096;

struct ExecutionRuntime {
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    rejection_sender: mpsc::Sender<CandidateQuoteKey>,
}

fn candidate_validity(candidate: &arb_contracts::CandidateUpdate) -> (u64, u64) {
    (candidate.snapshot.source_slot, candidate.valid_until_slot)
}

struct SubmissionNonceSequence {
    session_base: u128,
    sequence: u64,
}

impl SubmissionNonceSequence {
    fn new() -> Result<Self> {
        let unix_nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("system clock is before the Unix epoch")?
            .as_nanos();
        let session_base = (unix_nanos << 32) | u128::from(std::process::id());
        Ok(Self {
            session_base,
            sequence: 0,
        })
    }

    fn next(&mut self) -> Result<SubmissionNonce> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .context("submission nonce sequence exhausted")?;
        let value = self
            .session_base
            .checked_add(u128::from(self.sequence))
            .context("submission nonce overflowed")?;
        Ok(SubmissionNonce::new(value))
    }
}

#[derive(Default)]
struct RecentSignatureGuard {
    blockhash: Option<Hash>,
    signatures: HashSet<Signature>,
}

impl RecentSignatureGuard {
    fn accept(&mut self, blockhash: Hash, signature: &Signature) -> bool {
        if self.blockhash != Some(blockhash) {
            self.blockhash = Some(blockhash);
            self.signatures.clear();
        }
        self.signatures.insert(*signature)
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    initialize_tracing();
    run().await
}

async fn run() -> Result<()> {
    let config = ExecutorConfig::from_env()?;
    let monitor = MonitorClient::from_env(MonitorProducer::ExecutorClient)
        .map_err(anyhow::Error::msg)
        .context("failed to initialize Executor Monitor client")?;
    spawn_monitor_diagnostics(monitor.clone());
    let signer = Arc::new(SigningKey::from_file(&config.wallet_path)?);
    let transport = RpcTransport::new(config.rpc_url.clone(), config.rpc_timeout)?;
    let (lookup_table, blockhash_receiver) = initialize_runtime(&config, &transport).await?;

    if config.scheduling_mode == SchedulingMode::MaterialEvent {
        let trigger_queue = TriggerQueue::new(config.trigger_queue_capacity);
        let trigger_intake = TriggerIntake::new(config.trigger_feed_url.clone(), config.profile_id);
        tokio::spawn(trigger_intake.run(trigger_queue.clone()));
        if let Some(limits) = config.smoke_limits.clone() {
            tracing::info!(
                network = "mainnet",
                scheduling_mode = "material-event",
                max_duration_secs = limits.duration.as_secs(),
                max_broadcasts = limits.max_broadcasts,
                max_new_target_atas = limits.max_new_target_atas,
                wsol_amount_in = config.wsol_amount_in,
                execution_mode = ?config.mode,
                compute_unit_limit = config.compute_unit_limit,
                compute_unit_price_micro_lamports = config.compute_unit_price_micro_lamports,
                signer_public_key = %signer.pubkey(),
                "authorized material-event smoke-run boundary"
            );
            return run_material_smoke(
                config,
                limits,
                transport,
                signer,
                lookup_table,
                blockhash_receiver,
                trigger_queue,
                monitor,
            )
            .await;
        }
        return run_material_continuous(
            config,
            transport,
            signer,
            lookup_table,
            blockhash_receiver,
            trigger_queue,
            monitor,
        )
        .await;
    }

    let (candidate_sender, candidate_receiver) = watch::channel(Vec::new());
    let intake = CandidateIntake::new(config.candidate_feed_url.clone(), config.profile_id);
    tokio::spawn(intake.run(candidate_sender));
    let (selected_sender, selected_receiver) = watch::channel(None);
    let (rejection_sender, rejection_receiver) = mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    tokio::spawn(candidate_selector::run(
        candidate_receiver,
        rejection_receiver,
        selected_sender,
    ));
    if config.one_shot {
        return run_one_shot(&config, transport, signer, &lookup_table, selected_receiver).await;
    }
    let runtime = ExecutionRuntime {
        lookup_table,
        blockhash_receiver,
        candidate_receiver: selected_receiver,
        rejection_sender,
    };
    if let Some(limits) = config.smoke_limits.clone() {
        tracing::info!(
            network = "mainnet",
            max_duration_secs = limits.duration.as_secs(),
            max_broadcasts = limits.max_broadcasts,
            max_new_target_atas = limits.max_new_target_atas,
            wsol_amount_in = config.wsol_amount_in,
            execution_mode = ?config.mode,
            compute_unit_limit = config.compute_unit_limit,
            compute_unit_price_micro_lamports = config.compute_unit_price_micro_lamports,
            signer_public_key = %signer.pubkey(),
            "authorized smoke-run boundary"
        );
        return run_smoke(config, limits, transport, signer, runtime).await;
    }
    run_continuous(config, transport, signer, runtime).await
}

fn initialize_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .compact()
        .init();
}

fn spawn_monitor_diagnostics(monitor: MonitorClient) {
    tokio::spawn(async move {
        let mut previous = 0;
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let dropped = monitor.dropped_events();
            if dropped > previous {
                tracing::warn!(
                    monitor_dropped_events = dropped,
                    "Executor Monitor event queue dropped operational records"
                );
                previous = dropped;
            }
        }
    });
}

fn spawn_outcome_feedback(
    transport: RpcTransport,
    rejection_sender: mpsc::Sender<CandidateQuoteKey>,
) -> (mpsc::Sender<MonitoredAttempt>, JoinHandle<()>) {
    let (sender, receiver) = mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    let task = tokio::spawn(outcome_feedback::run(transport, receiver, rejection_sender));
    (sender, task)
}

enum MaterialAccountReadiness {
    Prepare(Box<AccountPreparer<RpcAtaBackend>>),
    CheckOnly { skip: bool },
}

#[derive(Clone)]
struct MonitorAttemptContext {
    trigger_id: TriggerId,
    attempt_id: Option<AttemptId>,
    candidate_id: arb_contracts::CandidateId,
    target_mint: arb_contracts::Address,
    pump_pool: arb_contracts::Address,
    meteora_pool: arb_contracts::Address,
    source_slot: u64,
    valid_until_slot: u64,
}

impl MonitorAttemptContext {
    fn begin(monitor: &MonitorClient, trigger: &ExecutionTrigger) -> Self {
        let mut context = Self {
            trigger_id: trigger.trigger_id,
            attempt_id: None,
            candidate_id: trigger.candidate.candidate_id,
            target_mint: trigger.candidate.key.target_mint,
            pump_pool: trigger.candidate.key.pump_pool,
            meteora_pool: trigger.candidate.key.meteora_pool,
            source_slot: trigger.candidate.snapshot.source_slot,
            valid_until_slot: trigger.valid_until_slot,
        };
        let emission = monitor.try_emit(context.payload(MonitorStage::TriggerReceived));
        if emission.sequence != 0 {
            context.attempt_id = Some(AttemptId(emission.sequence));
        }
        context
    }

    fn payload(&self, stage: MonitorStage) -> MonitorEventPayload {
        let mut payload = MonitorEventPayload::new(stage);
        payload.trigger_id = Some(self.trigger_id);
        payload.attempt_id = self.attempt_id;
        payload.candidate_id = Some(self.candidate_id);
        payload.target_mint = Some(self.target_mint);
        payload.pump_pool = Some(self.pump_pool);
        payload.meteora_pool = Some(self.meteora_pool);
        payload.source_slot = Some(self.source_slot);
        payload.valid_until_slot = Some(self.valid_until_slot);
        payload
    }

    fn prepared_payload(
        &self,
        stage: MonitorStage,
        prepared: &PreparedTransaction,
    ) -> MonitorEventPayload {
        let mut payload = self.payload(stage);
        payload.signature = Some(prepared.signature.to_string());
        payload.blockhash_context_slot = Some(prepared.blockhash_context_slot);
        payload.last_valid_block_height = Some(prepared.last_valid_block_height);
        payload
    }

    fn emit(&self, monitor: &MonitorClient, stage: MonitorStage) {
        let _ = monitor.try_emit(self.payload(stage));
    }

    fn emit_prepared(
        &self,
        monitor: &MonitorClient,
        stage: MonitorStage,
        prepared: &PreparedTransaction,
    ) {
        let _ = monitor.try_emit(self.prepared_payload(stage, prepared));
    }
}

fn classify_rpc_error(error: &str) -> (MonitorErrorClass, &'static str) {
    if error.contains("429") {
        (MonitorErrorClass::RpcRateLimited, "rpc-rate-limited")
    } else if error.contains("transport failed") || error.contains("timed out") {
        (MonitorErrorClass::RpcTransport, "rpc-transport")
    } else {
        (MonitorErrorClass::RpcResponse, "rpc-response")
    }
}

impl MaterialAccountReadiness {
    async fn ensure(
        &mut self,
        transport: &RpcTransport,
        trader: solana_pubkey::Pubkey,
        candidate: &arb_contracts::CandidateUpdate,
    ) -> Result<bool> {
        match self {
            Self::Prepare(preparer) => preparer.prepare(candidate, unix_ms()?).await,
            Self::CheckOnly { skip: true } => Ok(true),
            Self::CheckOnly { skip: false } => {
                readiness::candidate_accounts_exist(transport, trader, candidate).await
            }
        }
    }
}

async fn material_account_readiness(
    config: &ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    max_new_target_atas: Option<usize>,
) -> Result<MaterialAccountReadiness> {
    if let Some(ata_config) = &config.ata_preparer {
        let backend = RpcAtaBackend::new(
            transport,
            signer.clone(),
            ata_config.confirmation_timeout,
            config.startup_rpc_max_attempts,
            config.startup_rpc_initial_backoff,
        );
        let mut preparer = AccountPreparer::load(
            backend,
            signer.pubkey(),
            MAX_MANAGED_TARGET_ATAS,
            ata_config.min_idle,
            ata_config.state_file.clone(),
        )
        .await?;
        if let Some(limit) = max_new_target_atas {
            preparer = preparer.with_new_target_creation_limit(limit);
        }
        Ok(MaterialAccountReadiness::Prepare(Box::new(preparer)))
    } else {
        Ok(MaterialAccountReadiness::CheckOnly {
            skip: matches!(
                config.submission_mode,
                SubmissionMode::LocalBuild {
                    skip_account_readiness: true
                }
            ),
        })
    }
}

fn material_trigger_is_expired(
    config: &ExecutorConfig,
    trigger: &ExecutionTrigger,
    observed_slot: u64,
) -> bool {
    if trigger.validate(observed_slot).is_err() {
        return true;
    }
    unix_ms().map_or(true, |now_ms| {
        now_ms
            .checked_sub(trigger.observed_at_unix_ms)
            .is_none_or(|age_ms| age_ms >= duration_millis(config.material_event_ttl))
    })
}

fn duration_millis(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

fn prune_seen_triggers(seen: &mut HashMap<TriggerId, u64>, observed_slot: u64) {
    seen.retain(|_, valid_until_slot| *valid_until_slot >= observed_slot);
}

fn log_material_trigger_ready(trigger: &ExecutionTrigger) {
    let candidate_age_ms = unix_ms()
        .ok()
        .and_then(|now| now.checked_sub(trigger.observed_at_unix_ms))
        .unwrap_or(u64::MAX);
    tracing::info!(
        trigger_id = ?trigger.trigger_id,
        trigger_signature = %trigger.trigger_signature,
        trigger_venue = ?trigger.trigger_venue,
        target_mint = %trigger.candidate.key.target_mint,
        pump_pool = %trigger.candidate.key.pump_pool,
        meteora_pool = %trigger.candidate.key.meteora_pool,
        trigger_trade_quote_lamports = trigger.trigger_trade_quote_lamports,
        trigger_price_move_bps = trigger.trigger_price_move_bps,
        observed_gap_bps = trigger.observed_gap_bps,
        pump_fee_bps = trigger.pump_fee_bps,
        meteora_fee_bps = trigger.meteora_fee_bps,
        required_gap_bps = trigger.required_gap_bps,
        candidate_age_ms,
        "material execution trigger ready for one transaction build"
    );
}

#[allow(clippy::too_many_arguments)]
fn build_material_transaction(
    config: &ExecutorConfig,
    trigger: ExecutionTrigger,
    blockhash: &BlockhashSnapshot,
    lookup_table: &AddressLookupTableAccount,
    signer: &SigningKey,
    submission_nonces: &mut SubmissionNonceSequence,
) -> Result<PreparedTransaction> {
    let submission_nonce = submission_nonces.next()?;
    build_and_sign(
        trigger.candidate,
        config.mode,
        ExecutionArgs {
            wsol_amount_in: config.wsol_amount_in,
            min_profit_lamports: config.min_profit_lamports,
        },
        EnvelopeConfig {
            compute_unit_limit: config.compute_unit_limit,
            compute_unit_price_micro_lamports: config.compute_unit_price_micro_lamports,
            submission_nonce,
        },
        lookup_table,
        blockhash,
        signer,
    )
    .map_err(Into::into)
}

#[allow(clippy::too_many_lines)] // Keep the latency-sensitive stage transitions in one loop.
async fn run_material_continuous(
    config: ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    trigger_queue: TriggerQueue,
    monitor: MonitorClient,
) -> Result<()> {
    let mut readiness =
        material_account_readiness(&config, transport.clone(), signer.clone(), None).await?;
    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut next_send_at = Instant::now();
    let mut submission_nonces = SubmissionNonceSequence::new()?;
    let mut signature_guard = RecentSignatureGuard::default();
    let mut seen = HashMap::new();
    let (rejection_sender, mut rejection_receiver) =
        mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    tokio::spawn(async move { while rejection_receiver.recv().await.is_some() {} });
    let (outcome_sender, _) = spawn_outcome_feedback(transport.clone(), rejection_sender);
    loop {
        let trigger = trigger_queue.pop().await;
        let monitor_context = MonitorAttemptContext::begin(&monitor, &trigger);
        let blockhash = blockhash_receiver.borrow().clone();
        prune_seen_triggers(&mut seen, blockhash.context_slot);
        if seen
            .insert(trigger.trigger_id, trigger.valid_until_slot)
            .is_some()
            || material_trigger_is_expired(&config, &trigger, blockhash.context_slot)
        {
            monitor_context.emit(&monitor, MonitorStage::TriggerExpired);
            continue;
        }
        if !readiness
            .ensure(&transport, signer.pubkey(), &trigger.candidate)
            .await
            .unwrap_or(false)
        {
            tracing::info!("material trigger dropped because accounts are not ready");
            let mut payload = monitor_context.payload(MonitorStage::AccountReadinessFailed);
            payload.error_class = Some(MonitorErrorClass::AccountReadiness);
            payload.normalized_error = Some("account-readiness".to_owned());
            let _ = monitor.try_emit(payload);
            continue;
        }
        tokio::time::sleep_until(next_send_at).await;
        let blockhash = blockhash_receiver.borrow().clone();
        if blockhash.fetched_at.elapsed() > config.blockhash_max_age
            || material_trigger_is_expired(&config, &trigger, blockhash.context_slot)
        {
            monitor_context.emit(&monitor, MonitorStage::TriggerExpired);
            continue;
        }
        let candidate_quote_key = CandidateQuoteKey::from(&trigger.candidate);
        let trigger_id = format!("{:?}", trigger.trigger_id);
        log_material_trigger_ready(&trigger);
        let prepared = match build_material_transaction(
            &config,
            trigger,
            &blockhash,
            &lookup_table,
            &signer,
            &mut submission_nonces,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                tracing::warn!(error = %error, "material trigger transaction build failed");
                let mut payload = monitor_context.payload(MonitorStage::BuildFailed);
                payload.error_class = Some(MonitorErrorClass::Build);
                payload.normalized_error = Some("build".to_owned());
                let _ = monitor.try_emit(payload);
                continue;
            }
        };
        monitor_context.emit_prepared(&monitor, MonitorStage::BuildSucceeded, &prepared);
        match config.submission_mode {
            SubmissionMode::Simulate => {
                next_send_at = Instant::now() + config.interval;
                if config.one_shot {
                    monitored_simulation(&transport, &prepared, &monitor, &monitor_context).await;
                    return Ok(());
                }
                spawn_monitored_simulation(
                    transport.clone(),
                    prepared,
                    semaphore.clone(),
                    monitor.clone(),
                    monitor_context,
                );
            }
            SubmissionMode::LocalBuild { .. } => log_dry_run(&prepared),
            SubmissionMode::Send => {
                let Ok(permit) = semaphore.clone().try_acquire_owned() else {
                    tracing::info!("material trigger dropped because sender is at capacity");
                    continue;
                };
                if !signature_guard.accept(blockhash.blockhash, &prepared.signature) {
                    tracing::error!("duplicate material-event signature rejected before broadcast");
                    continue;
                }
                next_send_at = Instant::now() + config.interval;
                let transport = transport.clone();
                let outcome_sender = outcome_sender.clone();
                let monitor = monitor.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    monitor_context.emit_prepared(
                        &monitor,
                        MonitorStage::BroadcastSubmitted,
                        &prepared,
                    );
                    match transport.broadcast(&prepared).await {
                        Ok(signature) => {
                            tracing::info!(%signature, %trigger_id, "material-event transaction broadcast acknowledged");
                            monitor_context.emit_prepared(
                                &monitor,
                                MonitorStage::BroadcastAcknowledged,
                                &prepared,
                            );
                        }
                        Err(error) => {
                            tracing::warn!(%trigger_id, error = %error, "material-event transaction broadcast failed");
                            let mut payload = monitor_context
                                .prepared_payload(MonitorStage::BroadcastUncertain, &prepared);
                            let (class, label) = classify_rpc_error(&error.to_string());
                            payload.error_class = Some(class);
                            payload.normalized_error = Some(label.to_owned());
                            let _ = monitor.try_emit(payload);
                        }
                    }
                    let _ = outcome_sender
                        .send(MonitoredAttempt::from_prepared(
                            candidate_quote_key,
                            &prepared,
                        ))
                        .await;
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn run_material_smoke(
    config: ExecutorConfig,
    limits: SmokeLimits,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    trigger_queue: TriggerQueue,
    monitor: MonitorClient,
) -> Result<()> {
    let mut readiness = material_account_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        Some(limits.max_new_target_atas),
    )
    .await?;
    let mut next_send_at = Instant::now();
    let mut submission_nonces = SubmissionNonceSequence::new()?;
    let mut signature_guard = RecentSignatureGuard::default();
    let mut seen = HashMap::new();
    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut broadcasts = JoinSet::new();
    let stop_at = Instant::now() + limits.duration;
    let mut attempted = 0_usize;
    let (rejection_sender, mut rejection_receiver) =
        mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    tokio::spawn(async move { while rejection_receiver.recv().await.is_some() {} });
    let (outcome_sender, outcome_task) =
        spawn_outcome_feedback(transport.clone(), rejection_sender);
    while attempted < limits.max_broadcasts {
        let Ok(trigger) = tokio::time::timeout_at(stop_at, trigger_queue.pop()).await else {
            break;
        };
        let monitor_context = MonitorAttemptContext::begin(&monitor, &trigger);
        let blockhash = blockhash_receiver.borrow().clone();
        prune_seen_triggers(&mut seen, blockhash.context_slot);
        if seen
            .insert(trigger.trigger_id, trigger.valid_until_slot)
            .is_some()
            || material_trigger_is_expired(&config, &trigger, blockhash.context_slot)
        {
            monitor_context.emit(&monitor, MonitorStage::TriggerExpired);
            continue;
        }
        if !readiness
            .ensure(&transport, signer.pubkey(), &trigger.candidate)
            .await
            .unwrap_or(false)
        {
            let mut payload = monitor_context.payload(MonitorStage::AccountReadinessFailed);
            payload.error_class = Some(MonitorErrorClass::AccountReadiness);
            payload.normalized_error = Some("account-readiness".to_owned());
            let _ = monitor.try_emit(payload);
            continue;
        }
        if tokio::time::timeout_at(stop_at, tokio::time::sleep_until(next_send_at))
            .await
            .is_err()
        {
            break;
        }
        let blockhash = blockhash_receiver.borrow().clone();
        if blockhash.fetched_at.elapsed() > config.blockhash_max_age
            || material_trigger_is_expired(&config, &trigger, blockhash.context_slot)
        {
            monitor_context.emit(&monitor, MonitorStage::TriggerExpired);
            continue;
        }
        let candidate_quote_key = CandidateQuoteKey::from(&trigger.candidate);
        let trigger_id = format!("{:?}", trigger.trigger_id);
        log_material_trigger_ready(&trigger);
        let prepared = match build_material_transaction(
            &config,
            trigger,
            &blockhash,
            &lookup_table,
            &signer,
            &mut submission_nonces,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                tracing::warn!(error = %error, "material smoke transaction build failed");
                let mut payload = monitor_context.payload(MonitorStage::BuildFailed);
                payload.error_class = Some(MonitorErrorClass::Build);
                payload.normalized_error = Some("build".to_owned());
                let _ = monitor.try_emit(payload);
                continue;
            }
        };
        monitor_context.emit_prepared(&monitor, MonitorStage::BuildSucceeded, &prepared);
        let Ok(permit) = semaphore.clone().try_acquire_owned() else {
            tracing::info!("material smoke trigger dropped because sender is at capacity");
            continue;
        };
        if !signature_guard.accept(blockhash.blockhash, &prepared.signature) {
            continue;
        }
        next_send_at = Instant::now() + config.interval;
        attempted = attempted.saturating_add(1);
        let transport = transport.clone();
        let outcome_sender = outcome_sender.clone();
        let monitor = monitor.clone();
        broadcasts.spawn(async move {
            let _permit = permit;
            monitor_context.emit_prepared(&monitor, MonitorStage::BroadcastSubmitted, &prepared);
            let rpc_acknowledged = match transport.broadcast(&prepared).await {
                Ok(_) => {
                    monitor_context.emit_prepared(
                        &monitor,
                        MonitorStage::BroadcastAcknowledged,
                        &prepared,
                    );
                    true
                }
                Err(error) => {
                    let mut payload = monitor_context
                        .prepared_payload(MonitorStage::BroadcastUncertain, &prepared);
                    let (class, label) = classify_rpc_error(&error.to_string());
                    payload.error_class = Some(class);
                    payload.normalized_error = Some(label.to_owned());
                    let _ = monitor.try_emit(payload);
                    false
                }
            };
            let attempt = SmokeAttempt {
                sequence: attempted,
                trigger_id: Some(trigger_id),
                signature: prepared.signature,
                last_valid_block_height: prepared.last_valid_block_height,
                rpc_acknowledged,
            };
            let _ = outcome_sender
                .send(MonitoredAttempt::from_prepared(
                    candidate_quote_key,
                    &prepared,
                ))
                .await;
            attempt
        });
    }
    finish_smoke(
        broadcasts,
        attempted,
        outcome_sender,
        outcome_task,
        &transport,
        &limits,
    )
    .await
}

fn unix_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before the Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp does not fit u64")
}

async fn run_continuous(
    config: ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    runtime: ExecutionRuntime,
) -> Result<()> {
    let ready_receiver = start_candidate_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        runtime.candidate_receiver,
        None,
    )
    .await?;

    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut scheduler = AbsoluteScheduler::new(config.interval);
    let mut submission_nonces = SubmissionNonceSequence::new()?;
    let mut signature_guard = RecentSignatureGuard::default();
    let (outcome_sender, _) = spawn_outcome_feedback(transport.clone(), runtime.rejection_sender);
    loop {
        scheduler.tick().await;
        let Some(candidate) = ready_receiver.borrow().clone() else {
            continue;
        };
        let blockhash = runtime.blockhash_receiver.borrow().clone();
        if blockhash.fetched_at.elapsed() > config.blockhash_max_age {
            continue;
        }
        let (candidate_source_slot, candidate_valid_until_slot) = candidate_validity(&candidate);
        let candidate_quote_key = CandidateQuoteKey::from(&candidate);
        let prepared = match build_and_sign(
            candidate,
            config.mode,
            ExecutionArgs {
                wsol_amount_in: config.wsol_amount_in,
                min_profit_lamports: config.min_profit_lamports,
            },
            EnvelopeConfig {
                compute_unit_limit: config.compute_unit_limit,
                compute_unit_price_micro_lamports: config.compute_unit_price_micro_lamports,
                submission_nonce: submission_nonces.next()?,
            },
            &runtime.lookup_table,
            &blockhash,
            &signer,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                log_build_failure(
                    &error,
                    candidate_source_slot,
                    candidate_valid_until_slot,
                    blockhash.context_slot,
                );
                continue;
            }
        };
        match config.submission_mode {
            SubmissionMode::Simulate => {
                spawn_simulation(transport.clone(), prepared, semaphore.clone());
                continue;
            }
            SubmissionMode::LocalBuild { .. } => {
                log_dry_run(&prepared);
                continue;
            }
            SubmissionMode::Send => {}
        }
        let Ok(permit) = semaphore.clone().try_acquire_owned() else {
            tracing::warn!("broadcast skipped because the in-flight limit is full");
            continue;
        };
        if !signature_guard.accept(blockhash.blockhash, &prepared.signature) {
            tracing::error!("duplicate prepared signature rejected before broadcast");
            continue;
        }
        let transport = transport.clone();
        let outcome_sender = outcome_sender.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let blockhash_context_slot = prepared.blockhash_context_slot;
            let last_valid_block_height = prepared.last_valid_block_height;
            match transport.broadcast(&prepared).await {
                Ok(signature) => tracing::info!(
                    %signature,
                    blockhash_context_slot,
                    last_valid_block_height,
                    "transaction broadcast acknowledged"
                ),
                Err(error) => tracing::warn!(error = %error, "transaction broadcast failed"),
            }
            let _ = outcome_sender
                .send(MonitoredAttempt::from_prepared(
                    candidate_quote_key,
                    &prepared,
                ))
                .await;
        });
    }
}

#[derive(Clone)]
struct SmokeAttempt {
    sequence: usize,
    trigger_id: Option<String>,
    signature: Signature,
    last_valid_block_height: u64,
    rpc_acknowledged: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
enum SmokeTerminalState {
    Success,
    Reverted,
    Expired,
    Unresolved,
}

#[derive(Serialize)]
struct SmokeAttemptReport {
    sequence: usize,
    trigger_id: Option<String>,
    signature: String,
    rpc_acknowledged: bool,
    terminal_state: SmokeTerminalState,
    error_class: Option<String>,
    units_consumed: Option<u64>,
    fee_lamports: Option<u64>,
}

#[derive(Default)]
struct SmokeReport {
    attempted: usize,
    rpc_acknowledged: usize,
    rpc_ack_errors: usize,
    successful: usize,
    reverted: usize,
    expired: usize,
    unresolved: usize,
    landed_with_cu: usize,
    landed_with_fee: usize,
    total_cu: u64,
    total_fee_lamports: u64,
    monitor_rpc_errors: usize,
    attempts: Vec<SmokeAttemptReport>,
}

#[derive(Serialize)]
struct PersistedSmokeReport<'a> {
    version: u8,
    stop_reason: &'a str,
    attempted: usize,
    rpc_acknowledged: usize,
    rpc_ack_errors: usize,
    successful: usize,
    reverted: usize,
    expired: usize,
    unresolved: usize,
    average_cu: u64,
    average_fee_lamports: u64,
    monitor_rpc_errors: usize,
    attempts: &'a [SmokeAttemptReport],
}

async fn run_smoke(
    config: ExecutorConfig,
    limits: SmokeLimits,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    runtime: ExecutionRuntime,
) -> Result<()> {
    let ready_receiver = start_candidate_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        runtime.candidate_receiver,
        Some(limits.max_new_target_atas),
    )
    .await?;

    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut scheduler = AbsoluteScheduler::new(config.interval);
    let mut broadcasts = JoinSet::new();
    let stop_at = Instant::now() + limits.duration;
    let mut attempted = 0_usize;
    let mut submission_nonces = SubmissionNonceSequence::new()?;
    let mut signature_guard = RecentSignatureGuard::default();
    let (outcome_sender, outcome_task) =
        spawn_outcome_feedback(transport.clone(), runtime.rejection_sender);

    while attempted < limits.max_broadcasts {
        if tokio::time::timeout_at(stop_at, scheduler.tick())
            .await
            .is_err()
        {
            break;
        }
        let Some(candidate) = ready_receiver.borrow().clone() else {
            continue;
        };
        let blockhash = runtime.blockhash_receiver.borrow().clone();
        if blockhash.fetched_at.elapsed() > config.blockhash_max_age {
            continue;
        }
        let (candidate_source_slot, candidate_valid_until_slot) = candidate_validity(&candidate);
        let candidate_quote_key = CandidateQuoteKey::from(&candidate);
        let prepared = match build_and_sign(
            candidate,
            config.mode,
            ExecutionArgs {
                wsol_amount_in: config.wsol_amount_in,
                min_profit_lamports: config.min_profit_lamports,
            },
            EnvelopeConfig {
                compute_unit_limit: config.compute_unit_limit,
                compute_unit_price_micro_lamports: config.compute_unit_price_micro_lamports,
                submission_nonce: submission_nonces.next()?,
            },
            &runtime.lookup_table,
            &blockhash,
            &signer,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                log_build_failure(
                    &error,
                    candidate_source_slot,
                    candidate_valid_until_slot,
                    blockhash.context_slot,
                );
                continue;
            }
        };
        let Ok(permit) = semaphore.clone().try_acquire_owned() else {
            tracing::warn!("smoke broadcast skipped because the in-flight limit is full");
            continue;
        };
        if !signature_guard.accept(blockhash.blockhash, &prepared.signature) {
            tracing::error!("duplicate smoke signature rejected before broadcast");
            continue;
        }
        attempted = attempted.saturating_add(1);
        let transport = transport.clone();
        let outcome_sender = outcome_sender.clone();
        broadcasts.spawn(async move {
            let _permit = permit;
            let attempt = SmokeAttempt {
                sequence: attempted,
                trigger_id: None,
                signature: prepared.signature,
                last_valid_block_height: prepared.last_valid_block_height,
                rpc_acknowledged: transport.broadcast(&prepared).await.is_ok(),
            };
            let _ = outcome_sender
                .send(MonitoredAttempt::from_prepared(
                    candidate_quote_key,
                    &prepared,
                ))
                .await;
            attempt
        });
    }

    finish_smoke(
        broadcasts,
        attempted,
        outcome_sender,
        outcome_task,
        &transport,
        &limits,
    )
    .await
}

async fn finish_smoke(
    broadcasts: JoinSet<SmokeAttempt>,
    attempted: usize,
    outcome_sender: mpsc::Sender<MonitoredAttempt>,
    outcome_task: JoinHandle<()>,
    transport: &RpcTransport,
    limits: &SmokeLimits,
) -> Result<()> {
    let (mut report, attempts) = join_smoke_broadcasts(broadcasts, attempted).await;
    drop(outcome_sender);
    outcome_task.abort();
    collect_smoke_terminal_outcomes(transport, attempts, &mut report).await;
    report.attempts.sort_by_key(|attempt| attempt.sequence);
    let stop_reason = if attempted >= limits.max_broadcasts {
        "broadcast-limit"
    } else {
        "duration-limit"
    };
    persist_smoke_report(&limits.report_file, &report, stop_reason).await?;
    print_smoke_report(&report, stop_reason);
    Ok(())
}

async fn join_smoke_broadcasts(
    mut broadcasts: JoinSet<SmokeAttempt>,
    attempted: usize,
) -> (SmokeReport, Vec<SmokeAttempt>) {
    let mut report = SmokeReport {
        attempted,
        ..SmokeReport::default()
    };
    let mut attempts = Vec::with_capacity(attempted);
    while let Some(result) = broadcasts.join_next().await {
        if let Ok(attempt) = result {
            if attempt.rpc_acknowledged {
                report.rpc_acknowledged = report.rpc_acknowledged.saturating_add(1);
            } else {
                report.rpc_ack_errors = report.rpc_ack_errors.saturating_add(1);
            }
            attempts.push(attempt);
        } else {
            report.rpc_ack_errors = report.rpc_ack_errors.saturating_add(1);
            report.unresolved = report.unresolved.saturating_add(1);
        }
    }
    (report, attempts)
}

async fn collect_smoke_terminal_outcomes(
    transport: &RpcTransport,
    mut pending: Vec<SmokeAttempt>,
    report: &mut SmokeReport,
) {
    let deadline = Instant::now() + SMOKE_TERMINAL_TIMEOUT;
    while !pending.is_empty() && Instant::now() < deadline {
        let current_block_height = if let Ok(height) = transport.current_block_height().await {
            Some(height)
        } else {
            report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
            None
        };
        let mut next_pending = Vec::with_capacity(pending.len());
        for chunk in pending.chunks(SIGNATURE_STATUS_BATCH_SIZE) {
            let signatures: Vec<_> = chunk.iter().map(|attempt| attempt.signature).collect();
            let Ok(outcomes) = transport.signature_outcomes(&signatures).await else {
                report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
                next_pending.extend_from_slice(chunk);
                continue;
            };
            if outcomes.len() != chunk.len() {
                report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
                next_pending.extend_from_slice(chunk);
                continue;
            }
            for (attempt, outcome) in chunk.iter().zip(outcomes) {
                match outcome {
                    SignatureOutcome::Confirmed => {
                        record_landed(transport, attempt, true, None, report).await;
                    }
                    SignatureOutcome::Failed(error) => {
                        record_landed(
                            transport,
                            attempt,
                            false,
                            Some(classify_transaction_failure(&error)),
                            report,
                        )
                        .await;
                    }
                    SignatureOutcome::Pending
                        if current_block_height
                            .is_some_and(|height| height > attempt.last_valid_block_height) =>
                    {
                        report.expired = report.expired.saturating_add(1);
                        report.attempts.push(SmokeAttemptReport {
                            sequence: attempt.sequence,
                            trigger_id: attempt.trigger_id.clone(),
                            signature: attempt.signature.to_string(),
                            rpc_acknowledged: attempt.rpc_acknowledged,
                            terminal_state: SmokeTerminalState::Expired,
                            error_class: Some("blockhash-expired".to_owned()),
                            units_consumed: None,
                            fee_lamports: None,
                        });
                    }
                    SignatureOutcome::Pending => next_pending.push(attempt.clone()),
                }
            }
        }
        pending = next_pending;
        if !pending.is_empty() {
            tokio::time::sleep(SMOKE_STATUS_POLL_INTERVAL).await;
        }
    }
    report.unresolved = report.unresolved.saturating_add(pending.len());
    report
        .attempts
        .extend(pending.into_iter().map(|attempt| SmokeAttemptReport {
            sequence: attempt.sequence,
            trigger_id: attempt.trigger_id,
            signature: attempt.signature.to_string(),
            rpc_acknowledged: attempt.rpc_acknowledged,
            terminal_state: SmokeTerminalState::Unresolved,
            error_class: Some("terminal-state-timeout".to_owned()),
            units_consumed: None,
            fee_lamports: None,
        }));
}

async fn record_landed(
    transport: &RpcTransport,
    attempt: &SmokeAttempt,
    status_succeeded: bool,
    mut error_class: Option<String>,
    report: &mut SmokeReport,
) {
    let details = if let Ok(details) = transport.landed_transaction(&attempt.signature).await {
        details
    } else {
        report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
        None
    };
    let succeeded = status_succeeded && details.as_ref().is_none_or(|details| details.succeeded);
    let units_consumed = details.as_ref().and_then(|details| details.units_consumed);
    let fee_lamports = details.as_ref().and_then(|details| details.fee_lamports);
    if succeeded {
        report.successful = report.successful.saturating_add(1);
    } else {
        report.reverted = report.reverted.saturating_add(1);
        if error_class.is_none() {
            error_class = Some("transaction-error-unavailable".to_owned());
        }
    }
    record_landed_metrics(report, details);
    report.attempts.push(SmokeAttemptReport {
        sequence: attempt.sequence,
        trigger_id: attempt.trigger_id.clone(),
        signature: attempt.signature.to_string(),
        rpc_acknowledged: attempt.rpc_acknowledged,
        terminal_state: if succeeded {
            SmokeTerminalState::Success
        } else {
            SmokeTerminalState::Reverted
        },
        error_class,
        units_consumed,
        fee_lamports,
    });
}

fn record_landed_metrics(report: &mut SmokeReport, details: Option<LandedTransaction>) {
    let Some(details) = details else {
        return;
    };
    if let Some(cu) = details.units_consumed {
        report.landed_with_cu = report.landed_with_cu.saturating_add(1);
        report.total_cu = report.total_cu.saturating_add(cu);
    }
    if let Some(fee) = details.fee_lamports {
        report.landed_with_fee = report.landed_with_fee.saturating_add(1);
        report.total_fee_lamports = report.total_fee_lamports.saturating_add(fee);
    }
}

async fn persist_smoke_report(path: &Path, report: &SmokeReport, stop_reason: &str) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        tokio::fs::create_dir_all(parent)
            .await
            .context("failed to create smoke report directory [path redacted]")?;
    }
    let persisted = PersistedSmokeReport {
        version: 1,
        stop_reason,
        attempted: report.attempted,
        rpc_acknowledged: report.rpc_acknowledged,
        rpc_ack_errors: report.rpc_ack_errors,
        successful: report.successful,
        reverted: report.reverted,
        expired: report.expired,
        unresolved: report.unresolved,
        average_cu: average(report.total_cu, report.landed_with_cu),
        average_fee_lamports: average(report.total_fee_lamports, report.landed_with_fee),
        monitor_rpc_errors: report.monitor_rpc_errors,
        attempts: &report.attempts,
    };
    let bytes = serde_json::to_vec_pretty(&persisted)
        .context("failed to serialize redacted smoke report")?;
    let temporary = path.with_extension("tmp");
    tokio::fs::write(&temporary, bytes)
        .await
        .context("failed to write smoke report [path redacted]")?;
    #[cfg(unix)]
    tokio::fs::set_permissions(
        &temporary,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .await
    .context("failed to secure smoke report permissions [path redacted]")?;
    tokio::fs::rename(temporary, path)
        .await
        .context("failed to publish smoke report [path redacted]")?;
    Ok(())
}

fn print_smoke_report(report: &SmokeReport, stop_reason: &str) {
    let average_cu = average(report.total_cu, report.landed_with_cu);
    let average_fee_lamports = average(report.total_fee_lamports, report.landed_with_fee);
    println!(
        "executor_smoke_result attempted={} rpc_acknowledged={} rpc_ack_errors={} success={} reverted={} expired={} unresolved={} average_cu={} average_fee_lamports={} monitor_rpc_errors={} stop_reason={}",
        report.attempted,
        report.rpc_acknowledged,
        report.rpc_ack_errors,
        report.successful,
        report.reverted,
        report.expired,
        report.unresolved,
        average_cu,
        average_fee_lamports,
        report.monitor_rpc_errors,
        stop_reason
    );
}

fn average(total: u64, count: usize) -> u64 {
    u64::try_from(count)
        .ok()
        .filter(|count| *count != 0)
        .map_or(0, |count| total / count)
}

async fn run_one_shot(
    config: &ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    lookup_table: &AddressLookupTableAccount,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
) -> Result<()> {
    let candidate = if let Some(ata_config) = &config.ata_preparer {
        let backend = RpcAtaBackend::new(
            transport.clone(),
            signer.clone(),
            ata_config.confirmation_timeout,
            config.startup_rpc_max_attempts,
            config.startup_rpc_initial_backoff,
        );
        let preparer = AccountPreparer::load(
            backend,
            signer.pubkey(),
            MAX_MANAGED_TARGET_ATAS,
            ata_config.min_idle,
            ata_config.state_file.clone(),
        )
        .await?;
        tokio::time::timeout(
            Duration::from_secs(60),
            account_preparer::prepare_first(candidate_receiver, preparer),
        )
        .await
        .context("one-shot candidate preparation timed out")??
    } else {
        tokio::time::timeout(
            Duration::from_secs(60),
            readiness::first_ready(candidate_receiver, &transport, signer.pubkey()),
        )
        .await
        .context("one-shot read-only readiness timed out")??
    };
    let blockhash = startup_retry::retry(
        "one-shot blockhash acquisition",
        config.startup_rpc_max_attempts,
        config.startup_rpc_initial_backoff,
        || transport.latest_blockhash(),
    )
    .await?;
    let route_transaction = build_and_sign(
        candidate,
        config.mode,
        ExecutionArgs {
            wsol_amount_in: config.wsol_amount_in,
            min_profit_lamports: config.min_profit_lamports,
        },
        EnvelopeConfig {
            compute_unit_limit: config.compute_unit_limit,
            compute_unit_price_micro_lamports: config.compute_unit_price_micro_lamports,
            submission_nonce: SubmissionNonceSequence::new()?.next()?,
        },
        lookup_table,
        &blockhash,
        &signer,
    )?;
    let outcome = transport.simulate(&route_transaction).await?;
    let status = if outcome.program_error.is_none() {
        "success"
    } else {
        "rollback"
    };
    println!(
        "executor_one_shot_result status={status} units_consumed={}",
        outcome.units_consumed.unwrap_or_default()
    );
    Ok(())
}

async fn initialize_runtime(
    config: &ExecutorConfig,
    transport: &RpcTransport,
) -> Result<(
    Arc<AddressLookupTableAccount>,
    watch::Receiver<BlockhashSnapshot>,
)> {
    let (lookup_table, initial_blockhash) = load_startup_state(config, transport).await?;
    let (blockhash_sender, blockhash_receiver) = watch::channel(initial_blockhash);
    spawn_blockhash_refresher(
        transport.clone(),
        config.blockhash_refresh,
        blockhash_sender,
    );
    Ok((Arc::new(lookup_table), blockhash_receiver))
}

async fn spawn_candidate_readiness(
    config: &ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    ready_sender: watch::Sender<Option<arb_contracts::CandidateUpdate>>,
    max_new_target_atas: Option<usize>,
) -> Result<()> {
    if let Some(ata_config) = &config.ata_preparer {
        let backend = RpcAtaBackend::new(
            transport,
            signer.clone(),
            ata_config.confirmation_timeout,
            config.startup_rpc_max_attempts,
            config.startup_rpc_initial_backoff,
        );
        let mut preparer = AccountPreparer::load(
            backend,
            signer.pubkey(),
            MAX_MANAGED_TARGET_ATAS,
            ata_config.min_idle,
            ata_config.state_file.clone(),
        )
        .await?;
        if let Some(limit) = max_new_target_atas {
            preparer = preparer.with_new_target_creation_limit(limit);
        }
        tokio::spawn(account_preparer::run(
            candidate_receiver,
            ready_sender,
            preparer,
        ));
    } else {
        let skip_account_readiness = matches!(
            config.submission_mode,
            SubmissionMode::LocalBuild {
                skip_account_readiness: true
            }
        );
        tokio::spawn(readiness::run(
            candidate_receiver,
            ready_sender,
            transport,
            signer.pubkey(),
            skip_account_readiness,
        ));
    }
    Ok(())
}

async fn start_candidate_readiness(
    config: &ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    max_new_target_atas: Option<usize>,
) -> Result<watch::Receiver<Option<arb_contracts::CandidateUpdate>>> {
    let (ready_sender, ready_receiver) = watch::channel(None);
    spawn_candidate_readiness(
        config,
        transport,
        signer,
        candidate_receiver,
        ready_sender,
        max_new_target_atas,
    )
    .await?;
    Ok(ready_receiver)
}

fn spawn_simulation(
    transport: RpcTransport,
    prepared: PreparedTransaction,
    semaphore: Arc<Semaphore>,
) {
    let Ok(permit) = semaphore.try_acquire_owned() else {
        tracing::warn!("simulation skipped because the in-flight limit is full");
        return;
    };
    tokio::spawn(async move {
        let _permit = permit;
        log_simulation(&transport, &prepared).await;
    });
}

fn spawn_monitored_simulation(
    transport: RpcTransport,
    prepared: PreparedTransaction,
    semaphore: Arc<Semaphore>,
    monitor: MonitorClient,
    context: MonitorAttemptContext,
) {
    let Ok(permit) = semaphore.try_acquire_owned() else {
        let mut payload = context.payload(MonitorStage::SimulationRpcFailed);
        payload.error_class = Some(MonitorErrorClass::SenderCapacity);
        payload.normalized_error = Some("sender-capacity".to_owned());
        let _ = monitor.try_emit(payload);
        tracing::warn!("simulation skipped because the in-flight limit is full");
        return;
    };
    tokio::spawn(async move {
        let _permit = permit;
        monitored_simulation(&transport, &prepared, &monitor, &context).await;
    });
}

async fn monitored_simulation(
    transport: &RpcTransport,
    prepared: &PreparedTransaction,
    monitor: &MonitorClient,
    context: &MonitorAttemptContext,
) {
    match transport.simulate(prepared).await {
        Ok(outcome) if outcome.program_error.is_none() => {
            tracing::info!(
                units_consumed = ?outcome.units_consumed,
                "transaction simulation succeeded"
            );
            let mut payload = context.prepared_payload(MonitorStage::SimulationSucceeded, prepared);
            payload.compute_units_consumed = outcome.units_consumed;
            let _ = monitor.try_emit(payload);
        }
        Ok(outcome) => {
            tracing::info!(
                units_consumed = ?outcome.units_consumed,
                program_error = ?outcome.program_error.as_deref(),
                "transaction simulation completed with program rollback"
            );
            let mut payload = context.prepared_payload(MonitorStage::SimulationReverted, prepared);
            payload.compute_units_consumed = outcome.units_consumed;
            payload.error_class = Some(MonitorErrorClass::ProgramRollback);
            payload.normalized_error = outcome
                .program_error
                .as_deref()
                .map(classify_transaction_failure);
            let _ = monitor.try_emit(payload);
        }
        Err(error) => {
            tracing::warn!(error = %error, "transaction simulation RPC failed");
            let mut payload = context.prepared_payload(MonitorStage::SimulationRpcFailed, prepared);
            let (class, label) = classify_rpc_error(&error.to_string());
            payload.error_class = Some(class);
            payload.normalized_error = Some(label.to_owned());
            let _ = monitor.try_emit(payload);
        }
    }
}

async fn log_simulation(transport: &RpcTransport, prepared: &PreparedTransaction) {
    match transport.simulate(prepared).await {
        Ok(outcome) if outcome.program_error.is_none() => tracing::info!(
            units_consumed = ?outcome.units_consumed,
            "transaction simulation succeeded"
        ),
        Ok(outcome) => tracing::info!(
            units_consumed = ?outcome.units_consumed,
            program_error = ?outcome.program_error.as_deref(),
            "transaction simulation completed with program rollback"
        ),
        Err(error) => tracing::warn!(error = %error, "transaction simulation RPC failed"),
    }
}

async fn load_startup_state(
    config: &ExecutorConfig,
    transport: &RpcTransport,
) -> Result<(AddressLookupTableAccount, BlockhashSnapshot)> {
    let lookup_table = startup_retry::retry(
        "ALT loading and validation",
        config.startup_rpc_max_attempts,
        config.startup_rpc_initial_backoff,
        || transport.load_lookup_table(config.lookup_table),
    )
    .await
    .context("configured reusable ALT failed validation")?;
    let blockhash = startup_retry::retry(
        "initial blockhash acquisition",
        config.startup_rpc_max_attempts,
        config.startup_rpc_initial_backoff,
        || transport.latest_blockhash(),
    )
    .await?;
    Ok((lookup_table, blockhash))
}

fn spawn_blockhash_refresher(
    transport: RpcTransport,
    refresh: Duration,
    sender: watch::Sender<BlockhashSnapshot>,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(refresh);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            match transport.latest_blockhash().await {
                Ok(blockhash) => {
                    sender.send_replace(blockhash);
                }
                Err(error) => tracing::warn!(error = %error, "blockhash refresh failed"),
            }
        }
    });
}

fn log_dry_run(prepared: &PreparedTransaction) {
    tracing::debug!(
        wire_bytes = prepared.wire_bytes.len(),
        "transaction prepared; live sending is disabled"
    );
}

fn log_build_failure(
    error: &TransactionBuildError,
    candidate_source_slot: u64,
    candidate_valid_until_slot: u64,
    blockhash_context_slot: u64,
) {
    tracing::warn!(
        error = %error,
        candidate_source_slot,
        candidate_valid_until_slot,
        blockhash_context_slot,
        "transaction preparation skipped"
    );
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn submission_nonces_are_monotonic_within_one_sender_session() {
        let mut sequence = SubmissionNonceSequence::new().unwrap();
        assert_ne!(sequence.next().unwrap(), sequence.next().unwrap());
    }

    #[test]
    fn signature_guard_rejects_only_same_blockhash_replays() {
        let mut guard = RecentSignatureGuard::default();
        let signature = Signature::default();
        let first_hash = Hash::new_from_array([1; 32]);
        let next_hash = Hash::new_from_array([2; 32]);
        assert!(guard.accept(first_hash, &signature));
        assert!(!guard.accept(first_hash, &signature));
        assert!(guard.accept(next_hash, &signature));
    }

    #[tokio::test]
    async fn persists_redacted_smoke_report_with_private_permissions() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-smoke-report-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let report = SmokeReport {
            attempted: 1,
            rpc_acknowledged: 1,
            reverted: 1,
            landed_with_cu: 1,
            landed_with_fee: 1,
            total_cu: 57_572,
            total_fee_lamports: 5_090,
            attempts: vec![SmokeAttemptReport {
                sequence: 1,
                trigger_id: None,
                signature: Signature::default().to_string(),
                rpc_acknowledged: true,
                terminal_state: SmokeTerminalState::Reverted,
                error_class: Some("instruction-2-custom-6012".to_owned()),
                units_consumed: Some(57_572),
                fee_lamports: Some(5_090),
            }],
            ..SmokeReport::default()
        };

        persist_smoke_report(&path, &report, "duration-limit")
            .await
            .unwrap();
        let bytes = tokio::fs::read(&path).await.unwrap();
        let persisted: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(persisted["version"], 1);
        assert_eq!(
            persisted["attempts"][0]["error_class"],
            "instruction-2-custom-6012"
        );
        assert!(persisted.get("rpc_url").is_none());
        assert!(persisted.get("wallet_path").is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = tokio::fs::metadata(&path)
                .await
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        tokio::fs::remove_file(path).await.unwrap();
    }
}

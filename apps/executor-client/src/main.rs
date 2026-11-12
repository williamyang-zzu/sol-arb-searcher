//! Latency-sensitive transaction-submission process entry point.

use std::{
    collections::HashSet,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use arb_contracts::{
    AttemptId, ExecutionTrigger, MonitorBurstEndReason, MonitorErrorClass, MonitorEventPayload,
    MonitorProducer, MonitorStage, TriggerId,
};
use arb_executor_program_client::instruction::{
    DynamicExecutionArgs, ExecutionArgs, FixedExecutionArgs,
};
use arb_monitor_client::MonitorClient;
use serde::Serialize;
use sol_arb_executor_client::{
    account_preparer::{self, AccountPreparer, RpcAtaBackend, MAX_MANAGED_TARGET_ATAS},
    broadcaster::{LandedTransaction, RpcTransport, SignatureOutcome},
    burst_controller::{
        BurstAction, BurstController, BurstEndReason, ContextRefreshOutcome, OfferOutcome,
    },
    candidate_selector::{self, CandidateQuoteKey},
    config::{AmountSelectionConfig, ExecutorConfig, SchedulingMode, SmokeLimits, SubmissionMode},
    failure::{classify_transaction_failure, is_best_direction_quote_incomplete},
    intake::CandidateIntake,
    outcome_feedback::{self, MonitoredAttempt, QuoteIncompleteFeedback},
    query_budget::QueryBudget,
    readiness,
    scheduler::AbsoluteScheduler,
    sender::CadenceGate,
    signer::SigningKey,
    startup_retry,
    transaction_builder::{
        build_and_sign, BlockhashSnapshot, EnvelopeConfig, PreparedTransaction, SubmissionNonce,
        TransactionBuildError,
    },
    trigger_intake::TriggerIntake,
    trigger_queue::{ReceivedTrigger, TriggerQueue},
    wallet_preparer::{self, WalletKey, WalletLease, WalletReadiness},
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
const SMOKE_ACK_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
const SMOKE_STATUS_POLL_INTERVAL: Duration = Duration::from_millis(500);
const SIGNATURE_STATUS_BATCH_SIZE: usize = 256;
const OUTCOME_FEEDBACK_CHANNEL_CAPACITY: usize = 4_096;

struct ExecutionRuntime {
    health_receiver: watch::Receiver<Option<arb_contracts::SourceHealthSample>>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    rejection_sender: mpsc::Sender<QuoteIncompleteFeedback>,
}

struct WalletStopOnDrop(Option<WalletReadiness>);
impl Drop for WalletStopOnDrop {
    fn drop(&mut self) {
        if let Some(wallet) = &self.0 {
            wallet.stop();
        }
    }
}

fn live_source(
    receiver: &watch::Receiver<Option<arb_contracts::SourceHealthSample>>,
    config: &ExecutorConfig,
    blockhash: &BlockhashSnapshot,
) -> bool {
    source_is_fresh(
        receiver,
        config.source_freshness,
        blockhash,
        config.blockhash_max_age,
    )
}

struct MaterialExecutionRuntime {
    health_receiver: watch::Receiver<Option<arb_contracts::SourceHealthSample>>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    trigger_queue: TriggerQueue,
    context_receiver: watch::Receiver<Vec<arb_contracts::CandidateUpdate>>,
    monitor: MonitorClient,
    intake_tasks: [AbortOnDrop; 2],
}

fn candidate_validity(candidate: &arb_contracts::CandidateUpdate) -> (u64, u64) {
    (candidate.snapshot.source_slot, candidate.valid_until_slot)
}

fn source_is_fresh(
    receiver: &watch::Receiver<Option<arb_contracts::SourceHealthSample>>,
    policy: arb_contracts::SourceFreshnessPolicy,
    blockhash: &BlockhashSnapshot,
    blockhash_max_age: Duration,
) -> bool {
    blockhash.fetched_at.elapsed() <= blockhash_max_age
        && receiver
            .borrow()
            .is_some_and(|sample| sample.is_fresh(policy, blockhash.context_slot))
}

fn envelope_config(config: &ExecutorConfig, nonce: SubmissionNonce) -> EnvelopeConfig {
    EnvelopeConfig {
        compute_unit_limit: config.compute_unit_limit,
        compute_unit_price_micro_lamports: config.compute_unit_price_micro_lamports,
        submission_nonce: nonce,
        sender_tip: config
            .sender
            .as_ref()
            .map(|sender| sender.tip(nonce.value())),
    }
}

fn execution_args(config: &ExecutorConfig) -> ExecutionArgs {
    match config.amount_selection {
        AmountSelectionConfig::Fixed { wsol_amount_in } => {
            ExecutionArgs::Fixed(FixedExecutionArgs {
                wsol_amount_in,
                min_profit_lamports: config.min_profit_lamports,
            })
        }
        AmountSelectionConfig::Dynamic {
            min_wsol_amount_in,
            max_wsol_amount_in,
        } => ExecutionArgs::Dynamic(DynamicExecutionArgs {
            min_wsol_amount_in,
            max_wsol_amount_in,
            min_profit_lamports: config.min_profit_lamports,
        }),
    }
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

#[allow(clippy::too_many_lines)] // Keep startup authorization, transport selection and mode dispatch ordered.
async fn run() -> Result<()> {
    let config = ExecutorConfig::from_env()?;
    tracing::info!(wallet_prewarm_enabled=config.wallet_preparer.is_some(),ata_create_allowed=config.wallet_preparer.as_ref().is_some_and(|c|c.allow_create),ata_close_allowed=config.wallet_preparer.as_ref().is_some_and(|c|c.allow_close),submission_mode=?config.submission_mode,"Executor account preparation boundary selected");
    let monitor = MonitorClient::from_env(MonitorProducer::ExecutorClient)
        .map_err(anyhow::Error::msg)
        .context("failed to initialize Executor Monitor client")?;
    spawn_monitor_diagnostics(monitor.clone());
    let signer = Arc::new(SigningKey::from_file(&config.wallet_path)?);
    let transport = RpcTransport::new(config.rpc_url.clone(), config.rpc_timeout)?
        .with_sender(config.sender.clone(), config.rpc_timeout)?;
    let _sender_warmer = if config.submission_mode == SubmissionMode::Send {
        transport.warm_sender()
    } else {
        None
    };
    tracing::info!(
        broadcast_mode = if config.sender.is_some() {
            "helius-swqos"
        } else {
            "rpc"
        },
        configured_tip_lamports = config
            .sender
            .as_ref()
            .map_or(0, |sender| sender.tip_lamports),
        "Executor broadcast transport selected"
    );
    let (lookup_table, blockhash_receiver) = initialize_runtime(&config, &transport).await?;

    if config.scheduling_mode == SchedulingMode::MaterialEvent {
        return run_material_mode(
            config,
            transport,
            signer,
            lookup_table,
            blockhash_receiver,
            monitor,
        )
        .await;
    }

    let (candidate_sender, candidate_receiver) = watch::channel(Vec::new());
    let (health_sender, health_receiver) = watch::channel(None);
    let intake = CandidateIntake::new(config.candidate_feed_url.clone(), config.profile_id);
    tokio::spawn(intake.run_with_health(candidate_sender, health_sender, config.source_freshness));
    let (selected_sender, selected_receiver) = watch::channel(None);
    let (selector_rejection_sender, selector_rejection_receiver) =
        mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    tokio::spawn(candidate_selector::run(
        candidate_receiver,
        selector_rejection_receiver,
        selected_sender,
    ));
    let (rejection_sender, mut rejection_receiver) =
        mpsc::channel::<QuoteIncompleteFeedback>(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    tokio::spawn(async move {
        while let Some(feedback) = rejection_receiver.recv().await {
            if selector_rejection_sender
                .send(feedback.quote_key)
                .await
                .is_err()
            {
                break;
            }
        }
    });
    if config.one_shot {
        return run_one_shot(&config, transport, signer, &lookup_table, selected_receiver).await;
    }
    let runtime = ExecutionRuntime {
        health_receiver,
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
            amount_selection_mode = config.amount_selection.name(),
            min_wsol_amount_in = config.amount_selection.minimum(),
            max_wsol_amount_in = config.amount_selection.maximum(),
            execution_mode = ?config.mode,
            compute_unit_limit = config.compute_unit_limit,
            compute_unit_price_micro_lamports = config.compute_unit_price_micro_lamports,
            signer_public_key = %signer.pubkey(),
            "authorized smoke-run boundary"
        );
        return run_smoke(
            config,
            limits,
            transport,
            signer,
            runtime,
            monitor.is_enabled(),
        )
        .await;
    }
    run_continuous(config, transport, signer, runtime).await
}

async fn run_material_mode(
    config: ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    monitor: MonitorClient,
) -> Result<()> {
    let trigger_queue = TriggerQueue::new(config.trigger_queue_capacity);
    let trigger_intake = TriggerIntake::new(config.trigger_feed_url.clone(), config.profile_id);
    let trigger_task = AbortOnDrop(tokio::spawn(trigger_intake.run(trigger_queue.clone())));
    let (context_sender, context_receiver) = watch::channel(Vec::new());
    let (health_sender, health_receiver) = watch::channel(None);
    let context_intake = CandidateIntake::new(config.candidate_feed_url.clone(), config.profile_id);
    let context_task = AbortOnDrop(tokio::spawn(context_intake.run_with_health(
        context_sender,
        health_sender,
        config.source_freshness,
    )));
    let runtime = MaterialExecutionRuntime {
        health_receiver,
        lookup_table,
        blockhash_receiver,
        trigger_queue,
        context_receiver,
        monitor,
        intake_tasks: [trigger_task, context_task],
    };
    if let Some(limits) = config.smoke_limits.clone() {
        tracing::info!(
            network = "mainnet",
            scheduling_mode = "material-event",
            max_duration_secs = limits.duration.as_secs(),
            max_broadcasts = limits.max_broadcasts,
            max_new_target_atas = limits.max_new_target_atas,
            amount_selection_mode = config.amount_selection.name(),
            min_wsol_amount_in = config.amount_selection.minimum(),
            max_wsol_amount_in = config.amount_selection.maximum(),
            execution_mode = ?config.mode,
            compute_unit_limit = config.compute_unit_limit,
            compute_unit_price_micro_lamports = config.compute_unit_price_micro_lamports,
            signer_public_key = %signer.pubkey(),
            "authorized material-event smoke-run boundary"
        );
        return run_material_smoke(config, limits, transport, signer, runtime).await;
    }
    run_material_continuous(config, transport, signer, runtime).await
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
    rejection_sender: mpsc::Sender<QuoteIncompleteFeedback>,
) -> (mpsc::Sender<MonitoredAttempt>, JoinHandle<()>) {
    let (sender, receiver) = mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    let task = tokio::spawn(outcome_feedback::run(transport, receiver, rejection_sender));
    (sender, task)
}

enum MaterialAccountReadiness {
    Local(WalletReadiness),
    Prepare(Box<AccountPreparer<RpcAtaBackend>>),
    CheckOnly { skip: bool },
}

#[derive(Clone)]
struct MonitorAttemptContext {
    evidence: Option<arb_contracts::TriggerEvidence>,
    trigger_id: TriggerId,
    attempt_id: Option<AttemptId>,
    candidate_id: arb_contracts::CandidateId,
    target_mint: arb_contracts::Address,
    pump_pool: arb_contracts::Address,
    meteora_pool: arb_contracts::Address,
    source_slot: u64,
    valid_until_slot: u64,
    burst_send_index: Option<u32>,
    elapsed_since_burst_start_ms: Option<u64>,
}

impl MonitorAttemptContext {
    fn begin(
        monitor: &MonitorClient,
        trigger: &ExecutionTrigger,
        attempt_id: AttemptId,
        send_index: u32,
        elapsed_ms: u64,
    ) -> Self {
        let context = Self {
            evidence: Some(trigger.evidence),
            trigger_id: trigger.trigger_id,
            attempt_id: Some(attempt_id),
            candidate_id: trigger.candidate.candidate_id,
            target_mint: trigger.candidate.key.target_mint,
            pump_pool: trigger.candidate.key.pump_pool,
            meteora_pool: trigger.candidate.key.meteora_pool,
            source_slot: trigger.candidate.snapshot.source_slot,
            valid_until_slot: trigger.valid_until_slot,
            burst_send_index: Some(send_index),
            elapsed_since_burst_start_ms: Some(elapsed_ms),
        };
        let payload = context.payload(MonitorStage::BurstAttemptScheduled);
        let _ = monitor.try_emit(payload);
        context
    }

    fn payload(&self, stage: MonitorStage) -> MonitorEventPayload {
        let mut payload = MonitorEventPayload::new(stage);
        payload.trigger_evidence = self.evidence;
        payload.trigger_id = Some(self.trigger_id);
        payload.attempt_id = self.attempt_id;
        payload.candidate_id = Some(self.candidate_id);
        payload.target_mint = Some(self.target_mint);
        payload.pump_pool = Some(self.pump_pool);
        payload.meteora_pool = Some(self.meteora_pool);
        payload.source_slot = Some(self.source_slot);
        payload.valid_until_slot = Some(self.valid_until_slot);
        payload.burst_send_index = self.burst_send_index;
        payload.elapsed_since_burst_start_ms = self.elapsed_since_burst_start_ms;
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
        payload.broadcast_mode = Some(if prepared.sender_tip_lamports == 0 {
            arb_contracts::monitor::MonitorBroadcastMode::Rpc
        } else {
            arb_contracts::monitor::MonitorBroadcastMode::HeliusSwqos
        });
        payload.configured_tip_lamports = Some(prepared.sender_tip_lamports);
        payload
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

fn trigger_monitor_payload(trigger: &ExecutionTrigger, stage: MonitorStage) -> MonitorEventPayload {
    let mut payload = MonitorEventPayload::new(stage);
    payload.trigger_evidence = Some(trigger.evidence);
    payload.trigger_id = Some(trigger.trigger_id);
    payload.candidate_id = Some(trigger.candidate.candidate_id);
    payload.target_mint = Some(trigger.candidate.key.target_mint);
    payload.pump_pool = Some(trigger.candidate.key.pump_pool);
    payload.meteora_pool = Some(trigger.candidate.key.meteora_pool);
    payload.source_slot = Some(trigger.candidate.snapshot.source_slot);
    payload.valid_until_slot = Some(trigger.valid_until_slot);
    payload.trigger_venue = Some(trigger.trigger_venue);
    payload.trigger_pool = Some(match trigger.trigger_venue {
        arb_contracts::TriggerVenue::Pump => trigger.candidate.key.pump_pool,
        arb_contracts::TriggerVenue::Meteora => trigger.candidate.key.meteora_pool,
    });
    payload.trigger_slot = Some(trigger.trigger_slot);
    payload.trigger_signature = Some(trigger.trigger_signature.clone());
    payload.trigger_trade_quote_lamports = Some(trigger.trigger_trade_quote_lamports);
    payload.trigger_price_move_bps = trigger.trigger_price_move_bps;
    payload.trigger_reason = Some(trigger.reason);
    payload
}

fn monitor_burst_end_reason(reason: BurstEndReason) -> MonitorBurstEndReason {
    match reason {
        BurstEndReason::Timeout => MonitorBurstEndReason::Timeout,
        BurstEndReason::MaxTransactions => MonitorBurstEndReason::MaxTransactions,
        BurstEndReason::Preempted => MonitorBurstEndReason::Preempted,
        BurstEndReason::ContextExpired => MonitorBurstEndReason::ContextExpired,
        BurstEndReason::ExecutionContextFailure => MonitorBurstEndReason::ExecutionContextFailure,
        BurstEndReason::TargetFailed => MonitorBurstEndReason::TargetFailed,
    }
}

fn emit_burst_lifecycle(
    monitor: &MonitorClient,
    trigger: &ExecutionTrigger,
    stage: MonitorStage,
    reason: Option<BurstEndReason>,
) {
    let mut payload = trigger_monitor_payload(trigger, stage);
    payload.burst_end_reason = reason.map(monitor_burst_end_reason);
    let _ = monitor.try_emit(payload);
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
        received: std::time::Instant,
    ) -> Result<bool> {
        match self {
            Self::Local(local) => Ok(local.acquire(candidate, received).is_some()),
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
    stop_at: Option<Instant>,
) -> Result<MaterialAccountReadiness> {
    if let Some(ata_config) = &config.ata_preparer {
        let backend = RpcAtaBackend::new(
            transport,
            signer.clone(),
            ata_config.confirmation_timeout,
            config.startup_rpc_max_attempts,
            config.startup_rpc_initial_backoff,
        )
        .with_deadline(stop_at);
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

fn material_trigger_is_expired(trigger: &ExecutionTrigger, observed_slot: u64) -> bool {
    trigger.validate(observed_slot).is_err()
}

fn material_trigger_age_exceeds(
    trigger: &ExecutionTrigger,
    now_unix_ms: u64,
    maximum_age: Duration,
) -> bool {
    Duration::from_millis(now_unix_ms.saturating_sub(trigger.observed_at_unix_ms)) > maximum_age
}

#[derive(Clone, Copy)]
enum ReadinessExpiryPhase {
    Before,
    After,
}

fn material_trigger_expiry_label(
    trigger: &ExecutionTrigger,
    observed_slot: u64,
    now_unix_ms: u64,
    maximum_age: Duration,
    phase: ReadinessExpiryPhase,
) -> Option<&'static str> {
    let slot_expired = observed_slot > trigger.valid_until_slot
        || observed_slot > trigger.candidate.valid_until_slot;
    let age_expired = material_trigger_age_exceeds(trigger, now_unix_ms, maximum_age);
    match (phase, slot_expired, age_expired) {
        (ReadinessExpiryPhase::Before, true, true) => {
            Some("trigger-slot-and-age-expired-before-readiness")
        }
        (ReadinessExpiryPhase::Before, true, false) => {
            Some("trigger-slot-expired-before-readiness")
        }
        (ReadinessExpiryPhase::Before, false, true) => Some("trigger-age-expired-before-readiness"),
        (ReadinessExpiryPhase::After, true, true) => {
            Some("trigger-slot-and-age-expired-after-readiness")
        }
        (ReadinessExpiryPhase::After, true, false) => Some("trigger-slot-expired-after-readiness"),
        (ReadinessExpiryPhase::After, false, true) => Some("trigger-age-expired-after-readiness"),
        (_, false, false) if material_trigger_is_expired(trigger, observed_slot) => {
            Some("trigger-contract-invalid")
        }
        (_, false, false) => None,
    }
}

fn emit_trigger_expired(
    context: &MonitorAttemptContext,
    monitor: &MonitorClient,
    label: &'static str,
) {
    let mut payload = context.payload(MonitorStage::TriggerExpired);
    payload.normalized_error = Some(label.to_owned());
    let _ = monitor.try_emit(payload);
}

fn classify_readiness_error(error: &anyhow::Error) -> (MonitorErrorClass, &'static str) {
    let message = format!("{error:#}");
    if message.contains("creation limit reached") {
        (
            MonitorErrorClass::AccountReadiness,
            "account-readiness-creation-limit",
        )
    } else if message.contains("429") {
        (MonitorErrorClass::RpcRateLimited, "rpc-rate-limited")
    } else if message.contains("transport failed") || message.contains("timed out") {
        (MonitorErrorClass::RpcTransport, "rpc-transport")
    } else if message.contains("missing") {
        (
            MonitorErrorClass::AccountReadiness,
            "account-readiness-account-missing",
        )
    } else if message.contains("incompatible") || message.contains("unsupported") {
        (
            MonitorErrorClass::AccountReadiness,
            "account-readiness-invalid-account",
        )
    } else {
        (
            MonitorErrorClass::AccountReadiness,
            "account-readiness-other",
        )
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // Keep the cancellation boundary explicit.
fn spawn_material_readiness_worker(
    mut readiness: MaterialAccountReadiness,
    transport: RpcTransport,
    trader: solana_pubkey::Pubkey,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    health_receiver: watch::Receiver<Option<arb_contracts::SourceHealthSample>>,
    freshness_policy: arb_contracts::SourceFreshnessPolicy,
    blockhash_max_age: Duration,
    trigger_queue: TriggerQueue,
    maximum_age: Duration,
    monitor: MonitorClient,
    stop_at: Option<Instant>,
) -> (mpsc::Receiver<ReceivedTrigger>, AbortOnDrop) {
    let (ready_sender, ready_receiver) = mpsc::channel(1);
    let task = tokio::spawn(async move {
        let mut strict_seen = std::collections::HashMap::<TriggerId, std::time::Instant>::new();
        loop {
            let mut queued = tokio::select! {
                biased;
                () = ready_sender.closed() => break,
                () = wait_stop(stop_at) => break,
                trigger = trigger_queue.pop_with_receipt() => trigger,
            };
            let received = queued.received;
            let trigger = &queued.trigger;
            if ready_sender.is_closed() || stop_at.is_some_and(|end| Instant::now() >= end) {
                break;
            }
            if matches!(readiness, MaterialAccountReadiness::Local(_)) {
                strict_seen.retain(|_, at| at.elapsed() <= maximum_age.saturating_mul(2));
                if strict_seen.contains_key(&trigger.trigger_id) {
                    continue;
                }
                if strict_seen.len() >= 2048 {
                    tracing::error!("wallet ingress identity history full; fail closed without losing submitted records");
                    break;
                }
                strict_seen.insert(trigger.trigger_id, received);
            }
            let current_slot = blockhash_receiver.borrow().context_slot;
            let now_unix_ms = unix_ms().unwrap_or(u64::MAX);
            let _ = monitor.try_emit(trigger_monitor_payload(
                trigger,
                MonitorStage::TriggerReceived,
            ));
            let context = MonitorAttemptContext {
                evidence: Some(trigger.evidence),
                trigger_id: trigger.trigger_id,
                attempt_id: None,
                candidate_id: trigger.candidate.candidate_id,
                target_mint: trigger.candidate.key.target_mint,
                pump_pool: trigger.candidate.key.pump_pool,
                meteora_pool: trigger.candidate.key.meteora_pool,
                source_slot: trigger.candidate.snapshot.source_slot,
                valid_until_slot: trigger.valid_until_slot,
                burst_send_index: None,
                elapsed_since_burst_start_ms: None,
            };
            if let Some(label) = material_trigger_expiry_label(
                trigger,
                current_slot,
                now_unix_ms,
                maximum_age,
                ReadinessExpiryPhase::Before,
            ) {
                emit_trigger_expired(&context, &monitor, label);
                continue;
            }
            let readiness_started = Instant::now();
            if !source_is_fresh(
                &health_receiver,
                freshness_policy,
                &blockhash_receiver.borrow(),
                blockhash_max_age,
            ) {
                emit_trigger_expired(&context, &monitor, "source-not-fresh-before-readiness");
                continue;
            }
            let readiness_result = tokio::select! {
                biased;
                () = ready_sender.closed() => break,
                () = wait_stop(stop_at) => break,
                result = readiness.ensure(&transport, trader, &trigger.candidate, received) => result,
            };
            let readiness_elapsed_ms = readiness_started
                .elapsed()
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX);
            if matches!(readiness, MaterialAccountReadiness::Local(_)) {
                tracing::info!(
                    readiness_elapsed_ms,
                    ingress_to_check_ms = received.elapsed().as_millis(),
                    ready = matches!(readiness_result, Ok(true)),
                    "local wallet trigger admission checked"
                );
            }
            match readiness_result {
                Ok(true) => {
                    tracing::debug!(
                        trigger_id = ?trigger.trigger_id,
                        readiness_elapsed_ms,
                        "material account readiness completed"
                    );
                }
                Ok(false) => {
                    let mut payload = context.payload(MonitorStage::AccountReadinessFailed);
                    payload.error_class = Some(MonitorErrorClass::AccountReadiness);
                    payload.normalized_error = Some(
                        if matches!(readiness, MaterialAccountReadiness::Local(_)) {
                            "wallet-prewarm-not-ready"
                        } else {
                            "account-readiness-prerequisite-missing"
                        }
                        .to_owned(),
                    );
                    if let MaterialAccountReadiness::Local(local) = &readiness {
                        local.record_cold_ingress();
                    }
                    let _ = monitor.try_emit(payload);
                    continue;
                }
                Err(error) => {
                    let (class, label) = classify_readiness_error(&error);
                    let mut payload = context.payload(MonitorStage::AccountReadinessFailed);
                    payload.error_class = Some(class);
                    payload.normalized_error = Some(label.to_owned());
                    let _ = monitor.try_emit(payload);
                    tracing::warn!(
                        trigger_id = ?trigger.trigger_id,
                        readiness_elapsed_ms,
                        normalized_error = label,
                        "material account readiness failed"
                    );
                    continue;
                }
            }
            let current_slot = blockhash_receiver.borrow().context_slot;
            let now_unix_ms = unix_ms().unwrap_or(u64::MAX);
            if let Some(label) = material_trigger_expiry_label(
                trigger,
                current_slot,
                now_unix_ms,
                maximum_age,
                ReadinessExpiryPhase::After,
            ) {
                emit_trigger_expired(&context, &monitor, label);
                continue;
            }
            if !source_is_fresh(
                &health_receiver,
                freshness_policy,
                &blockhash_receiver.borrow(),
                blockhash_max_age,
            ) {
                emit_trigger_expired(&context, &monitor, "source-not-fresh-after-readiness");
                continue;
            }
            if let MaterialAccountReadiness::Local(local) = &readiness {
                let Some(lease) = local.acquire(&queued.trigger.candidate, received) else {
                    continue;
                };
                queued.wallet_lease = Some(lease);
            }
            if ready_sender.send(queued).await.is_err() {
                break;
            }
        }
    });
    (ready_receiver, AbortOnDrop(task))
}

struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn wait_stop(stop_at: Option<Instant>) {
    if let Some(end) = stop_at {
        if end > Instant::now() {
            tokio::time::sleep_until(end).await;
        }
    } else {
        std::future::pending::<()>().await;
    }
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
        trigger_price_move_bps = ?trigger.trigger_price_move_bps,
        trigger_reason = ?trigger.reason,
        observed_route_telemetry = trigger.observed_route.is_some(),
        candidate_age_ms,
        "material execution trigger ready for burst scheduling"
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
        execution_args(config),
        envelope_config(config, submission_nonce),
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
    runtime: MaterialExecutionRuntime,
) -> Result<()> {
    let result = run_material_burst_loop(config, transport, signer, runtime, None).await?;
    drop(result.outcome_sender);
    result.outcome_task.abort();
    result.shutdown.failure.map_or(Ok(()), Err)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn run_material_smoke(
    config: ExecutorConfig,
    limits: SmokeLimits,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    runtime: MaterialExecutionRuntime,
) -> Result<()> {
    let monitor_enabled = runtime.monitor.is_enabled();
    let result = run_material_burst_loop(
        config,
        transport.clone(),
        signer,
        runtime,
        Some(limits.clone()),
    )
    .await?;
    finish_smoke(
        result.broadcasts,
        result.attempted,
        result.outcome_sender,
        result.outcome_task,
        &transport,
        &limits,
        monitor_enabled,
        result.shutdown,
    )
    .await
}

struct MaterialBurstLoopResult {
    broadcasts: JoinSet<SmokeAttempt>,
    attempted: usize,
    outcome_sender: mpsc::Sender<MonitoredAttempt>,
    outcome_task: JoinHandle<()>,
    shutdown: SmokeShutdown,
}

/// Own submitted identities outside ACK workers so shutdown cannot lose them.
#[derive(Default)]
struct SmokeShutdown {
    submitted: Vec<SmokeAttempt>,
    failure: Option<anyhow::Error>,
}

fn smoke_deadline_reached(stop_at: Option<Instant>) -> bool {
    stop_at.is_some_and(|deadline| Instant::now() >= deadline)
}

fn readiness_channel_closed(stop_at: Option<Instant>) -> Result<()> {
    if smoke_deadline_reached(stop_at) {
        Ok(())
    } else {
        anyhow::bail!("material account-readiness worker stopped");
    }
}

async fn receive_material_ready(
    receiver: &mut mpsc::Receiver<ReceivedTrigger>,
    stop_at: Option<Instant>,
) -> Result<Option<ReceivedTrigger>> {
    tokio::select! {
        biased;
        () = wait_stop(stop_at) => Ok(None),
        trigger = receiver.recv() => {
            if trigger.is_none() {
                readiness_channel_closed(stop_at)?;
            }
            Ok(trigger)
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn run_material_burst_loop(
    config: ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    runtime: MaterialExecutionRuntime,
    smoke_limits: Option<SmokeLimits>,
) -> Result<MaterialBurstLoopResult> {
    let MaterialExecutionRuntime {
        mut health_receiver,
        lookup_table,
        blockhash_receiver,
        trigger_queue,
        mut context_receiver,
        monitor,
        intake_tasks: _intake_tasks,
    } = runtime;
    let started = Instant::now();
    let mut stop_at = smoke_limits
        .as_ref()
        .map(|limits| started + limits.duration);
    let startup_timeout = config.wallet_preparer.as_ref().map(|s| s.startup_timeout);
    // Control work has a hard outer bound covering startup plus the send window.
    // Dropping its tasks at the actual send deadline stops any remaining work.
    let control_stop = stop_at.map(|end| end + startup_timeout.unwrap_or_default());
    let (wallet, wallet_tasks) = if let Some(settings) = config.wallet_preparer.clone() {
        let (directories, receiver) = watch::channel(None);
        let backend = wallet_preparer::backend::RpcWalletBackend {
            transport: transport.clone(),
            signer: signer.clone(),
            queries: QueryBudget::with_spacing(1, settings.rpc_spacing, config.rpc_timeout)?,
            stop_at: control_stop,
        };
        let (local, worker) = wallet_preparer::start(
            settings,
            Arc::new(backend),
            signer.pubkey(),
            receiver,
            config.source_freshness.max_age,
            control_stop,
            smoke_limits.as_ref().map(|s| s.max_new_target_atas),
        )
        .await?;
        let intake = tokio::spawn(wallet_preparer::intake::run(
            config.candidate_feed_url.clone(),
            config.profile_id,
            config.source_freshness.max_age,
            directories,
        ));
        trigger_queue.set_wallet(local.clone());
        (Some(local), vec![AbortOnDrop(worker), AbortOnDrop(intake)])
    } else {
        (None, Vec::new())
    };
    let wallet_shutdown = WalletStopOnDrop(wallet.clone());
    if let (Some(local), Some(timeout), Some(limits)) = (&wallet, startup_timeout, &smoke_limits) {
        let deadline = started + timeout;
        loop {
            if local.ready_count() > 0
                && source_is_fresh(
                    &health_receiver,
                    config.source_freshness,
                    &blockhash_receiver.borrow(),
                    config.blockhash_max_age,
                )
            {
                break;
            }
            anyhow::ensure!(
                Instant::now() < deadline,
                "wallet startup readiness timed out; no trading window started"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        trigger_queue.clear().await;
        stop_at = Some(Instant::now() + limits.duration);
        tracing::info!(
            startup_elapsed_ms = started.elapsed().as_millis(),
            ready_targets = local.ready_count(),
            duration_secs = limits.duration.as_secs(),
            "wallet startup complete; smoke trading window begins"
        );
    }
    let readiness = if let Some(local) = &wallet {
        MaterialAccountReadiness::Local(local.clone())
    } else {
        material_account_readiness(
            &config,
            transport.clone(),
            signer.clone(),
            smoke_limits
                .as_ref()
                .map(|limits| limits.max_new_target_atas),
            stop_at,
        )
        .await?
    };
    let (mut ready_receiver, _readiness_task) = spawn_material_readiness_worker(
        readiness,
        transport.clone(),
        signer.pubkey(),
        blockhash_receiver.clone(),
        health_receiver.clone(),
        config.source_freshness,
        config.blockhash_max_age,
        trigger_queue.clone(),
        config.burst.activation_max_age,
        monitor.clone(),
        stop_at,
    );
    let mut controller = BurstController::new(config.burst.clone(), config.interval);
    let mut wallet_pins = std::collections::BTreeMap::<WalletKey, WalletLease>::new();
    let mut sender_cadence = submission_cadence(&config)?;
    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut submission_nonces = SubmissionNonceSequence::new()?;
    let mut signature_guard = RecentSignatureGuard::default();
    let mut broadcasts = JoinSet::new();
    let mut attempted = 0_usize;
    let mut next_attempt_id = 1_u64;
    let (feedback_sender, mut feedback_receiver) = mpsc::channel(OUTCOME_FEEDBACK_CHANNEL_CAPACITY);
    let (outcome_sender, outcome_task) =
        spawn_outcome_feedback(transport.clone(), feedback_sender.clone());
    let mut shutdown = SmokeShutdown::default();
    let shutdown_signal = tokio::signal::ctrl_c();
    tokio::pin!(shutdown_signal);

    // Keep submission ownership outside the fallible scheduling scope. An early
    // failure must reach the same bounded finalizer as a normal deadline.
    let scheduling_result: Result<()> = async {
    'scheduling: loop {
        if let Some(local)=&wallet {
            let referenced=controller.wallet_references();
            wallet_pins.retain(|key,_|referenced.iter().any(|c|WalletKey::from_candidate(c)==*key));
            for candidate in referenced {
                let key=WalletKey::from_candidate(candidate);
                if let std::collections::btree_map::Entry::Vacant(entry)=wallet_pins.entry(key) {
                    if let Some(lease)=local.acquire(candidate,std::time::Instant::now()){entry.insert(lease);}
                }
            }
        }
        if smoke_deadline_reached(stop_at) {
            break;
        }
        if smoke_limits
            .as_ref()
            .is_some_and(|limits| attempted >= limits.max_broadcasts)
        {
            break;
        }
        if smoke_limits.is_none() {
            while let Some(result) = broadcasts.try_join_next() {
                if result.is_err() {
                    tracing::warn!("material broadcast worker stopped unexpectedly");
                }
            }
        }
        let wake_at = controller
            .active_trigger()
            .map(|t|t.trigger_id);
        if let Some(id)=wake_at { if trigger_queue.is_revoked(id).await { controller.revoke(id); } }
        for id in trigger_queue.revocations().await { controller.revoke(id); }
        let wake_at = controller
            .next_wake_at()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(3_600));
        tokio::select! {
            signal = &mut shutdown_signal => { signal.context("Executor shutdown signal failed")?; break; }
            () = wait_stop(stop_at) => break,
            trigger = receive_material_ready(&mut ready_receiver, stop_at) => {
                let Some(ready_trigger) = trigger? else {
                    break;
                };
                let trigger=ready_trigger.trigger;
                if trigger_queue.is_revoked(trigger.trigger_id).await { continue; }
                let offered_trigger = trigger.clone();
                if let Some(local)=&wallet {
                    let Some(lease)=local.acquire(&trigger.candidate,std::time::Instant::now()) else {continue;};
                    wallet_pins.insert(lease.key,lease);
                }
                let blockhash = blockhash_receiver.borrow().clone();
                if !source_is_fresh(&health_receiver, config.source_freshness, &blockhash, config.blockhash_max_age) {
                    let mut payload = trigger_monitor_payload(&trigger, MonitorStage::TriggerExpired);
                    payload.normalized_error = Some("source-not-fresh-before-activation".to_owned());
                    let _ = monitor.try_emit(payload);
                    continue;
                }
                let outcome = controller.offer_ready(
                    trigger,
                    Instant::now(),
                    unix_ms()?,
                    blockhash.context_slot,
                );
                match outcome {
                    OfferOutcome::Started => {
                        emit_burst_lifecycle(
                            &monitor,
                            &offered_trigger,
                            MonitorStage::BurstStarted,
                            None,
                        );
                        tracing::info!("material burst started");
                    }
                    OfferOutcome::PendingStored => tracing::info!("material burst pending candidate stored"),
                    OfferOutcome::PendingReplaced => {
                        emit_burst_lifecycle(
                            &monitor,
                            &offered_trigger,
                            MonitorStage::BurstPendingReplaced,
                            None,
                        );
                        tracing::info!("material burst pending candidate replaced");
                    }
                    OfferOutcome::Duplicate => tracing::info!("duplicate material activation ignored"),
                    OfferOutcome::Expired => tracing::info!("expired material activation ignored"),
                    OfferOutcome::SameTargetContextRefreshed => {
                        tracing::info!(
                            burst_id = ?controller.active_id(),
                            source_slot = offered_trigger.candidate.snapshot.source_slot,
                            valid_until_slot = offered_trigger.valid_until_slot,
                            "same-target material execution context refreshed without restarting burst"
                        );
                    }
                    OfferOutcome::SameTargetIgnored => tracing::info!("same-target material activation recorded without restarting burst"),
                    OfferOutcome::WeakerPendingIgnored => tracing::info!("weaker material pending candidate ignored"),
                }
            }
            changed = health_receiver.changed() => {
                if changed.is_err() { anyhow::bail!("candidate health feed stopped"); }
                let blockhash = blockhash_receiver.borrow().clone();
                if !source_is_fresh(&health_receiver, config.source_freshness, &blockhash, config.blockhash_max_age) {
                    controller.discard_pending();
                    trigger_queue.clear().await;
                }
            }
            changed = context_receiver.changed() => {
                if changed.is_ok() {
                    let blockhash = blockhash_receiver.borrow().clone();
                    let active_target = controller
                        .active_trigger()
                        .map(|active| active.candidate.key.target_mint);
                    let newest = active_target.and_then(|target| {
                        context_receiver
                            .borrow_and_update()
                            .iter()
                            .filter(|candidate| candidate.key.target_mint == target)
                            .max_by_key(|candidate| {
                                (candidate.snapshot.source_slot, candidate.candidate_version)
                            })
                            .cloned()
                    });
                    if let Some(candidate) = newest {
                        let source_slot = candidate.snapshot.source_slot;
                        let valid_until_slot = candidate.valid_until_slot;
                        match controller.refresh_context(candidate, blockhash.context_slot) {
                            ContextRefreshOutcome::Refreshed => tracing::info!(
                                burst_id = ?controller.active_id(),
                                source_slot,
                                valid_until_slot,
                                "active material burst execution context atomically refreshed"
                            ),
                            ContextRefreshOutcome::Invalid => tracing::debug!(
                                source_slot,
                                valid_until_slot,
                                "invalid or expired material context refresh ignored"
                            ),
                            ContextRefreshOutcome::NoActiveBurst
                            | ContextRefreshOutcome::DifferentTarget
                            | ContextRefreshOutcome::NotNewer => {}
                        }
                    }
                }
            }
            feedback = feedback_receiver.recv() => {
                if let Some(feedback) = feedback {
                    if let Some(trigger_id) = feedback.trigger_id {
                        let applies_to_active_shape = controller.active_trigger().is_some_and(|active| {
                            active.trigger_id == trigger_id
                                && CandidateQuoteKey::from(&active.candidate) == feedback.quote_key
                        });
                        if applies_to_active_shape {
                            controller.mark_execution_context_failure_for_version(
                                trigger_id,
                                feedback.candidate_source_slot,
                                feedback.candidate_version,
                            );
                        } else {
                            tracing::debug!(
                                ?trigger_id,
                                "quote-incomplete feedback ignored for an inactive or replaced account shape"
                            );
                        }
                    }
                }
            }
            () = tokio::time::sleep_until(wake_at) => {}
        }

        loop {
            if smoke_deadline_reached(stop_at) {
                break 'scheduling;
            }
            let blockhash = blockhash_receiver.borrow().clone();
            let fresh = source_is_fresh(
                &health_receiver,
                config.source_freshness,
                &blockhash,
                config.blockhash_max_age,
            );
            if !fresh {
                controller.discard_pending();
            }
            match controller.poll(Instant::now(), unix_ms()?, blockhash.context_slot) {
                BurstAction::None => break,
                BurstAction::Ended { trigger, reason } => {
                    emit_burst_lifecycle(
                        &monitor,
                        &trigger,
                        MonitorStage::BurstEnded,
                        Some(reason),
                    );
                    tracing::info!(burst_id = ?trigger.trigger_id, ?reason, "material burst ended");
                    break;
                }
                BurstAction::Switched {
                    previous_trigger,
                    previous_reason,
                    next_trigger,
                } => {
                    emit_burst_lifecycle(
                        &monitor,
                        &previous_trigger,
                        MonitorStage::BurstPreempted,
                        Some(previous_reason),
                    );
                    emit_burst_lifecycle(&monitor, &next_trigger, MonitorStage::BurstStarted, None);
                    tracing::info!(
                        previous_burst_id = ?previous_trigger.trigger_id,
                        ?previous_reason,
                        next_burst_id = ?next_trigger.trigger_id,
                        "material burst switched"
                    );
                }
                BurstAction::ContextUnavailable {
                    trigger,
                    send_index,
                    elapsed_ms,
                } => {
                    let mut payload =
                        trigger_monitor_payload(&trigger, MonitorStage::BurstTickSkipped);
                    payload.burst_send_index = Some(send_index);
                    payload.elapsed_since_burst_start_ms = Some(elapsed_ms);
                    let _ = monitor.try_emit(payload);
                    tracing::info!(
                        burst_id = ?trigger.trigger_id,
                        send_index,
                        elapsed_ms,
                        "material burst tick skipped while waiting for a refreshed execution context"
                    );
                }
                BurstAction::Send {
                    trigger,
                    send_index,
                    elapsed_ms,
                } => {
                    if config.submission_mode==SubmissionMode::Send && wallet.as_ref().is_some_and(|local|!local.permits_blockhash(blockhash.last_valid_block_height)) {
                        let mut payload=trigger_monitor_payload(&trigger,MonitorStage::BurstTickSkipped);
                        payload.normalized_error=Some("wallet-protection-bound".to_owned());
                        let _=monitor.try_emit(payload);
                        break;
                    }
                    let wallet_send_lease=if let Some(local)=&wallet {
                        let Some(lease)=local.acquire(&trigger.candidate,std::time::Instant::now()) else {
                            let mut payload=trigger_monitor_payload(&trigger,MonitorStage::BurstTickSkipped);
                            payload.normalized_error=Some("wallet-account-not-ready".to_owned());
                            let _=monitor.try_emit(payload);
                            break;
                        };Some(lease)
                    }else{None};
                    if !fresh {
                        let mut payload =
                            trigger_monitor_payload(&trigger, MonitorStage::BurstTickSkipped);
                        payload.burst_send_index = Some(send_index);
                        payload.elapsed_since_burst_start_ms = Some(elapsed_ms);
                        payload.normalized_error = Some("source-not-fresh".to_owned());
                        let _ = monitor.try_emit(payload);
                        break;
                    }
                    if let Some(gate) = sender_cadence
                        .as_ref()
                        .filter(|gate| !gate.allows(Instant::now()))
                    {
                        controller.pace_next_send_at(gate.next_start());
                        let mut payload =
                            trigger_monitor_payload(&trigger, MonitorStage::BurstTickSkipped);
                        payload.burst_send_index = Some(send_index);
                        payload.elapsed_since_burst_start_ms = Some(elapsed_ms);
                        payload.error_class = Some(MonitorErrorClass::SenderCapacity);
                        payload.normalized_error = Some("sender-cadence".to_owned());
                        let _ = monitor.try_emit(payload);
                        break;
                    }
                    if blockhash.fetched_at.elapsed() > config.blockhash_max_age {
                        let mut payload =
                            trigger_monitor_payload(&trigger, MonitorStage::BurstTickSkipped);
                        payload.burst_send_index = Some(send_index);
                        payload.elapsed_since_burst_start_ms = Some(elapsed_ms);
                        payload.error_class = Some(MonitorErrorClass::RpcTransport);
                        payload.normalized_error = Some("stale-blockhash".to_owned());
                        let _ = monitor.try_emit(payload);
                        tracing::info!(
                            ?send_index,
                            elapsed_ms,
                            "material burst tick skipped because blockhash is stale"
                        );
                        break;
                    }
                    let attempt_id = AttemptId(next_attempt_id);
                    next_attempt_id = next_attempt_id.saturating_add(1);
                    let monitor_context = MonitorAttemptContext::begin(
                        &monitor, &trigger, attempt_id, send_index, elapsed_ms,
                    );
                    let candidate_quote_key = CandidateQuoteKey::from(&trigger.candidate);
                    let candidate_source_slot = trigger.candidate.snapshot.source_slot;
                    let candidate_version = trigger.candidate.candidate_version;
                    let trigger_id_value = trigger.trigger_id;
                    let trigger_id = format!("{trigger_id_value:?}");
                    log_material_trigger_ready(&trigger);
                    let prepared = match build_material_transaction(
                        &config,
                        *trigger,
                        &blockhash,
                        &lookup_table,
                        &signer,
                        &mut submission_nonces,
                    ) {
                        Ok(prepared) => prepared,
                        Err(error) => {
                            tracing::warn!(error = %error, "material burst transaction build failed");
                            let mut payload = monitor_context.payload(MonitorStage::BuildFailed);
                            payload.error_class = Some(MonitorErrorClass::Build);
                            payload.normalized_error = Some("build".to_owned());
                            let _ = monitor.try_emit(payload);
                            break;
                        }
                    };
                    monitor_context.emit_prepared(
                        &monitor,
                        MonitorStage::BuildSucceeded,
                        &prepared,
                    );
                    match config.submission_mode {
                        SubmissionMode::Simulate => {
                            let Ok(permit) = semaphore.clone().try_acquire_owned() else {
                                let mut payload =
                                    monitor_context.payload(MonitorStage::BurstTickSkipped);
                                payload.burst_send_index = Some(send_index);
                                payload.elapsed_since_burst_start_ms = Some(elapsed_ms);
                                payload.error_class = Some(MonitorErrorClass::SenderCapacity);
                                payload.normalized_error = Some("sender-capacity".to_owned());
                                let _ = monitor.try_emit(payload);
                                break;
                            };
                            controller.mark_submitted(trigger_id_value);
                            if config.one_shot {
                                let _ = monitored_simulation(
                                    &transport,
                                    &prepared,
                                    &monitor,
                                    &monitor_context,
                                )
                                .await;
                                drop(permit);
                                break 'scheduling;
                            }
                            let transport = transport.clone();
                            let monitor = monitor.clone();
                            let feedback_sender = feedback_sender.clone();
                            tokio::spawn(async move {
                                let _permit = permit;
                                if monitored_simulation(
                                    &transport,
                                    &prepared,
                                    &monitor,
                                    &monitor_context,
                                )
                                .await
                                {
                                    let _ = feedback_sender
                                        .send(QuoteIncompleteFeedback {
                                            quote_key: candidate_quote_key,
                                            trigger_id: Some(trigger_id_value),
                                            candidate_source_slot,
                                            candidate_version,
                                        })
                                        .await;
                                }
                            });
                        }
                        SubmissionMode::LocalBuild { .. } => {
                            controller.mark_submitted(trigger_id_value);
                            log_dry_run(&prepared);
                        }
                        SubmissionMode::Send => {
                            if smoke_deadline_reached(stop_at) {
                                break 'scheduling;
                            }
                            let Ok(permit) = semaphore.clone().try_acquire_owned() else {
                                let mut payload =
                                    monitor_context.payload(MonitorStage::BurstTickSkipped);
                                payload.burst_send_index = Some(send_index);
                                payload.elapsed_since_burst_start_ms = Some(elapsed_ms);
                                payload.error_class = Some(MonitorErrorClass::SenderCapacity);
                                payload.normalized_error = Some("sender-capacity".to_owned());
                                let _ = monitor.try_emit(payload);
                                tracing::info!(
                                    send_index,
                                    elapsed_ms,
                                    "material burst tick skipped because sender is at capacity"
                                );
                                break;
                            };
                            if !signature_guard.accept(blockhash.blockhash, &prepared.signature) {
                                tracing::error!(
                                    "duplicate material-event signature rejected before broadcast"
                                );
                                break;
                            }
                            let sequence = attempted.saturating_add(1);
                            let submitted = smoke_limits.as_ref().map(|_| SmokeAttempt {
                                sequence,
                                trigger_id: Some(trigger_id.clone()),
                                signature: prepared.signature,
                                last_valid_block_height: prepared.last_valid_block_height,
                                rpc_acknowledged: None,
                            });
                            let transport = transport.clone();
                            let outcome_sender = outcome_sender.clone();
                            let monitor = monitor.clone();
                            let request = async move {
                                let permit = permit;
                                let wallet_lease=wallet_send_lease;
                                if let Some(lease)=&wallet_lease {lease.record_submission(prepared.last_valid_block_height);}
                                let broadcast_started = Instant::now();
                                monitor_context.emit_prepared(
                                    &monitor,
                                    MonitorStage::BroadcastSubmitted,
                                    &prepared,
                                );
                                let rpc_acknowledged =
                                    match transport.broadcast_arbitrage(&prepared).await {
                                        Ok(_) => {
                                            let mut payload = monitor_context.prepared_payload(
                                                MonitorStage::BroadcastAcknowledged,
                                                &prepared,
                                            );
                                            payload.broadcast_ack_latency_ms =
                                                Some(sol_arb_executor_client::sender::elapsed_ms(
                                                    broadcast_started,
                                                ));
                                            let _ = monitor.try_emit(payload);
                                            true
                                        }
                                        Err(error) => {
                                            let mut payload = monitor_context.prepared_payload(
                                                MonitorStage::BroadcastUncertain,
                                                &prepared,
                                            );
                                            let (class, label) =
                                                classify_rpc_error(&error.to_string());
                                            payload.broadcast_ack_latency_ms =
                                                Some(sol_arb_executor_client::sender::elapsed_ms(
                                                    broadcast_started,
                                                ));
                                            payload.error_class = Some(class);
                                            payload.normalized_error = Some(label.to_owned());
                                            let _ = monitor.try_emit(payload);
                                            false
                                        }
                                    };
                                drop(permit);
                                let attempt = SmokeAttempt {
                                    sequence,
                                    trigger_id: Some(trigger_id),
                                    signature: prepared.signature,
                                    last_valid_block_height: prepared.last_valid_block_height,
                                    rpc_acknowledged: Some(rpc_acknowledged),
                                };
                                let _ = outcome_sender
                                    .send(MonitoredAttempt::from_prepared(
                                        candidate_quote_key,
                                        Some(trigger_id_value),
                                        candidate_source_slot,
                                        candidate_version,
                                        &prepared,
                                    ))
                                    .await;
                                attempt
                            };
                            // Start on this task; only the ACK/completion moves
                            // to a worker. No scheduling gap can consume spacing.
                            if let Some(completion) =
                                CadenceGate::start(sender_cadence.as_mut(), request).await
                            {
                                controller.mark_submitted(trigger_id_value);
                                attempted = sequence;
                                if let Some(submitted) = submitted {
                                    shutdown.submitted.push(submitted);
                                }
                                broadcasts.spawn(completion);
                            }
                            if let Some(gate) = sender_cadence.as_ref() {
                                controller.pace_next_send_at(gate.next_start());
                            }
                        }
                    }
                    break;
                }
            }
        }
    }
    Ok(())
    }.await;
    drop(wallet_shutdown);
    drop(wallet_tasks);
    shutdown.failure = scheduling_result.err();
    if let Some(trigger) = controller.active_trigger() {
        let mut payload = trigger_monitor_payload(trigger, MonitorStage::BurstEnded);
        payload.burst_end_reason = Some(MonitorBurstEndReason::Shutdown);
        let _ = monitor.try_emit(payload);
    }
    Ok(MaterialBurstLoopResult {
        broadcasts,
        attempted,
        outcome_sender,
        outcome_task,
        shutdown,
    })
}

fn unix_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before the Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp does not fit u64")
}

fn submission_cadence(config: &ExecutorConfig) -> Result<Option<CadenceGate>> {
    config
        .sender
        .as_ref()
        .filter(|_| config.submission_mode == SubmissionMode::Send)
        .map(|_| CadenceGate::new(config.interval))
        .transpose()
}

async fn run_continuous(
    config: ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    runtime: ExecutionRuntime,
) -> Result<()> {
    let (ready_receiver, _readiness_task) = start_candidate_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        runtime.candidate_receiver,
        None,
        None,
    )
    .await?;

    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut scheduler = AbsoluteScheduler::new(config.interval);
    let mut sender_cadence = submission_cadence(&config)?;
    let mut submission_nonces = SubmissionNonceSequence::new()?;
    let mut signature_guard = RecentSignatureGuard::default();
    let (outcome_sender, _) = spawn_outcome_feedback(transport.clone(), runtime.rejection_sender);
    loop {
        scheduler.tick().await;
        let Some(candidate) = ready_receiver.borrow().clone() else {
            continue;
        };
        let blockhash = runtime.blockhash_receiver.borrow().clone();
        if !live_source(&runtime.health_receiver, &config, &blockhash) {
            continue;
        }
        let (candidate_source_slot, candidate_valid_until_slot) = candidate_validity(&candidate);
        let candidate_version = candidate.candidate_version;
        let candidate_quote_key = CandidateQuoteKey::from(&candidate);
        let prepared = match build_and_sign(
            candidate,
            config.mode,
            execution_args(&config),
            envelope_config(&config, submission_nonces.next()?),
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
        let request = async move {
            let _permit = permit;
            let blockhash_context_slot = prepared.blockhash_context_slot;
            let last_valid_block_height = prepared.last_valid_block_height;
            match transport.broadcast_arbitrage(&prepared).await {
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
                    None,
                    candidate_source_slot,
                    candidate_version,
                    &prepared,
                ))
                .await;
        };
        if let Some(completion) = CadenceGate::start(sender_cadence.as_mut(), request).await {
            tokio::spawn(completion);
        }
        if let Some(gate) = sender_cadence.as_ref() {
            scheduler.pace_next_tick_at(gate.next_start());
        }
    }
}

#[derive(Clone)]
struct SmokeAttempt {
    sequence: usize,
    trigger_id: Option<String>,
    signature: Signature,
    last_valid_block_height: u64,
    // None means ACK was not observed before bounded shutdown, not rejection.
    rpc_acknowledged: Option<bool>,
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
    paid_tip_lamports: Option<u64>,
    gross_wsol_delta_lamports: Option<i64>,
    net_wsol_delta_after_all_fees_lamports: Option<i64>,
    sequence: usize,
    trigger_id: Option<String>,
    signature: String,
    rpc_acknowledged: bool,
    rpc_ack_received: bool,
    terminal_state: SmokeTerminalState,
    error_class: Option<String>,
    units_consumed: Option<u64>,
    fee_lamports: Option<u64>,
}

#[derive(Default)]
struct SmokeReport {
    delegated_to_monitor: bool,
    total_paid_tip_lamports: u64,
    total_gross_wsol_delta_lamports: i64,
    total_net_wsol_delta_after_all_fees_lamports: i64,
    missing_all_fee_metrics: usize,
    attempted: usize,
    rpc_acknowledged: usize,
    rpc_ack_errors: usize,
    rpc_ack_unknown: usize,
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
    total_paid_tip_lamports: Option<u64>,
    total_gross_wsol_delta_lamports: Option<i64>,
    total_net_wsol_delta_after_all_fees_lamports: Option<i64>,
    collection_source: &'static str,
    financial_totals_complete: bool,
    missing_all_fee_metrics: usize,
    version: u8,
    stop_reason: &'a str,
    attempted: usize,
    rpc_acknowledged: usize,
    rpc_ack_errors: usize,
    rpc_ack_unknown: usize,
    successful: usize,
    reverted: usize,
    expired: usize,
    unresolved: usize,
    average_cu: Option<u64>,
    average_fee_lamports: Option<u64>,
    monitor_rpc_errors: usize,
    attempts: &'a [SmokeAttemptReport],
}

#[allow(clippy::too_many_lines)]
async fn run_smoke(
    config: ExecutorConfig,
    limits: SmokeLimits,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    runtime: ExecutionRuntime,
    monitor_enabled: bool,
) -> Result<()> {
    let stop_at = Instant::now() + limits.duration;
    let (ready_receiver, readiness_task) = start_candidate_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        runtime.candidate_receiver,
        Some(limits.max_new_target_atas),
        Some(stop_at),
    )
    .await?;

    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut scheduler = AbsoluteScheduler::new(config.interval);
    let mut sender_cadence = submission_cadence(&config)?;
    let mut broadcasts = JoinSet::new();
    let mut attempted = 0_usize;
    let mut shutdown = SmokeShutdown::default();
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
        if !live_source(&runtime.health_receiver, &config, &blockhash) {
            continue;
        }
        let (candidate_source_slot, candidate_valid_until_slot) = candidate_validity(&candidate);
        let candidate_version = candidate.candidate_version;
        let candidate_quote_key = CandidateQuoteKey::from(&candidate);
        let prepared = match build_and_sign(
            candidate,
            config.mode,
            execution_args(&config),
            envelope_config(&config, submission_nonces.next()?),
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
        let sequence = attempted.saturating_add(1);
        if smoke_deadline_reached(Some(stop_at)) {
            break;
        }
        let submitted = SmokeAttempt {
            sequence,
            trigger_id: None,
            signature: prepared.signature,
            last_valid_block_height: prepared.last_valid_block_height,
            rpc_acknowledged: None,
        };
        let transport = transport.clone();
        let outcome_sender = outcome_sender.clone();
        let request = async move {
            let _permit = permit;
            let attempt = SmokeAttempt {
                sequence,
                trigger_id: None,
                signature: prepared.signature,
                last_valid_block_height: prepared.last_valid_block_height,
                rpc_acknowledged: Some(transport.broadcast_arbitrage(&prepared).await.is_ok()),
            };
            let _ = outcome_sender
                .send(MonitoredAttempt::from_prepared(
                    candidate_quote_key,
                    None,
                    candidate_source_slot,
                    candidate_version,
                    &prepared,
                ))
                .await;
            attempt
        };
        if let Some(completion) = CadenceGate::start(sender_cadence.as_mut(), request).await {
            attempted = sequence;
            shutdown.submitted.push(submitted);
            broadcasts.spawn(completion);
        }
        if let Some(gate) = sender_cadence.as_ref() {
            scheduler.pace_next_tick_at(gate.next_start());
        }
    }

    drop(readiness_task);
    finish_smoke(
        broadcasts,
        attempted,
        outcome_sender,
        outcome_task,
        &transport,
        &limits,
        monitor_enabled,
        shutdown,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn finish_smoke(
    broadcasts: JoinSet<SmokeAttempt>,
    attempted: usize,
    outcome_sender: mpsc::Sender<MonitoredAttempt>,
    outcome_task: JoinHandle<()>,
    transport: &RpcTransport,
    limits: &SmokeLimits,
    monitor_enabled: bool,
    shutdown: SmokeShutdown,
) -> Result<()> {
    drop(outcome_sender);
    outcome_task.abort();
    // A completed send must not wait behind a saturated, no-longer-needed feedback queue.
    let (mut report, attempts) =
        join_smoke_broadcasts(broadcasts, attempted, shutdown.submitted).await;
    persist_broadcast_manifest(&limits.report_file, &attempts).await?;
    if monitor_enabled {
        report.delegated_to_monitor = true;
        record_unresolved(attempts, &mut report, "delegated-to-monitor");
    } else {
        collect_smoke_terminal_outcomes(transport, attempts, &mut report).await;
    }
    report.attempts.sort_by_key(|attempt| attempt.sequence);
    let stop_reason = if shutdown.failure.is_some() {
        "execution-error"
    } else if attempted >= limits.max_broadcasts {
        "broadcast-limit"
    } else {
        "duration-limit"
    };
    persist_smoke_report(&limits.report_file, &report, stop_reason).await?;
    print_smoke_report(&report, stop_reason);
    shutdown.failure.map_or(Ok(()), Err)
}

async fn join_smoke_broadcasts(
    mut broadcasts: JoinSet<SmokeAttempt>,
    attempted: usize,
    mut attempts: Vec<SmokeAttempt>,
) -> (SmokeReport, Vec<SmokeAttempt>) {
    let mut report = SmokeReport {
        attempted,
        ..SmokeReport::default()
    };
    // This is only a shutdown grace period, never a resend/retry deadline.
    let deadline = Instant::now() + SMOKE_ACK_DRAIN_TIMEOUT;
    while let Ok(Some(result)) = tokio::time::timeout_at(deadline, broadcasts.join_next()).await {
        if let Ok(completed) = result {
            // Sequence numbers are contiguous and one-based; avoid O(N²) merges.
            if let Some(submitted) = completed
                .sequence
                .checked_sub(1)
                .and_then(|index| attempts.get_mut(index))
            {
                debug_assert_eq!(submitted.signature, completed.signature);
                *submitted = completed;
            }
        }
    }
    broadcasts.abort_all();
    for attempt in &attempts {
        match attempt.rpc_acknowledged {
            Some(true) => report.rpc_acknowledged += 1,
            Some(false) => report.rpc_ack_errors += 1,
            None => report.rpc_ack_unknown += 1,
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
    let budget =
        QueryBudget::new(8, 20, Duration::from_secs(5)).expect("constant query budget is valid");
    while !pending.is_empty() && Instant::now() < deadline {
        let current_block_height = if let Ok(height) = budget
            .call(Some(deadline), transport.current_block_height())
            .await
        {
            Some(height)
        } else {
            report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
            None
        };
        let mut next_pending = Vec::with_capacity(pending.len());
        let mut details = JoinSet::new();
        for chunk in pending.chunks(SIGNATURE_STATUS_BATCH_SIZE) {
            if Instant::now() >= deadline {
                next_pending.extend_from_slice(chunk);
                continue;
            }
            let signatures: Vec<_> = chunk.iter().map(|attempt| attempt.signature).collect();
            let Ok(outcomes) = budget
                .call(Some(deadline), transport.signature_outcomes(&signatures))
                .await
            else {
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
                    SignatureOutcome::Confirmed | SignatureOutcome::Failed(_) => {
                        while details.len() >= 8 {
                            if let Some(Ok((attempt, success, error, result))) =
                                details.join_next().await
                            {
                                record_landed_details(&attempt, success, error, result, report);
                            }
                        }
                        let success = matches!(outcome, SignatureOutcome::Confirmed);
                        let error = if let SignatureOutcome::Failed(error) = outcome {
                            Some(classify_transaction_failure(&error))
                        } else {
                            None
                        };
                        let (rpc, gate, attempt) =
                            (transport.clone(), budget.clone(), attempt.clone());
                        details.spawn(async move {
                            let result = gate
                                .call(Some(deadline), rpc.landed_transaction(&attempt.signature))
                                .await;
                            (attempt, success, error, result)
                        });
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
                            rpc_acknowledged: attempt.rpc_acknowledged.unwrap_or(false),
                            rpc_ack_received: attempt.rpc_acknowledged.is_some(),
                            terminal_state: SmokeTerminalState::Expired,
                            error_class: Some("blockhash-expired".to_owned()),
                            units_consumed: None,
                            fee_lamports: None,
                            paid_tip_lamports: None,
                            gross_wsol_delta_lamports: None,
                            net_wsol_delta_after_all_fees_lamports: None,
                        });
                    }
                    SignatureOutcome::Pending => next_pending.push(attempt.clone()),
                }
            }
        }
        while let Some(result) = details.join_next().await {
            if let Ok((attempt, success, error, result)) = result {
                record_landed_details(&attempt, success, error, result, report);
            }
        }
        pending = next_pending;
        if !pending.is_empty() {
            tokio::time::sleep_until(deadline.min(Instant::now() + SMOKE_STATUS_POLL_INTERVAL))
                .await;
        }
    }
    record_unresolved(pending, report, "terminal-state-timeout");
}

fn record_unresolved(pending: Vec<SmokeAttempt>, report: &mut SmokeReport, error: &str) {
    report.unresolved = report.unresolved.saturating_add(pending.len());
    report
        .attempts
        .extend(pending.into_iter().map(|attempt| SmokeAttemptReport {
            sequence: attempt.sequence,
            trigger_id: attempt.trigger_id,
            signature: attempt.signature.to_string(),
            rpc_acknowledged: attempt.rpc_acknowledged.unwrap_or(false),
            rpc_ack_received: attempt.rpc_acknowledged.is_some(),
            terminal_state: SmokeTerminalState::Unresolved,
            error_class: Some(error.to_owned()),
            units_consumed: None,
            fee_lamports: None,
            paid_tip_lamports: None,
            gross_wsol_delta_lamports: None,
            net_wsol_delta_after_all_fees_lamports: None,
        }));
}

fn record_landed_details(
    attempt: &SmokeAttempt,
    status_succeeded: bool,
    mut error_class: Option<String>,
    result: Result<Option<LandedTransaction>>,
    report: &mut SmokeReport,
) {
    let details = if let Ok(details) = result {
        details
    } else {
        report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
        None
    };
    let succeeded = status_succeeded && details.as_ref().is_none_or(|details| details.succeeded);
    let units_consumed = details.as_ref().and_then(|details| details.units_consumed);
    let fee_lamports = details.as_ref().and_then(|details| details.fee_lamports);
    let paid_tip_lamports = details
        .as_ref()
        .and_then(|details| details.paid_tip_lamports);
    let gross_wsol_delta_lamports = details
        .as_ref()
        .and_then(|details| details.gross_wsol_delta_lamports);
    let net_wsol_delta_after_all_fees_lamports = details
        .as_ref()
        .and_then(|details| details.net_wsol_delta_after_all_fees_lamports);
    if net_wsol_delta_after_all_fees_lamports.is_none() {
        report.missing_all_fee_metrics += 1;
    }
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
        rpc_acknowledged: attempt.rpc_acknowledged.unwrap_or(false),
        rpc_ack_received: attempt.rpc_acknowledged.is_some(),
        terminal_state: if succeeded {
            SmokeTerminalState::Success
        } else {
            SmokeTerminalState::Reverted
        },
        error_class,
        units_consumed,
        fee_lamports,
        paid_tip_lamports,
        gross_wsol_delta_lamports,
        net_wsol_delta_after_all_fees_lamports,
    });
}

fn record_landed_metrics(report: &mut SmokeReport, details: Option<LandedTransaction>) {
    let Some(details) = details else {
        return;
    };
    report.total_paid_tip_lamports = report
        .total_paid_tip_lamports
        .saturating_add(details.paid_tip_lamports.unwrap_or_default());
    report.total_gross_wsol_delta_lamports = report
        .total_gross_wsol_delta_lamports
        .saturating_add(details.gross_wsol_delta_lamports.unwrap_or_default());
    report.total_net_wsol_delta_after_all_fees_lamports = report
        .total_net_wsol_delta_after_all_fees_lamports
        .saturating_add(
            details
                .net_wsol_delta_after_all_fees_lamports
                .unwrap_or_default(),
        );
    if let Some(cu) = details.units_consumed {
        report.landed_with_cu = report.landed_with_cu.saturating_add(1);
        report.total_cu = report.total_cu.saturating_add(cu);
    }
    if let Some(fee) = details.fee_lamports {
        report.landed_with_fee = report.landed_with_fee.saturating_add(1);
        report.total_fee_lamports = report.total_fee_lamports.saturating_add(fee);
    }
}

async fn persist_broadcast_manifest(path: &Path, attempts: &[SmokeAttempt]) -> Result<()> {
    let path = path.with_extension("broadcasts.json");
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        tokio::fs::create_dir_all(parent)
            .await
            .context("failed to create manifest directory [path redacted]")?;
    }
    let rows: Vec<_> = attempts.iter().map(|attempt| serde_json::json!({
        "sequence":attempt.sequence,"trigger_id":attempt.trigger_id,"signature":attempt.signature.to_string(),
        "last_valid_block_height":attempt.last_valid_block_height,
        "rpc_acknowledged":attempt.rpc_acknowledged.unwrap_or(false),
        "rpc_ack_received":attempt.rpc_acknowledged.is_some()
    })).collect();
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({"version":1,"attempts":rows}))?;
    let temporary = path.with_extension("tmp");
    tokio::fs::write(&temporary, bytes)
        .await
        .context("failed to write broadcast manifest [path redacted]")?;
    #[cfg(unix)]
    tokio::fs::set_permissions(
        &temporary,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .await?;
    tokio::fs::rename(temporary, path)
        .await
        .context("failed to publish broadcast manifest [path redacted]")?;
    Ok(())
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
        version: 3,
        collection_source: if report.delegated_to_monitor {
            "monitor-pending"
        } else {
            "executor-standalone"
        },
        financial_totals_complete: report.unresolved == 0 && report.missing_all_fee_metrics == 0,
        total_paid_tip_lamports: (report.unresolved == 0 && report.missing_all_fee_metrics == 0)
            .then_some(report.total_paid_tip_lamports),
        total_gross_wsol_delta_lamports: (report.unresolved == 0
            && report.missing_all_fee_metrics == 0)
            .then_some(report.total_gross_wsol_delta_lamports),
        total_net_wsol_delta_after_all_fees_lamports: (report.unresolved == 0
            && report.missing_all_fee_metrics == 0)
            .then_some(report.total_net_wsol_delta_after_all_fees_lamports),
        missing_all_fee_metrics: report.missing_all_fee_metrics,
        stop_reason,
        attempted: report.attempted,
        rpc_acknowledged: report.rpc_acknowledged,
        rpc_ack_errors: report.rpc_ack_errors,
        rpc_ack_unknown: report.rpc_ack_unknown,
        successful: report.successful,
        reverted: report.reverted,
        expired: report.expired,
        unresolved: report.unresolved,
        average_cu: (report.landed_with_cu != 0)
            .then(|| average(report.total_cu, report.landed_with_cu)),
        average_fee_lamports: (report.landed_with_fee != 0)
            .then(|| average(report.total_fee_lamports, report.landed_with_fee)),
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
    let average_cu =
        (report.landed_with_cu != 0).then(|| average(report.total_cu, report.landed_with_cu));
    let average_fee_lamports = (report.landed_with_fee != 0)
        .then(|| average(report.total_fee_lamports, report.landed_with_fee));
    println!(
        "executor_smoke_result attempted={} rpc_acknowledged={} rpc_ack_errors={} rpc_ack_unknown={} success={} reverted={} expired={} unresolved={} average_cu={:?} average_fee_lamports={:?} monitor_rpc_errors={} stop_reason={}",
        report.attempted,
        report.rpc_acknowledged,
        report.rpc_ack_errors,
        report.rpc_ack_unknown,
        report.successful,
        report.reverted,
        report.expired,
        report.unresolved,
        average_cu,
        average_fee_lamports,
        report.monitor_rpc_errors,
        stop_reason
    );
    let complete = report.unresolved == 0 && report.missing_all_fee_metrics == 0;
    println!("executor_smoke_costs collection_source={} financial_totals_complete={} paid_tip_lamports={:?} gross_wsol_delta_lamports={:?} net_after_all_fees_lamports={:?} missing_all_fee_metrics={}",
        if report.delegated_to_monitor { "monitor-pending" } else { "executor-standalone" }, complete,
        complete.then_some(report.total_paid_tip_lamports),complete.then_some(report.total_gross_wsol_delta_lamports),
        complete.then_some(report.total_net_wsol_delta_after_all_fees_lamports),report.missing_all_fee_metrics);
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
        execution_args(config),
        envelope_config(config, SubmissionNonceSequence::new()?.next()?),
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

#[allow(clippy::too_many_arguments)]
async fn spawn_candidate_readiness(
    config: &ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    ready_sender: watch::Sender<Option<arb_contracts::CandidateUpdate>>,
    max_new_target_atas: Option<usize>,
    stop_at: Option<Instant>,
) -> Result<AbortOnDrop> {
    let task = if let Some(ata_config) = &config.ata_preparer {
        let backend = RpcAtaBackend::new(
            transport,
            signer.clone(),
            ata_config.confirmation_timeout,
            config.startup_rpc_max_attempts,
            config.startup_rpc_initial_backoff,
        )
        .with_deadline(stop_at);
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
        ))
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
        ))
    };
    Ok(AbortOnDrop(task))
}

async fn start_candidate_readiness(
    config: &ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    max_new_target_atas: Option<usize>,
    stop_at: Option<Instant>,
) -> Result<(
    watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
    AbortOnDrop,
)> {
    let (ready_sender, ready_receiver) = watch::channel(None);
    let task = spawn_candidate_readiness(
        config,
        transport,
        signer,
        candidate_receiver,
        ready_sender,
        max_new_target_atas,
        stop_at,
    )
    .await?;
    Ok((ready_receiver, task))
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

async fn monitored_simulation(
    transport: &RpcTransport,
    prepared: &PreparedTransaction,
    monitor: &MonitorClient,
    context: &MonitorAttemptContext,
) -> bool {
    match transport.simulate(prepared).await {
        Ok(outcome) if outcome.program_error.is_none() => {
            tracing::info!(
                units_consumed = ?outcome.units_consumed,
                "transaction simulation succeeded"
            );
            let mut payload = context.prepared_payload(MonitorStage::SimulationSucceeded, prepared);
            payload.compute_units_consumed = outcome.units_consumed;
            let _ = monitor.try_emit(payload);
            false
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
            outcome
                .program_error
                .as_deref()
                .is_some_and(is_best_direction_quote_incomplete)
        }
        Err(error) => {
            tracing::warn!(error = %error, "transaction simulation RPC failed");
            let mut payload = context.prepared_payload(MonitorStage::SimulationRpcFailed, prepared);
            let (class, label) = classify_rpc_error(&error.to_string());
            payload.error_class = Some(class);
            payload.normalized_error = Some(label.to_owned());
            let _ = monitor.try_emit(payload);
            false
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
    use arb_contracts::{
        Address, CandidateKey, CandidateUpdate, ExecutionProfileId, MarketExecutionContext,
        SnapshotRef, TriggerVenue,
    };
    use serde_json::Value;

    use super::*;

    fn trigger(observed_at_unix_ms: u64, valid_until_slot: u64) -> ExecutionTrigger {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        ExecutionTrigger {
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([4; 32]),
            execution_profile_id: ExecutionProfileId(1),
            trigger_venue: TriggerVenue::Pump,
            trigger_slot: 100,
            observed_at_unix_ms,
            trigger_signature: "public-signature".to_owned(),
            trigger_trade_quote_lamports: 1,
            trigger_price_move_bps: Some(1),
            observed_route: None,
            valid_until_slot,
            candidate: CandidateUpdate {
                candidate_id: key.id(),
                candidate_version: 1,
                execution_profile_id: ExecutionProfileId(1),
                key,
                snapshot: SnapshotRef {
                    source_slot: 100,
                    version: 1,
                    observed_at_unix_ms,
                },
                valid_until_slot,
                market: MarketExecutionContext {
                    target_token_program: Address::new([5; 32]),
                    pump_is_cashback_coin: false,
                    pump_global_config: Address::new([6; 32]),
                    pump_base_vault: Address::new([7; 32]),
                    pump_quote_vault: Address::new([8; 32]),
                    pump_protocol_fee_recipient: Address::new([9; 32]),
                    pump_buyback_fee_recipient: Address::new([10; 32]),
                    pump_coin_creator: Address::new([11; 32]),
                    meteora_bitmap_extension: None,
                    meteora_reserve_x: Address::new([12; 32]),
                    meteora_reserve_y: Address::new([13; 32]),
                    meteora_oracle: Address::new([14; 32]),
                    meteora_bin_arrays: vec![Address::new([15; 32])],
                },
            },
        }
    }

    #[test]
    fn submission_guard_rejects_unknown_stale_lagging_or_revoked_health() {
        use arb_contracts::{SourceFreshnessPolicy, SourceHealth, SourceHealthSample};
        let policy = SourceFreshnessPolicy::default();
        let blockhash = BlockhashSnapshot {
            blockhash: Hash::default(),
            context_slot: 100,
            last_valid_block_height: 200,
            fetched_at: Instant::now(),
        };
        let (sender, receiver) = watch::channel(None);
        let fresh = || source_is_fresh(&receiver, policy, &blockhash, Duration::from_secs(5));
        assert!(!fresh());
        let sample = SourceHealthSample {
            health: SourceHealth {
                ready: true,
                observed_slot: 100,
            },
            received_at: std::time::Instant::now(),
        };
        sender.send_replace(Some(sample));
        assert!(fresh());
        sender.send_replace(Some(SourceHealthSample {
            received_at: sample
                .received_at
                .checked_sub(Duration::from_secs(6))
                .unwrap(),
            ..sample
        }));
        assert!(!fresh());
        sender.send_replace(Some(SourceHealthSample {
            health: SourceHealth {
                ready: true,
                observed_slot: 67,
            },
            ..sample
        }));
        assert!(!fresh());
        sender.send_replace(Some(SourceHealthSample {
            health: SourceHealth {
                ready: false,
                observed_slot: 100,
            },
            ..sample
        }));
        assert!(!fresh());
        sender.send_replace(Some(sample));
        let stale_blockhash = BlockhashSnapshot {
            fetched_at: Instant::now() - Duration::from_secs(6),
            ..blockhash.clone()
        };
        assert!(!source_is_fresh(
            &receiver,
            policy,
            &stale_blockhash,
            Duration::from_secs(5)
        ));
        assert!(fresh());
    }

    #[tokio::test]
    async fn material_readiness_drops_unhealthy_trigger_and_accepts_a_new_live_one() {
        use arb_contracts::{SourceFreshnessPolicy, SourceHealth, SourceHealthSample};
        let policy = SourceFreshnessPolicy::default();
        let (_blockhash_sender, blockhash_receiver) = watch::channel(BlockhashSnapshot {
            blockhash: Hash::default(),
            context_slot: 100,
            last_valid_block_height: 200,
            fetched_at: Instant::now(),
        });
        let (health_sender, health_receiver) = watch::channel(None);
        let queue = TriggerQueue::new(2);
        // No signer, account file, or network request is needed to test this boundary.
        let rpc =
            RpcTransport::new("http://127.0.0.1:9".to_owned(), Duration::from_secs(1)).unwrap();
        let (mut ready, _task) = spawn_material_readiness_worker(
            MaterialAccountReadiness::CheckOnly { skip: true },
            rpc,
            solana_pubkey::Pubkey::new_from_array([1; 32]),
            blockhash_receiver,
            health_receiver,
            policy,
            Duration::from_secs(5),
            queue.clone(),
            Duration::from_secs(10),
            MonitorClient::disabled(),
            None,
        );
        queue.push(trigger(unix_ms().unwrap(), 132)).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(100), ready.recv())
                .await
                .is_err()
        );
        health_sender.send_replace(Some(SourceHealthSample {
            health: SourceHealth {
                ready: true,
                observed_slot: 100,
            },
            received_at: std::time::Instant::now(),
        }));
        let mut new_trigger = trigger(unix_ms().unwrap(), 132);
        new_trigger.trigger_id = TriggerId([5; 32]);
        queue.push(new_trigger.clone()).await;
        let accepted = tokio::time::timeout(Duration::from_secs(1), ready.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(accepted.trigger_id, new_trigger.trigger_id);
    }

    #[test]
    fn expiry_labels_distinguish_phase_and_cause() {
        let trigger = trigger(1_000, 132);
        assert_eq!(
            material_trigger_expiry_label(
                &trigger,
                110,
                3_001,
                Duration::from_secs(2),
                ReadinessExpiryPhase::After,
            ),
            Some("trigger-age-expired-after-readiness")
        );
        assert_eq!(
            material_trigger_expiry_label(
                &trigger,
                133,
                1_500,
                Duration::from_secs(2),
                ReadinessExpiryPhase::Before,
            ),
            Some("trigger-slot-expired-before-readiness")
        );
    }

    #[test]
    fn readiness_errors_are_reduced_to_sanitized_categories() {
        assert_eq!(
            classify_readiness_error(&anyhow::anyhow!(
                "smoke-run target ATA creation limit reached"
            )),
            (
                MonitorErrorClass::AccountReadiness,
                "account-readiness-creation-limit"
            )
        );
        assert_eq!(
            classify_readiness_error(&anyhow::anyhow!("HTTP 429 endpoint-secret")),
            (MonitorErrorClass::RpcRateLimited, "rpc-rate-limited")
        );
    }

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
                paid_tip_lamports: Some(0),
                gross_wsol_delta_lamports: None,
                net_wsol_delta_after_all_fees_lamports: None,
                sequence: 1,
                trigger_id: None,
                signature: Signature::default().to_string(),
                rpc_acknowledged: true,
                rpc_ack_received: true,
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
        assert_eq!(persisted["version"], 3);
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

    #[tokio::test]
    async fn monitor_delegation_writes_manifest_without_querying_rpc() {
        check_smoke_finalization(false).await;
    }

    #[tokio::test]
    async fn early_worker_failure_still_writes_reports_and_returns_error() {
        check_smoke_finalization(true).await;
    }

    async fn check_smoke_finalization(failed: bool) {
        let directory = std::env::temp_dir().join(format!(
            "arb-smoke-delegation-{failed}-{}-{}",
            std::process::id(),
            unix_ms().unwrap()
        ));
        let limits = SmokeLimits {
            duration: Duration::from_secs(1),
            max_broadcasts: 2,
            max_new_target_atas: 0,
            report_file: directory.join("smoke.json"),
        };
        let mut tasks = JoinSet::new();
        let submitted = SmokeAttempt {
            sequence: 1,
            trigger_id: None,
            signature: Signature::from([9; 64]),
            last_valid_block_height: 100,
            rpc_acknowledged: None,
        };
        let mut completed = submitted.clone();
        completed.rpc_acknowledged = Some(true);
        tasks.spawn(async move { completed });
        let (sender, _receiver) = mpsc::channel(1);
        let task = tokio::spawn(std::future::pending());
        let rpc =
            RpcTransport::new("http://127.0.0.1:9".to_owned(), Duration::from_secs(10)).unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            finish_smoke(
                tasks,
                1,
                sender,
                task,
                &rpc,
                &limits,
                true,
                SmokeShutdown {
                    submitted: vec![submitted],
                    failure: failed
                        .then(|| anyhow::anyhow!("material account-readiness worker stopped")),
                },
            ),
        )
        .await
        .unwrap();
        assert_eq!(result.is_err(), failed);
        let report: serde_json::Value =
            serde_json::from_slice(&tokio::fs::read(&limits.report_file).await.unwrap()).unwrap();
        assert_eq!(report["collection_source"], "monitor-pending");
        assert_eq!(report["financial_totals_complete"], false);
        assert_eq!(
            report["stop_reason"],
            if failed {
                "execution-error"
            } else {
                "duration-limit"
            }
        );
        assert_eq!(report["rpc_ack_unknown"], 0);
        assert!(report["total_paid_tip_lamports"].is_null());
        let manifest: serde_json::Value = serde_json::from_slice(
            &tokio::fs::read(limits.report_file.with_extension("broadcasts.json"))
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["attempts"].as_array().unwrap().len(), 1);
        assert_eq!(manifest["attempts"][0]["rpc_ack_received"], true);
        assert!(manifest["attempts"][0].get("rpc_url").is_none());
        tokio::fs::remove_file(limits.report_file.with_extension("broadcasts.json"))
            .await
            .unwrap();
        tokio::fs::remove_file(limits.report_file).await.unwrap();
        tokio::fs::remove_dir(directory).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn readiness_close_at_deadline_is_normal_but_early_close_is_fatal() {
        let (sender, mut receiver) = mpsc::channel(1);
        let deadline = Instant::now() + Duration::from_secs(1);
        drop(sender);
        assert!(receive_material_ready(&mut receiver, Some(deadline))
            .await
            .is_err());
        assert!(receive_material_ready(&mut receiver, None).await.is_err());
        tokio::time::advance(Duration::from_secs(1)).await;
        // Both branches are ready now; normal deadline must win deterministically.
        assert!(receive_material_ready(&mut receiver, Some(deadline))
            .await
            .unwrap()
            .is_none());
        assert!(smoke_deadline_reached(Some(deadline)));
    }

    #[tokio::test(start_paused = true)]
    async fn buffered_trigger_cannot_start_work_at_deadline() {
        let (sender, mut receiver) = mpsc::channel(1);
        let trigger = trigger(unix_ms().unwrap(), 100);
        sender
            .send(ReceivedTrigger {
                trigger,
                received: std::time::Instant::now(),
                wallet_lease: None,
            })
            .await
            .unwrap();
        let deadline = Instant::now();
        assert!(receive_material_ready(&mut receiver, Some(deadline))
            .await
            .unwrap()
            .is_none());
        assert_eq!(receiver.len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_bounds_ack_drain_and_retains_all_submitted_identities() {
        let submitted: Vec<_> = (1..=4)
            .map(|sequence| SmokeAttempt {
                sequence,
                trigger_id: None,
                signature: Signature::from([u8::try_from(sequence).unwrap(); 64]),
                last_valid_block_height: 100,
                rpc_acknowledged: None,
            })
            .collect();
        let mut tasks = JoinSet::new();
        let mut acknowledged = submitted[1].clone();
        acknowledged.rpc_acknowledged = Some(true);
        tasks.spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            acknowledged
        });
        let mut rejected = submitted[0].clone();
        rejected.rpc_acknowledged = Some(false);
        tasks.spawn(async move { rejected });
        tasks.spawn(std::future::pending::<SmokeAttempt>());
        tasks.spawn(async { panic!("synthetic ACK worker panic") });
        let start = Instant::now();
        let (report, attempts) = join_smoke_broadcasts(tasks, 4, submitted.clone()).await;
        assert_eq!(start.elapsed(), SMOKE_ACK_DRAIN_TIMEOUT);
        assert_eq!(report.rpc_acknowledged, 1);
        assert_eq!(report.rpc_ack_errors, 1);
        assert_eq!(report.rpc_ack_unknown, 2);
        assert_eq!(attempts.len(), 4);
        for (actual, original) in attempts.iter().zip(&submitted) {
            assert_eq!(actual.sequence, original.sequence);
            assert_eq!(actual.signature, original.signature);
        }
        assert!(attempts[2].rpc_acknowledged.is_none());
        assert!(attempts[3].rpc_acknowledged.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn readiness_guard_aborts_background_work_on_scope_exit() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let spent = Arc::new(AtomicBool::new(false));
        let copy = spent.clone();
        let guard = AbortOnDrop(tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            copy.store(true, Ordering::SeqCst);
        }));
        drop(guard);
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(!spent.load(Ordering::SeqCst));
        let start = Instant::now();
        tokio::select! {biased; ()=wait_stop(Some(start))=>{}, ()=async { spent.store(true,Ordering::SeqCst); }=>panic!("expired readiness must not start"), }
        assert!(!spent.load(Ordering::SeqCst));
    }
}

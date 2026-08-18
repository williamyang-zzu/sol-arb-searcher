//! Latency-sensitive transaction-submission process entry point.

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use arb_executor_program_client::instruction::ExecutionArgs;
use sol_arb_executor_client::{
    account_preparer::{self, AccountPreparer, RpcAtaBackend, MAX_MANAGED_TARGET_ATAS},
    broadcaster::{LandedTransaction, RpcTransport, SignatureOutcome},
    config::{ExecutorConfig, SmokeLimits, SubmissionMode},
    intake::CandidateIntake,
    readiness,
    scheduler::AbsoluteScheduler,
    signer::SigningKey,
    startup_retry,
    transaction_builder::{
        build_and_sign, BlockhashSnapshot, EnvelopeConfig, PreparedTransaction,
        TransactionBuildError,
    },
};
use solana_message::AddressLookupTableAccount;
use solana_signature::Signature;
use tokio::{
    sync::{watch, Semaphore},
    task::JoinSet,
    time::Instant,
};

const SMOKE_TERMINAL_TIMEOUT: Duration = Duration::from_secs(90);
const SMOKE_STATUS_POLL_INTERVAL: Duration = Duration::from_millis(500);
const SIGNATURE_STATUS_BATCH_SIZE: usize = 256;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    initialize_tracing();
    run().await
}

async fn run() -> Result<()> {
    let config = ExecutorConfig::from_env()?;
    let signer = Arc::new(SigningKey::from_file(&config.wallet_path)?);
    let transport = RpcTransport::new(config.rpc_url.clone(), config.rpc_timeout)?;
    let (lookup_table, blockhash_receiver) = initialize_runtime(&config, &transport).await?;

    let (candidate_sender, candidate_receiver) = watch::channel(None);
    let intake = CandidateIntake::new(config.candidate_feed_url.clone(), config.profile_id);
    tokio::spawn(intake.run(candidate_sender));
    if config.one_shot {
        return run_one_shot(
            &config,
            transport,
            signer,
            &lookup_table,
            candidate_receiver,
        )
        .await;
    }
    if let Some(limits) = config.smoke_limits {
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
        return run_smoke(
            config,
            limits,
            transport,
            signer,
            lookup_table,
            blockhash_receiver,
            candidate_receiver,
        )
        .await;
    }
    run_continuous(
        config,
        transport,
        signer,
        lookup_table,
        blockhash_receiver,
        candidate_receiver,
    )
    .await
}

fn initialize_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .compact()
        .init();
}

async fn run_continuous(
    config: ExecutorConfig,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
) -> Result<()> {
    let (ready_sender, ready_receiver) = watch::channel(None);
    spawn_candidate_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        candidate_receiver,
        ready_sender,
        None,
    )
    .await?;

    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut scheduler = AbsoluteScheduler::new(config.interval);
    loop {
        scheduler.tick().await;
        let Some(candidate) = ready_receiver.borrow().clone() else {
            continue;
        };
        let blockhash = blockhash_receiver.borrow().clone();
        if blockhash.fetched_at.elapsed() > config.blockhash_max_age {
            continue;
        }
        let candidate_source_slot = candidate.snapshot.source_slot;
        let candidate_valid_until_slot = candidate.valid_until_slot;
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
            },
            &lookup_table,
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
        let transport = transport.clone();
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
        });
    }
}

#[derive(Clone)]
struct SmokeAttempt {
    signature: Signature,
    last_valid_block_height: u64,
}

struct SmokeBroadcastResult {
    attempt: SmokeAttempt,
    rpc_acknowledged: bool,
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
}

async fn run_smoke(
    config: ExecutorConfig,
    limits: SmokeLimits,
    transport: RpcTransport,
    signer: Arc<SigningKey>,
    lookup_table: Arc<AddressLookupTableAccount>,
    blockhash_receiver: watch::Receiver<BlockhashSnapshot>,
    candidate_receiver: watch::Receiver<Option<arb_contracts::CandidateUpdate>>,
) -> Result<()> {
    let (ready_sender, ready_receiver) = watch::channel(None);
    spawn_candidate_readiness(
        &config,
        transport.clone(),
        signer.clone(),
        candidate_receiver,
        ready_sender,
        Some(limits.max_new_target_atas),
    )
    .await?;

    let semaphore = Arc::new(Semaphore::new(config.max_in_flight));
    let mut scheduler = AbsoluteScheduler::new(config.interval);
    let mut broadcasts = JoinSet::new();
    let stop_at = Instant::now() + limits.duration;
    let mut attempted = 0_usize;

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
        let blockhash = blockhash_receiver.borrow().clone();
        if blockhash.fetched_at.elapsed() > config.blockhash_max_age {
            continue;
        }
        let candidate_source_slot = candidate.snapshot.source_slot;
        let candidate_valid_until_slot = candidate.valid_until_slot;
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
            },
            &lookup_table,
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
        attempted = attempted.saturating_add(1);
        let transport = transport.clone();
        broadcasts.spawn(async move {
            let _permit = permit;
            let attempt = SmokeAttempt {
                signature: prepared.signature,
                last_valid_block_height: prepared.last_valid_block_height,
            };
            let rpc_acknowledged = transport.broadcast(&prepared).await.is_ok();
            SmokeBroadcastResult {
                attempt,
                rpc_acknowledged,
            }
        });
    }

    let (mut report, attempts) = join_smoke_broadcasts(broadcasts, attempted).await;
    collect_smoke_terminal_outcomes(&transport, attempts, &mut report).await;
    print_smoke_report(&report, attempted >= limits.max_broadcasts);
    Ok(())
}

async fn join_smoke_broadcasts(
    mut broadcasts: JoinSet<SmokeBroadcastResult>,
    attempted: usize,
) -> (SmokeReport, Vec<SmokeAttempt>) {
    let mut report = SmokeReport {
        attempted,
        ..SmokeReport::default()
    };
    let mut attempts = Vec::with_capacity(attempted);
    while let Some(result) = broadcasts.join_next().await {
        if let Ok(result) = result {
            if result.rpc_acknowledged {
                report.rpc_acknowledged = report.rpc_acknowledged.saturating_add(1);
            } else {
                report.rpc_ack_errors = report.rpc_ack_errors.saturating_add(1);
            }
            attempts.push(result.attempt);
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
                        record_landed(transport, attempt, true, report).await;
                    }
                    SignatureOutcome::Failed(_) => {
                        record_landed(transport, attempt, false, report).await;
                    }
                    SignatureOutcome::Pending
                        if current_block_height
                            .is_some_and(|height| height > attempt.last_valid_block_height) =>
                    {
                        report.expired = report.expired.saturating_add(1);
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
}

async fn record_landed(
    transport: &RpcTransport,
    attempt: &SmokeAttempt,
    status_succeeded: bool,
    report: &mut SmokeReport,
) {
    let details = if let Ok(details) = transport.landed_transaction(&attempt.signature).await {
        details
    } else {
        report.monitor_rpc_errors = report.monitor_rpc_errors.saturating_add(1);
        None
    };
    let succeeded = details
        .as_ref()
        .map_or(status_succeeded, |details| details.succeeded);
    if succeeded {
        report.successful = report.successful.saturating_add(1);
    } else {
        report.reverted = report.reverted.saturating_add(1);
    }
    record_landed_metrics(report, details);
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

fn print_smoke_report(report: &SmokeReport, broadcast_limit_reached: bool) {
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
        if broadcast_limit_reached {
            "broadcast-limit"
        } else {
            "duration-limit"
        }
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

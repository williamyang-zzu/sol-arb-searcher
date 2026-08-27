//! Market-data process entry point.

use std::{
    collections::BTreeSet,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use arb_candidate_feed::{
    pb::candidate_feed_server::CandidateFeedServer, server::CandidateFeedService,
};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump};
use sol_arb_searcher::{
    candidate::{RankedCandidateSet, RankingPolicy},
    checkpoint::{CheckpointData, CheckpointHandle, CheckpointLoad, CheckpointStore},
    config::{IngestionTransport, SearcherConfig},
    ingestion::{
        ChainEvent, RealtimeSource, ResumeRequest, StartupMode, SubscriptionPlan, WssRealtimeSource,
    },
    pool_registry::{PoolRegistry, RegistryHealth},
    publisher::CandidatePublisher,
    recovery::RecoveryBuffer,
    rpc::{ReconciliationSnapshot, RpcReconciler, SupportReconciliationSnapshot},
    yellowstone::YellowstoneSource,
};
use tokio::sync::{mpsc, watch};
use tokio::time::MissedTickBehavior;
use tonic::transport::Server;

// A complete universe pass is a low-frequency reconciliation/diagnostics
// safety net. Ordinary ranking changes are driven only by dirty target mints.
const DIAGNOSTICS_INTERVAL: Duration = Duration::from_secs(60);
const MAX_DIRTY_TARGETS: usize = 1_024;
const MAX_PUBLISHED_CANDIDATES: usize = arb_contracts::MAX_CANDIDATES_PER_UPDATE;
const SUPPORT_FILTER_SETTLE_SLOTS: u64 = 2;

#[derive(Default)]
struct IngestionDiagnostics {
    pump_pools: u64,
    pump_globals: u64,
    pump_unrecognized: u64,
    meteora_pairs: u64,
    meteora_bin_arrays: u64,
    meteora_bitmaps: u64,
    meteora_unrecognized: u64,
    token_programs: u64,
    token_owner_lookup_failed: u64,
    token_owner_missing: u64,
    gaps: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DirtyImpact {
    None,
    All,
    Target(Address),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AccountImpact {
    candidates: DirtyImpact,
    support_set_may_change: bool,
    checkpoint_eligible: bool,
}

impl AccountImpact {
    const NONE: Self = Self {
        candidates: DirtyImpact::None,
        support_set_may_change: false,
        checkpoint_eligible: false,
    };
}

#[derive(Default)]
struct DirtyCandidates {
    all: bool,
    targets: BTreeSet<Address>,
}

impl DirtyCandidates {
    fn merge(&mut self, impact: DirtyImpact) {
        match impact {
            DirtyImpact::All => {
                self.all = true;
                self.targets.clear();
            }
            DirtyImpact::Target(target) if !self.all => {
                self.targets.insert(target);
                if self.targets.len() > MAX_DIRTY_TARGETS {
                    self.all = true;
                    self.targets.clear();
                }
            }
            DirtyImpact::None | DirtyImpact::Target(_) => {}
        }
    }

    fn is_dirty(&self) -> bool {
        self.all || !self.targets.is_empty()
    }

    fn take_targets(&mut self) -> BTreeSet<Address> {
        std::mem::take(&mut self.targets)
    }

    fn clear(&mut self) {
        self.all = false;
        self.targets.clear();
    }
}

#[tokio::main]
#[allow(clippy::too_many_lines)] // Fail-closed process wiring remains visible in one path.
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .compact()
        .init();
    let config = SearcherConfig::from_env()?;
    let checkpoint_store = CheckpointStore::new(config.checkpoint_path.clone());
    let loaded_checkpoint = match checkpoint_store.load().await {
        CheckpointLoad::Absent => None,
        CheckpointLoad::Ready(checkpoint) => {
            tracing::info!(checkpoint_slot = checkpoint.slot, "checkpoint validated");
            Some(checkpoint)
        }
        CheckpointLoad::Rejected(reason) => {
            tracing::warn!(reason = ?reason, "checkpoint rejected; full reconciliation required");
            None
        }
    };
    let resume_request = if config.ingestion_transport == IngestionTransport::Yellowstone {
        loaded_checkpoint.as_ref().map(|checkpoint| ResumeRequest {
            checkpoint_slot: checkpoint.slot,
            overlap_slots: config.replay_overlap_slots,
            max_replay_slots: config.max_replay_slots,
        })
    } else {
        None
    };
    let checkpoint = CheckpointHandle::spawn(
        checkpoint_store,
        config.checkpoint_interval,
        config.event_channel_capacity,
        loaded_checkpoint.clone(),
    );
    let epoch = unix_ms()?.max(1);
    let (mut publisher, receiver) = CandidatePublisher::new(epoch);
    let feed_service = CandidateFeedService::new(receiver, config.profile_id);
    let feed_address = config.feed_bind;
    tokio::spawn(async move {
        if let Err(error) = Server::builder()
            .add_service(CandidateFeedServer::new(feed_service))
            .serve(feed_address)
            .await
        {
            tracing::error!(error = %error, "candidate feed stopped");
        }
    });
    let reconciler = RpcReconciler::new(
        config.rpc_url.clone(),
        config.snapshot_rpc_url.clone(),
        config.rpc_timeout,
        config.snapshot_rpc_timeout,
    )?;
    let (sender, mut receiver) = mpsc::channel(config.event_channel_capacity);
    let (swap_sender, mut swap_receiver) = mpsc::channel(config.swap_event_channel_capacity);
    let source: Arc<dyn RealtimeSource> = match config.ingestion_transport {
        IngestionTransport::Yellowstone => Arc::new(YellowstoneSource::new(
            config
                .grpc_url
                .as_deref()
                .context("Yellowstone ingestion endpoint is missing")?,
            config
                .grpc_x_token
                .as_ref()
                .map(|token| token.expose().to_owned()),
            config.grpc_connect_timeout,
        )?),
        IngestionTransport::Wss => Arc::new(WssRealtimeSource::new(
            config
                .wss_url
                .clone()
                .context("WSS ingestion endpoint is missing")?,
        )),
    };
    tracing::info!(
        transport = source.transport_name(),
        "chain ingestion selected"
    );
    let (slot_sender, mut slot_receiver) = watch::channel(0_u64);
    // Yellowstone keeps one stable discriminator-filtered wire subscription.
    // A compatible checkpoint narrows replay locally from its first event;
    // snapshot startup remains broad until reconciliation. Plan changes never
    // replace provider filters.
    let initial_subscription_plan = loaded_checkpoint.as_ref().map_or_else(
        || SubscriptionPlan::bootstrap(0),
        |checkpoint| SubscriptionPlan::targeted(0, checkpoint.support_accounts.clone()),
    );
    let (subscription_sender, subscription_receiver) = watch::channel(initial_subscription_plan);
    let ingestion_sender = sender.clone();
    let (source_ready_sender, mut source_ready_receiver) = watch::channel(false);
    let (startup_mode_sender, startup_mode_receiver) = watch::channel(StartupMode::Pending);
    tokio::spawn(async move {
        if let Err(error) = source
            .run(
                ingestion_sender,
                swap_sender,
                slot_sender,
                source_ready_sender,
                subscription_receiver,
                startup_mode_sender,
                resume_request,
            )
            .await
        {
            tracing::error!(error = %error, "chain ingestion stopped");
        }
    });
    wait_for_source_ready(&mut source_ready_receiver).await?;
    let startup_mode = *startup_mode_receiver.borrow();

    let metrics_started_at = Instant::now();
    let mut registry = PoolRegistry::new_with_metrics(
        config.coverage_policy(),
        config.min_pump_swap_quote_lamports,
        metrics_started_at,
    );
    let mut ranked = RankedCandidateSet::new(
        config.profile_id,
        config.candidate_ttl_slots,
        config.max_total_fee_bps,
        config.excluded_target_mints.clone(),
        RankingPolicy {
            min_pump_swaps_1m: config.min_pump_swaps_1m,
            min_pump_amplitude_1m_bps: config.min_pump_amplitude_1m_bps,
            volatility_bucket_bps: config.volatility_bucket_bps,
        },
    );
    let (recovery_sender, mut recovery_receiver) = mpsc::channel(1);
    let (support_refresh_sender, mut support_refresh_receiver) = mpsc::channel(1);
    let mut recovery_generation = 0_u64;
    let mut replay_active = matches!(startup_mode, StartupMode::Replay { .. });
    let mut accept_swap_metrics = !replay_active;
    let mut replay_checkpoint_support = loaded_checkpoint
        .as_ref()
        .map(|checkpoint| checkpoint.support_accounts.clone());
    let mut recovery_active = !replay_active;
    let mut support_refresh_active = false;
    let mut recovery_needed = false;
    let mut recovery_buffer = RecoveryBuffer::new(config.event_channel_capacity);
    if replay_active {
        let checkpoint = loaded_checkpoint
            .as_ref()
            .context("replay mode requires a validated checkpoint")?;
        apply_public_state(
            &mut registry,
            &checkpoint.accounts,
            &checkpoint.mint_owners,
            checkpoint.slot,
            unix_ms()?,
        );
        registry.set_health(RegistryHealth::Recovering);
        tracing::info!(
            checkpoint_slot = checkpoint.slot,
            "checkpoint restored; bounded replay recovery started"
        );
    } else {
        registry.set_health(RegistryHealth::Recovering);
        spawn_recovery(
            reconciler.clone(),
            recovery_sender.clone(),
            recovery_generation,
        );
    }
    let mut ingestion_diagnostics = IngestionDiagnostics::default();
    let mut diagnostics_tick = tokio::time::interval(DIAGNOSTICS_INTERVAL);
    diagnostics_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut evaluation_tick = tokio::time::interval(config.evaluation_interval);
    evaluation_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut expiration_tick = tokio::time::interval(Duration::from_secs(1));
    expiration_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut metrics_were_warm = false;
    let mut dirty_candidates = DirtyCandidates::default();
    loop {
        let mut emit_diagnostics = false;
        let mut evaluation_due = false;
        let mut publication_refresh_due = false;
        tokio::select! {
            swap = swap_receiver.recv() => {
                let Some(swap) = swap else {
                    break;
                };
                if accept_swap_metrics {
                    registry.observe_slot(swap.slot());
                    if let Some(target) = registry.observe_swap(swap, Instant::now()) {
                        dirty_candidates.merge(DirtyImpact::Target(target));
                    }
                }
            }
            _ = expiration_tick.tick() => {
                let now = Instant::now();
                for target in registry.expire_rolling_metrics(now) {
                    dirty_candidates.merge(DirtyImpact::Target(target));
                }
                let metrics_are_warm = registry.rolling_metrics_are_warm(now);
                if metrics_are_warm != metrics_were_warm {
                    metrics_were_warm = metrics_are_warm;
                    dirty_candidates.merge(DirtyImpact::All);
                }
                if metrics_are_warm && ranked.refresh_source_slot(registry.latest_slot()) {
                    publication_refresh_due = true;
                }
            }
            _ = evaluation_tick.tick() => {
                evaluation_due = true;
            }
            _ = diagnostics_tick.tick() => {
                emit_diagnostics = true;
                dirty_candidates.merge(DirtyImpact::All);
            }
            changed = slot_receiver.changed() => {
                if changed.is_err() {
                    break;
                }
                registry.observe_slot(*slot_receiver.borrow_and_update());
            }
            changed = source_ready_receiver.changed() => {
                if changed.is_err() {
                    break;
                }
                let source_ready = *source_ready_receiver.borrow_and_update();
                if !source_ready {
                    accept_swap_metrics = false;
                    registry.reset_rolling_metrics(Instant::now());
                    metrics_were_warm = false;
                    publisher.clear();
                } else if !replay_active {
                    registry.reset_rolling_metrics(Instant::now());
                    metrics_were_warm = false;
                    accept_swap_metrics = true;
                }
                if source_ready
                    && recovery_needed
                    && !recovery_active
                {
                    spawn_recovery(
                        reconciler.clone(),
                        recovery_sender.clone(),
                        recovery_generation,
                    );
                    recovery_active = true;
                    recovery_needed = false;
                }
            }
            recovery = recovery_receiver.recv(), if recovery_active => {
                let Some((generation, snapshot)) = recovery else {
                    break;
                };
                recovery_active = false;
                if generation == recovery_generation {
                    if !*source_ready_receiver.borrow() {
                        recovery_needed = true;
                        continue;
                    }
                    let recovery_diagnostics = snapshot.diagnostics;
                    let snapshot_support_accounts = snapshot.support_accounts.clone();
                    apply_reconciliation(&mut registry, &snapshot, unix_ms()?);
                    if !checkpoint
                        .replace(CheckpointData::from_reconciliation(snapshot))
                        .await
                    {
                        tracing::warn!("checkpoint writer stopped accepting replacement state");
                    }
                    let buffered_updates = recovery_buffer.len();
                    let (accounts, token_programs) = recovery_buffer.take();
                    let event_time = unix_ms()?;
                    for account in accounts {
                        let impact = apply_account_update(
                            &account,
                            event_time,
                            &mut registry,
                            &mut ingestion_diagnostics,
                            &reconciler,
                            &sender,
                        );
                        if impact.checkpoint_eligible && !checkpoint.account(account).await {
                            tracing::warn!("checkpoint writer stopped accepting account state");
                        }
                    }
                    for (mint, program) in token_programs {
                        registry.set_token_program(mint, program);
                        if !checkpoint.token_program(mint, program).await {
                            tracing::warn!("checkpoint writer stopped accepting token state");
                        }
                    }
                    let current_support_accounts = registry.support_account_addresses();
                    if config.ingestion_transport == IngestionTransport::Yellowstone
                        && current_support_accounts != snapshot_support_accounts
                    {
                        recovery_generation = recovery_generation.saturating_add(1);
                        let _ = checkpoint.recovering().await;
                        let added_support_accounts = added_support_accounts(
                            &snapshot_support_accounts,
                            &current_support_accounts,
                        );
                        subscription_sender.send_replace(SubscriptionPlan::targeted(
                            recovery_generation,
                            current_support_accounts.clone(),
                        ));
                        registry.set_health(RegistryHealth::Recovering);
                        publisher.clear();
                        recovery_buffer.clear();
                        spawn_support_refresh(
                            reconciler.clone(),
                            support_refresh_sender.clone(),
                            recovery_generation,
                            current_support_accounts,
                            added_support_accounts,
                            registry.latest_slot(),
                            slot_receiver.clone(),
                        );
                        support_refresh_active = true;
                        continue;
                    }
                    registry.set_health(RegistryHealth::Synced);
                    if !accept_swap_metrics {
                        registry.reset_rolling_metrics(Instant::now());
                        metrics_were_warm = false;
                        accept_swap_metrics = true;
                    }
                    recovery_needed = false;
                    dirty_candidates.merge(DirtyImpact::All);
                    subscription_sender.send_replace(SubscriptionPlan::targeted(
                        recovery_generation,
                        current_support_accounts.clone(),
                    ));
                    if !checkpoint
                        .synced(registry.latest_slot(), current_support_accounts)
                        .await
                    {
                        tracing::warn!("checkpoint writer stopped before synchronized state");
                    }
                    tracing::info!(
                        context_slot = registry.latest_slot(),
                        pump_pools = recovery_diagnostics.pump_pools,
                        unsupported_pump_pools = recovery_diagnostics.unsupported_pump_pools,
                        meteora_pairs = recovery_diagnostics.meteora_pairs,
                        matched_mints = recovery_diagnostics.matched_mints,
                        matched_pairs = recovery_diagnostics.matched_pairs,
                        support_accounts_requested = recovery_diagnostics.support_accounts,
                        buffered_updates,
                        "searcher cold-start reconciliation completed"
                    );
                } else {
                    recovery_needed = true;
                    if *source_ready_receiver.borrow() {
                        spawn_recovery(
                            reconciler.clone(),
                            recovery_sender.clone(),
                            recovery_generation,
                        );
                        recovery_active = true;
                        recovery_needed = false;
                    }
                    continue;
                }
            }
            support_refresh = support_refresh_receiver.recv() => {
                let Some((generation, snapshot)) = support_refresh else {
                    break;
                };
                if generation != recovery_generation || !support_refresh_active {
                    continue;
                }
                support_refresh_active = false;
                if !*source_ready_receiver.borrow() {
                    subscription_sender.send_replace(SubscriptionPlan::bootstrap(
                        recovery_generation,
                    ));
                    recovery_needed = true;
                    continue;
                }
                let SupportReconciliationSnapshot {
                    accounts,
                    support_accounts: snapshot_support_accounts,
                    context_slot,
                } = snapshot;
                let fetched_accounts = accounts.len();
                registry.observe_slot(context_slot);
                let event_time = unix_ms()?;
                for account in accounts {
                    let impact = apply_account_update(
                        &account,
                        event_time,
                        &mut registry,
                        &mut ingestion_diagnostics,
                        &reconciler,
                        &sender,
                    );
                    if impact.checkpoint_eligible && !checkpoint.account(account).await {
                        tracing::warn!("checkpoint writer stopped accepting support state");
                    }
                }
                let buffered_updates = recovery_buffer.len();
                let (accounts, token_programs) = recovery_buffer.take();
                for account in accounts {
                    let impact = apply_account_update(
                        &account,
                        event_time,
                        &mut registry,
                        &mut ingestion_diagnostics,
                        &reconciler,
                        &sender,
                    );
                    if impact.checkpoint_eligible && !checkpoint.account(account).await {
                        tracing::warn!("checkpoint writer stopped accepting buffered state");
                    }
                }
                for (mint, program) in token_programs {
                    registry.set_token_program(mint, program);
                    if !checkpoint.token_program(mint, program).await {
                        tracing::warn!("checkpoint writer stopped accepting token state");
                    }
                }
                let current_support_accounts = registry.support_account_addresses();
                registry.retain_support_accounts(&current_support_accounts);
                if current_support_accounts != snapshot_support_accounts {
                    recovery_generation = recovery_generation.saturating_add(1);
                    let _ = checkpoint.recovering().await;
                    let added_support_accounts = added_support_accounts(
                        &snapshot_support_accounts,
                        &current_support_accounts,
                    );
                    subscription_sender.send_replace(SubscriptionPlan::targeted(
                        recovery_generation,
                        current_support_accounts.clone(),
                    ));
                    registry.set_health(RegistryHealth::Recovering);
                    publisher.clear();
                    spawn_support_refresh(
                        reconciler.clone(),
                        support_refresh_sender.clone(),
                        recovery_generation,
                        current_support_accounts,
                        added_support_accounts,
                        registry.latest_slot(),
                        slot_receiver.clone(),
                    );
                    support_refresh_active = true;
                    continue;
                }
                registry.set_health(RegistryHealth::Synced);
                if !accept_swap_metrics {
                    registry.reset_rolling_metrics(Instant::now());
                    metrics_were_warm = false;
                    accept_swap_metrics = true;
                }
                dirty_candidates.merge(DirtyImpact::All);
                subscription_sender.send_replace(SubscriptionPlan::targeted(
                    recovery_generation,
                    current_support_accounts.clone(),
                ));
                if !checkpoint
                    .synced(registry.latest_slot(), current_support_accounts)
                    .await
                {
                    tracing::warn!("checkpoint writer stopped before support refresh commit");
                }
                tracing::info!(
                    context_slot = registry.latest_slot(),
                    support_accounts_requested = snapshot_support_accounts.len(),
                    fetched_accounts,
                    buffered_updates,
                    "searcher support-account refresh completed"
                );
            }
            event = receiver.recv() => {
                let Some(event) = event else {
                    break;
                };
                let event_time = unix_ms()?;
                if recovery_active || recovery_needed || support_refresh_active {
                    let buffered = match event {
                        ChainEvent::Account(account) => recovery_buffer.insert_account(account),
                        ChainEvent::TokenProgram { mint, program } => {
                            recovery_buffer.insert_token_program(mint, program)
                        }
                        ChainEvent::Activity { slot, signature, program } => {
                            registry.observe_slot(slot);
                            drop((signature, program));
                            true
                        }
                        ChainEvent::ReplayComplete { .. } => true,
                        ChainEvent::GapDetected(_) => {
                            ingestion_diagnostics.gaps =
                                ingestion_diagnostics.gaps.saturating_add(1);
                            false
                        }
                        ChainEvent::TokenProgramLookupFailed => {
                            ingestion_diagnostics.token_owner_lookup_failed = ingestion_diagnostics
                                .token_owner_lookup_failed
                                .saturating_add(1);
                            true
                        }
                        ChainEvent::TokenProgramOwnerMissing => {
                            ingestion_diagnostics.token_owner_missing = ingestion_diagnostics
                                .token_owner_missing
                                .saturating_add(1);
                            true
                        }
                    };
                    if !buffered {
                        accept_swap_metrics = false;
                        registry.reset_rolling_metrics(Instant::now());
                        metrics_were_warm = false;
                        support_refresh_active = false;
                        recovery_generation = recovery_generation.saturating_add(1);
                        let _ = checkpoint.recovering().await;
                        subscription_sender.send_replace(SubscriptionPlan::bootstrap(
                            recovery_generation,
                        ));
                        recovery_needed = true;
                        recovery_buffer.clear();
                        registry.set_health(RegistryHealth::Recovering);
                        publisher.clear();
                        if !recovery_active && *source_ready_receiver.borrow() {
                            spawn_recovery(
                                reconciler.clone(),
                                recovery_sender.clone(),
                                recovery_generation,
                            );
                            recovery_active = true;
                            recovery_needed = false;
                        }
                    }
                    continue;
                }
                match event {
                    ChainEvent::Account(account) => {
                        let impact = apply_account_update(
                            &account,
                            event_time,
                            &mut registry,
                            &mut ingestion_diagnostics,
                            &reconciler,
                            &sender,
                        );
                        dirty_candidates.merge(impact.candidates);
                        if impact.checkpoint_eligible && !checkpoint.account(account).await {
                            tracing::warn!("checkpoint writer stopped accepting account state");
                        }
                        if impact.support_set_may_change
                            && !replay_active
                            && config.ingestion_transport == IngestionTransport::Yellowstone
                        {
                            let current_support_accounts = registry.support_account_addresses();
                            if !local_filter_matches(
                                &subscription_sender,
                                &current_support_accounts,
                            ) {
                                let previous_support_accounts =
                                    subscription_sender.borrow().support_accounts.clone();
                                recovery_generation = recovery_generation.saturating_add(1);
                                let _ = checkpoint.recovering().await;
                                let added_support_accounts = added_support_accounts(
                                    &previous_support_accounts,
                                    &current_support_accounts,
                                );
                                subscription_sender.send_replace(SubscriptionPlan::targeted(
                                    recovery_generation,
                                    current_support_accounts.clone(),
                                ));
                                registry.set_health(RegistryHealth::Recovering);
                                publisher.clear();
                                recovery_buffer.clear();
                                spawn_support_refresh(
                                    reconciler.clone(),
                                    support_refresh_sender.clone(),
                                    recovery_generation,
                                    current_support_accounts,
                                    added_support_accounts,
                                    registry.latest_slot(),
                                    slot_receiver.clone(),
                                );
                                support_refresh_active = true;
                                continue;
                            }
                        }
                    }
                    ChainEvent::ReplayComplete { target_slot } => {
                        if !replay_active {
                            continue;
                        }
                        registry.observe_slot(target_slot);
                        let current_support_accounts = registry.support_account_addresses();
                        let previous_support_accounts =
                            replay_checkpoint_support.take().unwrap_or_default();
                        let support_is_complete =
                            previous_support_accounts == current_support_accounts;
                        if !support_is_complete {
                            replay_active = false;
                            recovery_generation = recovery_generation.saturating_add(1);
                            let _ = checkpoint.recovering().await;
                            let added_support_accounts = added_support_accounts(
                                &previous_support_accounts,
                                &current_support_accounts,
                            );
                            subscription_sender.send_replace(SubscriptionPlan::targeted(
                                recovery_generation,
                                current_support_accounts.clone(),
                            ));
                            registry.set_health(RegistryHealth::Recovering);
                            publisher.clear();
                            recovery_buffer.clear();
                            spawn_support_refresh(
                                reconciler.clone(),
                                support_refresh_sender.clone(),
                                recovery_generation,
                                current_support_accounts,
                                added_support_accounts,
                                registry.latest_slot(),
                                slot_receiver.clone(),
                            );
                            support_refresh_active = true;
                            tracing::info!(
                                "replayed dependency set changed; incremental support refresh started"
                            );
                            continue;
                        }
                        replay_active = false;
                        registry.reset_rolling_metrics(Instant::now());
                        metrics_were_warm = false;
                        accept_swap_metrics = true;
                        registry.set_health(RegistryHealth::Synced);
                        dirty_candidates.merge(DirtyImpact::All);
                        subscription_sender.send_replace(SubscriptionPlan::targeted(
                            recovery_generation,
                            current_support_accounts.clone(),
                        ));
                        if !checkpoint
                            .synced(registry.latest_slot(), current_support_accounts)
                            .await
                        {
                            tracing::warn!("checkpoint writer stopped before replay commit");
                        }
                        tracing::info!(
                            replay_target_slot = target_slot,
                            context_slot = registry.latest_slot(),
                            "bounded checkpoint replay completed"
                        );
                    }
                    ChainEvent::GapDetected(_) => {
                        ingestion_diagnostics.gaps = ingestion_diagnostics.gaps.saturating_add(1);
                        replay_active = false;
                        accept_swap_metrics = false;
                        registry.reset_rolling_metrics(Instant::now());
                        metrics_were_warm = false;
                        replay_checkpoint_support = None;
                        recovery_generation = recovery_generation.saturating_add(1);
                        let _ = checkpoint.recovering().await;
                        subscription_sender.send_replace(SubscriptionPlan::bootstrap(
                            recovery_generation,
                        ));
                        registry.set_health(RegistryHealth::Degraded);
                        publisher.clear();
                        registry.set_health(RegistryHealth::Recovering);
                        recovery_buffer.clear();
                        recovery_needed = true;
                        if !recovery_active && *source_ready_receiver.borrow() {
                            spawn_recovery(
                                reconciler.clone(),
                                recovery_sender.clone(),
                                recovery_generation,
                            );
                            recovery_active = true;
                            recovery_needed = false;
                        }
                        continue;
                    }
                    ChainEvent::TokenProgram { mint, program } => {
                        ingestion_diagnostics.token_programs =
                            ingestion_diagnostics.token_programs.saturating_add(1);
                        registry.set_token_program(mint, program);
                        if !checkpoint.token_program(mint, program).await {
                            tracing::warn!("checkpoint writer stopped accepting token state");
                        }
                        dirty_candidates.merge(DirtyImpact::Target(mint));
                    }
                    ChainEvent::TokenProgramLookupFailed => {
                        ingestion_diagnostics.token_owner_lookup_failed = ingestion_diagnostics
                            .token_owner_lookup_failed
                            .saturating_add(1);
                    }
                    ChainEvent::TokenProgramOwnerMissing => {
                        ingestion_diagnostics.token_owner_missing = ingestion_diagnostics
                            .token_owner_missing
                            .saturating_add(1);
                    }
                    ChainEvent::Activity {
                        slot,
                        signature,
                        program,
                    } => {
                        registry.observe_slot(slot);
                        // The dedicated successful-Swap stream owns ranking metrics.
                        // This compatibility event contributes liveness only.
                        drop((signature, program));
                    }
                }
            }
        }
        if !(emit_diagnostics
            || evaluation_due && dirty_candidates.is_dirty()
            || publication_refresh_due)
        {
            continue;
        }
        let now_ms = unix_ms()?;
        let (registry_diagnostics, ranking_diagnostics) =
            if emit_diagnostics || dirty_candidates.all {
                let evaluation = registry.evaluate_candidates();
                let registry_diagnostics = Some(evaluation.diagnostics);
                let ranking_diagnostics = Some(ranked.replace(evaluation.candidates));
                dirty_candidates.clear();
                (registry_diagnostics, ranking_diagnostics)
            } else if dirty_candidates.is_dirty() {
                let targets = dirty_candidates.take_targets();
                let candidates = registry.candidates_for_targets(&targets);
                (None, Some(ranked.replace_targets(&targets, candidates)))
            } else {
                (None, None)
            };
        let fresh_candidates = ranked.fresh_count(registry.latest_slot());
        let candidates = ranked.top(now_ms, registry.latest_slot(), MAX_PUBLISHED_CANDIDATES);
        if emit_diagnostics {
            let registry_diagnostics = registry_diagnostics
                .expect("diagnostics emission always performs a full candidate evaluation");
            let ranking_diagnostics = ranking_diagnostics
                .expect("diagnostics emission always performs a full ranking evaluation");
            if candidates.is_empty() {
                tracing::warn!(
                    registry_health = ?registry_diagnostics.health,
                    latest_slot = registry_diagnostics.latest_slot,
                    pump_global_present = registry_diagnostics.pump_global_present,
                    pump_pools = registry_diagnostics.pump_pools,
                    pump_wsol_pools = registry_diagnostics.pump_wsol_pools,
                    meteora_pairs = registry_diagnostics.meteora_pairs,
                    meteora_wsol_pairs = registry_diagnostics.meteora_wsol_pairs,
                    bin_array_pairs = registry_diagnostics.bin_array_pairs,
                    bin_arrays = registry_diagnostics.bin_arrays,
                    token_programs = registry_diagnostics.token_programs,
                    missing_token_program = registry_diagnostics.missing_token_program,
                    missing_meteora_pair = registry_diagnostics.missing_meteora_pair,
                    joined_routes = registry_diagnostics.joined_routes,
                    missing_bin_arrays = registry_diagnostics.missing_bin_arrays,
                    missing_bitmap_extension = registry_diagnostics.missing_bitmap_extension,
                    coverage_required_1 = registry_diagnostics.coverage_required_1,
                    coverage_required_2 = registry_diagnostics.coverage_required_2,
                    coverage_required_3 = registry_diagnostics.coverage_required_3,
                    coverage_required_4 = registry_diagnostics.coverage_required_4,
                    coverage_required_over_4 = registry_diagnostics.coverage_required_over_4,
                    coverage_over_policy = registry_diagnostics.coverage_over_policy,
                    coverage_over_capability = registry_diagnostics.coverage_over_capability,
                    invalid_meteora_fee = registry_diagnostics.invalid_meteora_fee,
                    executable_candidates = registry_diagnostics.executable_candidates,
                    fee_filtered = ranking_diagnostics.fee_filtered,
                    target_filtered = ranking_diagnostics.target_filtered,
                    activity_filtered = ranking_diagnostics.activity_filtered,
                    amplitude_filtered = ranking_diagnostics.amplitude_filtered,
                    eligible_candidates = ranking_diagnostics.eligible_candidates,
                    fresh_candidates,
                    stream_pump_pool_updates = ingestion_diagnostics.pump_pools,
                    stream_pump_global_updates = ingestion_diagnostics.pump_globals,
                    stream_pump_unrecognized = ingestion_diagnostics.pump_unrecognized,
                    stream_meteora_pair_updates = ingestion_diagnostics.meteora_pairs,
                    stream_meteora_bin_array_updates = ingestion_diagnostics.meteora_bin_arrays,
                    stream_meteora_bitmap_updates = ingestion_diagnostics.meteora_bitmaps,
                    stream_meteora_unrecognized = ingestion_diagnostics.meteora_unrecognized,
                    token_owner_updates = ingestion_diagnostics.token_programs,
                    token_owner_lookup_failed = ingestion_diagnostics.token_owner_lookup_failed,
                    token_owner_missing = ingestion_diagnostics.token_owner_missing,
                    stream_gaps = ingestion_diagnostics.gaps,
                    recovery_buffered_updates = recovery_buffer.len(),
                    "searcher candidate pipeline has no publishable candidate"
                );
            } else {
                tracing::info!(
                    registry_health = ?registry_diagnostics.health,
                    latest_slot = registry_diagnostics.latest_slot,
                    pump_pools = registry_diagnostics.pump_pools,
                    meteora_pairs = registry_diagnostics.meteora_pairs,
                    joined_routes = registry_diagnostics.joined_routes,
                    executable_candidates = registry_diagnostics.executable_candidates,
                    coverage_required_1 = registry_diagnostics.coverage_required_1,
                    coverage_required_2 = registry_diagnostics.coverage_required_2,
                    coverage_required_3 = registry_diagnostics.coverage_required_3,
                    coverage_required_4 = registry_diagnostics.coverage_required_4,
                    coverage_required_over_4 = registry_diagnostics.coverage_required_over_4,
                    coverage_over_policy = registry_diagnostics.coverage_over_policy,
                    coverage_over_capability = registry_diagnostics.coverage_over_capability,
                    fee_filtered = ranking_diagnostics.fee_filtered,
                    target_filtered = ranking_diagnostics.target_filtered,
                    activity_filtered = ranking_diagnostics.activity_filtered,
                    amplitude_filtered = ranking_diagnostics.amplitude_filtered,
                    fresh_candidates,
                    "searcher candidate pipeline ready"
                );
            }
        }
        let metrics_are_warm = registry.rolling_metrics_are_warm(Instant::now());
        if !metrics_are_warm {
            if emit_diagnostics {
                tracing::info!(
                    remaining_ms = registry
                        .rolling_warmup_remaining(Instant::now())
                        .as_millis(),
                    "searcher rolling market metrics are warming up"
                );
            }
            publisher.clear();
        } else if candidates.is_empty() {
            publisher.clear();
        } else {
            publisher.set(candidates);
        }
    }
    Ok(())
}

async fn wait_for_source_ready(receiver: &mut watch::Receiver<bool>) -> Result<()> {
    while !*receiver.borrow_and_update() {
        receiver
            .changed()
            .await
            .context("ingestion readiness channel closed before the source became ready")?;
    }
    Ok(())
}

fn apply_account_update(
    account: &arb_protocol_adapters::AccountSnapshot,
    event_time: u64,
    registry: &mut PoolRegistry,
    diagnostics: &mut IngestionDiagnostics,
    reconciler: &RpcReconciler,
    sender: &mpsc::Sender<ChainEvent>,
) -> AccountImpact {
    if account.owner == pump::program_id() {
        if let Ok(pool) = pump::parse_pool(account) {
            diagnostics.pump_pools = diagnostics.pump_pools.saturating_add(1);
            let mint = pool.base_mint;
            registry.upsert_pump(pool, event_time);
            if !registry.has_token_program(mint) {
                let reconciler = reconciler.clone();
                let sender = sender.clone();
                tokio::spawn(async move {
                    let event = match reconciler.account_owner(mint).await {
                        Ok(Some(program)) => ChainEvent::TokenProgram { mint, program },
                        Ok(None) => ChainEvent::TokenProgramOwnerMissing,
                        Err(_) => ChainEvent::TokenProgramLookupFailed,
                    };
                    let _ = sender.send(event).await;
                });
            }
            return AccountImpact {
                candidates: DirtyImpact::Target(mint),
                support_set_may_change: true,
                checkpoint_eligible: true,
            };
        }
        if let Ok(global) = pump::parse_global_config(account) {
            diagnostics.pump_globals = diagnostics.pump_globals.saturating_add(1);
            registry.set_pump_global(global);
            return AccountImpact {
                candidates: DirtyImpact::All,
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        diagnostics.pump_unrecognized = diagnostics.pump_unrecognized.saturating_add(1);
    } else if account.owner == meteora::program_id() {
        if let Ok(pair) = meteora::parse_pair(account) {
            diagnostics.meteora_pairs = diagnostics.meteora_pairs.saturating_add(1);
            let pair_address = pair.address;
            registry.upsert_meteora(pair, event_time);
            return AccountImpact {
                candidates: registry
                    .target_mint_for_meteora_pair(pair_address)
                    .map_or(DirtyImpact::None, DirtyImpact::Target),
                support_set_may_change: true,
                checkpoint_eligible: true,
            };
        }
        if let Ok(array) = meteora::parse_bin_array(account) {
            diagnostics.meteora_bin_arrays = diagnostics.meteora_bin_arrays.saturating_add(1);
            let pair = array.lb_pair;
            registry.upsert_bin_array(array);
            return AccountImpact {
                candidates: registry
                    .target_mint_for_meteora_pair(pair)
                    .map_or(DirtyImpact::None, DirtyImpact::Target),
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        if let Ok(bitmap) = meteora::parse_bitmap_extension(account) {
            diagnostics.meteora_bitmaps = diagnostics.meteora_bitmaps.saturating_add(1);
            let pair = bitmap.lb_pair;
            registry.upsert_bitmap_extension(bitmap);
            return AccountImpact {
                candidates: registry
                    .target_mint_for_meteora_pair(pair)
                    .map_or(DirtyImpact::None, DirtyImpact::Target),
                support_set_may_change: false,
                checkpoint_eligible: true,
            };
        }
        diagnostics.meteora_unrecognized = diagnostics.meteora_unrecognized.saturating_add(1);
    }
    AccountImpact::NONE
}

fn local_filter_matches(
    sender: &watch::Sender<SubscriptionPlan>,
    support_accounts: &[Address],
) -> bool {
    let current = sender.borrow();
    !current.broad_support_accounts && current.support_accounts == support_accounts
}

fn added_support_accounts(previous: &[Address], current: &[Address]) -> Vec<Address> {
    let previous: BTreeSet<_> = previous.iter().copied().collect();
    current
        .iter()
        .copied()
        .filter(|address| !previous.contains(address))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn spawn_support_refresh(
    reconciler: RpcReconciler,
    sender: mpsc::Sender<(u64, SupportReconciliationSnapshot)>,
    generation: u64,
    support_accounts: Vec<Address>,
    fetch_addresses: Vec<Address>,
    subscription_slot: u64,
    mut slots: watch::Receiver<u64>,
) {
    tokio::spawn(async move {
        let settle_slot = subscription_slot.saturating_add(SUPPORT_FILTER_SETTLE_SLOTS);
        let min_context_slot = loop {
            let current = *slots.borrow_and_update();
            if current >= settle_slot {
                break current;
            }
            if slots.changed().await.is_err() {
                return;
            }
        };
        let mut retry_delay = Duration::from_millis(250);
        loop {
            match reconciler
                .support_snapshot(
                    fetch_addresses.clone(),
                    support_accounts.clone(),
                    min_context_slot,
                )
                .await
            {
                Ok(snapshot) => {
                    let _ = sender.send((generation, snapshot)).await;
                    return;
                }
                Err(error) => tracing::warn!(
                    generation,
                    error = %error,
                    "support-account refresh retry scheduled"
                ),
            }
            tokio::time::sleep(retry_delay).await;
            retry_delay = (retry_delay * 2).min(Duration::from_secs(8));
        }
    });
}

fn spawn_recovery(
    reconciler: RpcReconciler,
    sender: mpsc::Sender<(u64, ReconciliationSnapshot)>,
    generation: u64,
) {
    tokio::spawn(async move {
        let mut retry_delay = Duration::from_millis(250);
        loop {
            match reconciler.bootstrap().await {
                Ok(snapshot) => {
                    let _ = sender.send((generation, snapshot)).await;
                    return;
                }
                Err(error) => tracing::warn!(
                    generation,
                    error = %error,
                    "RPC reconciliation retry scheduled"
                ),
            }
            tokio::time::sleep(retry_delay).await;
            retry_delay = (retry_delay * 2).min(Duration::from_secs(8));
        }
    });
}

fn apply_reconciliation(
    registry: &mut PoolRegistry,
    snapshot: &ReconciliationSnapshot,
    now_ms: u64,
) {
    apply_public_state(
        registry,
        &snapshot.accounts,
        &snapshot.mint_owners,
        snapshot.context_slot,
        now_ms,
    );
}

fn apply_public_state(
    registry: &mut PoolRegistry,
    accounts: &[arb_protocol_adapters::AccountSnapshot],
    mint_owners: &[(Address, Address)],
    context_slot: u64,
    now_ms: u64,
) {
    let latest_slot = registry.latest_slot().max(context_slot);
    let mut rebuilt = PoolRegistry::new(registry.coverage_policy());
    rebuilt.set_health(RegistryHealth::Recovering);
    rebuilt.observe_slot(latest_slot);
    for account in accounts {
        if account.owner == pump::program_id() {
            if let Ok(pool) = pump::parse_pool(account) {
                rebuilt.upsert_pump(pool, now_ms);
            } else if let Ok(global) = pump::parse_global_config(account) {
                rebuilt.set_pump_global(global);
            }
        } else if account.owner == meteora::program_id() {
            if let Ok(pair) = meteora::parse_pair(account) {
                rebuilt.upsert_meteora(pair, now_ms);
            } else if let Ok(array) = meteora::parse_bin_array(account) {
                rebuilt.upsert_bin_array(array);
            } else if let Ok(bitmap) = meteora::parse_bitmap_extension(account) {
                rebuilt.upsert_bitmap_extension(bitmap);
            }
        }
    }
    for (mint, program) in mint_owners {
        rebuilt.set_token_program(*mint, *program);
    }
    *registry = rebuilt;
}

fn unix_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp does not fit u64")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_target_burst_collapses_to_bounded_full_rebuild() {
        let mut dirty = DirtyCandidates::default();
        for value in 0..100_000 {
            let mut bytes = [0_u8; 32];
            bytes[..8].copy_from_slice(&u64::try_from(value).unwrap().to_le_bytes());
            dirty.merge(DirtyImpact::Target(Address::new(bytes)));
        }
        assert!(dirty.all);
        assert!(dirty.targets.is_empty());
    }

    #[test]
    fn full_rebuild_dominates_later_target_updates() {
        let mut dirty = DirtyCandidates::default();
        dirty.merge(DirtyImpact::All);
        dirty.merge(DirtyImpact::Target(Address::new([1; 32])));
        assert!(dirty.all);
        assert!(dirty.targets.is_empty());
    }

    #[test]
    fn support_delta_fetches_only_new_addresses() {
        let retained = Address::new([1; 32]);
        let removed = Address::new([2; 32]);
        let added = Address::new([3; 32]);
        assert_eq!(
            added_support_accounts(&[removed, retained], &[retained, added]),
            vec![added]
        );
    }
}

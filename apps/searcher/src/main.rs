//! Market-data process entry point.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use arb_candidate_feed::{
    pb::candidate_feed_server::CandidateFeedServer, server::CandidateFeedService,
};
use arb_protocol_adapters::{meteora, pump};
use sol_arb_searcher::{
    candidate::{RankedCandidateSet, ScoreWeights},
    config::SearcherConfig,
    ingestion::{ChainEvent, HeliusSlotSource, HeliusWssSource},
    pool_registry::{PoolRegistry, RegistryHealth},
    publisher::CandidatePublisher,
    rpc::{ReconciliationSnapshot, RpcReconciler},
};
use tokio::sync::{mpsc, watch};
use tokio::time::MissedTickBehavior;
use tonic::transport::Server;

const DIAGNOSTICS_INTERVAL: Duration = Duration::from_secs(10);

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
    let (slot_sender, mut slot_receiver) = watch::channel(0_u64);
    let slot_source = HeliusSlotSource::new(config.wss_url.clone());
    tokio::spawn(async move {
        slot_source.run(slot_sender).await;
    });

    let reconciler = RpcReconciler::new(config.rpc_url.clone(), config.rpc_timeout)?;
    let (sender, mut receiver) = mpsc::channel(config.event_channel_capacity);
    let source = HeliusWssSource::new(config.wss_url.clone());
    let ingestion_sender = sender.clone();
    tokio::spawn(async move {
        if let Err(error) = source.run(ingestion_sender).await {
            tracing::error!(error = %error, "chain ingestion stopped");
        }
    });

    let mut registry = PoolRegistry::default();
    let mut ranked = RankedCandidateSet::new(
        config.profile_id,
        config.candidate_ttl_slots,
        config.max_total_fee_bps,
        ScoreWeights {
            activity: config.score_activity_weight,
            movement: config.score_movement_weight,
            fees: config.score_fee_weight,
        },
    );
    registry.set_health(RegistryHealth::Synced);
    let (recovery_sender, mut recovery_receiver) = mpsc::channel(1);
    let mut recovery_generation = 0_u64;
    let mut recovery_active = true;
    spawn_recovery(
        reconciler.clone(),
        recovery_sender.clone(),
        recovery_generation,
    );
    let mut ingestion_diagnostics = IngestionDiagnostics::default();
    let mut diagnostics_tick = tokio::time::interval(DIAGNOSTICS_INTERVAL);
    diagnostics_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let mut emit_diagnostics = false;
        tokio::select! {
            _ = diagnostics_tick.tick() => {
                emit_diagnostics = true;
            }
            changed = slot_receiver.changed() => {
                if changed.is_err() {
                    break;
                }
                registry.observe_slot(*slot_receiver.borrow_and_update());
            }
            recovery = recovery_receiver.recv(), if recovery_active => {
                let Some((generation, snapshot)) = recovery else {
                    break;
                };
                recovery_active = false;
                if generation == recovery_generation {
                    apply_reconciliation(&mut registry, snapshot, unix_ms()?);
                    registry.set_health(RegistryHealth::Synced);
                } else {
                    spawn_recovery(
                        reconciler.clone(),
                        recovery_sender.clone(),
                        recovery_generation,
                    );
                    recovery_active = true;
                    continue;
                }
            }
            event = receiver.recv() => {
                let Some(event) = event else {
                    break;
                };
                let event_time = unix_ms()?;
                match event {
                    ChainEvent::Account(account) if account.owner == pump::program_id() => {
                        if let Ok(pool) = pump::parse_pool(&account) {
                            ingestion_diagnostics.pump_pools =
                                ingestion_diagnostics.pump_pools.saturating_add(1);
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
                        } else if let Ok(global) = pump::parse_global_config(&account) {
                            ingestion_diagnostics.pump_globals =
                                ingestion_diagnostics.pump_globals.saturating_add(1);
                            registry.set_pump_global(global);
                        } else {
                            ingestion_diagnostics.pump_unrecognized =
                                ingestion_diagnostics.pump_unrecognized.saturating_add(1);
                        }
                    }
                    ChainEvent::Account(account) if account.owner == meteora::program_id() => {
                        if let Ok(pair) = meteora::parse_pair(&account) {
                            ingestion_diagnostics.meteora_pairs =
                                ingestion_diagnostics.meteora_pairs.saturating_add(1);
                            registry.upsert_meteora(pair, event_time);
                        } else if let Ok(array) = meteora::parse_bin_array(&account) {
                            ingestion_diagnostics.meteora_bin_arrays =
                                ingestion_diagnostics.meteora_bin_arrays.saturating_add(1);
                            registry.upsert_bin_array(array);
                        } else if let Ok(bitmap) = meteora::parse_bitmap_extension(&account) {
                            ingestion_diagnostics.meteora_bitmaps =
                                ingestion_diagnostics.meteora_bitmaps.saturating_add(1);
                            registry.upsert_bitmap_extension(bitmap);
                        } else {
                            ingestion_diagnostics.meteora_unrecognized =
                                ingestion_diagnostics.meteora_unrecognized.saturating_add(1);
                        }
                    }
                    ChainEvent::GapDetected => {
                        ingestion_diagnostics.gaps = ingestion_diagnostics.gaps.saturating_add(1);
                        recovery_generation = recovery_generation.saturating_add(1);
                        registry.set_health(RegistryHealth::Degraded);
                        publisher.clear();
                        registry.set_health(RegistryHealth::Recovering);
                        if !recovery_active {
                            spawn_recovery(
                                reconciler.clone(),
                                recovery_sender.clone(),
                                recovery_generation,
                            );
                            recovery_active = true;
                        }
                        continue;
                    }
                    ChainEvent::TokenProgram { mint, program } => {
                        ingestion_diagnostics.token_programs =
                            ingestion_diagnostics.token_programs.saturating_add(1);
                        registry.set_token_program(mint, program);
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
                        // Account updates are the source of ranking state. Logs supply
                        // liveness/slot observations without transaction fetches here.
                        drop((signature, program));
                    }
                    ChainEvent::Account(_) => {}
                }
            }
        }
        let now_ms = unix_ms()?;
        let evaluation = registry.evaluate_candidates(now_ms, config.activity_window);
        let registry_diagnostics = evaluation.diagnostics;
        let ranking_diagnostics = ranked.replace(evaluation.candidates);
        let fresh_candidates = ranked.fresh_count(registry.latest_slot());
        let best = ranked.best(now_ms, registry.latest_slot());
        if emit_diagnostics {
            if best.is_some() {
                tracing::info!(
                    registry_health = ?registry_diagnostics.health,
                    latest_slot = registry_diagnostics.latest_slot,
                    pump_pools = registry_diagnostics.pump_pools,
                    meteora_pairs = registry_diagnostics.meteora_pairs,
                    joined_routes = registry_diagnostics.joined_routes,
                    executable_candidates = registry_diagnostics.executable_candidates,
                    fee_filtered = ranking_diagnostics.fee_filtered,
                    fresh_candidates,
                    "searcher candidate pipeline ready"
                );
            } else {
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
                    invalid_meteora_fee = registry_diagnostics.invalid_meteora_fee,
                    executable_candidates = registry_diagnostics.executable_candidates,
                    fee_filtered = ranking_diagnostics.fee_filtered,
                    eligible_candidates = ranking_diagnostics.eligible_candidates,
                    fresh_candidates,
                    wss_pump_pool_updates = ingestion_diagnostics.pump_pools,
                    wss_pump_global_updates = ingestion_diagnostics.pump_globals,
                    wss_pump_unrecognized = ingestion_diagnostics.pump_unrecognized,
                    wss_meteora_pair_updates = ingestion_diagnostics.meteora_pairs,
                    wss_meteora_bin_array_updates = ingestion_diagnostics.meteora_bin_arrays,
                    wss_meteora_bitmap_updates = ingestion_diagnostics.meteora_bitmaps,
                    wss_meteora_unrecognized = ingestion_diagnostics.meteora_unrecognized,
                    token_owner_updates = ingestion_diagnostics.token_programs,
                    token_owner_lookup_failed = ingestion_diagnostics.token_owner_lookup_failed,
                    token_owner_missing = ingestion_diagnostics.token_owner_missing,
                    stream_gaps = ingestion_diagnostics.gaps,
                    "searcher candidate pipeline has no publishable candidate"
                );
            }
        }
        if let Some(candidate) = best {
            publisher.set(candidate);
        } else {
            publisher.clear();
        }
    }
    Ok(())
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
    snapshot: ReconciliationSnapshot,
    now_ms: u64,
) {
    registry.observe_slot(snapshot.context_slot);
    for account in snapshot.accounts {
        if account.owner == pump::program_id() {
            if let Ok(pool) = pump::parse_pool(&account) {
                registry.upsert_pump(pool, now_ms);
            } else if let Ok(global) = pump::parse_global_config(&account) {
                registry.set_pump_global(global);
            }
        } else if account.owner == meteora::program_id() {
            if let Ok(pair) = meteora::parse_pair(&account) {
                registry.upsert_meteora(pair, now_ms);
            } else if let Ok(array) = meteora::parse_bin_array(&account) {
                registry.upsert_bin_array(array);
            } else if let Ok(bitmap) = meteora::parse_bitmap_extension(&account) {
                registry.upsert_bitmap_extension(bitmap);
            }
        }
    }
    for (mint, program) in snapshot.mint_owners {
        registry.set_token_program(mint, program);
    }
}

fn unix_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp does not fit u64")
}

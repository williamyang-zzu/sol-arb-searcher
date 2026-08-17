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
use tonic::transport::Server;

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
    loop {
        tokio::select! {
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
                            let mint = pool.base_mint;
                            registry.upsert_pump(pool, event_time);
                            if !registry.has_token_program(mint) {
                                let reconciler = reconciler.clone();
                                let sender = sender.clone();
                                tokio::spawn(async move {
                                    if let Ok(Some(program)) = reconciler.account_owner(mint).await {
                                        let _ = sender
                                            .send(ChainEvent::TokenProgram { mint, program })
                                            .await;
                                    }
                                });
                            }
                        } else if let Ok(global) = pump::parse_global_config(&account) {
                            registry.set_pump_global(global);
                        }
                    }
                    ChainEvent::Account(account) if account.owner == meteora::program_id() => {
                        if let Ok(pair) = meteora::parse_pair(&account) {
                            registry.upsert_meteora(pair, event_time);
                        } else if let Ok(array) = meteora::parse_bin_array(&account) {
                            registry.upsert_bin_array(array);
                        } else if let Ok(bitmap) = meteora::parse_bitmap_extension(&account) {
                            registry.upsert_bitmap_extension(bitmap);
                        }
                    }
                    ChainEvent::GapDetected => {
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
                        registry.set_token_program(mint, program);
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
        ranked.replace(registry.candidates(now_ms, config.activity_window));
        if let Some(candidate) = ranked.best(now_ms, registry.latest_slot()) {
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

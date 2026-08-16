//! Latency-sensitive transaction-submission process entry point.

mod broadcaster;
mod config;
mod intake;
mod readiness;
mod scheduler;
mod signer;
mod transaction_builder;

use std::sync::Arc;

use anyhow::{Context, Result};
use arb_executor_program_client::instruction::ExecutionArgs;
use broadcaster::RpcTransport;
use config::ExecutorConfig;
use intake::CandidateIntake;
use scheduler::AbsoluteScheduler;
use signer::SigningKey;
use tokio::sync::{watch, Semaphore};
use transaction_builder::{build_and_sign, EnvelopeConfig};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .compact()
        .init();
    let config = ExecutorConfig::from_env()?;
    let signer = Arc::new(SigningKey::from_file(&config.wallet_path)?);
    let transport = RpcTransport::new(config.rpc_url.clone(), config.rpc_timeout)?;
    let lookup_table = Arc::new(
        transport
            .load_lookup_table(config.lookup_table)
            .await
            .context("configured reusable ALT failed validation")?,
    );

    let initial_blockhash = transport.latest_blockhash().await?;
    let (blockhash_sender, blockhash_receiver) = watch::channel(initial_blockhash);
    let blockhash_transport = transport.clone();
    let blockhash_refresh = config.blockhash_refresh;
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(blockhash_refresh);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            match blockhash_transport.latest_blockhash().await {
                Ok(blockhash) => {
                    blockhash_sender.send_replace(blockhash);
                }
                Err(error) => tracing::warn!(error = %error, "blockhash refresh failed"),
            }
        }
    });

    let (candidate_sender, candidate_receiver) = watch::channel(None);
    let intake = CandidateIntake::new(config.candidate_feed_url.clone(), config.profile_id);
    tokio::spawn(intake.run(candidate_sender));
    let (ready_sender, ready_receiver) = watch::channel(None);
    tokio::spawn(readiness::run(
        candidate_receiver,
        ready_sender,
        transport.clone(),
        signer.pubkey(),
    ));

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
                tracing::warn!(error = %error, "transaction preparation skipped");
                continue;
            }
        };
        if !config.send_enabled {
            tracing::debug!("transaction prepared; live sending is disabled");
            continue;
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

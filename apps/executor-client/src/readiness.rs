//! Keeps account-readiness checks outside the latency-sensitive send loop.

use arb_contracts::CandidateUpdate;
use arb_executor_program_client::accounts::{ExecutorAccounts, ProgramIds};
use solana_pubkey::Pubkey;
use tokio::sync::watch;

use crate::broadcaster::RpcTransport;

/// Freezes the first candidate and checks its user token accounts without
/// creating or modifying anything.
///
/// # Errors
///
/// Returns an error if the stream closes or a required account is absent.
pub async fn first_ready(
    mut candidate_receiver: watch::Receiver<Option<CandidateUpdate>>,
    transport: &RpcTransport,
    trader: Pubkey,
) -> anyhow::Result<CandidateUpdate> {
    loop {
        candidate_receiver
            .changed()
            .await
            .map_err(|_| anyhow::anyhow!("candidate stream closed before publishing"))?;
        let Some(candidate) = candidate_receiver.borrow().clone() else {
            continue;
        };
        if !candidate_accounts_exist(transport, trader, &candidate).await? {
            anyhow::bail!("first candidate has missing token accounts");
        }
        return Ok(candidate);
    }
}

pub async fn run(
    mut candidate_receiver: watch::Receiver<Option<CandidateUpdate>>,
    ready_sender: watch::Sender<Option<CandidateUpdate>>,
    transport: RpcTransport,
    trader: Pubkey,
    skip_account_checks: bool,
) {
    while candidate_receiver.changed().await.is_ok() {
        let Some(candidate) = candidate_receiver.borrow().clone() else {
            ready_sender.send_replace(None);
            continue;
        };
        if skip_account_checks {
            ready_sender.send_replace(Some(candidate));
            continue;
        }
        match candidate_accounts_exist(&transport, trader, &candidate).await {
            Ok(true) => {
                ready_sender.send_replace(Some(candidate));
            }
            Ok(false) => {
                ready_sender.send_replace(None);
                tracing::warn!("candidate skipped because required token accounts are not ready");
            }
            Err(error) => {
                ready_sender.send_replace(None);
                tracing::warn!(error = %error, "candidate account-readiness check failed");
            }
        }
    }
}

async fn candidate_accounts_exist(
    transport: &RpcTransport,
    trader: Pubkey,
    candidate: &CandidateUpdate,
) -> anyhow::Result<bool> {
    let ids = ProgramIds::default();
    let accounts = ExecutorAccounts::derive(trader, candidate, &ids);
    let mut required = vec![accounts.user_wsol, accounts.user_target];
    if candidate.market.pump_is_cashback_coin {
        required.push(accounts.pump_user_volume_accumulator_wsol_ata);
    }
    transport.accounts_exist(&required).await
}

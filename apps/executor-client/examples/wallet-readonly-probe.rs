//! Bounded query-only diagnostic of restored wallet requirements; never schedules.
use anyhow::{ensure, Context, Result};
use arb_executor_program_client::accounts::{ProgramIds, TraderAccounts};
use sol_arb_executor_client::account_preparer::AtaSpec;
use sol_arb_executor_client::{
    broadcaster::RpcTransport,
    config::{ExecutorConfig, SubmissionMode},
    query_budget::QueryBudget,
    signer::SigningKey,
    wallet_preparer::{
        self,
        backend::{RpcWalletBackend, WalletBackend},
    },
};
use solana_pubkey::Pubkey;
use std::{sync::Arc, time::Duration};

async fn check_mints(backend: &RpcWalletBackend, trader: Pubkey, path: &str) -> Result<()> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(8193)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 8192, "public diagnostic input too large");
    let mints: Vec<String> = serde_json::from_slice(&bytes)?;
    ensure!(
        mints.len() <= 16,
        "public diagnostic target count exceeds16"
    );
    let ids = ProgramIds::default();
    for (index, mint) in mints.iter().enumerate() {
        let mint: Pubkey = mint.parse().context("invalid public diagnostic mint")?;
        let state = backend.accounts(&[mint]).await?;
        let Some(mint_state) = state.first().and_then(Option::as_ref) else {
            tracing::info!(
                index,
                mint_present = false,
                "post-run public wallet prerequisite check"
            );
            continue;
        };
        let program = mint_state.owner;
        let supported = mint_state.supported_mint_account_size(program).is_some();
        if !supported {
            tracing::info!(
                index,
                mint_present = true,
                mint_supported = false,
                "post-run public wallet prerequisite check"
            );
            continue;
        }
        let a = TraderAccounts::derive(trader, mint, program, &ids);
        let target = AtaSpec {
            address: a.user_target,
            authority: trader,
            mint,
            token_program: program,
        };
        let shared = AtaSpec {
            address: a.user_wsol,
            authority: trader,
            mint: ids.wsol_mint,
            token_program: ids.token_program,
        };
        let cashback = AtaSpec {
            address: a.cashback_wsol,
            authority: a.volume,
            ..shared
        };
        let accounts = backend
            .accounts(&[a.user_target, a.user_wsol, a.volume, a.cashback_wsol])
            .await?;
        ensure!(accounts.len() == 4, "post-run account response malformed");
        let target_present = accounts[0].is_some();
        let target_valid = accounts[0]
            .as_ref()
            .is_some_and(|v| v.matches_token(target));
        let shared_wsol_valid = accounts[1]
            .as_ref()
            .is_some_and(|v| v.matches_token(shared));
        let cashback_prerequisite_valid = accounts[2]
            .as_ref()
            .is_some_and(|v| v.owner == ids.pump_program)
            && accounts[3]
                .as_ref()
                .is_some_and(|v| v.matches_token(cashback));
        tracing::info!(
            index,
            mint_present = true,
            mint_supported = true,
            target_present,
            target_valid,
            shared_wsol_valid,
            cashback_prerequisite_valid,
            "post-run public wallet prerequisite check"
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_target(false)
        .with_ansi(false)
        .init();
    let config = ExecutorConfig::from_env()?;
    ensure!(
        matches!(
            config.submission_mode,
            SubmissionMode::LocalBuild {
                skip_account_readiness: false
            }
        ),
        "probe requires explicit no-send local-build mode"
    );
    let settings = config
        .wallet_preparer
        .context("probe requires opt-in wallet readiness")?;
    ensure!(
        !settings.allow_create && !settings.allow_close && config.ata_preparer.is_none(),
        "probe forbids all account mutations"
    );
    let signer = Arc::new(SigningKey::from_file(&config.wallet_path)?);
    let arguments: Vec<_> = std::env::args().collect();
    let mint_input = arguments
        .get(1)
        .filter(|arg| arg.as_str() == "--check-mints")
        .and_then(|_| arguments.get(2));
    tracing::info!(
        rpc_timeout_ms = config.rpc_timeout.as_millis(),
        query_spacing_ms = settings.rpc_spacing.as_millis(),
        "query-only wallet probe limits"
    );
    let backend = RpcWalletBackend {
        transport: RpcTransport::new(config.rpc_url, config.rpc_timeout)?,
        signer: signer.clone(),
        queries: QueryBudget::with_spacing(1, settings.rpc_spacing, config.rpc_timeout)?,
        stop_at: Some(
            tokio::time::Instant::now()
                + Duration::from_secs(if mint_input.is_some() { 60 } else { 15 }),
        ),
    };
    let backend = Arc::new(backend);
    if let Some(path) = mint_input {
        return check_mints(&backend, signer.pubkey(), path).await;
    }
    let began = std::time::Instant::now();
    let result = backend.accounts(&[signer.pubkey()]).await;
    tracing::info!(
        elapsed_ms = began.elapsed().as_millis(),
        success = result.is_ok(),
        "query-only single-account method check"
    );
    if std::env::args().any(|a| a == "--single-account") {
        return Ok(());
    }
    if std::env::args().any(|a| a == "--batch-shape") {
        for count in [2, 8, 32, 64] {
            let started = std::time::Instant::now();
            let read = backend.accounts(&vec![signer.pubkey(); count]).await;
            tracing::info!(
                count,
                elapsed_ms = started.elapsed().as_millis(),
                success = read.is_ok(),
                "query-only repeated-public-account batch check"
            );
        }
        return Ok(());
    }
    let (_directory, state) = tokio::sync::watch::channel(None);
    let (_, task) = wallet_preparer::start(
        settings,
        backend,
        signer.pubkey(),
        state,
        config.source_freshness.max_age,
        Some(tokio::time::Instant::now() + Duration::from_secs(10)),
        None,
    )
    .await?;
    tokio::time::sleep(Duration::from_secs(5)).await;
    task.abort();
    let _ = task.await;
    tracing::info!("query-only wallet probe finished; no scheduler or control permission");
    Ok(())
}

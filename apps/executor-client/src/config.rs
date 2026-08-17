use std::{env, path::PathBuf, str::FromStr, time::Duration};

use anyhow::{bail, Context, Result};
use arb_contracts::{ExecutionMode, ExecutionProfileId};
use solana_pubkey::Pubkey;

#[derive(Clone, Debug)]
pub struct ExecutorConfig {
    pub rpc_url: String,
    pub candidate_feed_url: String,
    pub wallet_path: PathBuf,
    pub lookup_table: Pubkey,
    pub profile_id: ExecutionProfileId,
    pub mode: ExecutionMode,
    pub wsol_amount_in: u64,
    pub min_profit_lamports: u64,
    pub compute_unit_limit: u32,
    pub compute_unit_price_micro_lamports: u64,
    pub interval: Duration,
    pub max_in_flight: usize,
    pub blockhash_refresh: Duration,
    pub blockhash_max_age: Duration,
    pub send_enabled: bool,
    pub simulate_only: bool,
    pub dry_run_skip_account_readiness: bool,
    pub rpc_timeout: Duration,
    pub startup_rpc_max_attempts: u32,
    pub startup_rpc_initial_backoff: Duration,
}

impl ExecutorConfig {
    /// Loads and validates the Executor Client runtime configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when a required value is missing, malformed, unsafe,
    /// or inconsistent with another timing/sending setting.
    pub fn from_env() -> Result<Self> {
        let send_enabled = parse("EXECUTOR_SEND_ENABLED", "false")?;
        let simulate_only = parse("EXECUTOR_SIMULATE_ONLY", "false")?;
        let dry_run_skip_account_readiness =
            parse("EXECUTOR_DRY_RUN_SKIP_ACCOUNT_READINESS", "false")?;
        if send_enabled && simulate_only {
            bail!("simulation and live sending cannot both be enabled");
        }
        if (send_enabled || simulate_only) && dry_run_skip_account_readiness {
            bail!("account-readiness checks can only be skipped in local-build dry-run mode");
        }
        if send_enabled {
            let network = required("EXECUTOR_NETWORK")?;
            if network == "mainnet"
                && env::var("EXECUTOR_MAINNET_ACK").as_deref()
                    != Ok("I_UNDERSTAND_THIS_SENDS_REAL_TRANSACTIONS")
            {
                bail!("mainnet sending requires the explicit mainnet acknowledgement");
            }
        }
        let compute_unit_limit = parse("COMPUTE_UNIT_LIMIT", "300000")?;
        if !(50_000..=1_400_000).contains(&compute_unit_limit) {
            bail!("COMPUTE_UNIT_LIMIT is outside the supported range");
        }
        let max_in_flight = parse("SENDER_MAX_IN_FLIGHT", "3")?;
        if max_in_flight == 0 {
            bail!("SENDER_MAX_IN_FLIGHT must be greater than zero");
        }
        let wsol_amount_in = required_parse("WSOL_AMOUNT_IN")?;
        if wsol_amount_in == 0 {
            bail!("WSOL_AMOUNT_IN must be greater than zero");
        }
        let min_profit_lamports = parse("MIN_PROFIT_LAMPORTS", "10000")?;
        if min_profit_lamports == 0 {
            bail!("MIN_PROFIT_LAMPORTS must be greater than zero");
        }
        let interval = Duration::from_millis(parse("TRANSACTION_INTERVAL_MS", "1000")?);
        let blockhash_refresh = Duration::from_millis(parse("BLOCKHASH_REFRESH_MS", "400")?);
        let blockhash_max_age = Duration::from_millis(parse("BLOCKHASH_MAX_AGE_MS", "1500")?);
        let rpc_timeout = Duration::from_millis(parse("EXECUTOR_RPC_TIMEOUT_MS", "3000")?);
        let startup_rpc_max_attempts = parse("EXECUTOR_STARTUP_RPC_MAX_ATTEMPTS", "5")?;
        let startup_rpc_initial_backoff =
            Duration::from_millis(parse("EXECUTOR_STARTUP_RPC_INITIAL_BACKOFF_MS", "200")?);
        if interval.is_zero() || blockhash_refresh.is_zero() || rpc_timeout.is_zero() {
            bail!("executor timing intervals must be greater than zero");
        }
        if !(1..=20).contains(&startup_rpc_max_attempts) {
            bail!("EXECUTOR_STARTUP_RPC_MAX_ATTEMPTS must be between 1 and 20");
        }
        if startup_rpc_initial_backoff.is_zero()
            || startup_rpc_initial_backoff > Duration::from_secs(10)
        {
            bail!("EXECUTOR_STARTUP_RPC_INITIAL_BACKOFF_MS must be between 1 and 10000");
        }
        if blockhash_max_age < blockhash_refresh {
            bail!("BLOCKHASH_MAX_AGE_MS must not be less than BLOCKHASH_REFRESH_MS");
        }
        Ok(Self {
            rpc_url: required("EXECUTOR_RPC_URL")?,
            candidate_feed_url: required("CANDIDATE_FEED_URL")?,
            wallet_path: PathBuf::from(required("WALLET_PATH")?),
            lookup_table: required_parse("ADDRESS_LOOKUP_TABLE")?,
            profile_id: ExecutionProfileId(parse("EXECUTION_PROFILE_ID", "1")?),
            mode: execution_mode(&required("EXECUTION_MODE")?)?,
            wsol_amount_in,
            min_profit_lamports,
            compute_unit_limit,
            compute_unit_price_micro_lamports: parse("COMPUTE_UNIT_PRICE_MICRO_LAMPORTS", "300")?,
            interval,
            max_in_flight,
            blockhash_refresh,
            blockhash_max_age,
            send_enabled,
            simulate_only,
            dry_run_skip_account_readiness,
            rpc_timeout,
            startup_rpc_max_attempts,
            startup_rpc_initial_backoff,
        })
    }
}

fn execution_mode(value: &str) -> Result<ExecutionMode> {
    match value {
        "best-direction" => Ok(ExecutionMode::BestDirection),
        "pump-to-meteora" => Ok(ExecutionMode::PumpToMeteora),
        "meteora-to-pump" => Ok(ExecutionMode::MeteoraToPump),
        _ => bail!("EXECUTION_MODE is invalid"),
    }
}

fn required(name: &'static str) -> Result<String> {
    env::var(name).with_context(|| format!("missing required environment variable {name}"))
}

fn required_parse<T>(name: &'static str) -> Result<T>
where
    T: FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    required(name)?
        .parse()
        .with_context(|| format!("invalid value for {name}"))
}

fn parse<T>(name: &'static str, default: &'static str) -> Result<T>
where
    T: FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    env::var(name)
        .unwrap_or_else(|_| default.to_owned())
        .parse()
        .with_context(|| format!("invalid value for {name}"))
}

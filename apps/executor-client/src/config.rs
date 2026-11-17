use std::{env, path::PathBuf, str::FromStr, time::Duration};

use crate::sender::SenderConfig;
use anyhow::{bail, Context, Result};
use arb_contracts::{ExecutionMode, ExecutionProfileId};
use solana_pubkey::Pubkey;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SchedulingMode {
    MaterialEvent,
    HistoricalSpam,
}

impl FromStr for SchedulingMode {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "material-event" => Ok(Self::MaterialEvent),
            "historical-spam" => Ok(Self::HistoricalSpam),
            _ => bail!("EXECUTOR_SCHEDULING_MODE must be material-event or historical-spam"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SubmissionMode {
    LocalBuild { skip_account_readiness: bool },
    Simulate,
    Send,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmountSelectionConfig {
    Fixed {
        wsol_amount_in: u64,
    },
    Dynamic {
        min_wsol_amount_in: u64,
        max_wsol_amount_in: u64,
    },
}

impl AmountSelectionConfig {
    #[must_use]
    pub const fn minimum(self) -> u64 {
        match self {
            Self::Fixed { wsol_amount_in } => wsol_amount_in,
            Self::Dynamic {
                min_wsol_amount_in, ..
            } => min_wsol_amount_in,
        }
    }

    #[must_use]
    pub const fn maximum(self) -> u64 {
        match self {
            Self::Fixed { wsol_amount_in } => wsol_amount_in,
            Self::Dynamic {
                max_wsol_amount_in, ..
            } => max_wsol_amount_in,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fixed { .. } => "fixed",
            Self::Dynamic { .. } => "dynamic",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AtaPreparerConfig {
    pub min_idle: Duration,
    pub confirmation_timeout: Duration,
    pub state_file: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SmokeLimits {
    pub duration: Duration,
    pub max_broadcasts: usize,
    pub max_new_target_atas: usize,
    pub report_file: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BurstPolicy {
    pub duration: Duration,
    pub max_transactions: u32,
    pub activation_max_age: Duration,
    pub preempt_price_move_margin_bps: u32,
}

#[derive(Clone, Debug)]
pub struct ExecutorConfig {
    pub wallet_preparer: Option<crate::wallet_preparer::config::WalletConfig>,
    pub source_freshness: arb_contracts::SourceFreshnessPolicy,
    pub rpc_url: String,
    pub sender: Option<SenderConfig>,
    pub candidate_feed_url: String,
    pub trigger_feed_url: String,
    pub scheduling_mode: SchedulingMode,
    pub trigger_queue_capacity: usize,
    pub burst: BurstPolicy,
    pub wallet_path: PathBuf,
    pub lookup_table: Pubkey,
    pub profile_id: ExecutionProfileId,
    pub mode: ExecutionMode,
    pub amount_selection: AmountSelectionConfig,
    pub min_profit_lamports: u64,
    pub compute_unit_limit: u32,
    pub compute_unit_price_micro_lamports: u64,
    pub interval: Duration,
    pub max_in_flight: usize,
    pub blockhash_refresh: Duration,
    pub blockhash_max_age: Duration,
    pub submission_mode: SubmissionMode,
    pub one_shot: bool,
    pub smoke_limits: Option<SmokeLimits>,
    pub rpc_timeout: Duration,
    pub startup_rpc_max_attempts: u32,
    pub startup_rpc_initial_backoff: Duration,
    pub ata_preparer: Option<AtaPreparerConfig>,
}

impl ExecutorConfig {
    /// Loads and validates the Executor Client runtime configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when a required value is missing, malformed, unsafe,
    /// or inconsistent with another timing/sending setting.
    #[allow(clippy::too_many_lines)] // Runtime cross-field validation stays at one explicit boundary.
    pub fn from_env() -> Result<Self> {
        let wallet_preparer = crate::wallet_preparer::config::WalletConfig::from_env()?;
        let source_freshness = source_freshness_policy()?;
        let submission_mode = submission_mode()?;
        let ata_preparer = ata_preparer_config(submission_mode)?;
        let one_shot = parse("EXECUTOR_ONE_SHOT", "false")?;
        if one_shot && submission_mode != SubmissionMode::Simulate {
            bail!("EXECUTOR_ONE_SHOT requires simulate-only mode");
        }
        let smoke_limits = smoke_limits(submission_mode, one_shot)?;
        let compute_unit_limit = parse("COMPUTE_UNIT_LIMIT", "300000")?;
        if !(50_000..=1_400_000).contains(&compute_unit_limit) {
            bail!("COMPUTE_UNIT_LIMIT is outside the supported range");
        }
        let max_in_flight = parse("SENDER_MAX_IN_FLIGHT", "3")?;
        if max_in_flight == 0 {
            bail!("SENDER_MAX_IN_FLIGHT must be greater than zero");
        }
        let amount_selection = amount_selection_config()?;
        let min_profit_lamports = parse("MIN_PROFIT_LAMPORTS", "10000")?;
        if min_profit_lamports == 0 {
            bail!("MIN_PROFIT_LAMPORTS must be greater than zero");
        }
        let interval = Duration::from_millis(parse("TRANSACTION_INTERVAL_MS", "1000")?);
        let compute_unit_price_micro_lamports = parse("COMPUTE_UNIT_PRICE_MICRO_LAMPORTS", "300")?;
        let sender = sender_config(compute_unit_price_micro_lamports, interval)?;
        let scheduling_mode = SchedulingMode::from_str(
            &env::var("EXECUTOR_SCHEDULING_MODE").unwrap_or_else(|_| "material-event".to_owned()),
        )?;
        if wallet_preparer.is_some() && scheduling_mode != SchedulingMode::MaterialEvent {
            bail!("wallet prewarm requires material-event scheduling");
        }
        let mode = execution_mode(&required("EXECUTION_MODE")?)?;
        if scheduling_mode == SchedulingMode::MaterialEvent && mode != ExecutionMode::BestDirection
        {
            bail!("material-event scheduling requires EXECUTION_MODE=best-direction");
        }
        validate_amount_selection_execution(amount_selection, mode)?;
        let burst = validate_burst_policy(
            parse("EXECUTOR_BURST_DURATION_MS", "60000")?,
            parse("EXECUTOR_MAX_BURST_TX", "60")?,
            parse("EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS", "10000")?,
            parse("EXECUTOR_PREEMPT_PRICE_MOVE_MARGIN_BPS", "200")?,
        )?;
        if scheduling_mode == SchedulingMode::MaterialEvent && interval > burst.duration {
            bail!("TRANSACTION_INTERVAL_MS must not exceed EXECUTOR_BURST_DURATION_MS");
        }
        let trigger_queue_capacity = parse("EXECUTOR_EVENT_QUEUE_CAPACITY", "2")?;
        let blockhash_refresh = Duration::from_millis(parse("BLOCKHASH_REFRESH_MS", "400")?);
        let blockhash_max_age = Duration::from_millis(parse("BLOCKHASH_MAX_AGE_MS", "1500")?);
        let rpc_timeout = Duration::from_millis(parse("EXECUTOR_RPC_TIMEOUT_MS", "3000")?);
        let startup_rpc_max_attempts = parse("EXECUTOR_STARTUP_RPC_MAX_ATTEMPTS", "5")?;
        let startup_rpc_initial_backoff =
            Duration::from_millis(parse("EXECUTOR_STARTUP_RPC_INITIAL_BACKOFF_MS", "200")?);
        if interval.is_zero() || blockhash_refresh.is_zero() || rpc_timeout.is_zero() {
            bail!("executor timing intervals must be greater than zero");
        }
        if !(1..=64).contains(&trigger_queue_capacity) {
            bail!("EXECUTOR_EVENT_QUEUE_CAPACITY must be between 1 and 64");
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
        let candidate_feed_url = required("CANDIDATE_FEED_URL")?;
        let trigger_feed_url = env::var("TRIGGER_FEED_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| candidate_feed_url.clone());
        Ok(Self {
            wallet_preparer,
            source_freshness,
            rpc_url: required("EXECUTOR_RPC_URL")?,
            sender,
            candidate_feed_url,
            trigger_feed_url,
            scheduling_mode,
            trigger_queue_capacity,
            burst,
            wallet_path: PathBuf::from(required("WALLET_PATH")?),
            lookup_table: required_parse("ADDRESS_LOOKUP_TABLE")?,
            profile_id: ExecutionProfileId(parse("EXECUTION_PROFILE_ID", "1")?),
            mode,
            amount_selection,
            min_profit_lamports,
            compute_unit_limit,
            compute_unit_price_micro_lamports,
            interval,
            max_in_flight,
            blockhash_refresh,
            blockhash_max_age,
            submission_mode,
            one_shot,
            smoke_limits,
            rpc_timeout,
            startup_rpc_max_attempts,
            startup_rpc_initial_backoff,
            ata_preparer,
        })
    }
}

fn source_freshness_policy() -> Result<arb_contracts::SourceFreshnessPolicy> {
    let policy = arb_contracts::SourceFreshnessPolicy {
        max_lag_slots: parse("SOURCE_FRESHNESS_MAX_LAG_SLOTS", "32")?,
        max_age: Duration::from_millis(parse("SOURCE_FRESHNESS_MAX_AGE_MS", "5000")?),
    };
    if policy.max_lag_slots == 0 || policy.max_age < Duration::from_secs(2) {
        bail!("source freshness requires positive slot lag and max age >= 2000ms");
    }
    Ok(policy)
}

fn sender_config(price: u64, interval: Duration) -> Result<Option<SenderConfig>> {
    let mode = env::var("EXECUTOR_BROADCAST_MODE").unwrap_or_else(|_| "rpc".to_owned());
    if mode == "rpc" {
        return Ok(None);
    }
    let sender = SenderConfig::parse_with_ams_http(
        &mode,
        env::var("HELIUS_SENDER_URL").ok().as_deref(),
        parse("HELIUS_SENDER_TIP_LAMPORTS", "5000")?,
        price,
        ams_http_opt_in(
            env::var("HELIUS_SENDER_ALLOW_REGIONAL_HTTP")
                .ok()
                .as_deref(),
        )?,
    )?;
    if interval < Duration::from_millis(20) {
        bail!("Sender interval must be at least 20 ms for the standard 50 TPS allowance");
    }
    Ok(sender)
}

fn ams_http_opt_in(value: Option<&str>) -> Result<bool> {
    value
        .unwrap_or("false")
        .parse()
        .context("invalid HELIUS_SENDER_ALLOW_REGIONAL_HTTP; expected true or false")
}

fn amount_selection_config() -> Result<AmountSelectionConfig> {
    match env::var("AMOUNT_SELECTION_MODE")
        .unwrap_or_else(|_| "fixed".to_owned())
        .as_str()
    {
        "fixed" => {
            let wsol_amount_in = required_parse("WSOL_AMOUNT_IN")?;
            if wsol_amount_in == 0 {
                bail!("WSOL_AMOUNT_IN must be greater than zero");
            }
            Ok(AmountSelectionConfig::Fixed { wsol_amount_in })
        }
        "dynamic" => {
            let min_wsol_amount_in = parse("WSOL_MIN_AMOUNT_IN", "5000000")?;
            let max_wsol_amount_in = parse("WSOL_MAX_AMOUNT_IN", "250000000")?;
            if min_wsol_amount_in == 0 || max_wsol_amount_in < min_wsol_amount_in {
                bail!("dynamic WSOL amount range must have a positive minimum no greater than its maximum");
            }
            Ok(AmountSelectionConfig::Dynamic {
                min_wsol_amount_in,
                max_wsol_amount_in,
            })
        }
        _ => bail!("AMOUNT_SELECTION_MODE must be fixed or dynamic"),
    }
}

fn validate_amount_selection_execution(
    amount_selection: AmountSelectionConfig,
    mode: ExecutionMode,
) -> Result<()> {
    if matches!(amount_selection, AmountSelectionConfig::Dynamic { .. })
        && mode != ExecutionMode::BestDirection
    {
        bail!("AMOUNT_SELECTION_MODE=dynamic requires EXECUTION_MODE=best-direction");
    }
    Ok(())
}

fn validate_burst_policy(
    duration_ms: u64,
    max_transactions: u32,
    activation_max_age_ms: u64,
    preempt_price_move_margin_bps: u32,
) -> Result<BurstPolicy> {
    let duration = Duration::from_millis(duration_ms);
    let activation_max_age = Duration::from_millis(activation_max_age_ms);
    if duration.is_zero() || duration > Duration::from_secs(300) {
        bail!("EXECUTOR_BURST_DURATION_MS must be between 1 and 300000");
    }
    if !(1..=3_000).contains(&max_transactions) {
        bail!("EXECUTOR_MAX_BURST_TX must be between 1 and 3000");
    }
    if activation_max_age.is_zero() || activation_max_age > duration {
        bail!("EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS must be positive and no greater than the burst duration");
    }
    if preempt_price_move_margin_bps == 0 || preempt_price_move_margin_bps > 100_000 {
        bail!("EXECUTOR_PREEMPT_PRICE_MOVE_MARGIN_BPS is outside the supported range");
    }
    Ok(BurstPolicy {
        duration,
        max_transactions,
        activation_max_age,
        preempt_price_move_margin_bps,
    })
}

fn smoke_limits(submission_mode: SubmissionMode, one_shot: bool) -> Result<Option<SmokeLimits>> {
    if !parse("EXECUTOR_SMOKE_MODE", "false")? {
        return Ok(None);
    }
    if one_shot {
        bail!("EXECUTOR_SMOKE_MODE cannot be combined with EXECUTOR_ONE_SHOT");
    }
    if submission_mode != SubmissionMode::Send {
        bail!("EXECUTOR_SMOKE_MODE requires live sending to be enabled");
    }
    validate_smoke_limits(
        required_parse("SMOKE_RUN_DURATION_SECS")?,
        required_parse("SMOKE_MAX_BROADCASTS")?,
        required_parse("SMOKE_MAX_NEW_TARGET_ATAS")?,
        PathBuf::from(
            env::var("SMOKE_REPORT_FILE")
                .unwrap_or_else(|_| "target/executor-smoke-report.json".to_owned()),
        ),
    )
    .map(Some)
}

fn validate_smoke_limits(
    duration_secs: u64,
    max_broadcasts: usize,
    max_new_target_atas: usize,
    report_file: PathBuf,
) -> Result<SmokeLimits> {
    if !(1..=3_600).contains(&duration_secs) {
        bail!("SMOKE_RUN_DURATION_SECS must be between 1 and 3600");
    }
    if !(1..=30_000).contains(&max_broadcasts) {
        bail!("SMOKE_MAX_BROADCASTS must be between 1 and 30000");
    }
    if max_new_target_atas > 100 {
        bail!("SMOKE_MAX_NEW_TARGET_ATAS must not exceed 100");
    }
    if report_file.as_os_str().is_empty() {
        bail!("SMOKE_REPORT_FILE must not be empty");
    }
    Ok(SmokeLimits {
        duration: Duration::from_secs(duration_secs),
        max_broadcasts,
        max_new_target_atas,
        report_file,
    })
}

fn submission_mode() -> Result<SubmissionMode> {
    let send_enabled = parse("EXECUTOR_SEND_ENABLED", "false")?;
    let simulate_only = parse("EXECUTOR_SIMULATE_ONLY", "false")?;
    let skip_account_readiness = parse("EXECUTOR_DRY_RUN_SKIP_ACCOUNT_READINESS", "false")?;
    if send_enabled && simulate_only {
        bail!("simulation and live sending cannot both be enabled");
    }
    if (send_enabled || simulate_only) && skip_account_readiness {
        bail!("account-readiness checks can only be skipped in local-build dry-run mode");
    }
    if send_enabled {
        require_mainnet_ack(
            "EXECUTOR_MAINNET_ACK",
            "I_UNDERSTAND_THIS_SENDS_REAL_TRANSACTIONS",
            "mainnet sending requires the explicit mainnet acknowledgement",
        )?;
        return Ok(SubmissionMode::Send);
    }
    if simulate_only {
        Ok(SubmissionMode::Simulate)
    } else {
        Ok(SubmissionMode::LocalBuild {
            skip_account_readiness,
        })
    }
}

fn ata_preparer_config(submission_mode: SubmissionMode) -> Result<Option<AtaPreparerConfig>> {
    if !parse("ATA_PREPARER_ENABLED", "false")? {
        return Ok(None);
    }
    if matches!(
        submission_mode,
        SubmissionMode::LocalBuild {
            skip_account_readiness: true
        }
    ) {
        bail!("ATA preparation cannot be combined with skipped account-readiness checks");
    }
    require_mainnet_ack(
        "ATA_PREPARER_MAINNET_ACK",
        "I_UNDERSTAND_ATA_PREPARATION_SPENDS_SOL",
        "mainnet ATA preparation requires the explicit ATA acknowledgement",
    )?;
    let min_idle = Duration::from_secs(parse("ATA_PREPARER_MIN_IDLE_SECS", "3600")?);
    let confirmation_timeout =
        Duration::from_secs(parse("ATA_PREPARER_CONFIRM_TIMEOUT_SECS", "30")?);
    if min_idle < Duration::from_secs(300) {
        bail!("ATA_PREPARER_MIN_IDLE_SECS must be at least 300");
    }
    if !(Duration::from_secs(5)..=Duration::from_secs(120)).contains(&confirmation_timeout) {
        bail!("ATA_PREPARER_CONFIRM_TIMEOUT_SECS must be between 5 and 120");
    }
    Ok(Some(AtaPreparerConfig {
        min_idle,
        confirmation_timeout,
        state_file: PathBuf::from(
            env::var("ATA_PREPARER_STATE_FILE")
                .unwrap_or_else(|_| "target/ata-cache-state.json".to_owned()),
        ),
    }))
}

fn require_mainnet_ack(
    name: &'static str,
    expected: &'static str,
    message: &'static str,
) -> Result<()> {
    if required("EXECUTOR_NETWORK")? == "mainnet" && env::var(name).as_deref() != Ok(expected) {
        bail!(message);
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ams_plaintext_permission_is_default_off_and_strict() {
        assert!(!ams_http_opt_in(None).unwrap());
        assert!(!ams_http_opt_in(Some("false")).unwrap());
        assert!(ams_http_opt_in(Some("true")).unwrap());
        for value in ["", "1", "yes", "TRUE", " true", "fixture-only"] {
            let error = ams_http_opt_in(Some(value)).unwrap_err();
            assert!(error
                .to_string()
                .contains("HELIUS_SENDER_ALLOW_REGIONAL_HTTP"));
            assert!(!format!("{error:#}").contains("fixture-only"));
        }
    }

    #[test]
    fn validates_bounded_smoke_limits() {
        let limits = validate_smoke_limits(60, 60, 3, PathBuf::from("target/smoke.json")).unwrap();
        assert_eq!(limits.duration, Duration::from_secs(60));
        assert_eq!(limits.max_broadcasts, 60);
        assert_eq!(limits.max_new_target_atas, 3);
        assert_eq!(limits.report_file, PathBuf::from("target/smoke.json"));
    }

    #[test]
    fn rejects_unbounded_smoke_values() {
        let path = || PathBuf::from("target/smoke.json");
        assert!(validate_smoke_limits(0, 1, 0, path()).is_err());
        assert!(validate_smoke_limits(1, 0, 0, path()).is_err());
        assert!(validate_smoke_limits(1, 1, 101, path()).is_err());
        assert!(validate_smoke_limits(1, 1, 0, PathBuf::new()).is_err());
    }

    #[test]
    fn validates_bounded_burst_policy() {
        let policy = validate_burst_policy(60_000, 60, 10_000, 200).unwrap();
        assert_eq!(policy.duration, Duration::from_secs(60));
        assert_eq!(policy.max_transactions, 60);
        assert_eq!(policy.activation_max_age, Duration::from_secs(10));
    }

    #[test]
    fn larger_submission_counts_remain_explicitly_bounded() {
        let burst = validate_burst_policy(60_000, 3_000, 10_000, 200).unwrap();
        assert_eq!(burst.max_transactions, 3_000);
        assert!(validate_burst_policy(60_000, 3_001, 10_000, 200).is_err());

        let path = || PathBuf::from("target/smoke.json");
        let smoke = validate_smoke_limits(300, 15_000, 10, path()).unwrap();
        assert_eq!(smoke.max_broadcasts, 15_000);
        assert_eq!(smoke.duration, Duration::from_secs(300));
        assert_eq!(smoke.max_new_target_atas, 10);
        assert!(validate_smoke_limits(300, 15_000, 101, path()).is_err());
        assert!(validate_smoke_limits(3_601, 15_000, 10, path()).is_err());
    }

    #[test]
    fn ten_minute_smoke_accepts_thirty_thousand_with_independent_guards() {
        let path = || PathBuf::from("target/smoke.json");
        let smoke = validate_smoke_limits(600, 30_000, 10, path()).unwrap();
        assert_eq!(smoke.duration, Duration::from_secs(600));
        assert_eq!(smoke.max_broadcasts, 30_000);
        assert_eq!(smoke.max_new_target_atas, 10);
        assert!(validate_smoke_limits(600, 30_001, 10, path()).is_err());
        assert!(validate_smoke_limits(600, 30_000, 101, path()).is_err());
        assert!(validate_smoke_limits(3_601, 30_000, 10, path()).is_err());
    }

    #[test]
    fn twenty_minute_smoke_accepts_sixty_new_atas_with_one_second_bursts() {
        let path = || PathBuf::from("target/smoke.json");
        let limits = validate_smoke_limits(1_200, 30_000, 60, path()).unwrap();
        assert_eq!(limits.max_new_target_atas, 60);
        assert_eq!(limits.duration, Duration::from_secs(1_200));
        assert!(validate_smoke_limits(1_200, 30_000, 101, path()).is_err());
        assert!(validate_smoke_limits(1_200, 30_001, 60, path()).is_err());
        assert!(validate_smoke_limits(1_200, 30_000, 50, path()).is_ok());
        let burst = validate_burst_policy(1_000, 50, 1_000, 200).unwrap();
        assert_eq!(burst.duration, Duration::from_secs(1));
        assert_eq!(burst.max_transactions, 50);
        assert!(validate_burst_policy(1_000, 50, 1_001, 200).is_err());
    }

    #[test]
    fn thirty_minute_smoke_accepts_one_hundred_new_atas_with_independent_guards() {
        let path = || PathBuf::from("target/smoke.json");
        let limits = validate_smoke_limits(1_800, 30_000, 100, path()).unwrap();
        assert_eq!(limits.duration, Duration::from_secs(1_800));
        assert_eq!(limits.max_broadcasts, 30_000);
        assert_eq!(limits.max_new_target_atas, 100);
        assert!(validate_smoke_limits(1_800, 30_000, 101, path()).is_err());
        assert!(validate_smoke_limits(1_800, 30_001, 100, path()).is_err());
        assert!(validate_smoke_limits(3_601, 30_000, 100, path()).is_err());
        assert!(validate_smoke_limits(1_800, 30_000, 0, path()).is_ok());
    }

    #[test]
    fn rejects_inconsistent_burst_policy() {
        assert!(validate_burst_policy(0, 20, 2_000, 200).is_err());
        assert!(validate_burst_policy(1_000, 20, 2_000, 200).is_err());
        assert!(validate_burst_policy(20_000, 0, 2_000, 200).is_err());
        assert!(validate_burst_policy(20_000, 20, 2_000, 0).is_err());
    }

    #[test]
    fn amount_selection_accessors_keep_fixed_and_dynamic_bounds_distinct() {
        let fixed = AmountSelectionConfig::Fixed {
            wsol_amount_in: 5_000_000,
        };
        assert_eq!(fixed.minimum(), 5_000_000);
        assert_eq!(fixed.maximum(), 5_000_000);
        assert_eq!(fixed.name(), "fixed");

        let dynamic = AmountSelectionConfig::Dynamic {
            min_wsol_amount_in: 5_000_000,
            max_wsol_amount_in: 250_000_000,
        };
        assert_eq!(dynamic.minimum(), 5_000_000);
        assert_eq!(dynamic.maximum(), 250_000_000);
        assert_eq!(dynamic.name(), "dynamic");
    }

    #[test]
    fn dynamic_amount_selection_requires_best_direction() {
        let dynamic = AmountSelectionConfig::Dynamic {
            min_wsol_amount_in: 5_000_000,
            max_wsol_amount_in: 250_000_000,
        };
        assert!(validate_amount_selection_execution(dynamic, ExecutionMode::BestDirection).is_ok());
        assert!(
            validate_amount_selection_execution(dynamic, ExecutionMode::PumpToMeteora).is_err()
        );
        assert!(
            validate_amount_selection_execution(dynamic, ExecutionMode::MeteoraToPump).is_err()
        );
        assert!(validate_amount_selection_execution(
            AmountSelectionConfig::Fixed {
                wsol_amount_in: 5_000_000,
            },
            ExecutionMode::PumpToMeteora,
        )
        .is_ok());
    }
}

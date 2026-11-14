use std::{
    collections::BTreeSet, env, fmt, net::SocketAddr, path::PathBuf, str::FromStr, time::Duration,
};

use anyhow::{bail, Context, Result};
use arb_contracts::{Address, ExecutionProfileId};

use crate::coverage::CoveragePolicy;
use crate::material_event::{MaterialEventPolicy, SelectionMode};
use crate::opportunity::{OpportunityPolicy, OpportunitySelectionPolicy};

const DEFAULT_EXCLUDED_TARGET_MINTS: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IngestionTransport {
    Yellowstone,
    Wss,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotRpcMode {
    Standard,
    HeliusV2,
}

impl FromStr for SnapshotRpcMode {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "standard" => Ok(Self::Standard),
            "helius-v2" => Ok(Self::HeliusV2),
            _ => bail!("SEARCHER_SNAPSHOT_RPC_MODE must be standard or helius-v2"),
        }
    }
}

impl FromStr for IngestionTransport {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "yellowstone" => Ok(Self::Yellowstone),
            "wss" => Ok(Self::Wss),
            _ => bail!("SEARCHER_INGESTION_TRANSPORT must be yellowstone or wss"),
        }
    }
}

#[derive(Clone)]
pub struct SecretString(String);

impl SecretString {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[derive(Clone)]
pub struct SearcherConfig {
    pub prewarm: crate::prewarm::config::PrewarmConfig,
    pub shred: crate::shred::config::ShredConfig,
    pub source_freshness: arb_contracts::SourceFreshnessPolicy,
    pub rpc_url: String,
    pub snapshot_rpc_url: String,
    pub snapshot_rpc_mode: SnapshotRpcMode,
    pub snapshot_page_size: usize,
    pub ingestion_transport: IngestionTransport,
    pub grpc_url: Option<String>,
    pub grpc_x_token: Option<SecretString>,
    pub grpc_connect_timeout: Duration,
    pub runtime_replay_timeout: Duration,
    pub wss_url: Option<String>,
    pub feed_bind: SocketAddr,
    pub profile_id: ExecutionProfileId,
    pub selection_mode: SelectionMode,
    pub material_event: MaterialEventPolicy,
    pub material_event_max_ingest_lag_slots: u64,
    pub material_activation_max_age: Duration,
    pub trigger_feed_capacity: usize,
    pub event_channel_capacity: usize,
    pub swap_event_channel_capacity: usize,
    pub candidate_ttl_slots: u64,
    pub active_id_drift_bins: u32,
    pub bin_array_budget: usize,
    pub evaluation_interval: Duration,
    pub max_total_fee_bps: u32,
    pub excluded_target_mints: BTreeSet<Address>,
    pub opportunity_selection: OpportunitySelectionPolicy,
    pub min_pump_swap_quote_lamports: u64,
    pub warm_set_size: usize,
    pub materializer_concurrency: usize,
    pub materialization_refresh_interval: Duration,
    pub material_context_refresh_duration: Duration,
    pub route_cache_ttl: Duration,
    pub rpc_timeout: Duration,
    pub snapshot_rpc_timeout: Duration,
    pub checkpoint_path: PathBuf,
    pub checkpoint_interval: Duration,
    pub replay_overlap_slots: u64,
    pub max_replay_slots: u64,
}

impl SearcherConfig {
    /// Loads and validates Searcher runtime configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when a required value is missing, malformed, unsafe,
    /// or violates a feed/timing/ranking invariant.
    #[allow(clippy::too_many_lines)] // Keep cross-field startup validation in one auditable path.
    pub fn from_env() -> Result<Self> {
        let source_freshness = arb_contracts::SourceFreshnessPolicy {
            max_lag_slots: parse("SOURCE_FRESHNESS_MAX_LAG_SLOTS", "32")?,
            max_age: Duration::from_millis(parse("SOURCE_FRESHNESS_MAX_AGE_MS", "5000")?),
        };
        if source_freshness.max_lag_slots == 0 || source_freshness.max_age < Duration::from_secs(2)
        {
            bail!("source freshness requires positive slot lag and max age >= 2000ms");
        }
        let rpc_url = required("SEARCHER_RPC_URL")?;
        let snapshot_rpc_url = env::var("SEARCHER_SNAPSHOT_RPC_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| rpc_url.clone());
        let snapshot_rpc_mode = SnapshotRpcMode::from_str(
            &env::var("SEARCHER_SNAPSHOT_RPC_MODE").unwrap_or_else(|_| "helius-v2".to_owned()),
        )?;
        let snapshot_page_size = parse("SEARCHER_SNAPSHOT_PAGE_SIZE", "5000")?;
        if !(1..=10_000).contains(&snapshot_page_size) {
            bail!("SEARCHER_SNAPSHOT_PAGE_SIZE must be between 1 and 10000");
        }
        let ingestion_transport = IngestionTransport::from_str(
            &env::var("SEARCHER_INGESTION_TRANSPORT").unwrap_or_else(|_| "yellowstone".to_owned()),
        )?;
        let grpc_url = optional("SEARCHER_GRPC_URL");
        let grpc_x_token = optional("SEARCHER_GRPC_X_TOKEN").map(SecretString);
        let wss_url = optional("SEARCHER_WSS_URL");
        match ingestion_transport {
            IngestionTransport::Yellowstone if grpc_url.is_none() => {
                bail!("SEARCHER_GRPC_URL is required for Yellowstone ingestion");
            }
            IngestionTransport::Wss => {
                bail!(
                    "WSS ingestion cannot supply the required successful self-CPI swap events; use Yellowstone ingestion"
                );
            }
            IngestionTransport::Yellowstone => {}
        }
        let feed_bind: SocketAddr = parse("CANDIDATE_FEED_BIND", "127.0.0.1:50051")?;
        if !feed_bind.ip().is_loopback()
            && env::var("CANDIDATE_FEED_ALLOW_REMOTE").as_deref() != Ok("true")
        {
            bail!("candidate feed must bind to loopback unless remote mode is explicitly enabled");
        }
        let event_channel_capacity = parse("SEARCHER_EVENT_CHANNEL_CAPACITY", "16384")?;
        if event_channel_capacity < 64 {
            bail!("SEARCHER_EVENT_CHANNEL_CAPACITY must be at least 64");
        }
        let swap_event_channel_capacity = parse("SEARCHER_SWAP_EVENT_CHANNEL_CAPACITY", "8192")?;
        if swap_event_channel_capacity < 64 {
            bail!("SEARCHER_SWAP_EVENT_CHANNEL_CAPACITY must be at least 64");
        }
        let selection_mode = SelectionMode::from_str(
            &env::var("SEARCHER_SELECTION_MODE").unwrap_or_else(|_| "material-event".to_owned()),
        )?;
        let shred = crate::shred::config::ShredConfig {
            minimum_trade_quote_lamports: 1,
            minimum_price_move_bps: 1,
            mode: env::var("SEARCHER_SIGNAL_MODE")
                .unwrap_or_else(|_| "yellowstone".to_owned())
                .parse()?,
            diagnostics_enabled: parse("SEARCHER_SHRED_DIAGNOSTICS_ENABLED", "false")?,
            entry_url: optional("SEARCHER_SHRED_ENTRY_URL"),
            max_age: Duration::from_millis(parse("SEARCHER_SHRED_MAX_EVENT_AGE_MS", "1000")?),
            state_max_age: Duration::from_millis(parse("SEARCHER_SHRED_STATE_MAX_AGE_MS", "2000")?),
            state_max_lag_slots: source_freshness.max_lag_slots,
            queue_capacity: parse("SEARCHER_SHRED_QUEUE_CAPACITY", "32")?,
            cache_capacity: parse("SEARCHER_SHRED_ACCOUNT_CACHE_CAPACITY", "512")?,
            max_visited_bins: parse("SEARCHER_SHRED_MAX_VISITED_BINS", "256")?,
            router_early_allowlist: std::collections::BTreeSet::new(),
        };
        if shred.mode != crate::shred::config::SignalMode::Yellowstone
            && selection_mode != SelectionMode::MaterialEvent
        {
            bail!("shred signal modes require material-event selection");
        }
        let material_reference_arb_lamports: u64 =
            parse("SEARCHER_MATERIAL_REFERENCE_ARB_LAMPORTS", "5000000")?;
        let material_amount_multiplier: u64 = parse("SEARCHER_MATERIAL_AMOUNT_MULTIPLIER", "10")?;
        let material_minimum_quote_lamports = material_reference_arb_lamports
            .checked_mul(material_amount_multiplier)
            .context("Material Event reference amount multiplied beyond u64")?;
        let material_event = MaterialEventPolicy {
            minimum_quote_lamports: material_minimum_quote_lamports,
            minimum_price_move_bps: parse("SEARCHER_MATERIAL_MIN_PRICE_MOVE_BPS", "700")?,
        };
        if !material_event.is_valid() {
            bail!("Searcher Material Event policy is invalid");
        }
        let mut shred = shred;
        shred.minimum_trade_quote_lamports = crate::shred::config::minimum_trade_quote(
            shred.mode,
            env::var("SEARCHER_SHRED_MIN_TRADE_QUOTE_LAMPORTS")
                .ok()
                .as_deref(),
            material_event.minimum_quote_lamports,
        )?;
        shred.minimum_price_move_bps = crate::shred::config::minimum_price_move(
            shred.mode,
            env::var("SEARCHER_SHRED_MIN_PRICE_MOVE_BPS")
                .ok()
                .as_deref(),
            material_event.minimum_price_move_bps,
        )?;
        shred.router_early_allowlist = crate::shred::config::router_early_allowlist(
            shred.mode,
            env::var("SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST")
                .ok()
                .as_deref(),
        )?;
        shred.validate()?;
        let material_event_max_ingest_lag_slots =
            parse("SEARCHER_MATERIAL_EVENT_MAX_INGEST_LAG_SLOTS", "32")?;
        // Both processes use the same non-secret activation policy. Overrides
        // must be passed to Searcher as well as Executor Client.
        let material_activation_max_age =
            Duration::from_millis(parse("EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS", "10000")?);
        if material_activation_max_age.is_zero() {
            bail!("material activation maximum age must be nonzero");
        }
        let trigger_feed_capacity = parse("TRIGGER_FEED_CAPACITY", "64")?;
        if !(2..=4096).contains(&trigger_feed_capacity) {
            bail!("TRIGGER_FEED_CAPACITY must be between 2 and 4096");
        }
        let candidate_ttl_slots = parse("SEARCHER_CANDIDATE_TTL_SLOTS", "96")?;
        let active_id_drift_bins = parse("SEARCHER_ACTIVE_ID_DRIFT_BINS", "32")?;
        let bin_array_budget = parse("SEARCHER_COVERAGE_BIN_ARRAY_BUDGET", "4")?;
        CoveragePolicy::new(active_id_drift_bins, bin_array_budget)
            .map_err(|error| anyhow::anyhow!("invalid Searcher coverage policy: {error:?}"))?;
        let evaluation_interval =
            Duration::from_millis(parse("SEARCHER_EVALUATION_INTERVAL_MS", "50")?);
        let excluded_target_mints = parse_address_set(
            "SEARCHER_EXCLUDED_TARGET_MINTS",
            DEFAULT_EXCLUDED_TARGET_MINTS,
        )?;
        let warm_set_size = parse("SEARCHER_WARM_SET_SIZE", "32")?;
        let materializer_concurrency = parse("SEARCHER_MATERIALIZER_CONCURRENCY", "4")?;
        let materialization_refresh_interval =
            Duration::from_secs(parse("SEARCHER_MATERIALIZATION_REFRESH_SECS", "5")?);
        let material_context_refresh_duration = Duration::from_millis(parse(
            "SEARCHER_MATERIAL_CONTEXT_REFRESH_DURATION_MS",
            "60000",
        )?);
        let route_cache_ttl = Duration::from_secs(parse("SEARCHER_ROUTE_CACHE_TTL_SECS", "180")?);
        let rpc_timeout = Duration::from_millis(parse("SEARCHER_RPC_TIMEOUT_MS", "15000")?);
        let grpc_connect_timeout =
            Duration::from_millis(parse("SEARCHER_GRPC_CONNECT_TIMEOUT_MS", "10000")?);
        let runtime_replay_timeout =
            Duration::from_millis(parse("SEARCHER_RUNTIME_REPLAY_TIMEOUT_MS", "30000")?);
        if runtime_replay_timeout.is_zero() || runtime_replay_timeout > Duration::from_secs(120) {
            bail!("runtime replay timeout must be between 1 and 120000 milliseconds");
        }
        let snapshot_rpc_timeout =
            Duration::from_millis(parse("SEARCHER_SNAPSHOT_RPC_TIMEOUT_MS", "300000")?);
        let checkpoint_path = PathBuf::from(
            env::var("SEARCHER_CHECKPOINT_PATH")
                .unwrap_or_else(|_| "target/searcher-checkpoint.bin".to_owned()),
        );
        let checkpoint_interval =
            Duration::from_secs(parse("SEARCHER_CHECKPOINT_INTERVAL_SECS", "10")?);
        let replay_overlap_slots = parse("SEARCHER_REPLAY_OVERLAP_SLOTS", "32")?;
        let max_replay_slots = parse("SEARCHER_MAX_REPLAY_SLOTS", "4096")?;
        if candidate_ttl_slots == 0
            || material_event_max_ingest_lag_slots == 0
            || rpc_timeout.is_zero()
            || grpc_connect_timeout.is_zero()
            || evaluation_interval.is_zero()
            || checkpoint_interval.is_zero()
        {
            bail!("searcher TTL and timing intervals must be greater than zero");
        }
        if snapshot_rpc_timeout < rpc_timeout || snapshot_rpc_timeout > Duration::from_secs(300) {
            bail!("SEARCHER_SNAPSHOT_RPC_TIMEOUT_MS must be at least the ordinary RPC timeout and at most 300000");
        }
        if evaluation_interval > Duration::from_secs(1) {
            bail!("SEARCHER_EVALUATION_INTERVAL_MS must not exceed 1000");
        }
        if !(arb_contracts::MAX_CANDIDATES_PER_UPDATE..=64).contains(&warm_set_size) {
            bail!("SEARCHER_WARM_SET_SIZE must be between 10 and 64");
        }
        if !(1..=16).contains(&materializer_concurrency) {
            bail!("SEARCHER_MATERIALIZER_CONCURRENCY must be between 1 and 16");
        }
        if materialization_refresh_interval.is_zero()
            || materialization_refresh_interval > Duration::from_secs(60)
            || material_context_refresh_duration < materialization_refresh_interval
            || material_context_refresh_duration > Duration::from_secs(300)
            || route_cache_ttl < materialization_refresh_interval
            || route_cache_ttl > Duration::from_secs(600)
        {
            bail!("Searcher materialization refresh/cache timings are invalid");
        }
        if checkpoint_path.as_os_str().is_empty() {
            bail!("SEARCHER_CHECKPOINT_PATH must not be empty");
        }
        if checkpoint_interval > Duration::from_secs(300) {
            bail!("SEARCHER_CHECKPOINT_INTERVAL_SECS must not exceed 300");
        }
        if replay_overlap_slots == 0
            || max_replay_slots < replay_overlap_slots
            || max_replay_slots > 100_000
        {
            bail!("searcher replay slots must be non-zero, ordered, and bounded");
        }
        let opportunity_selection = match selection_mode {
            SelectionMode::MaterialEvent => OpportunitySelectionPolicy::default(),
            SelectionMode::HistoricalSpam => OpportunitySelectionPolicy {
                tracker: OpportunityPolicy {
                    maximum_price_age: Duration::from_millis(parse(
                        "SEARCHER_MAX_TRADE_PRICE_AGE_MS",
                        "2000",
                    )?),
                    maximum_notional_ratio_bps: parse(
                        "SEARCHER_MAX_OBSERVED_TRADE_NOTIONAL_RATIO_BPS",
                        "20000",
                    )?,
                    start_bps: parse("SEARCHER_OPPORTUNITY_START_BPS", "60")?,
                    end_bps: parse("SEARCHER_OPPORTUNITY_END_BPS", "40")?,
                },
                minimum_pump_trades_10s: parse("SEARCHER_MIN_PUMP_TRADES_10S", "2")?,
                minimum_pump_trades_60s: parse("SEARCHER_MIN_PUMP_SWAPS_1M", "10")?,
                maximum_pump_last_trade_age: Duration::from_millis(parse(
                    "SEARCHER_MAX_PUMP_LAST_TRADE_AGE_MS",
                    "2000",
                )?),
                candidate_hold_duration: Duration::from_millis(parse(
                    "SEARCHER_CANDIDATE_HOLD_MS",
                    "15000",
                )?),
                minimum_opportunity_starts_60s: parse("SEARCHER_MIN_OPPORTUNITIES_60S", "1")?,
                minimum_average_started_duration: Duration::from_millis(parse(
                    "SEARCHER_MIN_AVG_OPPORTUNITY_DURATION_MS",
                    "50",
                )?),
            },
        };
        if selection_mode == SelectionMode::HistoricalSpam
            && (!opportunity_selection.is_valid()
                || opportunity_selection.tracker.maximum_price_age > Duration::from_secs(60)
                || opportunity_selection.maximum_pump_last_trade_age > Duration::from_secs(60)
                || opportunity_selection.candidate_hold_duration > Duration::from_secs(60)
                || opportunity_selection.minimum_average_started_duration > Duration::from_secs(60))
        {
            bail!("Searcher opportunity-selection timings or thresholds are invalid");
        }
        let min_pump_swap_quote_lamports = match selection_mode {
            SelectionMode::MaterialEvent => 0,
            SelectionMode::HistoricalSpam => parse("SEARCHER_MIN_PUMP_SWAP_QUOTE_LAMPORTS", "0")?,
        };
        let prewarm = crate::prewarm::config::PrewarmConfig::from_env()?;
        if shred.mode != crate::shred::config::SignalMode::Yellowstone && !prewarm.enabled {
            bail!("shred signal modes require SEARCHER_PREWARM_ENABLED=true for local historical state");
        }
        if prewarm.enabled
            && (ingestion_transport != IngestionTransport::Yellowstone
                || selection_mode != SelectionMode::MaterialEvent)
        {
            bail!("prewarm requires Yellowstone ingestion and material-event selection");
        }
        Ok(Self {
            prewarm,
            shred,
            source_freshness,
            rpc_url,
            snapshot_rpc_url,
            snapshot_rpc_mode,
            snapshot_page_size,
            ingestion_transport,
            grpc_url,
            grpc_x_token,
            grpc_connect_timeout,
            runtime_replay_timeout,
            wss_url,
            feed_bind,
            profile_id: ExecutionProfileId(parse("EXECUTION_PROFILE_ID", "1")?),
            selection_mode,
            material_event,
            material_event_max_ingest_lag_slots,
            material_activation_max_age,
            trigger_feed_capacity,
            event_channel_capacity,
            swap_event_channel_capacity,
            candidate_ttl_slots,
            active_id_drift_bins,
            bin_array_budget,
            evaluation_interval,
            max_total_fee_bps: parse("SEARCHER_MAX_TOTAL_FEE_BPS", "500")?,
            excluded_target_mints,
            opportunity_selection,
            min_pump_swap_quote_lamports,
            warm_set_size,
            materializer_concurrency,
            materialization_refresh_interval,
            material_context_refresh_duration,
            route_cache_ttl,
            rpc_timeout,
            snapshot_rpc_timeout,
            checkpoint_path,
            checkpoint_interval,
            replay_overlap_slots,
            max_replay_slots,
        })
    }

    #[must_use]
    pub fn coverage_policy(&self) -> CoveragePolicy {
        CoveragePolicy {
            active_id_drift_bins: self.active_id_drift_bins,
            bin_array_budget: self.bin_array_budget,
        }
    }
}

fn required(name: &'static str) -> Result<String> {
    env::var(name).with_context(|| format!("missing required environment variable {name}"))
}

fn optional(name: &'static str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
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

fn parse_address_set(name: &'static str, default: &'static str) -> Result<BTreeSet<Address>> {
    env::var(name)
        .unwrap_or_else(|_| default.to_owned())
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| Address::from_str(value).with_context(|| format!("invalid address in {name}")))
        .collect()
}

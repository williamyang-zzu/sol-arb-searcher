use std::{env, net::SocketAddr, str::FromStr, time::Duration};

use anyhow::{bail, Context, Result};
use arb_contracts::ExecutionProfileId;

#[derive(Clone, Debug)]
pub struct SearcherConfig {
    pub rpc_url: String,
    pub snapshot_rpc_url: String,
    pub wss_url: String,
    pub feed_bind: SocketAddr,
    pub profile_id: ExecutionProfileId,
    pub event_channel_capacity: usize,
    pub candidate_ttl_slots: u64,
    pub activity_window: Duration,
    pub max_total_fee_bps: u32,
    pub score_activity_weight: i128,
    pub score_movement_weight: i128,
    pub score_fee_weight: i128,
    pub rpc_timeout: Duration,
    pub snapshot_rpc_timeout: Duration,
}

impl SearcherConfig {
    /// Loads and validates Searcher runtime configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when a required value is missing, malformed, unsafe,
    /// or violates a feed/timing/ranking invariant.
    pub fn from_env() -> Result<Self> {
        let rpc_url = required("SEARCHER_RPC_URL")?;
        let snapshot_rpc_url = env::var("SEARCHER_SNAPSHOT_RPC_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| rpc_url.clone());
        let wss_url = required("SEARCHER_WSS_URL")?;
        let feed_bind: SocketAddr = parse("CANDIDATE_FEED_BIND", "127.0.0.1:50051")?;
        if !feed_bind.ip().is_loopback()
            && env::var("CANDIDATE_FEED_ALLOW_REMOTE").as_deref() != Ok("true")
        {
            bail!("candidate feed must bind to loopback unless remote mode is explicitly enabled");
        }
        let event_channel_capacity = parse("SEARCHER_EVENT_CHANNEL_CAPACITY", "4096")?;
        if event_channel_capacity < 64 {
            bail!("SEARCHER_EVENT_CHANNEL_CAPACITY must be at least 64");
        }
        let candidate_ttl_slots = parse("SEARCHER_CANDIDATE_TTL_SLOTS", "32")?;
        let activity_window = Duration::from_secs(parse("SEARCHER_ACTIVITY_WINDOW_SECS", "120")?);
        let rpc_timeout = Duration::from_millis(parse("SEARCHER_RPC_TIMEOUT_MS", "15000")?);
        let snapshot_rpc_timeout =
            Duration::from_millis(parse("SEARCHER_SNAPSHOT_RPC_TIMEOUT_MS", "60000")?);
        if candidate_ttl_slots == 0 || activity_window.is_zero() || rpc_timeout.is_zero() {
            bail!("searcher TTL and timing intervals must be greater than zero");
        }
        if snapshot_rpc_timeout < rpc_timeout || snapshot_rpc_timeout > Duration::from_secs(300) {
            bail!("SEARCHER_SNAPSHOT_RPC_TIMEOUT_MS must be at least the ordinary RPC timeout and at most 300000");
        }
        let score_activity_weight = required_parse("SEARCHER_SCORE_ACTIVITY_WEIGHT")?;
        let score_movement_weight = required_parse("SEARCHER_SCORE_MOVEMENT_WEIGHT")?;
        let score_fee_weight = required_parse("SEARCHER_SCORE_FEE_WEIGHT")?;
        if score_activity_weight < 0 || score_movement_weight < 0 || score_fee_weight < 0 {
            bail!("searcher score weights must not be negative");
        }
        if score_activity_weight == 0 && score_movement_weight == 0 && score_fee_weight == 0 {
            bail!("at least one searcher score weight must be positive");
        }
        Ok(Self {
            rpc_url,
            snapshot_rpc_url,
            wss_url,
            feed_bind,
            profile_id: ExecutionProfileId(parse("EXECUTION_PROFILE_ID", "1")?),
            event_channel_capacity,
            candidate_ttl_slots,
            activity_window,
            max_total_fee_bps: parse("SEARCHER_MAX_TOTAL_FEE_BPS", "500")?,
            score_activity_weight,
            score_movement_weight,
            score_fee_weight,
            rpc_timeout,
            snapshot_rpc_timeout,
        })
    }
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

fn required(name: &'static str) -> Result<String> {
    env::var(name).with_context(|| format!("missing required environment variable {name}"))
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

use std::{env, path::PathBuf, time::Duration};

use anyhow::{bail, Context, Result};

const DEFAULT_SOCKET_PATH: &str = "/run/sol-arb-monitor/monitor.sock";
const DEFAULT_DATABASE_PATH: &str = "/var/lib/sol-arb-monitor/monitor.sqlite3";

#[derive(Clone, Debug)]
pub struct MonitorConfig {
    pub socket_path: PathBuf,
    pub database_path: PathBuf,
    pub rpc_url: String,
    pub rpc_timeout: Duration,
    pub poll_interval: Duration,
    pub queue_capacity: usize,
    pub retention_days: u64,
    pub rpc_max_in_flight: usize,
    pub rpc_requests_per_second: u32,
}

impl MonitorConfig {
    pub fn from_env() -> Result<Self> {
        let queue_capacity = parse("MONITOR_SERVER_QUEUE_CAPACITY", "8192")?;
        if !(64..=65_536).contains(&queue_capacity) {
            bail!("MONITOR_SERVER_QUEUE_CAPACITY must be between 64 and 65536");
        }
        let retention_days = parse("MONITOR_RETENTION_DAYS", "14")?;
        let rpc_max_in_flight = parse("MONITOR_RPC_MAX_IN_FLIGHT", "8")?;
        let rpc_requests_per_second = parse("MONITOR_RPC_REQUESTS_PER_SECOND", "20")?;
        if !(2..=64).contains(&rpc_max_in_flight) || !(1..=1000).contains(&rpc_requests_per_second)
        {
            bail!("Monitor RPC concurrency or rate is outside its bounded range");
        }
        if !(1..=365).contains(&retention_days) {
            bail!("MONITOR_RETENTION_DAYS must be between 1 and 365");
        }
        let rpc_timeout = Duration::from_millis(parse("MONITOR_RPC_TIMEOUT_MS", "5000")?);
        let poll_interval = Duration::from_millis(parse("MONITOR_STATUS_POLL_INTERVAL_MS", "500")?);
        if rpc_timeout.is_zero() || poll_interval < Duration::from_millis(100) {
            bail!("Monitor RPC timeout and polling interval are invalid");
        }
        Ok(Self {
            socket_path: PathBuf::from(
                env::var("MONITOR_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_owned()),
            ),
            database_path: database_path(),
            rpc_url: env::var("MONITOR_RPC_URL")
                .context("missing required environment variable MONITOR_RPC_URL")?,
            rpc_timeout,
            poll_interval,
            queue_capacity,
            retention_days,
            rpc_max_in_flight,
            rpc_requests_per_second,
        })
    }
}

pub fn database_path() -> PathBuf {
    PathBuf::from(
        env::var("MONITOR_DATABASE_PATH").unwrap_or_else(|_| DEFAULT_DATABASE_PATH.to_owned()),
    )
}

fn parse<T>(name: &'static str, default: &'static str) -> Result<T>
where
    T: std::str::FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    env::var(name)
        .unwrap_or_else(|_| default.to_owned())
        .parse()
        .with_context(|| format!("invalid value for {name}"))
}

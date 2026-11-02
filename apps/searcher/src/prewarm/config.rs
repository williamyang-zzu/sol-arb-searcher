use anyhow::{bail, Context, Result};
use std::{env, time::Duration};

/// Operational budgets only; disabled until explicitly selected for acceptance.
#[derive(Clone, Debug)]
pub struct PrewarmConfig {
    pub enabled: bool,
    pub max_routes: usize,
    pub max_accounts: usize,
    pub max_bytes: usize,
    pub idle_ttl: Duration,
    pub update_interval: Duration,
    pub rpc_interval: Duration,
}
impl Default for PrewarmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_routes: 16,
            max_accounts: 512,
            max_bytes: 64 * 1024 * 1024,
            idle_ttl: Duration::from_secs(120),
            update_interval: Duration::from_secs(2),
            rpc_interval: Duration::from_millis(500),
        }
    }
}
impl PrewarmConfig {
    /// # Errors
    /// Rejects malformed or unbounded operational settings without reading secrets.
    pub fn from_env() -> Result<Self> {
        fn value<T: std::str::FromStr>(key: &str, default: T) -> Result<T> {
            env::var(key).map_or(Ok(default), |v| {
                v.parse().map_err(|_| anyhow::anyhow!("invalid {key}"))
            })
        }
        let d = Self::default();
        let c = Self {
            enabled: value("SEARCHER_PREWARM_ENABLED", d.enabled)?,
            max_routes: value("SEARCHER_PREWARM_MAX_ROUTES", d.max_routes)?,
            max_accounts: value("SEARCHER_PREWARM_MAX_ACCOUNTS", d.max_accounts)?,
            max_bytes: value("SEARCHER_PREWARM_MAX_BYTES", d.max_bytes)?,
            idle_ttl: Duration::from_millis(value("SEARCHER_PREWARM_IDLE_MS", 120_000)?),
            update_interval: Duration::from_millis(value(
                "SEARCHER_PREWARM_UPDATE_INTERVAL_MS",
                2_000,
            )?),
            rpc_interval: Duration::from_millis(value("SEARCHER_PREWARM_RPC_INTERVAL_MS", 500)?),
        };
        c.validate().context("invalid prewarm budgets")?;
        Ok(c)
    }
    /// # Errors
    /// Rejects resource settings outside the supported bounded range.
    pub fn validate(&self) -> Result<()> {
        if !(1..=64).contains(&self.max_routes)
            || !(1..=2048).contains(&self.max_accounts)
            || !(1024 * 1024..=256 * 1024 * 1024).contains(&self.max_bytes)
            || !(Duration::from_secs(5)..=Duration::from_secs(600)).contains(&self.idle_ttl)
            || !(Duration::from_millis(250)..=Duration::from_secs(30))
                .contains(&self.update_interval)
            || !(Duration::from_millis(250)..=Duration::from_secs(10)).contains(&self.rpc_interval)
        {
            bail!("prewarm budgets outside bounded range");
        }
        Ok(())
    }
}

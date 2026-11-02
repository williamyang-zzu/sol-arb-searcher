use anyhow::{bail, Context, Result};
use std::{env, time::Duration};

/// Operational budgets only; disabled until explicitly selected for acceptance.
#[derive(Clone, Debug)]
pub struct PrewarmConfig {
    pub enabled: bool,
    pub max_routes: usize,
    pub max_accounts: usize,
    pub max_bytes: usize,
    pub ready_idle_ttl: Option<Duration>,
    pub unready_timeout: Duration,
    pub recent_ttl: Duration,
    pub update_interval: Duration,
    pub rpc_interval: Duration,
}
impl Default for PrewarmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_routes: 64,
            max_accounts: 512,
            max_bytes: 64 * 1024 * 1024,
            ready_idle_ttl: None,
            unready_timeout: Duration::from_secs(120),
            recent_ttl: Duration::from_secs(120),
            update_interval: Duration::from_secs(2),
            rpc_interval: Duration::from_millis(500),
        }
    }
}
impl PrewarmConfig {
    /// # Errors
    /// Rejects malformed or unbounded operational settings without reading secrets.
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|key| env::var(key).ok())
    }
    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self> {
        fn value<T: std::str::FromStr>(
            lookup: &impl Fn(&str) -> Option<String>,
            key: &str,
            default: T,
        ) -> Result<T> {
            lookup(key).map_or(Ok(default), |v| {
                v.parse().map_err(|_| anyhow::anyhow!("invalid {key}"))
            })
        }
        let d = Self::default();
        // The legacy variable remains a finite fallback for all three timers.
        // Without it, READY has no idle expiry. Only the new READY variable accepts zero.
        let legacy = lookup("SEARCHER_PREWARM_IDLE_MS")
            .map(|v| v.parse::<u64>().context("invalid SEARCHER_PREWARM_IDLE_MS"))
            .transpose()?;
        if legacy.is_some_and(|ms| !(5_000..=600_000).contains(&ms)) {
            bail!("SEARCHER_PREWARM_IDLE_MS outside bounded range");
        }
        let ready_ms = value(
            &lookup,
            "SEARCHER_PREWARM_READY_IDLE_MS",
            legacy.unwrap_or(0),
        )?;
        let c = Self {
            enabled: value(&lookup, "SEARCHER_PREWARM_ENABLED", d.enabled)?,
            max_routes: value(&lookup, "SEARCHER_PREWARM_MAX_ROUTES", d.max_routes)?,
            max_accounts: value(&lookup, "SEARCHER_PREWARM_MAX_ACCOUNTS", d.max_accounts)?,
            max_bytes: value(&lookup, "SEARCHER_PREWARM_MAX_BYTES", d.max_bytes)?,
            ready_idle_ttl: (ready_ms != 0).then(|| Duration::from_millis(ready_ms)),
            unready_timeout: Duration::from_millis(value(
                &lookup,
                "SEARCHER_PREWARM_UNREADY_TIMEOUT_MS",
                legacy.unwrap_or(120_000),
            )?),
            recent_ttl: Duration::from_millis(value(
                &lookup,
                "SEARCHER_PREWARM_RECENT_RETENTION_MS",
                legacy.unwrap_or(120_000),
            )?),
            update_interval: Duration::from_millis(value(
                &lookup,
                "SEARCHER_PREWARM_UPDATE_INTERVAL_MS",
                2_000,
            )?),
            rpc_interval: Duration::from_millis(value(
                &lookup,
                "SEARCHER_PREWARM_RPC_INTERVAL_MS",
                500,
            )?),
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
            || self
                .ready_idle_ttl
                .is_some_and(|d| !(Duration::from_secs(5)..=Duration::from_secs(600)).contains(&d))
            || !(Duration::from_secs(5)..=Duration::from_secs(600)).contains(&self.unready_timeout)
            || !(Duration::from_secs(5)..=Duration::from_secs(600)).contains(&self.recent_ttl)
            || !(Duration::from_millis(250)..=Duration::from_secs(30))
                .contains(&self.update_interval)
            || !(Duration::from_millis(250)..=Duration::from_secs(10)).contains(&self.rpc_interval)
        {
            bail!("prewarm budgets outside bounded range");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(values: &[(&str, &str)]) -> Result<PrewarmConfig> {
        PrewarmConfig::from_lookup(|k| {
            values
                .iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| (*v).to_owned())
        })
    }
    #[test]
    fn defaults_and_legacy_migration_keep_timers_independent() {
        let c = config(&[]).unwrap();
        assert_eq!(c.max_routes, 64);
        assert_eq!(c.max_accounts, 512);
        assert_eq!(c.max_bytes, 64 * 1024 * 1024);
        assert!(c.ready_idle_ttl.is_none());
        assert_eq!(c.unready_timeout, Duration::from_secs(120));
        let c = config(&[("SEARCHER_PREWARM_IDLE_MS", "60000")]).unwrap();
        assert_eq!(c.ready_idle_ttl, Some(Duration::from_secs(60)));
        assert_eq!(c.unready_timeout, Duration::from_secs(60));
        assert_eq!(c.recent_ttl, Duration::from_secs(60));
        let c = config(&[
            ("SEARCHER_PREWARM_IDLE_MS", "60000"),
            ("SEARCHER_PREWARM_READY_IDLE_MS", "0"),
            ("SEARCHER_PREWARM_UNREADY_TIMEOUT_MS", "120000"),
            ("SEARCHER_PREWARM_RECENT_RETENTION_MS", "90000"),
        ])
        .unwrap();
        assert!(c.ready_idle_ttl.is_none());
        assert_eq!(c.unready_timeout, Duration::from_secs(120));
        assert_eq!(c.recent_ttl, Duration::from_secs(90));
    }
    #[test]
    fn only_ready_expiry_can_be_disabled_and_all_budgets_remain_bounded() {
        for key in [
            "SEARCHER_PREWARM_IDLE_MS",
            "SEARCHER_PREWARM_UNREADY_TIMEOUT_MS",
            "SEARCHER_PREWARM_RECENT_RETENTION_MS",
        ] {
            assert!(config(&[(key, "0")]).is_err());
        }
        assert!(config(&[("SEARCHER_PREWARM_READY_IDLE_MS", "1")]).is_err());
        assert!(config(&[("SEARCHER_PREWARM_MAX_ROUTES", "65")]).is_err());
        assert!(config(&[("SEARCHER_PREWARM_MAX_ACCOUNTS", "2049")]).is_err());
    }
}

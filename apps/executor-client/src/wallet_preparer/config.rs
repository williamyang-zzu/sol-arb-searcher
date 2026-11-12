//! Explicit opt-in and independently gated account mutations.

use anyhow::{bail, Context, Result};
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Debug)]
pub struct WalletConfig {
    pub protect_submissions: bool,
    pub budget_epoch: u64,
    pub max_targets: usize,
    pub validity: Duration,
    pub refresh: Duration,
    pub rpc_spacing: Duration,
    pub batch_size: usize,
    pub startup_timeout: Duration,
    pub idle: Duration,
    pub allow_create: bool,
    pub allow_close: bool,
    pub rent_limit: u64,
    pub creation_limit: usize,
    pub fee_limit: u64,
    pub state_file: PathBuf,
    pub legacy_file: PathBuf,
}

impl WalletConfig {
    /// # Errors
    /// Rejects unsafe/unbounded timings and incomplete mutation authorizations.
    pub fn from_env() -> Result<Option<Self>> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub(super) fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>> {
        let boolean = |key, default| -> Result<bool> {
            get(key).map_or(Ok(default), |v| v.parse().context("invalid wallet boolean"))
        };
        let integer = |key, default| -> Result<u64> {
            get(key).map_or(Ok(default), |v| v.parse().context("invalid wallet integer"))
        };
        if !boolean("EXECUTOR_ACCOUNT_PREWARM_ENABLED", false)? {
            return Ok(None);
        }
        let allow_create = boolean("ATA_PREPARER_ALLOW_CREATE", false)?;
        let allow_close = boolean("ATA_PREPARER_ALLOW_CLOSE", false)?;
        let legacy_file = PathBuf::from(
            get("ATA_PREPARER_STATE_FILE")
                .unwrap_or_else(|| "target/ata-cache-state.json".to_owned()),
        );
        let c = Self {
            protect_submissions: boolean("EXECUTOR_SEND_ENABLED", false)?,
            budget_epoch: integer("ATA_PREPARER_BUDGET_EPOCH", 0)?,
            max_targets: integer("ATA_PREPARER_MAX_TARGET_ATAS", 50)?.try_into()?,
            validity: Duration::from_millis(integer("ATA_PREPARER_VALIDITY_MS", 60_000)?),
            refresh: Duration::from_millis(integer("ATA_PREPARER_REFRESH_MS", 30_000)?),
            rpc_spacing: Duration::from_millis(integer("ATA_PREPARER_RPC_INTERVAL_MS", 1000)?),
            batch_size: integer("ATA_PREPARER_RPC_BATCH_SIZE", 8)?.try_into()?,
            startup_timeout: Duration::from_secs(integer("ATA_PREPARER_STARTUP_TIMEOUT_SECS", 60)?),
            idle: Duration::from_secs(integer("ATA_PREPARER_MIN_IDLE_SECS", 3600)?),
            allow_create,
            allow_close,
            rent_limit: integer("ATA_PREPARER_MAX_RENT_LAMPORTS", 0)?,
            creation_limit: integer("ATA_PREPARER_MAX_CREATIONS_PER_24H", 0)?.try_into()?,
            fee_limit: integer("ATA_PREPARER_MAX_MAINTENANCE_FEES_LAMPORTS", 0)?,
            state_file: get("ATA_PREPARER_WALLET_STATE_FILE").map_or_else(
                || legacy_file.with_extension("wallet-v2.json"),
                PathBuf::from,
            ),
            legacy_file,
        };
        if !(1..=80).contains(&c.max_targets)
            || !(5000..=300_000).contains(&c.validity.as_millis())
            || c.refresh.is_zero()
            || c.refresh >= c.validity
            || !(1000..=60_000).contains(&c.rpc_spacing.as_millis())
            || !(1..=100).contains(&c.batch_size)
            || !(5..=300).contains(&c.startup_timeout.as_secs())
            || c.idle < Duration::from_secs(300)
            || c.creation_limit > 1000
        {
            bail!("wallet prewarm settings outside bounded range");
        }
        if c.state_file == c.legacy_file {
            bail!("wallet journal must not replace the legacy ATA catalog");
        }
        if allow_create || allow_close {
            if c.budget_epoch == 0
                || !boolean("ATA_PREPARER_ENABLED", false)?
                || c.fee_limit == 0
                || (allow_create && (c.rent_limit == 0 || c.creation_limit == 0))
            {
                bail!(
                    "wallet account mutations require independent permissions and complete budgets"
                );
            }
            if get("ATA_PREPARER_MAINNET_ACK").as_deref()
                != Some("I_UNDERSTAND_ATA_PREPARATION_SPENDS_SOL")
            {
                bail!("wallet account mutations require explicit ATA acknowledgement");
            }
        }
        Ok(Some(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_in_is_read_only_and_mutation_budgets_fail_closed() {
        assert!(WalletConfig::from_lookup(|_| None).unwrap().is_none());
        let config = |key: &str| match key {
            "EXECUTOR_ACCOUNT_PREWARM_ENABLED" => Some("true".into()),
            _ => None,
        };
        let c = WalletConfig::from_lookup(config).unwrap().unwrap();
        assert!(!c.allow_create && !c.allow_close);
        assert_eq!(c.max_targets, 50);
        for flag in ["ATA_PREPARER_ALLOW_CREATE", "ATA_PREPARER_ALLOW_CLOSE"] {
            assert!(WalletConfig::from_lookup(|k| if k == flag {
                Some("true".into())
            } else {
                config(k)
            })
            .is_err());
        }
    }

    #[test]
    fn explicit_capacity_preserves_room_beyond_existing_catalog_without_spending() {
        let config = |capacity: &'static str| {
            WalletConfig::from_lookup(|key| match key {
                "EXECUTOR_ACCOUNT_PREWARM_ENABLED" => Some("true".into()),
                "ATA_PREPARER_MAX_TARGET_ATAS" => Some(capacity.into()),
                _ => None,
            })
        };
        let expanded = config("80").unwrap().unwrap();
        assert_eq!(expanded.max_targets, 80);
        assert!(!expanded.allow_create && !expanded.allow_close);
        assert_eq!(expanded.rent_limit, 0);
        assert_eq!(expanded.fee_limit, 0);
        assert!(config("81").is_err());
        assert!(config("0").is_err());
    }
}

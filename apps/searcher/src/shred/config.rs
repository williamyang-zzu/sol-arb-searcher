//! Public mode/budget configuration; error messages never echo endpoints.
use arb_protocol_adapters::large_trade::RouterProfile;
use std::{collections::BTreeSet, str::FromStr, time::Duration};

use anyhow::{bail, Result};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SignalMode {
    #[default]
    Yellowstone,
    Shadow,
    Early,
}

impl FromStr for SignalMode {
    type Err = anyhow::Error;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "yellowstone" => Ok(Self::Yellowstone),
            "shred-shadow" => Ok(Self::Shadow),
            "shred-early" => Ok(Self::Early),
            _ => bail!("SEARCHER_SIGNAL_MODE must be yellowstone, shred-shadow or shred-early"),
        }
    }
}

impl SignalMode {
    #[must_use]
    pub const fn publishes_predictions(self) -> bool {
        matches!(self, Self::Early)
    }
}

#[derive(Clone)]
pub struct ShredConfig {
    pub mode: SignalMode,
    pub minimum_trade_quote_lamports: u64,
    pub minimum_price_move_bps: u32,
    pub diagnostics_enabled: bool,
    pub entry_url: Option<String>,
    pub max_age: Duration,
    pub state_max_age: Duration,
    pub state_max_lag_slots: u64,
    pub queue_capacity: usize,
    pub cache_capacity: usize,
    pub max_visited_bins: usize,
    pub router_early_allowlist: BTreeSet<RouterProfile>,
}

/// Independent local rollout permission; old direct/Jupiter paths are unaffected.
/// # Errors
/// Unknown/duplicate profiles and oversized lists fail without echoing the input.
pub fn router_early_allowlist(
    mode: SignalMode,
    value: Option<&str>,
) -> Result<BTreeSet<RouterProfile>> {
    let mut result = BTreeSet::new();
    if mode == SignalMode::Yellowstone {
        return Ok(result);
    }
    let value = value.unwrap_or("");
    if value.len() > 256 {
        bail!("invalid SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST");
    }
    if value.trim().is_empty() {
        return Ok(result);
    }
    for item in value.split(',') {
        let profile = RouterProfile::parse(item.trim())
            .ok_or_else(|| anyhow::anyhow!("invalid SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST"))?;
        if !result.insert(profile) {
            bail!("duplicate SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST profile");
        }
    }
    Ok(result)
}

/// Pure parser: Yellowstone ignores this Entry-only setting, including invalid values.
/// # Errors
/// Enabled Entry modes require a positive u64 integer; an explicit empty value is invalid.
pub fn minimum_trade_quote(mode: SignalMode, value: Option<&str>, inherited: u64) -> Result<u64> {
    if mode == SignalMode::Yellowstone {
        return Ok(inherited);
    }
    let amount = value
        .map_or(Ok(inherited), str::parse::<u64>)
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "SEARCHER_SHRED_MIN_TRADE_QUOTE_LAMPORTS must be a positive u64 integer"
            )
        })?;
    Ok(amount)
}

/// Entry-only override; unset inherits executed policy, empty/zero is invalid.
/// # Errors
/// Enabled Entry modes require a positive u32 integer.
pub fn minimum_price_move(mode: SignalMode, value: Option<&str>, inherited: u32) -> Result<u32> {
    if mode == SignalMode::Yellowstone {
        return Ok(inherited);
    }
    value
        .map_or(Ok(inherited), str::parse::<u32>)
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| {
            anyhow::anyhow!("SEARCHER_SHRED_MIN_PRICE_MOVE_BPS must be a positive u32 integer")
        })
}

#[must_use]
pub const fn amount_admitted(quote_lamports: u64, minimum: u64) -> bool {
    minimum > 0 && quote_lamports >= minimum
}

impl ShredConfig {
    #[must_use]
    pub fn router_may_activate(&self, profile: Option<RouterProfile>) -> bool {
        profile.is_none_or(|p| self.router_early_allowlist.contains(&p))
    }

    /// Admission uses the same inclusive integer semantics as executed events.
    #[must_use]
    pub fn admits(&self, quote_lamports: u64, movement_bps: Option<u32>) -> bool {
        amount_admitted(quote_lamports, self.minimum_trade_quote_lamports)
            && movement_bps.is_some_and(|v| v >= self.minimum_price_move_bps)
    }

    /// # Errors
    /// Rejects missing endpoints, embedded credentials and unbounded budgets.
    pub fn validate(&self) -> Result<()> {
        if self.mode != SignalMode::Yellowstone {
            let Some(url) = self.entry_url.as_ref() else {
                bail!("SEARCHER_SHRED_ENTRY_URL is required in shred modes");
            };
            let url = reqwest::Url::parse(url)
                .map_err(|_| anyhow::anyhow!("invalid Entry endpoint [redacted]"))?;
            if !matches!(url.scheme(), "http" | "https")
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                bail!("Entry endpoint must use HTTP(S), without embedded credentials or query");
            }
        }
        if self.minimum_trade_quote_lamports == 0
            || self.minimum_price_move_bps == 0
            || self.max_age.is_zero()
            || self.max_age > Duration::from_secs(10)
            || self.state_max_age.is_zero()
            || self.state_max_age > Duration::from_secs(10)
            || !(1..=1024).contains(&self.queue_capacity)
            || !(16..=4096).contains(&self.cache_capacity)
            || !(1..=1024).contains(&self.max_visited_bins)
        {
            bail!("invalid bounded Entry age, cache, queue or bin budget");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_compact_buy_has_independent_default_off_permission() {
        for mode in [SignalMode::Shadow, SignalMode::Early] {
            assert!(!router_early_allowlist(mode, None)
                .unwrap()
                .contains(&RouterProfile::PumpBuyExactQuoteV2));
            assert!(
                !router_early_allowlist(mode, Some("pump-sell-v2,axiom-pump-buy"))
                    .unwrap()
                    .contains(&RouterProfile::PumpBuyExactQuoteV2)
            );
            assert_eq!(
                router_early_allowlist(mode, Some("pump-buy-exact-quote-v2")).unwrap(),
                BTreeSet::from([RouterProfile::PumpBuyExactQuoteV2])
            );
        }
        assert!(
            router_early_allowlist(SignalMode::Yellowstone, Some("pump-buy-exact-quote-v2"))
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn router_rollout_is_default_off_strict_and_isolated_from_yellowstone() {
        for mode in [SignalMode::Shadow, SignalMode::Early] {
            for empty in [None, Some(""), Some(" ")] {
                assert!(router_early_allowlist(mode, empty).unwrap().is_empty());
            }
            let profiles = router_early_allowlist(
                mode,
                Some("pump-app-sell, axiom-pump-sell,jupiter-pump-v2"),
            )
            .unwrap();
            assert_eq!(profiles.len(), 3);
            assert!(!profiles.contains(&RouterProfile::AxiomPumpBuy));
            assert!(!profiles.contains(&RouterProfile::JupiterPumpSplitBuy));
            assert!(!profiles.contains(&RouterProfile::StbotPumpSell));
            assert!(!profiles.contains(&RouterProfile::PumpSellV2));
            assert!(!profiles.contains(&RouterProfile::JupiterPumpFeeSell));
            assert!(!profiles.contains(&RouterProfile::PumpIsolatedBuy));
            assert!(!profiles.contains(&RouterProfile::OkxPumpSplitSell));
            assert!(!profiles.contains(&RouterProfile::JupiterPumpParallelBuy));
            assert!(!profiles.contains(&RouterProfile::PumpAppLimitSell));
            assert!(!profiles.contains(&RouterProfile::AxiomPumpExtendedBuy));
            assert_eq!(
                router_early_allowlist(mode, Some("axiom-pump-extended-buy")).unwrap(),
                BTreeSet::from([RouterProfile::AxiomPumpExtendedBuy])
            );
            assert_eq!(
                router_early_allowlist(mode, Some("pump-app-limit-sell")).unwrap(),
                BTreeSet::from([RouterProfile::PumpAppLimitSell])
            );
            assert_eq!(
                router_early_allowlist(mode, Some("jupiter-pump-parallel-buy")).unwrap(),
                BTreeSet::from([RouterProfile::JupiterPumpParallelBuy])
            );
            let all = "pump-app-sell,axiom-pump-sell,jupiter-pump-v2,axiom-pump-buy,jupiter-pump-split-buy,stbot-pump-sell,pump-sell-v2,jupiter-pump-fee-sell,pump-isolated-buy,okx-pump-split-sell";
            assert_eq!(router_early_allowlist(mode, Some(all)).unwrap().len(), 10);
            assert_eq!(
                router_early_allowlist(mode, Some("jupiter-pump-split-buy,stbot-pump-sell"))
                    .unwrap(),
                BTreeSet::from([
                    RouterProfile::JupiterPumpSplitBuy,
                    RouterProfile::StbotPumpSell
                ])
            );
            assert_eq!(
                router_early_allowlist(mode, Some("axiom-pump-buy")).unwrap(),
                BTreeSet::from([RouterProfile::AxiomPumpBuy])
            );
            for invalid in [
                "all",
                "Pump-app-sell",
                "pump-app-sell,",
                "pump-app-sell,pump-app-sell",
                &"x".repeat(257),
            ] {
                assert!(router_early_allowlist(mode, Some(invalid)).is_err());
                assert!(
                    router_early_allowlist(SignalMode::Yellowstone, Some(invalid))
                        .unwrap()
                        .is_empty()
                );
            }
        }
    }
    #[test]
    fn modes_are_exclusive_and_unknown_values_fail() {
        assert_eq!(
            "yellowstone".parse::<SignalMode>().unwrap(),
            SignalMode::Yellowstone
        );
        assert_eq!(
            "shred-shadow".parse::<SignalMode>().unwrap(),
            SignalMode::Shadow
        );
        assert_eq!(
            "shred-early".parse::<SignalMode>().unwrap(),
            SignalMode::Early
        );
        assert!("yellowstone,shred-early".parse::<SignalMode>().is_err());
        assert!("".parse::<SignalMode>().is_err());
        assert!(!SignalMode::Yellowstone.publishes_predictions());
        assert!(!SignalMode::Shadow.publishes_predictions());
        assert!(SignalMode::Early.publishes_predictions());
    }
    #[test]
    fn amount_setting_default_bounds_empty_and_yellowstone_isolation() {
        assert_eq!(
            minimum_trade_quote(SignalMode::Early, None, 50_000_000).unwrap(),
            50_000_000
        );
        for value in ["", "0", "-1", "5SOL", "18446744073709551616"] {
            assert!(minimum_trade_quote(SignalMode::Early, Some(value), 50_000_000).is_err());
            assert_eq!(
                minimum_trade_quote(SignalMode::Yellowstone, Some(value), 50_000_000).unwrap(),
                50_000_000
            );
        }
        assert_eq!(
            minimum_trade_quote(SignalMode::Shadow, Some("1"), 50_000_000).unwrap(),
            1
        );
        assert_eq!(
            minimum_trade_quote(SignalMode::Early, Some("18446744073709551615"), 50_000_000)
                .unwrap(),
            u64::MAX
        );
    }
    #[test]
    fn amount_comparison_is_inclusive_and_checked_in_integer_units() {
        assert!(!amount_admitted(4_999_999_999, 5_000_000_000));
        assert!(amount_admitted(5_000_000_000, 5_000_000_000));
        assert!(amount_admitted(5_000_000_001, 5_000_000_000));
        assert!(amount_admitted(u64::MAX, u64::MAX));
        assert!(!amount_admitted(u64::MAX, 0));
    }
    #[test]
    fn movement_override_inherits_but_explicit_bad_values_are_not_defaults() {
        for mode in [SignalMode::Shadow, SignalMode::Early] {
            assert_eq!(minimum_price_move(mode, None, 321).unwrap(), 321);
            assert_eq!(minimum_price_move(mode, Some("100"), 321).unwrap(), 100);
            for value in ["", "0", "-1", "1%", "4294967296"] {
                assert!(minimum_price_move(mode, Some(value), 321).is_err());
                assert_eq!(
                    minimum_price_move(SignalMode::Yellowstone, Some(value), 321).unwrap(),
                    321
                );
            }
        }
    }
}

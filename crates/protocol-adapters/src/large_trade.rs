//! Nominal intent valuation from a qualified immutable cohort, never a fill/profit quote.
use crate::{
    impact::{ImpactError, ImpactFailure, PredictedImpact, SwapIntent},
    impact_layout, meteora, pump, AccountSnapshot,
};
use arb_contracts::{Address, TradeValuation, TriggerVenue};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum TargetIntent {
    Direct(SwapIntent),
    Routed(Box<RoutedIntent>),
}

#[derive(Clone, Debug)]
pub struct RoutedIntent(pub(crate) PoolIntent);

#[derive(Clone, Debug)]
pub(crate) struct PoolIntent {
    pub pool: Address,
    pub venue: TriggerVenue,
    pub mints: [Address; 2],
    pub vaults: [Address; 2],
    pub programs: [Address; 2],
    pub input_index: usize,
    pub amount: u64,
    pub amount_is_output: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NominalTrade {
    pub pool: Address,
    pub venue: TriggerVenue,
    pub target_mint: Address,
    pub is_buy: bool,
    pub quote_lamports: u64,
    pub valuation: TradeValuation,
}

/// Minimal proactive identity/mark-price cohort for Entry amount admission.
#[must_use]
pub fn pump_intent_dependencies(pool: &pump::PumpPoolSnapshot) -> Vec<Address> {
    vec![
        pool.address,
        pool.base_mint,
        pool.quote_mint,
        pool.base_vault,
        pool.quote_vault,
    ]
}

impl From<SwapIntent> for TargetIntent {
    fn from(intent: SwapIntent) -> Self {
        Self::Direct(intent)
    }
}
impl TargetIntent {
    fn descriptor(&self) -> Result<PoolIntent, ImpactError> {
        match self {
            Self::Direct(v) => v.pool_intent(),
            Self::Routed(v) => Ok(v.0.clone()),
        }
    }
    #[must_use]
    pub fn pool(&self) -> Address {
        match self {
            Self::Direct(v) => v.pool(),
            Self::Routed(v) => v.0.pool,
        }
    }
    /// Pricing identity/state only. No fee config, target bitmap or full-fill Bin walk.
    #[must_use]
    pub fn dependencies(&self) -> Vec<Address> {
        self.descriptor()
            .map_or_else(|_| vec![self.pool()], |p| p.dependencies())
    }
    /// # Errors
    /// Unknown pool layouts cannot identify an active price Bin.
    pub fn valuation_dependencies(
        &self,
        accounts: &[AccountSnapshot],
    ) -> Result<Vec<Address>, ImpactError> {
        let p = self.descriptor()?;
        let mut keys = p.dependencies();
        if p.venue == TriggerVenue::Meteora && p.mints[p.input_index] != wsol() {
            let pair = meteora::parse_pair(
                accounts
                    .iter()
                    .find(|a| a.address == p.pool)
                    .ok_or(ImpactError::State)?,
            )
            .map_err(|_| ImpactError::State)?;
            keys.push(meteora::bin_array_address(
                p.pool,
                meteora::bin_array_index(pair.active_id),
            ));
        }
        keys.sort_unstable();
        keys.dedup();
        Ok(keys)
    }
    /// # Errors
    /// Missing/inconsistent state, unknown extensions and arithmetic failures stay Unknown.
    pub fn nominal(&self, accounts: &[AccountSnapshot]) -> Result<NominalTrade, ImpactError> {
        self.descriptor()?.nominal(accounts)
    }
    /// Retained impact diagnostics/tests; routed intents are not full target simulation.
    /// # Errors
    /// Routed/unsupported targets are not assigned fabricated impact estimates.
    pub fn predict_detailed(
        &self,
        accounts: &[AccountSnapshot],
        timestamp: i64,
        bins: usize,
    ) -> Result<PredictedImpact, ImpactFailure> {
        match self {
            Self::Direct(v) => v.predict_detailed(accounts, timestamp, bins),
            Self::Routed(_) => Err(ImpactError::Unsupported.into()),
        }
    }
}
impl PoolIntent {
    fn dependencies(&self) -> Vec<Address> {
        let mut keys = vec![
            self.pool,
            self.mints[0],
            self.mints[1],
            self.vaults[0],
            self.vaults[1],
        ];
        keys.sort_unstable();
        keys.dedup();
        keys
    }
    fn nominal(&self, accounts: &[AccountSnapshot]) -> Result<NominalTrade, ImpactError> {
        let map = accounts
            .iter()
            .map(|a| (a.address, a))
            .collect::<BTreeMap<_, _>>();
        let get = |key| map.get(&key).copied().ok_or(ImpactError::State);
        if self.input_index > 1 || self.amount == 0 || self.mints[0] == self.mints[1] {
            return Err(ImpactError::Unsupported);
        }
        let quote_index = self
            .mints
            .iter()
            .position(|m| *m == wsol())
            .ok_or(ImpactError::Unsupported)?;
        for i in 0..2 {
            let mint = get(self.mints[i])?;
            crate::impact::validate_mint(mint)?;
            if mint.owner != self.programs[i] || get(self.vaults[i])?.owner != mint.owner {
                return Err(ImpactError::State);
            }
        }
        let is_buy = self.input_index == quote_index;
        let (price_num, price_den) = match self.venue {
            TriggerVenue::Pump => {
                let pool = pump::parse_pool(get(self.pool)?).map_err(|_| ImpactError::State)?;
                if quote_index != 1
                    || pool.base_mint != self.mints[0]
                    || pool.quote_mint != self.mints[1]
                    || pool.base_vault != self.vaults[0]
                    || pool.quote_vault != self.vaults[1]
                {
                    return Err(ImpactError::State);
                }
                let base =
                    crate::impact::vault_amount(get(self.vaults[0])?, self.mints[0], self.pool)?;
                let quote =
                    crate::impact::vault_amount(get(self.vaults[1])?, self.mints[1], self.pool)?;
                (
                    u128::from(quote)
                        .checked_add(u128::from(pool.virtual_quote_reserves))
                        .ok_or(ImpactError::Arithmetic)?,
                    u128::from(base),
                )
            }
            TriggerVenue::Meteora => {
                let account = get(self.pool)?;
                let pair = meteora::parse_pair(account).map_err(|_| ImpactError::State)?;
                if [pair.token_x_mint, pair.token_y_mint] != self.mints
                    || [pair.reserve_x, pair.reserve_y] != self.vaults
                    || account.data.get(82) != Some(&0)
                {
                    return Err(ImpactError::State);
                }
                // Validate reserve identities/extensions even for a declared WSOL input.
                for i in 0..2 {
                    crate::impact::vault_amount(get(self.vaults[i])?, self.mints[i], self.pool)?;
                }
                if is_buy {
                    (1, 1)
                } else {
                    let index = meteora::bin_array_index(pair.active_id);
                    let array = get(meteora::bin_array_address(self.pool, index))?;
                    let parsed = meteora::parse_bin_array(array).map_err(|_| ImpactError::State)?;
                    if parsed.lb_pair != self.pool || parsed.index != index {
                        return Err(ImpactError::State);
                    }
                    let price =
                        impact_layout::parse_bin_for_id(&array.data, pair.active_id, index)?
                            .price_q64;
                    if quote_index == 1 {
                        (price, 1_u128 << 64)
                    } else {
                        (1_u128 << 64, price)
                    }
                }
            }
        };
        if price_num == 0 || price_den == 0 {
            return Err(ImpactError::State);
        }
        let valuation = if self.amount_is_output {
            TradeValuation::LocalTokenOutput
        } else if is_buy {
            TradeValuation::DeclaredWsolInput
        } else {
            TradeValuation::LocalTokenInput
        };
        let quote_lamports = if valuation == TradeValuation::DeclaredWsolInput {
            self.amount
        } else {
            floor_value(self.amount, price_num, price_den)?
        };
        Ok(NominalTrade {
            pool: self.pool,
            venue: self.venue,
            target_mint: self.mints[1 - quote_index],
            is_buy,
            quote_lamports,
            valuation,
        })
    }
}
/// Checked conservative floor. A small value may legitimately round to zero.
/// # Errors
/// Overflow or a zero denominator cannot produce a threshold decision.
pub fn floor_value(amount: u64, numerator: u128, denominator: u128) -> Result<u64, ImpactError> {
    if denominator == 0 {
        return Err(ImpactError::Arithmetic);
    }
    u64::try_from(
        u128::from(amount)
            .checked_mul(numerator)
            .ok_or(ImpactError::Arithmetic)?
            / denominator,
    )
    .map_err(|_| ImpactError::Arithmetic)
}
pub(crate) fn wsol() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .expect("pinned WSOL")
}

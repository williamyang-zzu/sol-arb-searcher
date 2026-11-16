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
pub struct RoutedIntent(
    pub(crate) PoolIntent,
    pub(crate) Option<SwapIntent>,
    pub(crate) Option<RouterProfile>,
);

/// Newly evidenced input profiles have independent, default-off early admission.
/// These identifiers are local metadata, never Trigger/Monitor wire fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RouterProfile {
    PumpAppSell,
    AxiomPumpSell,
    JupiterPumpV2,
    AxiomPumpBuy,
    JupiterPumpSplitBuy,
    StbotPumpSell,
    PumpSellV2,
    JupiterPumpFeeSell,
    PumpIsolatedBuy,
    OkxPumpSplitSell,
    JupiterPumpParallelBuy,
    PumpAppLimitSell,
    AxiomPumpExtendedBuy,
    PumpBuyExactQuoteV2,
}

impl RouterProfile {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PumpAppSell => "pump-app-sell",
            Self::AxiomPumpSell => "axiom-pump-sell",
            Self::JupiterPumpV2 => "jupiter-pump-v2",
            Self::AxiomPumpBuy => "axiom-pump-buy",
            Self::JupiterPumpSplitBuy => "jupiter-pump-split-buy",
            Self::StbotPumpSell => "stbot-pump-sell",
            Self::PumpSellV2 => "pump-sell-v2",
            Self::JupiterPumpFeeSell => "jupiter-pump-fee-sell",
            Self::PumpIsolatedBuy => "pump-isolated-buy",
            Self::OkxPumpSplitSell => "okx-pump-split-sell",
            Self::JupiterPumpParallelBuy => "jupiter-pump-parallel-buy",
            Self::PumpAppLimitSell => "pump-app-limit-sell",
            Self::AxiomPumpExtendedBuy => "axiom-pump-extended-buy",
            Self::PumpBuyExactQuoteV2 => "pump-buy-exact-quote-v2",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pump-app-sell" => Some(Self::PumpAppSell),
            "axiom-pump-sell" => Some(Self::AxiomPumpSell),
            "jupiter-pump-v2" => Some(Self::JupiterPumpV2),
            "axiom-pump-buy" => Some(Self::AxiomPumpBuy),
            "jupiter-pump-split-buy" => Some(Self::JupiterPumpSplitBuy),
            "stbot-pump-sell" => Some(Self::StbotPumpSell),
            "pump-sell-v2" => Some(Self::PumpSellV2),
            "jupiter-pump-fee-sell" => Some(Self::JupiterPumpFeeSell),
            "pump-isolated-buy" => Some(Self::PumpIsolatedBuy),
            "okx-pump-split-sell" => Some(Self::OkxPumpSplitSell),
            "jupiter-pump-parallel-buy" => Some(Self::JupiterPumpParallelBuy),
            "pump-app-limit-sell" => Some(Self::PumpAppLimitSell),
            "axiom-pump-extended-buy" => Some(Self::AxiomPumpExtendedBuy),
            "pump-buy-exact-quote-v2" => Some(Self::PumpBuyExactQuoteV2),
            _ => None,
        }
    }
}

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
    #[must_use]
    pub fn router_profile(&self) -> Option<RouterProfile> {
        match self {
            Self::Direct(_) => None,
            Self::Routed(value) => value.2,
        }
    }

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
    /// Complete static protocol cohort; dynamic DLMM coverage is added below.
    #[must_use]
    pub fn prediction_dependencies(&self) -> Vec<Address> {
        match self {
            Self::Direct(v) => v.dependencies(),
            Self::Routed(v) => {
                v.1.as_ref()
                    .map_or_else(|| v.0.dependencies(), SwapIntent::dependencies)
            }
        }
    }
    /// Plan a finite symmetric Bin window in advance; missing accounts never trigger RPC here.
    /// # Errors
    /// Invalid pool layout, excessive budget or index overflow stays Unknown.
    pub fn impact_dependencies(
        &self,
        accounts: &[AccountSnapshot],
        bins: usize,
    ) -> Result<Vec<Address>, ImpactError> {
        let p = self.descriptor()?;
        let mut keys = self.prediction_dependencies();
        if p.venue == TriggerVenue::Meteora {
            let pair = meteora::parse_pair(
                accounts
                    .iter()
                    .find(|a| a.address == p.pool)
                    .ok_or(ImpactError::State)?,
            )
            .map_err(|_| ImpactError::State)?;
            keys.extend(meteora_prediction_dependencies(&pair, bins)?);
        }
        keys.sort_unstable();
        keys.dedup();
        Ok(keys)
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
    /// Missing projections/unsupported targets are not assigned fabricated estimates.
    pub fn predict_detailed(
        &self,
        accounts: &[AccountSnapshot],
        timestamp: i64,
        bins: usize,
    ) -> Result<PredictedImpact, ImpactFailure> {
        match self {
            Self::Direct(v) => v.predict_detailed(accounts, timestamp, bins),
            Self::Routed(v) => {
                let prediction =
                    v.1.as_ref()
                        .ok_or(ImpactError::Unsupported)?
                        .predict_detailed(accounts, timestamp, bins)?;
                if matches!(
                    v.2,
                    Some(
                        RouterProfile::JupiterPumpV2
                            | RouterProfile::AxiomPumpBuy
                            | RouterProfile::AxiomPumpExtendedBuy
                            | RouterProfile::PumpBuyExactQuoteV2
                            | RouterProfile::JupiterPumpSplitBuy
                            | RouterProfile::JupiterPumpParallelBuy
                            | RouterProfile::PumpIsolatedBuy
                    )
                ) {
                    crate::router::compat::normalize_buy_quote(prediction, accounts, v.0.amount)
                        .map_err(Into::into)
                } else {
                    Ok(prediction)
                }
            }
        }
    }
}
/// Bounded per-pool target coverage, shared by proactive preparation and event hints.
/// # Errors
/// Budgets and signed bin arithmetic are checked; no partial truncated cohort is returned.
pub fn meteora_prediction_dependencies(
    pair: &meteora::MeteoraPairSnapshot,
    bins: usize,
) -> Result<Vec<Address>, ImpactError> {
    let distance = i32::try_from(bins)
        .ok()
        .filter(|b| (1..=1024).contains(b))
        .ok_or(ImpactError::Coverage)?;
    let low = pair
        .active_id
        .checked_sub(distance)
        .ok_or(ImpactError::Arithmetic)?;
    let high = pair
        .active_id
        .checked_add(distance)
        .ok_or(ImpactError::Arithmetic)?;
    let mut keys = vec![
        pair.address,
        pair.token_x_mint,
        pair.token_y_mint,
        pair.reserve_x,
        pair.reserve_y,
    ];
    let first = meteora::bin_array_index(low);
    let last = meteora::bin_array_index(high);
    for index in first..=last {
        keys.push(meteora::bin_array_address(pair.address, index));
    }
    if first < -512 || last > 511 {
        keys.push(meteora::bitmap_extension_address(pair.address));
    }
    Ok(keys)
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

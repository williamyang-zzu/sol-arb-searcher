//! Bounded, on-demand preparation of execution accounts for warm candidates.

use std::collections::{BTreeMap, HashMap};

use anyhow::{anyhow, Context, Result};
use arb_contracts::{Address, CandidateKey};
use arb_protocol_adapters::{
    meteora::{self, BinArraySnapshot, BitmapExtensionSnapshot, MeteoraPairSnapshot},
    pump::{self, PumpPoolSnapshot},
    token,
};

use crate::{
    coverage::{self, CoveragePlan, CoveragePolicy},
    rpc::RpcReconciler,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PairMaterializationRef {
    pub address: Address,
    pub swap_count_1m: u64,
}

/// Identifies the bounded pool set that may satisfy one materialization.
///
/// Pump-triggered events keep their Pump pool fixed while allowing the
/// materializer to reject reserve-ineligible Meteora pools before selecting one route.
/// Meteora-triggered and historical routes remain exact.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum MaterializationScope {
    Exact(CandidateKey),
    PumpAnchored {
        target_mint: Address,
        pump_pool: Address,
    },
}

impl MaterializationScope {
    #[must_use]
    pub fn target_mint(self) -> Address {
        match self {
            Self::Exact(key) => key.target_mint,
            Self::PumpAnchored { target_mint, .. } => target_mint,
        }
    }

    #[must_use]
    pub fn pump_pool(self) -> Address {
        match self {
            Self::Exact(key) => key.pump_pool,
            Self::PumpAnchored { pump_pool, .. } => pump_pool,
        }
    }

    #[must_use]
    pub fn accepts(self, key: CandidateKey) -> bool {
        match self {
            Self::Exact(expected) => key == expected,
            Self::PumpAnchored {
                target_mint,
                pump_pool,
            } => key.target_mint == target_mint && key.pump_pool == pump_pool,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaterializationRequest {
    pub scope: MaterializationScope,
    pub meteora_pairs: Vec<PairMaterializationRef>,
    pub min_context_slot: u64,
}

impl MaterializationRequest {
    /// Refresh an already admitted concrete route, without reselecting a pool
    /// that the activation preflight just excluded. This is not an event gate.
    pub fn retain_context_pair(&mut self, key: CandidateKey) {
        self.meteora_pairs
            .retain(|pair| self.scope.accepts(key) && pair.address == key.meteora_pool);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaterializedRoute {
    pub target_mint: Address,
    pub target_token_program: Address,
    pub pump: PumpPoolSnapshot,
    pub meteora_pair: MeteoraPairSnapshot,
    pub reserve_x_amount: u64,
    pub reserve_y_amount: u64,
    pub bin_arrays: BTreeMap<i64, BinArraySnapshot>,
    pub bitmap_extension: Option<BitmapExtensionSnapshot>,
    pub coverage: CoveragePlan,
    pub context_slot: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MaterializationDiagnostics {
    pub pair_references: usize,
    pub incompatible_pairs: usize,
    pub missing_reserve_accounts: usize,
    pub empty_reserve_pairs: usize,
    pub empty_quote_window_pairs: usize,
    pub invalid_fee_pairs: usize,
}

#[derive(Debug)]
pub struct MaterializationOutcome {
    pub local_epoch: Option<u64>,
    pub route: MaterializedRoute,
    pub diagnostics: MaterializationDiagnostics,
}

/// Address-free failure categories for operational diagnostics. These classes
/// deliberately exclude endpoint details, account addresses, and raw errors.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum MaterializationFailureClass {
    LocalStateUnavailable,
    RpcMinContextSlot,
    RpcRateLimited,
    RpcTimeout,
    RpcTransport,
    RpcResponse,
    RpcOther,
    PumpAccount,
    PumpRelationship,
    TargetMint,
    UnsupportedTokenProgram,
    NoMeteoraPair,
    AllMeteoraPoolsHaveEmptyReserve,
    AllMeteoraPoolsHaveEmptyQuoteWindow,
    NoUsableMeteoraPool,
    BitmapExtensionUnavailable,
    MissingRequiredBinArray,
    NoInitializedBinArrayInQuoteWindow,
    NoKnownBinArray,
    CoveragePolicyBudget,
    CoverageExecutorCapability,
    InvalidBinLiquidityState,
    Other,
}

#[must_use]
pub fn classify_failure(error: &anyhow::Error) -> MaterializationFailureClass {
    let message = format!("{error:#}");
    if error
        .downcast_ref::<crate::prewarm::cache::MissingDependencies>()
        .is_some()
        || message.contains("local view before event fence")
    {
        MaterializationFailureClass::LocalStateUnavailable
    } else if message.contains("RPC error -32016") || message.contains("minimum context slot") {
        MaterializationFailureClass::RpcMinContextSlot
    } else if message.contains("HTTP 429") || message.contains("RPC error 429") {
        MaterializationFailureClass::RpcRateLimited
    } else if message.contains("transport failed (timeout/") {
        MaterializationFailureClass::RpcTimeout
    } else if message.contains("transport failed") {
        MaterializationFailureClass::RpcTransport
    } else if message.contains("response failed") || message.contains("response is missing") {
        MaterializationFailureClass::RpcResponse
    } else if message.contains("RPC error") || message.contains("returned HTTP") {
        MaterializationFailureClass::RpcOther
    } else if message.contains("Pump pool account is missing")
        || message.contains("Pump pool is incompatible")
    {
        MaterializationFailureClass::PumpAccount
    } else if message.contains("Pump relationship changed") {
        MaterializationFailureClass::PumpRelationship
    } else if message.contains("target mint account is missing") {
        MaterializationFailureClass::TargetMint
    } else if message.contains("unsupported token program") {
        MaterializationFailureClass::UnsupportedTokenProgram
    } else if message.contains("no Meteora pair reference") {
        MaterializationFailureClass::NoMeteoraPair
    } else if message.contains("all compatible Meteora pools have an empty reserve") {
        MaterializationFailureClass::AllMeteoraPoolsHaveEmptyReserve
    } else if message.contains("all compatible Meteora pools have an empty quote window") {
        MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow
    } else if message.contains("no reserve-eligible compatible Meteora pool") {
        MaterializationFailureClass::NoUsableMeteoraPool
    } else if message.contains("Bin liquidity state is incomplete") {
        MaterializationFailureClass::InvalidBinLiquidityState
    } else if message.contains("BitmapExtensionUnavailable") {
        MaterializationFailureClass::BitmapExtensionUnavailable
    } else if message.contains("MissingRequiredBinArray") {
        MaterializationFailureClass::MissingRequiredBinArray
    } else if message.contains("NoInitializedBinArrayInQuoteWindow") {
        MaterializationFailureClass::NoInitializedBinArrayInQuoteWindow
    } else if message.contains("NoKnownBinArray") {
        MaterializationFailureClass::NoKnownBinArray
    } else if message.contains("ExceedsPolicyBudget") {
        MaterializationFailureClass::CoveragePolicyBudget
    } else if message.contains("ExceedsExecutorCapability") {
        MaterializationFailureClass::CoverageExecutorCapability
    } else {
        MaterializationFailureClass::Other
    }
}

/// Materializes one warm Token without performing a price or profit quote.
/// Material activation sets `check_output_liquidity`; background revisions and
/// historical compatibility retain their existing prefix-only preparation.
///
/// # Errors
///
/// Fails closed when relationships changed, public accounts are incomplete,
/// all Meteora pools are unusable/reserve-ineligible, or complete bounded `BinArray`
/// coverage cannot be assembled.
#[allow(clippy::similar_names, clippy::too_many_lines)] // Keep the fail-closed staged fetch visible.
pub async fn materialize(
    rpc: &RpcReconciler,
    request: &MaterializationRequest,
    policy: CoveragePolicy,
    check_output_liquidity: bool,
) -> Result<MaterializationOutcome> {
    materialize_from(
        AccountReader::Rpc(rpc),
        request,
        policy,
        check_output_liquidity,
    )
    .await
}

/// Shared validation for ordinary RPC and an immutable complete local view.
/// The local variant has no RPC handle and cannot accidentally hydrate on a miss.
pub enum AccountReader<'a> {
    Rpc(&'a RpcReconciler),
    Local(&'a crate::prewarm::cache::LocalView),
    TracingLocal {
        view: &'a crate::prewarm::cache::LocalView,
        requested: &'a std::sync::Mutex<std::collections::BTreeSet<Address>>,
    },
}
impl AccountReader<'_> {
    async fn accounts(
        &self,
        keys: Vec<Address>,
        prefix: Option<usize>,
        minimum: Option<u64>,
    ) -> Result<(u64, Vec<arb_protocol_adapters::AccountSnapshot>)> {
        match self {
            Self::Rpc(rpc) => rpc.accounts(keys, prefix, minimum).await,
            Self::Local(view) => view.accounts(&keys, minimum),
            Self::TracingLocal { view, requested } => {
                requested.lock().expect("prewarm read trace").extend(&keys);
                view.accounts(&keys, minimum)
            }
        }
    }
    async fn account_owner(&self, address: Address) -> Result<Option<Address>> {
        match self {
            Self::Rpc(rpc) => rpc.account_owner(address).await,
            Self::TracingLocal { view, requested } => {
                requested
                    .lock()
                    .expect("prewarm read trace")
                    .insert(address);
                Ok(view.accounts(&[address], None)?.1.first().map(|a| a.owner))
            }
            Self::Local(view) => Ok(view.accounts(&[address], None)?.1.first().map(|a| a.owner)),
        }
    }
}

/// # Errors
/// Uses the same protocol, relationship, output-window and coverage checks for both sources.
#[allow(clippy::similar_names, clippy::too_many_lines)]
pub async fn materialize_from(
    rpc: AccountReader<'_>,
    request: &MaterializationRequest,
    policy: CoveragePolicy,
    check_output_liquidity: bool,
) -> Result<MaterializationOutcome> {
    if request.meteora_pairs.is_empty() {
        return Err(anyhow!("warm route has no Meteora pair reference"));
    }
    let mut context_slot = request.min_context_slot;
    // Liquidity preflight deliberately comes before Pump, mint-owner and
    // support-account hydration. Dead Meteora pools are excluded before the
    // more expensive BinArray/bitmap path, while the compact universe remains
    // free of dynamic reserve state.
    let pair_addresses = request
        .meteora_pairs
        .iter()
        .map(|pair| pair.address)
        .collect();
    let (slot, pair_accounts) = rpc
        .accounts(
            pair_addresses,
            Some(meteora::LB_PAIR_PREFIX_LEN),
            Some(request.min_context_slot),
        )
        .await?;
    context_slot = context_slot.max(slot);
    let mut diagnostics = MaterializationDiagnostics {
        pair_references: request.meteora_pairs.len(),
        ..MaterializationDiagnostics::default()
    };
    let activity: HashMap<_, _> = request
        .meteora_pairs
        .iter()
        .map(|pair| (pair.address, pair.swap_count_1m))
        .collect();
    let mut pairs = Vec::new();
    for account in &pair_accounts {
        let Ok(pair) = meteora::parse_pair(account) else {
            diagnostics.incompatible_pairs = diagnostics.incompatible_pairs.saturating_add(1);
            continue;
        };
        if target_mint_for_pair(&pair) != Some(request.scope.target_mint())
            || !activity.contains_key(&pair.address)
        {
            diagnostics.incompatible_pairs = diagnostics.incompatible_pairs.saturating_add(1);
            continue;
        }
        pairs.push(pair);
    }

    let reserve_addresses: Vec<_> = pairs
        .iter()
        .flat_map(|pair| [pair.reserve_x, pair.reserve_y])
        .collect();
    let (slot, reserve_accounts) = rpc
        .accounts(
            reserve_addresses,
            Some(token::TOKEN_ACCOUNT_AMOUNT_PREFIX_LEN),
            Some(request.min_context_slot),
        )
        .await?;
    context_slot = context_slot.max(slot);
    let reserve_accounts: HashMap<_, _> = reserve_accounts
        .iter()
        .map(|account| (account.address, account))
        .collect();

    let compatible_pair_count = pairs.len();
    let mut selectable = Vec::new();
    for pair in pairs {
        let Some(reserve_x) = reserve_accounts.get(&pair.reserve_x) else {
            diagnostics.missing_reserve_accounts =
                diagnostics.missing_reserve_accounts.saturating_add(1);
            continue;
        };
        let Some(reserve_y) = reserve_accounts.get(&pair.reserve_y) else {
            diagnostics.missing_reserve_accounts =
                diagnostics.missing_reserve_accounts.saturating_add(1);
            continue;
        };
        let (Ok(reserve_x_amount), Ok(reserve_y_amount)) = (
            token::token_account_amount(reserve_x),
            token::token_account_amount(reserve_y),
        ) else {
            diagnostics.missing_reserve_accounts =
                diagnostics.missing_reserve_accounts.saturating_add(1);
            continue;
        };
        // Reserve eligibility is a property of this pool, not of the Token. Keep trying
        // the mint's remaining Meteora pools.
        if pool_has_empty_reserve(reserve_x_amount, reserve_y_amount) {
            diagnostics.empty_reserve_pairs = diagnostics.empty_reserve_pairs.saturating_add(1);
            continue;
        }
        if coverage::current_quote_window_definitely_empty(&pair) {
            diagnostics.empty_quote_window_pairs =
                diagnostics.empty_quote_window_pairs.saturating_add(1);
            continue;
        }
        let Ok(fee_rate) = pair.fee_parameters.total_rate() else {
            diagnostics.invalid_fee_pairs = diagnostics.invalid_fee_pairs.saturating_add(1);
            continue;
        };
        selectable.push(SelectablePair {
            swap_count_1m: activity.get(&pair.address).copied().unwrap_or_default(),
            pair,
            reserve_x_amount,
            reserve_y_amount,
            fee_rate,
        });
    }
    if selectable.is_empty()
        && compatible_pair_count > 0
        && diagnostics.empty_reserve_pairs == compatible_pair_count
    {
        return Err(anyhow!(
            "all compatible Meteora pools have an empty reserve"
        ));
    }
    if selectable.is_empty()
        && compatible_pair_count > 0
        && diagnostics.empty_quote_window_pairs + diagnostics.empty_reserve_pairs
            == compatible_pair_count
    {
        return Err(anyhow!(
            "all compatible Meteora pools have an empty quote window"
        ));
    }
    if selectable.is_empty() {
        return Err(anyhow!(
            "no reserve-eligible compatible Meteora pool could be materialized"
        ));
    }
    // Hydrate only the preferred pool, then its next eligible alternative if
    // that pool's actual directional window is definitely empty. No all-market
    // preload, profit quote, input-size estimate or permanent pool exclusion.
    selectable.sort_by(compare_pairs);
    let mut prepared = None;
    for mut selected in selectable {
        let mut addresses = support_addresses(&selected.pair, policy);
        if check_output_liquidity {
            // Read the Pair and Bin contents in the same small RPC batch. A
            // moved active id must not be judged against an older Pair prefix.
            addresses.push(selected.pair.address);
        }
        let (slot, support_accounts) = rpc
            .accounts(
                addresses,
                Some(if check_output_liquidity {
                    meteora::BIN_ARRAY_ACCOUNT_LEN
                } else {
                    meteora::SUPPORT_ACCOUNT_PREFIX_LEN
                }),
                Some(context_slot),
            )
            .await?;
        context_slot = context_slot.max(slot);
        let pair_account = if check_output_liquidity {
            let account = support_accounts
                .iter()
                .find(|account| account.address == selected.pair.address)
                .context("warm Meteora Bin liquidity state is incomplete")?;
            let latest = meteora::parse_pair(account)
                .context("warm Meteora Bin liquidity state is incomplete")?;
            if latest.token_x_mint != selected.pair.token_x_mint
                || latest.token_y_mint != selected.pair.token_y_mint
                || latest.reserve_x != selected.pair.reserve_x
                || latest.reserve_y != selected.pair.reserve_y
            {
                return Err(anyhow!("warm Meteora Bin liquidity state is incomplete"));
            }
            selected.pair = latest;
            Some(account)
        } else {
            None
        };
        let mut arrays = BTreeMap::new();
        let mut bitmap_extension = None;
        for account in &support_accounts {
            if let Ok(array) = meteora::parse_bin_array(account) {
                if array.lb_pair == selected.pair.address {
                    arrays.insert(array.index, array);
                }
            } else if let Ok(bitmap) = meteora::parse_bitmap_extension(account) {
                if bitmap.lb_pair == selected.pair.address {
                    bitmap_extension = Some(bitmap);
                }
            }
        }
        let coverage =
            coverage::plan(&selected.pair, bitmap_extension.as_ref(), &arrays, policy)
                .map_err(|error| anyhow!("warm Meteora coverage is incomplete: {error:?}"))?;
        if let Some(pair_account) = pair_account {
            let liquidity = meteora::current_window_liquidity(
                pair_account,
                &support_accounts,
                bitmap_extension.as_ref(),
                u32::try_from(coverage::EXECUTOR_QUOTE_VISITED_BINS_PER_DIRECTION)
                    .context("pinned Executor visit budget is invalid")?,
            )
            .context("warm Meteora Bin liquidity state is incomplete")?;
            if liquidity.is_empty() {
                diagnostics.empty_quote_window_pairs += 1;
                continue;
            }
        }
        context_slot = context_slot.max(coverage.source_slot);
        prepared = Some((selected, arrays, bitmap_extension, coverage));
        break;
    }
    let (selected, arrays, bitmap_extension, coverage) =
        prepared.context("all compatible Meteora pools have an empty quote window")?;

    let (slot, pump_accounts) = rpc
        .accounts(
            vec![request.scope.pump_pool()],
            Some(pump::POOL_PREFIX_LEN),
            Some(request.min_context_slot),
        )
        .await?;
    context_slot = context_slot.max(slot);
    let pump = pump_accounts
        .first()
        .context("warm Pump pool account is missing")
        .and_then(|account| pump::parse_pool(account).context("warm Pump pool is incompatible"))?;
    if pump.address != request.scope.pump_pool()
        || pump.base_mint != request.scope.target_mint()
        || pump.quote_mint != wsol_address()
    {
        return Err(anyhow!("warm Pump relationship changed"));
    }

    let target_token_program = rpc
        .account_owner(request.scope.target_mint())
        .await?
        .context("warm target mint account is missing")?;
    token::classify_owner(target_token_program)
        .context("warm target mint uses an unsupported token program")?;

    Ok(MaterializationOutcome {
        local_epoch: None,
        route: MaterializedRoute {
            target_mint: request.scope.target_mint(),
            target_token_program,
            pump,
            meteora_pair: selected.pair,
            reserve_x_amount: selected.reserve_x_amount,
            reserve_y_amount: selected.reserve_y_amount,
            bin_arrays: arrays,
            bitmap_extension,
            coverage,
            context_slot,
        },
        diagnostics,
    })
}

struct SelectablePair {
    pair: MeteoraPairSnapshot,
    reserve_x_amount: u64,
    reserve_y_amount: u64,
    fee_rate: u128,
    swap_count_1m: u64,
}

fn pool_has_empty_reserve(first_reserve_amount: u64, second_reserve_amount: u64) -> bool {
    // Reserve eligibility only: this does not prove executable Bin liquidity.
    first_reserve_amount == 0 || second_reserve_amount == 0
}

fn compare_pairs(left: &SelectablePair, right: &SelectablePair) -> std::cmp::Ordering {
    left.fee_rate
        .cmp(&right.fee_rate)
        .then_with(|| right.swap_count_1m.cmp(&left.swap_count_1m))
        .then_with(|| left.pair.address.cmp(&right.pair.address))
}

#[cfg(test)]
fn select_best_pair(pairs: Vec<SelectablePair>) -> Option<SelectablePair> {
    pairs.into_iter().min_by(compare_pairs)
}

pub(crate) fn support_addresses(
    pair: &MeteoraPairSnapshot,
    policy: CoveragePolicy,
) -> Vec<Address> {
    let mut addresses: Vec<_> = coverage::coverage_array_indices(pair.active_id, policy)
        .into_iter()
        .map(|index| meteora::bin_array_address(pair.address, index))
        .collect();
    if coverage::coverage_array_indices(pair.active_id, policy)
        .iter()
        .any(|index| !(-512..=511).contains(index))
    {
        addresses.push(meteora::bitmap_extension_address(pair.address));
    }
    addresses.sort_unstable();
    addresses.dedup();
    addresses
}

fn target_mint_for_pair(pair: &MeteoraPairSnapshot) -> Option<Address> {
    let wsol = wsol_address();
    if pair.token_x_mint == wsol {
        Some(pair.token_y_mint)
    } else if pair.token_y_mint == wsol {
        Some(pair.token_x_mint)
    } else {
        None
    }
}

fn wsol_address() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .expect("hard-coded WSOL mint must be valid")
}

#[cfg(test)]
mod tests {
    use arb_protocol_adapters::meteora::FeeParameters;

    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn pair(address_byte: u8, fee: u16) -> MeteoraPairSnapshot {
        MeteoraPairSnapshot {
            address: address(address_byte),
            slot: 1,
            local_sequence: 0,
            token_x_mint: address(9),
            token_y_mint: wsol_address(),
            reserve_x: address(address_byte.saturating_add(20)),
            reserve_y: address(address_byte.saturating_add(30)),
            oracle: address(address_byte.saturating_add(40)),
            active_id: 0,
            bitmap: [0; 16],
            fee_parameters: FeeParameters {
                bin_step: 1,
                base_factor: fee,
                base_fee_power_factor: 0,
                variable_fee_control: 0,
                volatility_accumulator: 0,
            },
        }
    }

    #[test]
    fn pump_anchored_scope_accepts_pool_fallback_but_exact_scope_does_not() {
        let first = CandidateKey {
            target_mint: address(1),
            pump_pool: address(2),
            meteora_pool: address(3),
        };
        let fallback = CandidateKey {
            meteora_pool: address(4),
            ..first
        };
        let anchored = MaterializationScope::PumpAnchored {
            target_mint: first.target_mint,
            pump_pool: first.pump_pool,
        };
        assert!(anchored.accepts(first));
        assert!(anchored.accepts(fallback));
        assert!(MaterializationScope::Exact(first).accepts(first));
        assert!(!MaterializationScope::Exact(first).accepts(fallback));
    }

    #[test]
    fn reserve_filter_is_pool_scoped_and_eligible_alternative_wins() {
        let zero = SelectablePair {
            pair: pair(1, 1),
            reserve_x_amount: 0,
            reserve_y_amount: 0,
            fee_rate: 1,
            swap_count_1m: 10,
        };
        let live = SelectablePair {
            pair: pair(2, 2),
            reserve_x_amount: 1,
            reserve_y_amount: 1,
            fee_rate: 2,
            swap_count_1m: 1,
        };
        let single_x = SelectablePair {
            pair: pair(3, 1),
            reserve_x_amount: 1,
            reserve_y_amount: 0,
            fee_rate: 1,
            swap_count_1m: 100,
        };
        let single_y = SelectablePair {
            pair: pair(4, 1),
            reserve_x_amount: 0,
            reserve_y_amount: 1,
            fee_rate: 1,
            swap_count_1m: 100,
        };
        let selectable: Vec<_> = [zero, single_x, single_y, live]
            .into_iter()
            .filter(|pair| !pool_has_empty_reserve(pair.reserve_x_amount, pair.reserve_y_amount))
            .collect();
        let selected = select_best_pair(selectable).unwrap();
        assert_eq!(selected.pair.address, address(2));
        assert!(pool_has_empty_reserve(0, 0));
        assert!(pool_has_empty_reserve(1, 0));
        assert!(pool_has_empty_reserve(0, 1));
        assert!(!pool_has_empty_reserve(1, 1));
        assert!(!pool_has_empty_reserve(u64::MAX, u64::MAX));
    }

    #[test]
    fn all_empty_reserve_states_leave_no_selectable_pool() {
        let selectable = [(0, 0), (1, 0), (0, 1)]
            .into_iter()
            .filter(|(x, y)| !pool_has_empty_reserve(*x, *y))
            .map(|(x, y)| SelectablePair {
                pair: pair(1, 1),
                reserve_x_amount: x,
                reserve_y_amount: y,
                fee_rate: 1,
                swap_count_1m: 1,
            })
            .collect();
        assert!(select_best_pair(selectable).is_none());
    }

    #[test]
    fn fee_precedes_activity_when_selecting_one_pool_per_token() {
        let cheap = SelectablePair {
            pair: pair(1, 1),
            reserve_x_amount: 1,
            reserve_y_amount: 1,
            fee_rate: 10,
            swap_count_1m: 1,
        };
        let active_but_expensive = SelectablePair {
            pair: pair(2, 2),
            reserve_x_amount: 1,
            reserve_y_amount: 1,
            fee_rate: 20,
            swap_count_1m: 1_000,
        };
        let selected = select_best_pair(vec![active_but_expensive, cheap]).unwrap();
        assert_eq!(selected.pair.address, address(1));
    }

    #[test]
    fn bitmap_dead_pool_is_filtered_before_fee_selection() {
        let dead = pair(1, 1);
        let mut live = pair(2, 2);
        let active_array = meteora::bin_array_index(live.active_id);
        let bit = usize::try_from(active_array + 512).unwrap();
        live.bitmap[bit / 64] |= 1_u64 << (bit % 64);

        assert!(coverage::current_quote_window_definitely_empty(&dead));
        assert!(!coverage::current_quote_window_definitely_empty(&live));

        let selected = select_best_pair(
            [
                SelectablePair {
                    pair: dead,
                    reserve_x_amount: 1,
                    reserve_y_amount: 1,
                    fee_rate: 1,
                    swap_count_1m: 100,
                },
                SelectablePair {
                    pair: live,
                    reserve_x_amount: 1,
                    reserve_y_amount: 1,
                    fee_rate: 2,
                    swap_count_1m: 1,
                },
            ]
            .into_iter()
            .filter(|pair| !coverage::current_quote_window_definitely_empty(&pair.pair))
            .collect(),
        )
        .unwrap();
        assert_eq!(selected.pair.address, address(2));
    }

    #[test]
    fn support_plan_is_bounded_to_the_coverage_window() {
        let pair = pair(1, 1);
        let addresses = support_addresses(&pair, CoveragePolicy::default());
        assert!(addresses.len() <= 4);
    }

    #[test]
    fn failure_classification_is_address_free_and_specific() {
        assert_eq!(
            classify_failure(&anyhow!("getMultipleAccounts RPC error -32016")),
            MaterializationFailureClass::RpcMinContextSlot
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "warm Meteora coverage is incomplete: MissingRequiredBinArray"
            )),
            MaterializationFailureClass::MissingRequiredBinArray
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "no reserve-eligible compatible Meteora pool could be materialized"
            )),
            MaterializationFailureClass::NoUsableMeteoraPool
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "getMultipleAccounts transport failed (timeout/other) [endpoint redacted]"
            )),
            MaterializationFailureClass::RpcTimeout
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "getMultipleAccounts returned HTTP 429 Too Many Requests"
            )),
            MaterializationFailureClass::RpcRateLimited
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "all compatible Meteora pools have an empty reserve"
            )),
            MaterializationFailureClass::AllMeteoraPoolsHaveEmptyReserve
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "all compatible Meteora pools have an empty quote window"
            )),
            MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow
        );
        assert_eq!(
            classify_failure(&anyhow!(
                "warm Meteora coverage is incomplete: NoInitializedBinArrayInQuoteWindow"
            )),
            MaterializationFailureClass::NoInitializedBinArrayInQuoteWindow
        );
    }
}

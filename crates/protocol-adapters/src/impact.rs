//! Bounded, single-instruction impact prediction. This is NOT transaction execution.
//! Missing state, unsupported extensions, failed slippage or incomplete fill is Unknown.

use crate::{impact_layout as layout, impact_math as math, meteora, pump, token, AccountSnapshot};
use arb_contracts::{Address, TriggerVenue};
use solana_pubkey::Pubkey;
use std::collections::BTreeMap;
use thiserror::Error;

pub const PUMP_BUY: [u8; 8] = [102, 6, 61, 18, 1, 218, 235, 234];
pub const PUMP_BUY_EXACT_QUOTE: [u8; 8] = [198, 46, 21, 82, 180, 217, 232, 112];
pub const PUMP_SELL: [u8; 8] = [51, 230, 133, 164, 1, 127, 131, 173];
pub const METEORA_SWAP: [u8; 8] = [248, 198, 158, 145, 225, 117, 135, 200];
pub const METEORA_SWAP2: [u8; 8] = [65, 75, 63, 76, 235, 91, 91, 136];

#[derive(Clone, Debug)]
pub struct SwapIntent {
    program: Address,
    accounts: Vec<Address>,
    discriminator: [u8; 8],
    amount: u64,
    limit: u64,
    // Only populated by the checked single-hop router adapter, not wire decoding.
    attributed_direction: Option<bool>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Error)]
pub enum ImpactError {
    #[error("unsupported-target")]
    Unsupported,
    #[error("missing-or-inconsistent-state")]
    State,
    #[error("arithmetic-or-slippage")]
    Arithmetic,
    #[error("target-coverage-incomplete")]
    Coverage,
}

/// Bounded protocol stages, without amounts, trader accounts or strategy metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub enum ImpactStage {
    Evidence,
    PumpPool,
    PumpRelationships,
    PumpMint,
    PumpBaseVault,
    PumpQuoteVault,
    PumpGlobal,
    PumpFeeConfig,
    PumpLayout,
    PumpQuote,
    MeteoraPair,
    MeteoraRelationships,
    MeteoraMintX,
    MeteoraMintY,
    MeteoraLayout,
    MeteoraBitmap,
    MeteoraArray,
    MeteoraBin,
    MeteoraQuote,
}
impl ImpactStage {
    pub const ALL: [Self; 19] = [
        Self::Evidence,
        Self::PumpPool,
        Self::PumpRelationships,
        Self::PumpMint,
        Self::PumpBaseVault,
        Self::PumpQuoteVault,
        Self::PumpGlobal,
        Self::PumpFeeConfig,
        Self::PumpLayout,
        Self::PumpQuote,
        Self::MeteoraPair,
        Self::MeteoraRelationships,
        Self::MeteoraMintX,
        Self::MeteoraMintY,
        Self::MeteoraLayout,
        Self::MeteoraBitmap,
        Self::MeteoraArray,
        Self::MeteoraBin,
        Self::MeteoraQuote,
    ];
}
#[derive(Clone, Copy, Debug)]
pub struct ImpactFailure {
    pub error: ImpactError,
    pub stage: ImpactStage,
}
impl From<ImpactError> for ImpactFailure {
    fn from(error: ImpactError) -> Self {
        Self {
            error,
            stage: ImpactStage::Evidence,
        }
    }
}

impl From<math::QuoteError> for ImpactError {
    fn from(_: math::QuoteError) -> Self {
        Self::Arithmetic
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ImpactMovement {
    Pump {
        kind: pump::PumpSwapKind,
        base_amount: u64,
        quote_vault_delta: u64,
        pre_base: u64,
        pre_quote: u64,
        virtual_quote: u64,
    },
    Meteora {
        start_bin: i32,
        end_bin: i32,
        bin_step: u16,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct PredictedImpact {
    pub pool: Address,
    pub target_mint: Address,
    pub venue: TriggerVenue,
    pub is_buy: bool,
    pub quote_lamports: u64,
    pub movement: ImpactMovement,
}

/// Deterministic pricing dependencies for background Pump preparation, not a quote.
/// # Panics
/// Only an invalid compile-time pinned Program address can panic.
#[must_use]
pub fn pump_prediction_dependencies(pool: &pump::PumpPoolSnapshot) -> Vec<Address> {
    let program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let fee_program: Pubkey = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"
        .parse()
        .expect("pinned fee program");
    let global = Pubkey::find_program_address(&[b"global_config"], &program).0;
    let fees = Pubkey::find_program_address(&[b"fee_config", program.as_ref()], &fee_program).0;
    vec![
        pool.address,
        pool.base_mint,
        pool.base_vault,
        pool.quote_vault,
        Address::new(global.to_bytes()),
        Address::new(fees.to_bytes()),
    ]
}

impl SwapIntent {
    /// Decode only the pinned direct exact-in swaps and Pump exact-base buy.
    /// # Errors
    /// Unsupported/truncated instructions are not interpreted speculatively.
    pub fn decode(
        program: Address,
        accounts: Vec<Address>,
        data: &[u8],
    ) -> Result<Self, ImpactError> {
        let discriminator: [u8; 8] = data
            .get(..8)
            .ok_or(ImpactError::Unsupported)?
            .try_into()
            .map_err(|_| ImpactError::Unsupported)?;
        let (minimum_accounts, maximum_data) = if program == pump::program_id() {
            match discriminator {
                PUMP_BUY | PUMP_BUY_EXACT_QUOTE => (23, 25),
                PUMP_SELL => (21, 24),
                _ => return Err(ImpactError::Unsupported),
            }
        } else if program == meteora::program_id() {
            match discriminator {
                METEORA_SWAP => (16, 24),
                // Only empty RemainingAccountsInfo; transfer hooks are not simulated.
                METEORA_SWAP2 if data.get(24..28) == Some(&[0, 0, 0, 0]) => (17, 28),
                _ => return Err(ImpactError::Unsupported),
            }
        } else {
            return Err(ImpactError::Unsupported);
        };
        // ADR-091: identified deployed Pump bytecode accepts omitted trailing
        // track_volume for old exact-quote buys. Only this verified 24-byte
        // variant is added; other instructions and arbitrary tails stay closed.
        let omitted_quote_volume = program == pump::program_id()
            && discriminator == PUMP_BUY_EXACT_QUOTE
            && data.len() == 24;
        if accounts.len() < minimum_accounts
            || accounts.len() > 64
            || (data.len() != maximum_data && !omitted_quote_volume)
        {
            return Err(ImpactError::Unsupported);
        }
        if program == pump::program_id()
            && discriminator != PUMP_SELL
            && data.get(24).is_some_and(|flag| *flag > 1)
        {
            return Err(ImpactError::Unsupported);
        }
        let amount = read_u64(data, 8)?;
        if amount == 0 {
            return Err(ImpactError::Unsupported);
        }
        let intent = Self {
            program,
            accounts,
            discriminator,
            amount,
            limit: read_u64(data, 16)?,
            attributed_direction: None,
        };
        if program == meteora::program_id() {
            intent.meteora_direction()?;
        }
        Ok(intent)
    }

    /// Typed pool-level exact-input projection from the checked router adapter.
    /// This is not a serialized transaction or a direct instruction ABI claim.
    pub(crate) fn attributed_exact_in(
        program: Address,
        accounts: Vec<Address>,
        discriminator: [u8; 8],
        amount: u64,
        minimum_output: u64,
        direction: Option<bool>,
    ) -> Self {
        Self {
            program,
            accounts,
            discriminator,
            amount,
            limit: minimum_output,
            attributed_direction: direction,
        }
    }

    #[must_use]
    pub fn pool(&self) -> Address {
        self.accounts[0]
    }

    pub(crate) fn pool_intent(&self) -> Result<crate::large_trade::PoolIntent, ImpactError> {
        use crate::large_trade::PoolIntent;
        if self.program == pump::program_id() {
            Ok(PoolIntent {
                pool: self.pool(),
                venue: TriggerVenue::Pump,
                mints: [self.accounts[3], self.accounts[4]],
                vaults: [self.accounts[7], self.accounts[8]],
                programs: [self.accounts[11], self.accounts[12]],
                input_index: usize::from(self.discriminator != PUMP_SELL),
                amount: self.amount,
                amount_is_output: self.discriminator == PUMP_BUY,
            })
        } else {
            Ok(PoolIntent {
                pool: self.pool(),
                venue: TriggerVenue::Meteora,
                mints: [self.accounts[6], self.accounts[7]],
                vaults: [self.accounts[2], self.accounts[3]],
                programs: [self.accounts[11], self.accounts[12]],
                input_index: usize::from(!self.meteora_direction()?),
                amount: self.amount,
                amount_is_output: false,
            })
        }
    }

    /// A cheap conclusive upper-bound filter, never a guessed quote for sells.
    #[must_use]
    pub fn quote_budget_below(&self, minimum: u64) -> bool {
        if self.program == pump::program_id() {
            match self.discriminator {
                PUMP_BUY_EXACT_QUOTE => self.amount < minimum,
                PUMP_BUY => self.limit < minimum,
                _ => false,
            }
        } else {
            let input = self
                .meteora_direction()
                .ok()
                .map(|forward| self.accounts[if forward { 6 } else { 7 }]);
            input == Some(wsol()) && self.amount < minimum
        }
    }

    /// Minimum complete account set for this prediction; no whole-market hydration.
    #[must_use]
    pub fn dependencies(&self) -> Vec<Address> {
        let mut result = if self.program == pump::program_id() {
            vec![
                self.accounts[0],
                self.accounts[2],
                self.accounts[3],
                self.accounts[7],
                self.accounts[8],
                self.accounts[if self.discriminator == PUMP_SELL {
                    19
                } else {
                    21
                }],
            ]
        } else {
            let fixed = if self.discriminator == METEORA_SWAP {
                15
            } else {
                16
            };
            let mut accounts = vec![self.accounts[0], self.accounts[6], self.accounts[7]];
            if self.accounts[1] != meteora::program_id() {
                accounts.push(self.accounts[1]);
            }
            accounts.extend_from_slice(&self.accounts[fixed..]);
            accounts
        };
        result.sort_unstable();
        result.dedup();
        result
    }

    /// Estimate one target from an immutable coherent snapshot, without mutating it.
    /// # Errors
    /// Returns Unknown for missing/unsupported state, slippage, overflow or budget exhaustion.
    pub fn predict(
        &self,
        accounts: &[AccountSnapshot],
        timestamp: i64,
        max_bins: usize,
    ) -> Result<PredictedImpact, ImpactError> {
        self.predict_detailed(accounts, timestamp, max_bins)
            .map_err(|failure| failure.error)
    }

    /// Identical estimator and guards, with the protocol stage of a rejected estimate.
    /// # Errors
    /// Returns a bounded stage plus the original error classification.
    pub fn predict_detailed(
        &self,
        accounts: &[AccountSnapshot],
        timestamp: i64,
        max_bins: usize,
    ) -> Result<PredictedImpact, ImpactFailure> {
        let map = accounts
            .iter()
            .map(|a| (a.address, a))
            .collect::<BTreeMap<_, _>>();
        let mut stage = ImpactStage::Evidence;
        let result = if self.program == pump::program_id() {
            self.predict_pump(&map, &mut stage)
        } else {
            self.predict_meteora(&map, timestamp, max_bins, &mut stage)
        };
        result.map_err(|error| ImpactFailure { error, stage })
    }

    #[allow(clippy::too_many_lines)] // Keep validation and all reserve-delta branches auditable together.
    fn predict_pump(
        &self,
        map: &BTreeMap<Address, &AccountSnapshot>,
        phase: &mut ImpactStage,
    ) -> Result<PredictedImpact, ImpactError> {
        let get = |index: usize| {
            map.get(&self.accounts[index])
                .copied()
                .ok_or(ImpactError::State)
        };
        *phase = ImpactStage::PumpPool;
        let pool = pump::parse_pool(get(0)?).map_err(|_| ImpactError::State)?;
        *phase = ImpactStage::PumpRelationships;
        if pool.base_mint != self.accounts[3]
            || pool.quote_mint != wsol()
            || self.accounts[4] != wsol()
            || pool.base_vault != self.accounts[7]
            || pool.quote_vault != self.accounts[8]
        {
            return Err(ImpactError::State);
        }
        *phase = ImpactStage::PumpMint;
        let mint = get(3)?;
        validate_mint(mint)?;
        *phase = ImpactStage::PumpRelationships;
        if get(7)?.owner != mint.owner || get(8)?.owner != token::legacy_program_id() {
            return Err(ImpactError::State);
        }
        if self.accounts[11] != mint.owner || self.accounts[12] != token::legacy_program_id() {
            return Err(ImpactError::State);
        }
        *phase = ImpactStage::PumpBaseVault;
        let base = vault_amount(get(7)?, pool.base_mint, self.pool())?;
        *phase = ImpactStage::PumpQuoteVault;
        let quote = vault_amount(get(8)?, wsol(), self.pool())?;
        *phase = ImpactStage::PumpGlobal;
        let global = pump::parse_global_config(get(2)?).map_err(|_| ImpactError::State)?;
        *phase = ImpactStage::PumpFeeConfig;
        let fee_index = if self.discriminator == PUMP_SELL {
            19
        } else {
            21
        };
        let fee_program = self.accounts[fee_index + 1];
        let pinned_fee_program: Address = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"
            .parse()
            .map_err(|_| ImpactError::State)?;
        if fee_program != pinned_fee_program {
            return Err(ImpactError::State);
        }
        let expected = Pubkey::find_program_address(
            &[
                b"fee_config",
                &Pubkey::new_from_array(pump::program_id().to_bytes()).to_bytes(),
            ],
            &Pubkey::new_from_array(fee_program.to_bytes()),
        )
        .0;
        let fee_account = get(fee_index)?;
        if fee_account.address.to_bytes() != expected.to_bytes() || fee_account.owner != fee_program
        {
            return Err(ImpactError::State);
        }
        if fee_account.data.get(..8) != Some(&[143, 52, 146, 187, 219, 123, 76, 155]) {
            return Err(ImpactError::State);
        }
        *phase = ImpactStage::PumpLayout;
        let state = layout::parse_pump_pool(&get(0)?.data)?;
        let canonical = Pubkey::find_program_address(
            &[b"pool-authority", &pool.base_mint.to_bytes()],
            &"6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"
                .parse()
                .map_err(|_| ImpactError::State)?,
        )
        .0;
        *phase = ImpactStage::PumpFeeConfig;
        let mut fees = layout::select_pump_fees_from_data(
            &fee_account.data,
            layout::PumpFees {
                lp_fee_bps: global.fees.lp_fee_bps,
                protocol_fee_bps: global.fees.protocol_fee_bps,
                creator_fee_bps: global.fees.creator_fee_bps,
            },
            state.creator == canonical.to_bytes(),
            layout::mint_supply(&mint.data)?,
            base,
            quote
                .checked_add(pool.virtual_quote_reserves)
                .ok_or(ImpactError::Arithmetic)?,
        )?;
        if pool.coin_creator == Address::default() {
            fees.creator_fee_bps = 0;
        }
        let lp = fees.lp_fee_bps;
        let protocol = fees.protocol_fee_bps;
        let creator = fees.creator_fee_bps;
        *phase = ImpactStage::PumpQuote;
        let (kind, base_amount, quote_amount, delta) = match self.discriminator {
            PUMP_BUY_EXACT_QUOTE => {
                let q = math::pump_buy_exact_quote_in(
                    self.amount,
                    base,
                    quote,
                    pool.virtual_quote_reserves,
                    lp,
                    protocol,
                    creator,
                )?;
                if q.amount_out < self.limit {
                    return Err(ImpactError::Arithmetic);
                }
                let raw = self
                    .amount
                    .checked_sub(q.fee)
                    .ok_or(ImpactError::Arithmetic)?;
                let delta = raw
                    .checked_add(fee(raw, lp)?)
                    .ok_or(ImpactError::Arithmetic)?;
                (pump::PumpSwapKind::Buy, q.amount_out, self.amount, delta)
            }
            PUMP_BUY => {
                let denominator = base
                    .checked_sub(self.amount)
                    .filter(|v| *v > 0)
                    .ok_or(ImpactError::Arithmetic)?;
                let raw = ceil(
                    u128::from(
                        quote
                            .checked_add(pool.virtual_quote_reserves)
                            .ok_or(ImpactError::Arithmetic)?,
                    ) * u128::from(self.amount),
                    u128::from(denominator),
                )?;
                let total = raw
                    .checked_add(fee(raw, lp)?)
                    .and_then(|v| v.checked_add(fee(raw, protocol).ok()?))
                    .and_then(|v| v.checked_add(fee(raw, creator).ok()?))
                    .ok_or(ImpactError::Arithmetic)?;
                if total > self.limit {
                    return Err(ImpactError::Arithmetic);
                }
                (
                    pump::PumpSwapKind::Buy,
                    self.amount,
                    total,
                    raw.checked_add(fee(raw, lp)?)
                        .ok_or(ImpactError::Arithmetic)?,
                )
            }
            PUMP_SELL => {
                let q = math::pump_sell_base_in(
                    self.amount,
                    base,
                    quote,
                    pool.virtual_quote_reserves,
                    lp,
                    protocol,
                    creator,
                )?;
                if q.amount_out < self.limit {
                    return Err(ImpactError::Arithmetic);
                }
                let raw = u64::try_from(
                    u128::from(
                        quote
                            .checked_add(pool.virtual_quote_reserves)
                            .ok_or(ImpactError::Arithmetic)?,
                    ) * u128::from(self.amount)
                        / u128::from(
                            base.checked_add(self.amount)
                                .ok_or(ImpactError::Arithmetic)?,
                        ),
                )
                .map_err(|_| ImpactError::Arithmetic)?;
                (
                    pump::PumpSwapKind::Sell,
                    self.amount,
                    q.amount_out,
                    raw.checked_sub(fee(raw, lp)?)
                        .ok_or(ImpactError::Arithmetic)?,
                )
            }
            _ => return Err(ImpactError::Unsupported),
        };
        Ok(PredictedImpact {
            pool: self.pool(),
            target_mint: pool.base_mint,
            venue: TriggerVenue::Pump,
            is_buy: kind == pump::PumpSwapKind::Buy,
            quote_lamports: quote_amount,
            movement: ImpactMovement::Pump {
                kind,
                base_amount,
                quote_vault_delta: delta,
                pre_base: base,
                pre_quote: quote,
                virtual_quote: pool.virtual_quote_reserves,
            },
        })
    }

    #[allow(clippy::too_many_lines)] // One bounded traversal, no independent quote engine or speculative state.
    fn predict_meteora(
        &self,
        map: &BTreeMap<Address, &AccountSnapshot>,
        timestamp: i64,
        max_bins: usize,
        phase: &mut ImpactStage,
    ) -> Result<PredictedImpact, ImpactError> {
        let get = |address: Address| map.get(&address).copied().ok_or(ImpactError::State);
        *phase = ImpactStage::MeteoraPair;
        let account = get(self.pool())?;
        let pair = meteora::parse_pair(account).map_err(|_| ImpactError::State)?;
        *phase = ImpactStage::MeteoraRelationships;
        if pair.reserve_x != self.accounts[2]
            || pair.reserve_y != self.accounts[3]
            || pair.token_x_mint != self.accounts[6]
            || pair.token_y_mint != self.accounts[7]
        {
            return Err(ImpactError::State);
        }
        *phase = ImpactStage::MeteoraMintX;
        let mint_x = get(pair.token_x_mint)?;
        validate_mint(mint_x)?;
        *phase = ImpactStage::MeteoraMintY;
        let mint_y = get(pair.token_y_mint)?;
        validate_mint(mint_y)?;
        *phase = ImpactStage::MeteoraRelationships;
        if mint_x.owner != self.accounts[11] || mint_y.owner != self.accounts[12] {
            return Err(ImpactError::State);
        }
        for (reserve, mint, program) in [
            (pair.reserve_x, pair.token_x_mint, mint_x.owner),
            (pair.reserve_y, pair.token_y_mint, mint_y.owner),
        ] {
            let account = get(reserve)?;
            if account.owner != program {
                return Err(ImpactError::State);
            }
            vault_amount(account, mint, self.pool())?;
        }
        let swap_for_y = self.meteora_direction()?;
        let target_is_x = pair.token_y_mint == wsol();
        if !target_is_x && pair.token_x_mint != wsol() {
            return Err(ImpactError::Unsupported);
        }
        if account.data.get(82) != Some(&0) {
            return Err(ImpactError::Unsupported);
        }
        *phase = ImpactStage::MeteoraLayout;
        let state = layout::parse_lb_pair(&account.data)?;
        let mut variable = state.variable_parameters;
        layout::update_reference(
            state.active_id,
            &mut variable,
            state.static_parameters,
            timestamp,
        );
        let fee_on_input = layout::fee_on_input(&state, swap_for_y)?;
        let limits = layout::supports_limit_orders(&state)?;
        let mut remaining = self.amount;
        let mut output = 0_u64;
        let mut active = state.active_id;
        for _ in 0..max_bins {
            let index = meteora::bin_array_index(active);
            *phase = ImpactStage::MeteoraBitmap;
            let initialized = if (-512..=511).contains(&index) {
                layout::default_bitmap_contains(&state.bitmap, index)
            } else {
                let bitmap = get(meteora::bitmap_extension_address(self.pool()))?;
                meteora::parse_bitmap_extension(bitmap).map_err(|_| ImpactError::State)?;
                layout::extension_bitmap_contains(&bitmap.data, index)?
            };
            if initialized {
                *phase = ImpactStage::MeteoraArray;
                let array = get(meteora::bin_array_address(self.pool(), index))
                    .map_err(|_| ImpactError::Coverage)?;
                let parsed = meteora::parse_bin_array(array).map_err(|_| ImpactError::State)?;
                if parsed.lb_pair != self.pool() || parsed.index != index {
                    return Err(ImpactError::State);
                }
                *phase = ImpactStage::MeteoraBin;
                let mut bin = layout::parse_bin_for_id(&array.data, active, index)?;
                if !limits {
                    bin.open_order_amount = 0;
                    bin.processed_order_remaining_amount = 0;
                }
                layout::update_volatility_accumulator(
                    active,
                    &mut variable,
                    state.static_parameters,
                );
                *phase = ImpactStage::MeteoraQuote;
                let q = math::dlmm_quote_exact_in_partial(
                    remaining,
                    &[bin],
                    swap_for_y,
                    fee_on_input,
                    layout::dlmm_fee_parameters(&state, variable),
                )?;
                remaining = remaining
                    .checked_sub(q.amount_in)
                    .ok_or(ImpactError::Arithmetic)?;
                output = output
                    .checked_add(q.amount_out)
                    .ok_or(ImpactError::Arithmetic)?;
                if remaining == 0 {
                    break;
                }
            }
            active = if swap_for_y {
                active.checked_sub(1)
            } else {
                active.checked_add(1)
            }
            .ok_or(ImpactError::Arithmetic)?;
        }
        if remaining != 0 {
            return Err(ImpactError::Coverage);
        }
        let output_vault = get(if swap_for_y {
            pair.reserve_y
        } else {
            pair.reserve_x
        })?;
        let output_mint = if swap_for_y {
            pair.token_y_mint
        } else {
            pair.token_x_mint
        };
        if output > vault_amount(output_vault, output_mint, self.pool())? {
            return Err(ImpactError::Coverage);
        }
        if output < self.limit || output == 0 {
            return Err(ImpactError::Arithmetic);
        }
        let is_buy = swap_for_y != target_is_x;
        Ok(PredictedImpact {
            pool: self.pool(),
            target_mint: if target_is_x {
                pair.token_x_mint
            } else {
                pair.token_y_mint
            },
            venue: TriggerVenue::Meteora,
            is_buy,
            quote_lamports: if is_buy { self.amount } else { output },
            movement: ImpactMovement::Meteora {
                start_bin: state.active_id,
                end_bin: active,
                bin_step: state.bin_step,
            },
        })
    }

    fn meteora_direction(&self) -> Result<bool, ImpactError> {
        if let Some(direction) = self.attributed_direction {
            return Ok(direction);
        }
        // Canonical user ATAs establish immutable mint identity without adding
        // a different trader's account to every pool pricing cohort. Arbitrary
        // delegated/non-ATA accounts remain on the executed decoder in V1.
        let associated: Pubkey = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
            .parse()
            .map_err(|_| ImpactError::State)?;
        for (mint, program, direction) in [
            (self.accounts[6], self.accounts[11], true),
            (self.accounts[7], self.accounts[12], false),
        ] {
            let ata = Pubkey::find_program_address(
                &[
                    &self.accounts[10].to_bytes(),
                    &program.to_bytes(),
                    &mint.to_bytes(),
                ],
                &associated,
            )
            .0;
            if self.accounts[4].to_bytes() == ata.to_bytes() {
                return Ok(direction);
            }
        }
        Err(ImpactError::Unsupported)
    }
}

fn ceil(a: u128, b: u128) -> Result<u64, ImpactError> {
    if b == 0 {
        return Err(ImpactError::Arithmetic);
    }
    u64::try_from(a.checked_add(b - 1).ok_or(ImpactError::Arithmetic)? / b)
        .map_err(|_| ImpactError::Arithmetic)
}
fn fee(a: u64, bps: u16) -> Result<u64, ImpactError> {
    ceil(u128::from(a) * u128::from(bps), 10_000)
}
fn read_u64(data: &[u8], offset: usize) -> Result<u64, ImpactError> {
    Ok(u64::from_le_bytes(
        data.get(offset..offset + 8)
            .ok_or(ImpactError::State)?
            .try_into()
            .map_err(|_| ImpactError::State)?,
    ))
}
fn read_address(data: &[u8], offset: usize) -> Result<Address, ImpactError> {
    Ok(Address::new(
        data.get(offset..offset + 32)
            .ok_or(ImpactError::State)?
            .try_into()
            .map_err(|_| ImpactError::State)?,
    ))
}
fn wsol() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .expect("pinned WSOL")
}

fn extensions(account: &AccountSnapshot, base: usize, allowed: &[u16]) -> Result<(), ImpactError> {
    if account.owner == token::legacy_program_id() {
        return if account.data.len() == base {
            Ok(())
        } else {
            Err(ImpactError::Unsupported)
        };
    }
    if account.owner != token::token_2022_program_id() {
        return Err(ImpactError::Unsupported);
    }
    if account.data.len() == base {
        return Ok(());
    }
    if account.data.len() < 166 || account.data[165] != if base == 82 { 1 } else { 2 } {
        return Err(ImpactError::Unsupported);
    }
    let mut offset = 166;
    while offset < account.data.len() {
        if account.data[offset..].iter().all(|b| *b == 0) {
            break;
        }
        let header = account
            .data
            .get(offset..offset + 4)
            .ok_or(ImpactError::State)?;
        let kind = u16::from_le_bytes([header[0], header[1]]);
        let size = usize::from(u16::from_le_bytes([header[2], header[3]]));
        if !allowed.contains(&kind) {
            return Err(ImpactError::Unsupported);
        }
        offset = offset
            .checked_add(4)
            .and_then(|v| v.checked_add(size))
            .filter(|v| *v <= account.data.len())
            .ok_or(ImpactError::State)?;
    }
    Ok(())
}
pub(crate) fn validate_mint(account: &AccountSnapshot) -> Result<(), ImpactError> {
    extensions(account, 82, &[18, 19])?;
    if account.data.get(45) != Some(&1) {
        return Err(ImpactError::State);
    }
    Ok(())
}
fn validate_token_account(account: &AccountSnapshot) -> Result<(), ImpactError> {
    extensions(account, 165, &[7])?;
    if account.data.get(108) != Some(&1) {
        return Err(ImpactError::State);
    }
    Ok(())
}
pub(crate) fn vault_amount(
    account: &AccountSnapshot,
    mint: Address,
    owner: Address,
) -> Result<u64, ImpactError> {
    validate_token_account(account)?;
    if read_address(&account.data, 0)? != mint || read_address(&account.data, 32)? != owner {
        return Err(ImpactError::State);
    }
    read_u64(&account.data, 64)
}

#[cfg(test)]
#[path = "impact_tests.rs"]
mod tests;

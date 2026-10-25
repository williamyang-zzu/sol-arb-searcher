//! Version-pinned integer layout primitives mirrored from executor quote/accounts.rs.
//! Owners, discriminators, PDA relationships and full data are checked by impact.rs.
#![allow(
    clippy::missing_errors_doc,
    clippy::too_many_arguments,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
use super::impact_math::{Bin, DlmmFeeParameters, QuoteError};

const DISCRIMINATOR_LEN: usize = 8;
const BIN_SIZE: usize = 144;
const BIN_ARRAY_HEADER_SIZE: usize = 48;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PumpPoolState {
    pub creator: [u8; 32],
    pub base_mint: [u8; 32],
    pub coin_creator: [u8; 32],
    pub virtual_quote_reserves: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PumpFees {
    pub lp_fee_bps: u16,
    pub protocol_fee_bps: u16,
    pub creator_fee_bps: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DlmmStaticParameters {
    pub base_factor: u16,
    pub filter_period: u16,
    pub decay_period: u16,
    pub reduction_factor: u16,
    pub variable_fee_control: u32,
    pub max_volatility_accumulator: u32,
    pub protocol_share: u16,
    pub base_fee_power_factor: u8,
    pub function_type: u8,
    pub collect_fee_mode: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DlmmVariableParameters {
    pub volatility_accumulator: u32,
    pub volatility_reference: u32,
    pub index_reference: i32,
    pub last_update_timestamp: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LbPairState {
    pub static_parameters: DlmmStaticParameters,
    pub variable_parameters: DlmmVariableParameters,
    pub active_id: i32,
    pub bin_step: u16,
    pub bitmap: [u64; 16],
    pub rewards_are_empty: bool,
}

fn bytes<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N], QuoteError> {
    data.get(offset..offset + N)
        .ok_or(QuoteError::InvalidInput)?
        .try_into()
        .map_err(|_| QuoteError::InvalidInput)
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, QuoteError> {
    Ok(u16::from_le_bytes(bytes(data, offset)?))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, QuoteError> {
    Ok(u32::from_le_bytes(bytes(data, offset)?))
}

fn read_i32(data: &[u8], offset: usize) -> Result<i32, QuoteError> {
    Ok(i32::from_le_bytes(bytes(data, offset)?))
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64, QuoteError> {
    Ok(u64::from_le_bytes(bytes(data, offset)?))
}

fn read_i64(data: &[u8], offset: usize) -> Result<i64, QuoteError> {
    Ok(i64::from_le_bytes(bytes(data, offset)?))
}

fn read_u128(data: &[u8], offset: usize) -> Result<u128, QuoteError> {
    Ok(u128::from_le_bytes(bytes(data, offset)?))
}

fn parse_fees(data: &[u8], offset: usize) -> Result<PumpFees, QuoteError> {
    Ok(PumpFees {
        lp_fee_bps: read_u64(data, offset)?
            .try_into()
            .map_err(|_| QuoteError::InvalidInput)?,
        protocol_fee_bps: read_u64(data, offset + 8)?
            .try_into()
            .map_err(|_| QuoteError::InvalidInput)?,
        creator_fee_bps: read_u64(data, offset + 16)?
            .try_into()
            .map_err(|_| QuoteError::InvalidInput)?,
    })
}

pub fn parse_pump_pool(data: &[u8]) -> Result<PumpPoolState, QuoteError> {
    let virtual_reserves = i128::from_le_bytes(bytes(data, 245)?);
    Ok(PumpPoolState {
        creator: bytes(data, 11)?,
        base_mint: bytes(data, 43)?,
        coin_creator: bytes(data, 211)?,
        virtual_quote_reserves: virtual_reserves
            .try_into()
            .map_err(|_| QuoteError::InvalidInput)?,
    })
}

pub fn select_pump_fees_from_data(
    data: &[u8],
    global: PumpFees,
    is_pump_pool: bool,
    mint_supply: u64,
    base_reserve: u64,
    effective_quote_reserve: u64,
) -> Result<PumpFees, QuoteError> {
    let flat_offset = DISCRIMINATOR_LEN + 1 + 32;
    let flat_fees = parse_fees(data, flat_offset)?;
    if !is_pump_pool {
        return Ok(flat_fees);
    }
    if base_reserve == 0 {
        return Err(QuoteError::InvalidInput);
    }
    let tier_count = read_u32(data, flat_offset + 24)? as usize;
    let tiers_offset = flat_offset + 28;
    let available_tiers = data.len().saturating_sub(tiers_offset) / 40;
    if tier_count == 0 || tier_count > available_tiers || tier_count > 64 {
        return if tier_count == 0 {
            Ok(global)
        } else {
            Err(QuoteError::InvalidInput)
        };
    }
    let market_cap = u128::from(effective_quote_reserve)
        .checked_mul(u128::from(mint_supply))
        .ok_or(QuoteError::MathOverflow)?
        / u128::from(base_reserve);
    let mut selected = parse_fees(data, tiers_offset + 16)?;
    for tier_index in 0..tier_count {
        let offset = tiers_offset
            .checked_add(tier_index.checked_mul(40).ok_or(QuoteError::MathOverflow)?)
            .ok_or(QuoteError::MathOverflow)?;
        if market_cap >= read_u128(data, offset)? {
            selected = parse_fees(data, offset + 16)?;
        }
    }
    Ok(selected)
}

pub fn mint_supply(data: &[u8]) -> Result<u64, QuoteError> {
    read_u64(data, 36)
}

pub fn parse_lb_pair(data: &[u8]) -> Result<LbPairState, QuoteError> {
    let base = DISCRIMINATOR_LEN;
    let static_parameters = DlmmStaticParameters {
        base_factor: read_u16(data, base)?,
        filter_period: read_u16(data, base + 2)?,
        decay_period: read_u16(data, base + 4)?,
        reduction_factor: read_u16(data, base + 6)?,
        variable_fee_control: read_u32(data, base + 8)?,
        max_volatility_accumulator: read_u32(data, base + 12)?,
        protocol_share: read_u16(data, base + 24)?,
        base_fee_power_factor: *data.get(base + 26).ok_or(QuoteError::InvalidInput)?,
        function_type: *data.get(base + 27).ok_or(QuoteError::InvalidInput)?,
        collect_fee_mode: *data.get(base + 28).ok_or(QuoteError::InvalidInput)?,
    };
    let variable_base = base + 32;
    let variable_parameters = DlmmVariableParameters {
        volatility_accumulator: read_u32(data, variable_base)?,
        volatility_reference: read_u32(data, variable_base + 4)?,
        index_reference: read_i32(data, variable_base + 8)?,
        last_update_timestamp: read_i64(data, variable_base + 16)?,
    };
    let mut bitmap = [0_u64; 16];
    let bitmap_base = base + 576;
    for (index, word) in bitmap.iter_mut().enumerate() {
        *word = read_u64(data, bitmap_base + index * 8)?;
    }
    let first_reward_mint: [u8; 32] = bytes(data, base + 256)?;
    let second_reward_mint: [u8; 32] = bytes(data, base + 400)?;
    Ok(LbPairState {
        static_parameters,
        variable_parameters,
        active_id: read_i32(data, base + 68)?,
        bin_step: read_u16(data, base + 72)?,
        bitmap,
        rewards_are_empty: first_reward_mint == [0; 32] && second_reward_mint == [0; 32],
    })
}

fn parse_bin(data: &[u8], bins_base: usize, bin_index: usize) -> Result<Bin, QuoteError> {
    let offset = bins_base
        .checked_add(
            bin_index
                .checked_mul(BIN_SIZE)
                .ok_or(QuoteError::MathOverflow)?,
        )
        .ok_or(QuoteError::MathOverflow)?;
    Ok(Bin {
        amount_x: read_u64(data, offset)?,
        amount_y: read_u64(data, offset + 8)?,
        price_q64: read_u128(data, offset + 16)?,
        open_order_amount: read_u64(data, offset + 112)?,
        processed_order_remaining_amount: read_u64(data, offset + 128)?,
        limit_order_ask_side: *data.get(offset + 140).ok_or(QuoteError::InvalidInput)? != 0,
    })
}

pub fn parse_bin_for_id(data: &[u8], bin_id: i32, array_index: i64) -> Result<Bin, QuoteError> {
    let bin_index = bin_offset(bin_id, array_index)?;
    parse_bin(data, DISCRIMINATOR_LEN + BIN_ARRAY_HEADER_SIZE, bin_index)
}

#[must_use]
pub fn bin_array_index(bin_id: i32) -> i64 {
    i64::from(bin_id).div_euclid(70)
}

pub fn bin_offset(bin_id: i32, array_index: i64) -> Result<usize, QuoteError> {
    let offset = i64::from(bin_id)
        .checked_sub(
            array_index
                .checked_mul(70)
                .ok_or(QuoteError::MathOverflow)?,
        )
        .ok_or(QuoteError::MathOverflow)?;
    if !(0..70).contains(&offset) {
        return Err(QuoteError::InvalidInput);
    }
    offset.try_into().map_err(|_| QuoteError::InvalidInput)
}

#[must_use]
pub fn default_bitmap_contains(bitmap: &[u64; 16], array_index: i64) -> bool {
    if !(-512..=511).contains(&array_index) {
        return false;
    }
    let bit = (array_index + 512) as usize;
    bitmap[bit / 64] & (1_u64 << (bit % 64)) != 0
}

pub fn extension_bitmap_contains(data: &[u8], array_index: i64) -> Result<bool, QuoteError> {
    const BITMAP_WORDS: i64 = 512;
    const EXTENSION_CHUNKS: i64 = 12;
    const HEADER: usize = 8 + 32;
    const SIDE_BYTES: usize = 12 * 8 * 8;
    if (-512..=511).contains(&array_index) {
        return Ok(false);
    }
    let (side_offset, chunk, bit) = if array_index >= 512 {
        let relative = array_index;
        (HEADER, relative / BITMAP_WORDS - 1, relative % BITMAP_WORDS)
    } else {
        let relative = array_index
            .checked_add(1)
            .ok_or(QuoteError::MathOverflow)?
            .checked_neg()
            .ok_or(QuoteError::MathOverflow)?;
        (
            HEADER + SIDE_BYTES,
            relative / BITMAP_WORDS - 1,
            relative % BITMAP_WORDS,
        )
    };
    if !(0..EXTENSION_CHUNKS).contains(&chunk) {
        return Ok(false);
    }
    let word = bit / 64;
    let word_bit = bit % 64;
    let offset = side_offset
        .checked_add((chunk as usize) * 64)
        .and_then(|value| value.checked_add((word as usize) * 8))
        .ok_or(QuoteError::MathOverflow)?;
    Ok(read_u64(data, offset)? & (1_u64 << word_bit) != 0)
}

pub fn update_reference(
    active_id: i32,
    variable: &mut DlmmVariableParameters,
    parameters: DlmmStaticParameters,
    timestamp: i64,
) {
    let elapsed = timestamp.saturating_sub(variable.last_update_timestamp);
    if elapsed >= i64::from(parameters.filter_period) {
        variable.index_reference = active_id;
        variable.volatility_reference = if elapsed < i64::from(parameters.decay_period) {
            (u64::from(variable.volatility_accumulator)
                .saturating_mul(u64::from(parameters.reduction_factor))
                / 10_000) as u32
        } else {
            0
        };
    }
}

pub fn update_volatility_accumulator(
    active_id: i32,
    variable: &mut DlmmVariableParameters,
    parameters: DlmmStaticParameters,
) {
    let delta = i64::from(variable.index_reference)
        .abs_diff(i64::from(active_id))
        .min(u64::from(u32::MAX)) as u32;
    variable.volatility_accumulator = variable
        .volatility_reference
        .saturating_add(delta.saturating_mul(10_000))
        .min(parameters.max_volatility_accumulator);
}

#[must_use]
pub fn dlmm_fee_parameters(
    pair: &LbPairState,
    variable: DlmmVariableParameters,
) -> DlmmFeeParameters {
    DlmmFeeParameters {
        bin_step: pair.bin_step,
        base_factor: pair.static_parameters.base_factor,
        base_fee_power_factor: pair.static_parameters.base_fee_power_factor,
        variable_fee_control: pair.static_parameters.variable_fee_control,
        volatility_accumulator: variable.volatility_accumulator,
    }
}

pub fn fee_on_input(pair: &LbPairState, swap_for_y: bool) -> Result<bool, QuoteError> {
    match pair.static_parameters.collect_fee_mode {
        0 => Ok(true),
        1 => Ok(!swap_for_y),
        _ => Err(QuoteError::InvalidInput),
    }
}

pub fn supports_limit_orders(pair: &LbPairState) -> Result<bool, QuoteError> {
    match pair.static_parameters.function_type {
        2 => Ok(true),
        1 => Ok(false),
        0 => Ok(pair.rewards_are_empty),
        _ => Err(QuoteError::InvalidInput),
    }
}

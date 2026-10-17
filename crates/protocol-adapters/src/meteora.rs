//! Meteora DLMM account decoding and public protocol interpretation.

use std::{collections::BTreeMap, str::FromStr};

use arb_contracts::Address;
use solana_pubkey::Pubkey;
use thiserror::Error;

use crate::AccountSnapshot;

pub const LB_PAIR_DISCRIMINATOR: [u8; 8] = [33, 11, 49, 98, 181, 101, 177, 13];
pub const BIN_ARRAY_DISCRIMINATOR: [u8; 8] = [92, 142, 92, 220, 5, 148, 70, 181];
pub const BITMAP_EXTENSION_DISCRIMINATOR: [u8; 8] = [80, 111, 124, 113, 55, 237, 18, 5];
pub const SWAP_EVENT_DISCRIMINATOR: [u8; 8] = [81, 108, 227, 190, 205, 208, 10, 196];
pub const SWAP2_EVENT_DISCRIMINATOR: [u8; 8] = [46, 116, 82, 215, 148, 27, 84, 77];
/// Full Borsh length of the legacy `Swap` type in the pinned Meteora IDL.
pub const SWAP_EVENT_LEN: usize = 137;
/// Full Borsh length of the `Swap2Evt` type in the pinned Meteora IDL.
pub const SWAP2_EVENT_LEN: usize = 155;
pub const LB_PAIR_PREFIX_LEN: usize = 712;
pub const LB_PAIR_DIRECTORY_PREFIX_LEN: usize = LB_PAIR_TOKEN_Y_OFFSET + 32;
pub const BIN_ARRAY_PREFIX_LEN: usize = 56;
/// Pinned full `BinArray` layout; only on-demand liquidity preflight needs it.
pub const BIN_ARRAY_ACCOUNT_LEN: usize = BIN_ARRAY_PREFIX_LEN + 70 * 144;
pub const BITMAP_EXTENSION_PREFIX_LEN: usize = 1_576;
pub const SUPPORT_ACCOUNT_PREFIX_LEN: usize = BITMAP_EXTENSION_PREFIX_LEN;
pub const BINS_PER_ARRAY: i32 = 70;
pub const LB_PAIR_TOKEN_X_OFFSET: usize = 88;
pub const LB_PAIR_TOKEN_Y_OFFSET: usize = 120;
const RESERVE_X_OFFSET: usize = 152;
const RESERVE_Y_OFFSET: usize = 184;
const ORACLE_OFFSET: usize = 552;
const ACTIVE_ID_OFFSET: usize = 76;
const BIN_STEP_OFFSET: usize = 80;
const BIN_ARRAY_PAIR_OFFSET: usize = 24;
const DEFAULT_BITMAP_OFFSET: usize = 584;
const BITMAP_EXTENSION_HEADER_LEN: usize = 40;
const BITMAP_EXTENSION_CHUNKS: usize = 12;
const BITMAP_EXTENSION_WORDS_PER_CHUNK: usize = 8;
const BITMAP_EXTENSION_SIDE_BYTES: usize = 768;
const FEE_PRECISION: u128 = 1_000_000_000;
const MAX_FEE_RATE: u128 = 100_000_000;

#[must_use]
/// Returns the pinned Meteora DLMM Program address.
///
/// # Panics
///
/// Panics only if the compile-time pinned address is malformed.
pub fn program_id() -> Address {
    Address::from_str("LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo")
        .expect("hard-coded Meteora program id must be valid")
}

#[must_use]
pub fn bin_array_index(bin_id: i32) -> i64 {
    i64::from(bin_id).div_euclid(i64::from(BINS_PER_ARRAY))
}

#[must_use]
pub fn bin_array_address(pair: Address, index: i64) -> Address {
    let program = Pubkey::new_from_array(program_id().to_bytes());
    let pair = Pubkey::new_from_array(pair.to_bytes());
    let index = index.to_le_bytes();
    Address::new(
        Pubkey::find_program_address(&[b"bin_array", pair.as_ref(), &index], &program)
            .0
            .to_bytes(),
    )
}

#[must_use]
pub fn bitmap_extension_address(pair: Address) -> Address {
    let program = Pubkey::new_from_array(program_id().to_bytes());
    let pair = Pubkey::new_from_array(pair.to_bytes());
    Address::new(
        Pubkey::find_program_address(&[b"bitmap", pair.as_ref()], &program)
            .0
            .to_bytes(),
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FeeParameters {
    pub bin_step: u16,
    pub base_factor: u16,
    pub base_fee_power_factor: u8,
    pub variable_fee_control: u32,
    pub volatility_accumulator: u32,
}

impl FeeParameters {
    /// Reproduces the pinned DLMM integer fee calculation.
    ///
    /// # Errors
    ///
    /// Returns [`MeteoraDecodeError::ArithmeticOverflow`] for invalid arithmetic.
    pub fn total_rate(self) -> Result<u128, MeteoraDecodeError> {
        let power = 10_u128
            .checked_pow(u32::from(self.base_fee_power_factor))
            .ok_or(MeteoraDecodeError::ArithmeticOverflow)?;
        let base = u128::from(self.base_factor)
            .checked_mul(u128::from(self.bin_step))
            .and_then(|value| value.checked_mul(10))
            .and_then(|value| value.checked_mul(power))
            .ok_or(MeteoraDecodeError::ArithmeticOverflow)?;
        let variable = if self.variable_fee_control == 0 {
            0
        } else {
            let volatility_bin = u128::from(self.volatility_accumulator)
                .checked_mul(u128::from(self.bin_step))
                .ok_or(MeteoraDecodeError::ArithmeticOverflow)?;
            u128::from(self.variable_fee_control)
                .checked_mul(
                    volatility_bin
                        .checked_mul(volatility_bin)
                        .ok_or(MeteoraDecodeError::ArithmeticOverflow)?,
                )
                .and_then(|value| value.checked_add(99_999_999_999))
                .ok_or(MeteoraDecodeError::ArithmeticOverflow)?
                / 100_000_000_000
        };
        Ok(base
            .checked_add(variable)
            .ok_or(MeteoraDecodeError::ArithmeticOverflow)?
            .min(MAX_FEE_RATE))
    }

    /// Converts the fee rate to basis points, rounding upward.
    ///
    /// # Errors
    ///
    /// Returns [`MeteoraDecodeError::ArithmeticOverflow`] for invalid arithmetic.
    pub fn total_bps_ceil(self) -> Result<u32, MeteoraDecodeError> {
        let rate = self.total_rate()?;
        let bps = rate
            .checked_mul(10_000)
            .and_then(|value| value.checked_add(FEE_PRECISION - 1))
            .ok_or(MeteoraDecodeError::ArithmeticOverflow)?
            / FEE_PRECISION;
        bps.try_into()
            .map_err(|_| MeteoraDecodeError::ArithmeticOverflow)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeteoraPairSnapshot {
    pub address: Address,
    pub slot: u64,
    pub local_sequence: u64,
    pub token_x_mint: Address,
    pub token_y_mint: Address,
    pub reserve_x: Address,
    pub reserve_y: Address,
    pub oracle: Address,
    pub active_id: i32,
    pub bitmap: [u64; 16],
    pub fee_parameters: FeeParameters,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeteoraPairDirectorySnapshot {
    pub address: Address,
    pub token_x_mint: Address,
    pub token_y_mint: Address,
    pub bin_step: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BinArraySnapshot {
    pub address: Address,
    pub slot: u64,
    pub local_sequence: u64,
    pub index: i64,
    pub lb_pair: Address,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BitmapExtensionSnapshot {
    pub address: Address,
    pub slot: u64,
    pub local_sequence: u64,
    pub lb_pair: Address,
    pub positive_bitmap: [[u64; BITMAP_EXTENSION_WORDS_PER_CHUNK]; BITMAP_EXTENSION_CHUNKS],
    pub negative_bitmap: [[u64; BITMAP_EXTENSION_WORDS_PER_CHUNK]; BITMAP_EXTENSION_CHUNKS],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeteoraSwapKind {
    Swap,
    Swap2,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeteoraSwapEvent {
    pub kind: MeteoraSwapKind,
    pub lb_pair: Address,
    pub start_bin_id: i32,
    pub end_bin_id: i32,
    /// `true` means token X was exchanged for token Y.
    pub swap_for_y: bool,
    /// Input actually transferred out by the user for the executed swap.
    pub amount_in: u64,
    /// Requested input left unfilled by Swap2. Always zero for Swap.
    pub amount_left: u64,
    /// Amount transferred out by the protocol event.
    pub amount_out: u64,
    /// Fee rate emitted by the pinned event, in Meteora's event representation.
    pub fee_bps: u128,
    /// Legacy `Swap.fee`, or `Swap2Evt.mm_fee` for Swap2.
    pub mm_fee: u64,
    pub protocol_fee: u64,
    /// Swap2 limit-order fee. Legacy Swap events report zero.
    pub limit_order_fee: u64,
    pub host_fee: u64,
    /// Swap2 fee-placement flags. Legacy Swap events do not expose them.
    pub fees_on_input: Option<bool>,
    pub fees_on_token_x: Option<bool>,
}

impl MeteoraSwapEvent {
    /// Returns the input amount actually consumed by the swap.
    ///
    /// # Errors
    ///
    /// Returns a typed amount error when the event reports no executed input or
    /// no output. `Swap2Evt.amount_left` is the unfilled part of the request;
    /// it is not included in `amount_in` and therefore must not be subtracted.
    pub fn consumed_amount_in(&self) -> Result<u64, MeteoraDecodeError> {
        if self.amount_in == 0 {
            return Err(MeteoraDecodeError::ZeroConsumedEventInput);
        }
        if self.amount_out == 0 {
            return Err(MeteoraDecodeError::ZeroEventOutput);
        }
        Ok(self.amount_in)
    }
}

/// Decodes the identity prefix shared by the pinned Meteora swap events.
///
/// Returning `Ok(None)` means the bytes belong to another Anchor event.
///
/// # Errors
///
/// Returns [`MeteoraDecodeError::DataTooShort`] when a matching event is truncated.
pub fn parse_swap_event(data: &[u8]) -> Result<Option<MeteoraSwapEvent>, MeteoraDecodeError> {
    let kind = match data.get(..8) {
        Some(discriminator) if discriminator == SWAP_EVENT_DISCRIMINATOR => MeteoraSwapKind::Swap,
        Some(discriminator) if discriminator == SWAP2_EVENT_DISCRIMINATOR => MeteoraSwapKind::Swap2,
        _ => return Ok(None),
    };
    let (
        swap_for_y_offset,
        amount_in_offset,
        amount_left_offset,
        amount_out_offset,
        fee_bps_offset,
        mm_fee_offset,
        protocol_fee_offset,
        limit_order_fee_offset,
        host_fee_offset,
        fee_flags_offsets,
    ) = match kind {
        MeteoraSwapKind::Swap => (96, 80, None, 88, 113, 97, 105, None, 129, None),
        MeteoraSwapKind::Swap2 => (
            80,
            97,
            Some(105),
            113,
            81,
            121,
            129,
            Some(137),
            145,
            Some((153, 154)),
        ),
    };
    let event = MeteoraSwapEvent {
        kind,
        lb_pair: read_address(data, 8)?,
        start_bin_id: read_i32(data, 72)?,
        end_bin_id: read_i32(data, 76)?,
        swap_for_y: read_bool(data, swap_for_y_offset)?,
        amount_in: read_u64(data, amount_in_offset)?,
        amount_left: amount_left_offset.map_or(Ok(0), |offset| read_u64(data, offset))?,
        amount_out: read_u64(data, amount_out_offset)?,
        fee_bps: read_u128(data, fee_bps_offset)?,
        mm_fee: read_u64(data, mm_fee_offset)?,
        protocol_fee: read_u64(data, protocol_fee_offset)?,
        limit_order_fee: limit_order_fee_offset.map_or(Ok(0), |offset| read_u64(data, offset))?,
        host_fee: read_u64(data, host_fee_offset)?,
        fees_on_input: fee_flags_offsets
            .map(|(offset, _)| read_bool(data, offset))
            .transpose()?,
        fees_on_token_x: fee_flags_offsets
            .map(|(_, offset)| read_bool(data, offset))
            .transpose()?,
    };
    event.consumed_amount_in()?;
    Ok(Some(event))
}

/// Decodes the pinned DLMM pair layout.
///
/// # Errors
///
/// Returns [`MeteoraDecodeError`] for an owner/layout mismatch or invalid field.
pub fn parse_pair(account: &AccountSnapshot) -> Result<MeteoraPairSnapshot, MeteoraDecodeError> {
    validate(account, LB_PAIR_DISCRIMINATOR)?;
    let base = 8;
    let mut bitmap = [0_u64; 16];
    for (index, word) in bitmap.iter_mut().enumerate() {
        *word = read_u64(&account.data, DEFAULT_BITMAP_OFFSET + index * 8)?;
    }
    Ok(MeteoraPairSnapshot {
        address: account.address,
        slot: account.slot,
        local_sequence: account.local_sequence,
        token_x_mint: read_address(&account.data, LB_PAIR_TOKEN_X_OFFSET)?,
        token_y_mint: read_address(&account.data, LB_PAIR_TOKEN_Y_OFFSET)?,
        reserve_x: read_address(&account.data, RESERVE_X_OFFSET)?,
        reserve_y: read_address(&account.data, RESERVE_Y_OFFSET)?,
        oracle: read_address(&account.data, ORACLE_OFFSET)?,
        active_id: read_i32(&account.data, ACTIVE_ID_OFFSET)?,
        bitmap,
        fee_parameters: FeeParameters {
            bin_step: read_u16(&account.data, BIN_STEP_OFFSET)?,
            base_factor: read_u16(&account.data, base)?,
            base_fee_power_factor: *account
                .data
                .get(base + 26)
                .ok_or(MeteoraDecodeError::DataTooShort)?,
            variable_fee_control: read_u32(&account.data, base + 8)?,
            volatility_accumulator: read_u32(&account.data, base + 32)?,
        },
    })
}

/// Decodes only the immutable mint relationship required for a directory join.
///
/// This deliberately accepts the shorter directory prefix so cold-start code
/// does not need to transfer or retain every complete DLMM pair account.
///
/// # Errors
///
/// Returns [`MeteoraDecodeError`] for an owner, discriminator, or layout mismatch.
pub fn parse_pair_directory(
    account: &AccountSnapshot,
) -> Result<MeteoraPairDirectorySnapshot, MeteoraDecodeError> {
    validate(account, LB_PAIR_DISCRIMINATOR)?;
    Ok(MeteoraPairDirectorySnapshot {
        address: account.address,
        token_x_mint: read_address(&account.data, LB_PAIR_TOKEN_X_OFFSET)?,
        token_y_mint: read_address(&account.data, LB_PAIR_TOKEN_Y_OFFSET)?,
        bin_step: read_u16(&account.data, BIN_STEP_OFFSET)?,
    })
}

/// Decodes the pinned DLMM Bin Array prefix.
///
/// # Errors
///
/// Returns [`MeteoraDecodeError`] for an owner/layout mismatch or invalid field.
pub fn parse_bin_array(account: &AccountSnapshot) -> Result<BinArraySnapshot, MeteoraDecodeError> {
    validate(account, BIN_ARRAY_DISCRIMINATOR)?;
    Ok(BinArraySnapshot {
        address: account.address,
        slot: account.slot,
        local_sequence: account.local_sequence,
        index: read_i64(&account.data, 8)?,
        lb_pair: read_address(&account.data, BIN_ARRAY_PAIR_OFFSET)?,
    })
}

/// Output-asset presence, not a quote, fill guarantee or profitability estimate.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WindowLiquidity {
    pub swap_for_y: bool,
    pub swap_for_x: bool,
}

impl WindowLiquidity {
    #[must_use]
    pub fn is_empty(self) -> bool {
        !self.swap_for_y && !self.swap_for_x
    }
}

/// Checks directional output assets in a caller-bounded current-active window.
/// Empty/uninitialized bins consume visits, matching the pinned Executor. Only
/// the currently initialized arrays are consulted. Unsupported limit orders
/// and orders on the wrong output side do not make a direction non-empty.
///
/// # Errors
///
/// Missing, truncated, mismatched or unsupported state is an error, never proof
/// of an empty window. Positive output assets are conservative evidence only:
/// this deliberately does not evaluate prices, fees, input sizes or rounding.
pub fn current_window_liquidity(
    pair_account: &AccountSnapshot,
    accounts: &[AccountSnapshot],
    bitmap_extension: Option<&BitmapExtensionSnapshot>,
    visited_bins_per_direction: u32,
) -> Result<WindowLiquidity, MeteoraDecodeError> {
    if visited_bins_per_direction == 0 {
        return Err(MeteoraDecodeError::InvalidLiquidityState);
    }
    let pair = parse_pair(pair_account)?;
    let mut arrays = BTreeMap::new();
    for account in accounts {
        if account.data.get(..8) != Some(BIN_ARRAY_DISCRIMINATOR.as_slice()) {
            continue;
        }
        let array = parse_bin_array(account)?;
        if array.lb_pair != pair.address
            || array.address != bin_array_address(pair.address, array.index)
            || arrays.insert(array.index, account).is_some()
        {
            return Err(MeteoraDecodeError::InvalidLiquidityState);
        }
    }
    let supports_orders = match pair_account.data.get(8 + 27).copied() {
        Some(2) => true,
        Some(1) => false,
        Some(0) => {
            read_address(&pair_account.data, 8 + 256)? == Address::new([0; 32])
                && read_address(&pair_account.data, 8 + 400)? == Address::new([0; 32])
        }
        _ => return Err(MeteoraDecodeError::InvalidLiquidityState),
    };
    let mut result = WindowLiquidity::default();
    for swap_for_y in [true, false] {
        let mut bin_id = pair.active_id;
        for _ in 0..visited_bins_per_direction {
            let index = bin_array_index(bin_id);
            let initialized = if (-512..=511).contains(&index) {
                default_bitmap_contains(&pair.bitmap, index)
            } else {
                let bitmap = bitmap_extension
                    .filter(|bitmap| bitmap.lb_pair == pair.address)
                    .ok_or(MeteoraDecodeError::InvalidLiquidityState)?;
                extension_bitmap_contains(bitmap, index)
            };
            if initialized {
                let account = arrays
                    .get(&index)
                    .ok_or(MeteoraDecodeError::InvalidLiquidityState)?;
                if account.data.len() < BIN_ARRAY_ACCOUNT_LEN {
                    return Err(MeteoraDecodeError::DataTooShort);
                }
                let offset = usize::try_from(i64::from(bin_id).rem_euclid(70))
                    .map_err(|_| MeteoraDecodeError::ArithmeticOverflow)?;
                let base = BIN_ARRAY_PREFIX_LEN + offset * 144;
                let mm_out = read_u64(&account.data, base + if swap_for_y { 8 } else { 0 })?;
                let ask_side = account.data[base + 140] != 0;
                let order_side_matches = swap_for_y != ask_side;
                let has_order = supports_orders
                    && order_side_matches
                    && (read_u64(&account.data, base + 112)? > 0
                        || read_u64(&account.data, base + 128)? > 0);
                if mm_out > 0 || has_order {
                    if swap_for_y {
                        result.swap_for_y = true;
                    } else {
                        result.swap_for_x = true;
                    }
                }
            }
            bin_id = if swap_for_y {
                bin_id.saturating_sub(1)
            } else {
                bin_id.saturating_add(1)
            };
        }
    }
    Ok(result)
}

/// Decodes the pinned DLMM bitmap-extension prefix.
///
/// # Errors
///
/// Returns [`MeteoraDecodeError`] for an owner/layout mismatch or invalid field.
pub fn parse_bitmap_extension(
    account: &AccountSnapshot,
) -> Result<BitmapExtensionSnapshot, MeteoraDecodeError> {
    validate(account, BITMAP_EXTENSION_DISCRIMINATOR)?;
    let mut positive_bitmap = [[0_u64; BITMAP_EXTENSION_WORDS_PER_CHUNK]; BITMAP_EXTENSION_CHUNKS];
    let mut negative_bitmap = [[0_u64; BITMAP_EXTENSION_WORDS_PER_CHUNK]; BITMAP_EXTENSION_CHUNKS];
    for chunk in 0..BITMAP_EXTENSION_CHUNKS {
        for word in 0..BITMAP_EXTENSION_WORDS_PER_CHUNK {
            let relative = chunk * 64 + word * 8;
            positive_bitmap[chunk][word] =
                read_u64(&account.data, BITMAP_EXTENSION_HEADER_LEN + relative)?;
            negative_bitmap[chunk][word] = read_u64(
                &account.data,
                BITMAP_EXTENSION_HEADER_LEN + BITMAP_EXTENSION_SIDE_BYTES + relative,
            )?;
        }
    }
    Ok(BitmapExtensionSnapshot {
        address: account.address,
        slot: account.slot,
        local_sequence: account.local_sequence,
        lb_pair: read_address(&account.data, 8)?,
        positive_bitmap,
        negative_bitmap,
    })
}

#[must_use]
pub fn default_bitmap_contains(bitmap: &[u64; 16], array_index: i64) -> bool {
    if !(-512..=511).contains(&array_index) {
        return false;
    }
    let Ok(bit) = usize::try_from(array_index + 512) else {
        return false;
    };
    bitmap[bit / 64] & (1_u64 << (bit % 64)) != 0
}

#[must_use]
pub fn extension_bitmap_contains(bitmap: &BitmapExtensionSnapshot, array_index: i64) -> bool {
    const BITMAP_WORDS: i64 = 512;
    if (-512..=511).contains(&array_index) {
        return false;
    }
    let (side, relative) = if array_index >= 512 {
        (&bitmap.positive_bitmap, array_index)
    } else {
        let Some(relative) = array_index.checked_add(1).and_then(i64::checked_neg) else {
            return false;
        };
        (&bitmap.negative_bitmap, relative)
    };
    let Ok(chunk) = usize::try_from(relative / BITMAP_WORDS - 1) else {
        return false;
    };
    if chunk >= BITMAP_EXTENSION_CHUNKS {
        return false;
    }
    let bit = relative % BITMAP_WORDS;
    let Ok(word) = usize::try_from(bit / 64) else {
        return false;
    };
    let Ok(word_bit) = u32::try_from(bit % 64) else {
        return false;
    };
    side[chunk][word] & (1_u64 << word_bit) != 0
}

fn validate(account: &AccountSnapshot, discriminator: [u8; 8]) -> Result<(), MeteoraDecodeError> {
    if account.owner != program_id() {
        return Err(MeteoraDecodeError::InvalidOwner);
    }
    if account.data.get(..8) != Some(discriminator.as_slice()) {
        return Err(MeteoraDecodeError::InvalidDiscriminator);
    }
    Ok(())
}

fn read_address(data: &[u8], offset: usize) -> Result<Address, MeteoraDecodeError> {
    let value: [u8; 32] = data
        .get(offset..offset + 32)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(Address::new(value))
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, MeteoraDecodeError> {
    let value = data
        .get(offset..offset + 2)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(u16::from_le_bytes(value))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, MeteoraDecodeError> {
    let value = data
        .get(offset..offset + 4)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(u32::from_le_bytes(value))
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64, MeteoraDecodeError> {
    let value = data
        .get(offset..offset + 8)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(u64::from_le_bytes(value))
}

fn read_u128(data: &[u8], offset: usize) -> Result<u128, MeteoraDecodeError> {
    let value = data
        .get(offset..offset + 16)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(u128::from_le_bytes(value))
}

fn read_bool(data: &[u8], offset: usize) -> Result<bool, MeteoraDecodeError> {
    match data.get(offset).copied() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        Some(_) => Err(MeteoraDecodeError::InvalidBoolean),
        None => Err(MeteoraDecodeError::DataTooShort),
    }
}

fn read_i32(data: &[u8], offset: usize) -> Result<i32, MeteoraDecodeError> {
    let value = data
        .get(offset..offset + 4)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(i32::from_le_bytes(value))
}

fn read_i64(data: &[u8], offset: usize) -> Result<i64, MeteoraDecodeError> {
    let value = data
        .get(offset..offset + 8)
        .ok_or(MeteoraDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| MeteoraDecodeError::DataTooShort)?;
    Ok(i64::from_le_bytes(value))
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum MeteoraDecodeError {
    #[error("Meteora account is not owned by the pinned DLMM program")]
    InvalidOwner,
    #[error("Meteora account discriminator does not match the expected type")]
    InvalidDiscriminator,
    #[error("Meteora account data is shorter than the pinned layout")]
    DataTooShort,
    #[error("Meteora fee arithmetic overflowed")]
    ArithmeticOverflow,
    #[error("Meteora boolean field is not encoded as zero or one")]
    InvalidBoolean,
    #[error("Meteora liquidity state is missing, mismatched or unsupported")]
    InvalidLiquidityState,
    #[error("Meteora swap event consumed no input")]
    ZeroConsumedEventInput,
    #[error("Meteora swap event produced no output")]
    ZeroEventOutput,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liquidity_fixture(active: i32) -> (AccountSnapshot, Vec<AccountSnapshot>) {
        let mut pair = account(vec![0; LB_PAIR_PREFIX_LEN]);
        pair.data[..8].copy_from_slice(&LB_PAIR_DISCRIMINATOR);
        pair.data[ACTIVE_ID_OFFSET..ACTIVE_ID_OFFSET + 4].copy_from_slice(&active.to_le_bytes());
        let first = bin_array_index(active.saturating_sub(15));
        let last = bin_array_index(active.saturating_add(15));
        let arrays = (first..=last)
            .map(|index| {
                if (-512..=511).contains(&index) {
                    let bit = usize::try_from(index + 512).unwrap();
                    let base = DEFAULT_BITMAP_OFFSET + bit / 64 * 8;
                    let word = read_u64(&pair.data, base).unwrap() | (1 << (bit % 64));
                    pair.data[base..base + 8].copy_from_slice(&word.to_le_bytes());
                }
                let mut a = account(vec![0; BIN_ARRAY_ACCOUNT_LEN]);
                a.address = bin_array_address(pair.address, index);
                a.data[..8].copy_from_slice(&BIN_ARRAY_DISCRIMINATOR);
                a.data[8..16].copy_from_slice(&index.to_le_bytes());
                a.data[BIN_ARRAY_PAIR_OFFSET..BIN_ARRAY_PAIR_OFFSET + 32]
                    .copy_from_slice(&pair.address.to_bytes());
                a
            })
            .collect();
        (pair, arrays)
    }

    fn put_bin(arrays: &mut [AccountSnapshot], id: i32, field: usize, amount: u64) {
        let a = arrays
            .iter_mut()
            .find(|a| read_i64(&a.data, 8).unwrap() == bin_array_index(id))
            .unwrap();
        let base = BIN_ARRAY_PREFIX_LEN + usize::try_from(id.rem_euclid(70)).unwrap() * 144;
        a.data[base + field..base + field + 8].copy_from_slice(&amount.to_le_bytes());
    }

    #[test]
    fn window_counts_empty_bins_and_includes_only_the_directional_output_side() {
        let (pair, mut arrays) = liquidity_fixture(30);
        put_bin(&mut arrays, 14, 8, 99); // just beyond the descending window
        put_bin(&mut arrays, 46, 0, 99); // just beyond the ascending window
        assert!(current_window_liquidity(&pair, &arrays, None, 16)
            .unwrap()
            .is_empty());
        put_bin(&mut arrays, 15, 0, 99); // wrong output side below active
        put_bin(&mut arrays, 45, 8, 99); // wrong output side above active
        assert!(current_window_liquidity(&pair, &arrays, None, 16)
            .unwrap()
            .is_empty());
        put_bin(&mut arrays, 15, 8, 1);
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16).unwrap(),
            WindowLiquidity {
                swap_for_y: true,
                swap_for_x: false
            }
        );
        put_bin(&mut arrays, 45, 0, 1);
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16).unwrap(),
            WindowLiquidity {
                swap_for_y: true,
                swap_for_x: true
            }
        );
    }

    #[test]
    fn active_bin_counts_for_both_sides_and_negative_array_boundary_is_euclidean() {
        let (pair, mut arrays) = liquidity_fixture(-1);
        put_bin(&mut arrays, -16, 8, 1);
        put_bin(&mut arrays, 14, 0, 1);
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16).unwrap(),
            WindowLiquidity {
                swap_for_y: true,
                swap_for_x: true
            }
        );
        let (pair, mut arrays) = liquidity_fixture(0);
        put_bin(&mut arrays, 0, 0, u64::MAX);
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16).unwrap(),
            WindowLiquidity {
                swap_for_y: false,
                swap_for_x: true
            }
        );
    }

    #[test]
    fn limit_orders_follow_function_reward_and_output_side_semantics() {
        let (mut pair, mut arrays) = liquidity_fixture(30);
        put_bin(&mut arrays, 29, 112, 1); // bid-side order: output Y descending
        pair.data[35] = 1; // liquidity-mining, no limit-order support
        assert!(current_window_liquidity(&pair, &arrays, None, 16)
            .unwrap()
            .is_empty());
        pair.data[35] = 2;
        assert!(
            current_window_liquidity(&pair, &arrays, None, 16)
                .unwrap()
                .swap_for_y
        );
        pair.data[35] = 0;
        assert!(
            current_window_liquidity(&pair, &arrays, None, 16)
                .unwrap()
                .swap_for_y
        );
        pair.data[8 + 256] = 1;
        assert!(current_window_liquidity(&pair, &arrays, None, 16)
            .unwrap()
            .is_empty());
        pair.data[8 + 256] = 0;
        put_bin(&mut arrays, 29, 112, 0);
        put_bin(&mut arrays, 31, 128, 1); // bid-side is wrong for ascending
        assert!(current_window_liquidity(&pair, &arrays, None, 16)
            .unwrap()
            .is_empty());
        let base = BIN_ARRAY_PREFIX_LEN + 31 * 144;
        arrays[0].data[base + 140] = 1;
        assert!(
            current_window_liquidity(&pair, &arrays, None, 16)
                .unwrap()
                .swap_for_x
        );
        pair.data[35] = 3;
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16),
            Err(MeteoraDecodeError::InvalidLiquidityState)
        );
    }

    #[test]
    fn incomplete_or_mismatched_bin_data_is_not_empty_liquidity() {
        let (pair, mut arrays) = liquidity_fixture(30);
        assert!(current_window_liquidity(&pair, &[], None, 16).is_err());
        arrays[0].data.truncate(SUPPORT_ACCOUNT_PREFIX_LEN);
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16),
            Err(MeteoraDecodeError::DataTooShort)
        );
        let (pair, mut arrays) = liquidity_fixture(30);
        arrays[0].data[BIN_ARRAY_PAIR_OFFSET] ^= 1;
        assert!(current_window_liquidity(&pair, &arrays, None, 16).is_err());
        let (pair, mut arrays) = liquidity_fixture(30);
        arrays[0].owner = Address::new([1; 32]);
        assert_eq!(
            current_window_liquidity(&pair, &arrays, None, 16),
            Err(MeteoraDecodeError::InvalidOwner)
        );
    }

    #[test]
    fn bitmap_extension_and_clear_bits_do_not_invent_liquidity() {
        for index in [512, -513] {
            let active = index * 70 + 30;
            let (pair, mut arrays) = liquidity_fixture(active);
            put_bin(&mut arrays, active, 0, 1);
            let mut bitmap = BitmapExtensionSnapshot {
                address: bitmap_extension_address(pair.address),
                slot: 42,
                local_sequence: 0,
                lb_pair: pair.address,
                positive_bitmap: [[0; 8]; 12],
                negative_bitmap: [[0; 8]; 12],
            };
            assert!(current_window_liquidity(&pair, &arrays, None, 16).is_err());
            assert!(current_window_liquidity(&pair, &arrays, Some(&bitmap), 16)
                .unwrap()
                .is_empty());
            if index > 0 {
                bitmap.positive_bitmap[0][0] = 1;
            } else {
                bitmap.negative_bitmap[0][0] = 1;
            }
            assert!(
                current_window_liquidity(&pair, &arrays, Some(&bitmap), 16)
                    .unwrap()
                    .swap_for_x
            );
        }
    }

    fn account(data: Vec<u8>) -> AccountSnapshot {
        AccountSnapshot {
            address: Address::new([9; 32]),
            owner: program_id(),
            slot: 42,
            local_sequence: 3,
            data,
        }
    }

    #[test]
    fn fee_vector_matches_pinned_executor_math() {
        let parameters = FeeParameters {
            bin_step: 100,
            base_factor: 20_000,
            base_fee_power_factor: 0,
            variable_fee_control: 0,
            volatility_accumulator: 0,
        };
        assert_eq!(parameters.total_bps_ceil(), Ok(200));
    }

    #[test]
    fn parses_short_pair_directory_prefix() {
        let mut data = vec![0; LB_PAIR_DIRECTORY_PREFIX_LEN];
        data[..8].copy_from_slice(&LB_PAIR_DISCRIMINATOR);
        data[BIN_STEP_OFFSET..BIN_STEP_OFFSET + 2].copy_from_slice(&100_u16.to_le_bytes());
        data[LB_PAIR_TOKEN_X_OFFSET..LB_PAIR_TOKEN_X_OFFSET + 32].copy_from_slice(&[4; 32]);
        data[LB_PAIR_TOKEN_Y_OFFSET..LB_PAIR_TOKEN_Y_OFFSET + 32].copy_from_slice(&[5; 32]);

        let parsed = parse_pair_directory(&account(data)).expect("fixture must parse");
        assert_eq!(parsed.address, Address::new([9; 32]));
        assert_eq!(parsed.token_x_mint, Address::new([4; 32]));
        assert_eq!(parsed.token_y_mint, Address::new([5; 32]));
        assert_eq!(parsed.bin_step, 100);
    }

    #[test]
    fn parses_default_bitmap_from_complete_pair_prefix() {
        let mut data = vec![0; LB_PAIR_PREFIX_LEN];
        data[..8].copy_from_slice(&LB_PAIR_DISCRIMINATOR);
        data[DEFAULT_BITMAP_OFFSET..DEFAULT_BITMAP_OFFSET + 8]
            .copy_from_slice(&1_u64.to_le_bytes());
        let parsed = parse_pair(&account(data)).expect("fixture must parse");
        assert_eq!(parsed.bitmap[0], 1);
        assert!(default_bitmap_contains(&parsed.bitmap, -512));
    }

    #[test]
    fn parses_bin_array_membership() {
        let mut data = vec![0; BIN_ARRAY_PAIR_OFFSET + 32];
        data[..8].copy_from_slice(&BIN_ARRAY_DISCRIMINATOR);
        data[8..16].copy_from_slice(&(-7_i64).to_le_bytes());
        data[BIN_ARRAY_PAIR_OFFSET..BIN_ARRAY_PAIR_OFFSET + 32].copy_from_slice(&[4; 32]);
        let parsed = parse_bin_array(&account(data)).expect("fixture must parse");
        assert_eq!(parsed.index, -7);
        assert_eq!(parsed.lb_pair, Address::new([4; 32]));
    }

    #[test]
    fn parses_both_swap_event_prefixes() {
        let mut swap = vec![0; SWAP_EVENT_LEN];
        swap[..8].copy_from_slice(&SWAP_EVENT_DISCRIMINATOR);
        swap[8..40].copy_from_slice(&[7; 32]);
        swap[72..76].copy_from_slice(&(-351_i32).to_le_bytes());
        swap[76..80].copy_from_slice(&(-350_i32).to_le_bytes());
        swap[80..88].copy_from_slice(&10_u64.to_le_bytes());
        swap[88..96].copy_from_slice(&9_u64.to_le_bytes());
        swap[96] = 1;
        swap[97..105].copy_from_slice(&3_u64.to_le_bytes());
        swap[105..113].copy_from_slice(&2_u64.to_le_bytes());
        swap[113..129].copy_from_slice(&4_u128.to_le_bytes());
        swap[129..137].copy_from_slice(&1_u64.to_le_bytes());
        assert_eq!(
            parse_swap_event(&swap).unwrap(),
            Some(MeteoraSwapEvent {
                kind: MeteoraSwapKind::Swap,
                lb_pair: Address::new([7; 32]),
                start_bin_id: -351,
                end_bin_id: -350,
                swap_for_y: true,
                amount_in: 10,
                amount_left: 0,
                amount_out: 9,
                fee_bps: 4,
                mm_fee: 3,
                protocol_fee: 2,
                limit_order_fee: 0,
                host_fee: 1,
                fees_on_input: None,
                fees_on_token_x: None,
            })
        );

        let mut swap2 = vec![0; SWAP2_EVENT_LEN];
        swap2[..8].copy_from_slice(&SWAP2_EVENT_DISCRIMINATOR);
        swap2[8..40].copy_from_slice(&[8; 32]);
        swap2[72..76].copy_from_slice(&(-352_i32).to_le_bytes());
        swap2[76..80].copy_from_slice(&(-351_i32).to_le_bytes());
        swap2[80] = 0;
        swap2[81..97].copy_from_slice(&5_u128.to_le_bytes());
        swap2[97..105].copy_from_slice(&10_u64.to_le_bytes());
        swap2[105..113].copy_from_slice(&2_u64.to_le_bytes());
        swap2[113..121].copy_from_slice(&7_u64.to_le_bytes());
        swap2[121..129].copy_from_slice(&4_u64.to_le_bytes());
        swap2[129..137].copy_from_slice(&3_u64.to_le_bytes());
        swap2[137..145].copy_from_slice(&2_u64.to_le_bytes());
        swap2[145..153].copy_from_slice(&1_u64.to_le_bytes());
        swap2[153] = 1;
        swap2[154] = 0;
        let parsed = parse_swap_event(&swap2).unwrap().unwrap();
        assert_eq!(parsed.kind, MeteoraSwapKind::Swap2);
        assert!(!parsed.swap_for_y);
        assert_eq!(parsed.consumed_amount_in(), Ok(10));
        assert_eq!(parsed.start_bin_id, -352);
        assert_eq!(parsed.end_bin_id, -351);
        assert_eq!(parsed.fee_bps, 5);
        assert_eq!(parsed.mm_fee, 4);
        assert_eq!(parsed.protocol_fee, 3);
        assert_eq!(parsed.limit_order_fee, 2);
        assert_eq!(parsed.host_fee, 1);
        assert_eq!(parsed.fees_on_input, Some(true));
        assert_eq!(parsed.fees_on_token_x, Some(false));
    }

    #[test]
    fn uses_executed_input_without_subtracting_unfilled_request() {
        let event = MeteoraSwapEvent {
            kind: MeteoraSwapKind::Swap2,
            lb_pair: Address::new([8; 32]),
            start_bin_id: 1,
            end_bin_id: 2,
            swap_for_y: false,
            amount_in: 10,
            amount_left: 11,
            amount_out: 1,
            fee_bps: 0,
            mm_fee: 0,
            protocol_fee: 0,
            limit_order_fee: 0,
            host_fee: 0,
            fees_on_input: Some(false),
            fees_on_token_x: Some(false),
        };
        assert_eq!(event.consumed_amount_in(), Ok(10));

        let zero_consumed = MeteoraSwapEvent {
            amount_in: 0,
            ..event.clone()
        };
        assert_eq!(
            zero_consumed.consumed_amount_in(),
            Err(MeteoraDecodeError::ZeroConsumedEventInput)
        );

        let zero_output = MeteoraSwapEvent {
            amount_left: 0,
            amount_out: 0,
            ..event
        };
        assert_eq!(
            zero_output.consumed_amount_in(),
            Err(MeteoraDecodeError::ZeroEventOutput)
        );
    }

    #[test]
    fn parses_bitmap_extension_membership() {
        let mut data = vec![0; BITMAP_EXTENSION_PREFIX_LEN];
        data[..8].copy_from_slice(&BITMAP_EXTENSION_DISCRIMINATOR);
        data[8..40].copy_from_slice(&[6; 32]);
        data[BITMAP_EXTENSION_HEADER_LEN..BITMAP_EXTENSION_HEADER_LEN + 8]
            .copy_from_slice(&1_u64.to_le_bytes());
        data[BITMAP_EXTENSION_HEADER_LEN + BITMAP_EXTENSION_SIDE_BYTES
            ..BITMAP_EXTENSION_HEADER_LEN + BITMAP_EXTENSION_SIDE_BYTES + 8]
            .copy_from_slice(&2_u64.to_le_bytes());
        let parsed = parse_bitmap_extension(&account(data)).expect("fixture must parse");
        assert_eq!(parsed.lb_pair, Address::new([6; 32]));
        assert_eq!(parsed.positive_bitmap[0][0], 1);
        assert_eq!(parsed.negative_bitmap[0][0], 2);
        assert!(extension_bitmap_contains(&parsed, 512));
        assert!(extension_bitmap_contains(&parsed, -514));
    }

    #[test]
    fn derives_distinct_pinned_pair_support_accounts() {
        let pair = Address::new([7; 32]);
        assert_ne!(bin_array_address(pair, -1), bin_array_address(pair, 0));
        assert_ne!(bin_array_address(pair, 0), bitmap_extension_address(pair));
        assert_eq!(bin_array_index(-1), -1);
        assert_eq!(bin_array_index(69), 0);
        assert_eq!(bin_array_index(70), 1);
    }
}

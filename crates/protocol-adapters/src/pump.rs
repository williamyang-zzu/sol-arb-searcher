//! `PumpSwap` account decoding and public protocol interpretation.

use std::str::FromStr;

use arb_contracts::Address;
use thiserror::Error;

use crate::AccountSnapshot;

pub const POOL_DISCRIMINATOR: [u8; 8] = [241, 154, 109, 4, 17, 177, 109, 188];
pub const GLOBAL_CONFIG_DISCRIMINATOR: [u8; 8] = [149, 8, 156, 202, 160, 252, 176, 217];
pub const BUY_EVENT_DISCRIMINATOR: [u8; 8] = [103, 244, 82, 31, 44, 245, 119, 119];
pub const SELL_EVENT_DISCRIMINATOR: [u8; 8] = [62, 47, 55, 10, 165, 3, 220, 42];
pub const POOL_PREFIX_LEN: usize = 261;
/// Stable pool core, before append-only flags and virtual reserves.
pub const POOL_CORE_PREFIX_LEN: usize = COIN_CREATOR_OFFSET + 32;
/// Preserve the optional cashback flag on layouts without virtual reserves.
pub const POOL_CASHBACK_PREFIX_LEN: usize = CASHBACK_OFFSET + 1;
/// Immutable mint relationship required by the cold-start market directory.
pub const POOL_DIRECTORY_PREFIX_LEN: usize = POOL_QUOTE_MINT_OFFSET + 32;
pub const GLOBAL_CONFIG_PREFIX_LEN: usize = 675;
const BASE_MINT_OFFSET: usize = 43;
pub const POOL_QUOTE_MINT_OFFSET: usize = 75;
const BASE_VAULT_OFFSET: usize = 139;
const QUOTE_VAULT_OFFSET: usize = 171;
const COIN_CREATOR_OFFSET: usize = 211;
const CASHBACK_OFFSET: usize = 244;
const VIRTUAL_QUOTE_RESERVES_OFFSET: usize = 245;
const GLOBAL_LP_FEE_OFFSET: usize = 40;
const GLOBAL_PROTOCOL_FEE_OFFSET: usize = 48;
const GLOBAL_PROTOCOL_RECIPIENTS_OFFSET: usize = 57;
const GLOBAL_CREATOR_FEE_OFFSET: usize = 313;
const GLOBAL_BUYBACK_RECIPIENTS_OFFSET: usize = 643;
const EVENT_POOL_BASE_RESERVES_OFFSET: usize = 8 + 5 * 8;
const EVENT_POOL_QUOTE_RESERVES_OFFSET: usize = 8 + 6 * 8;
const EVENT_BASE_AMOUNT_OFFSET: usize = 16;
const EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET: usize = 8 + 12 * 8;
const EVENT_USER_QUOTE_AMOUNT_OFFSET: usize = 8 + 13 * 8;
const EVENT_POOL_OFFSET: usize = 8 + 14 * 8;
const EVENT_AFTER_COIN_CREATOR_OFFSET: usize = EVENT_POOL_OFFSET + 7 * 32;
const BUY_EVENT_IX_NAME_LENGTH_OFFSET: usize = EVENT_AFTER_COIN_CREATOR_OFFSET + 2 * 8 + 1 + 5 * 8;
const SELL_EVENT_VIRTUAL_QUOTE_RESERVES_OFFSET: usize = EVENT_AFTER_COIN_CREATOR_OFFSET + 6 * 8;
const BUY_EVENT_POST_IX_NAME_FIELDS_LEN: usize = 4 * 8;

#[must_use]
/// Returns the pinned `PumpSwap` Program address.
///
/// # Panics
///
/// Panics only if the compile-time pinned address is malformed.
pub fn program_id() -> Address {
    Address::from_str("pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA")
        .expect("hard-coded Pump program id must be valid")
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PumpPoolSnapshot {
    pub address: Address,
    pub slot: u64,
    pub local_sequence: u64,
    pub base_mint: Address,
    pub quote_mint: Address,
    pub base_vault: Address,
    pub quote_vault: Address,
    pub coin_creator: Address,
    pub is_cashback_coin: bool,
    pub virtual_quote_reserves: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PumpPoolDirectorySnapshot {
    pub address: Address,
    pub base_mint: Address,
    pub quote_mint: Address,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PumpFees {
    pub lp_fee_bps: u16,
    pub protocol_fee_bps: u16,
    pub creator_fee_bps: u16,
}

impl PumpFees {
    #[must_use]
    pub fn total_bps(self) -> u32 {
        u32::from(self.lp_fee_bps)
            + u32::from(self.protocol_fee_bps)
            + u32::from(self.creator_fee_bps)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PumpGlobalSnapshot {
    pub address: Address,
    pub slot: u64,
    pub fees: PumpFees,
    pub protocol_fee_recipient: Address,
    pub buyback_fee_recipient: Address,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PumpSwapKind {
    Buy,
    Sell,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PumpSwapEvent {
    pub kind: PumpSwapKind,
    pub pool: Address,
    /// Actual base-token amount transferred to/from the user.
    pub base_amount: u64,
    /// Actual user-side quote-token amount, inclusive of protocol-defined fees.
    pub quote_amount: u64,
    /// Actual raw quote-vault reserve delta. For buys this is
    /// `quote_amount_in_with_lp_fee`; for sells this is
    /// `quote_amount_out_without_lp_fee`.
    pub pool_quote_reserve_delta: u64,
    /// Raw pool base reserve immediately before this swap.
    pub pool_base_token_reserves: u64,
    /// Raw pool quote reserve immediately before this swap.
    pub pool_quote_token_reserves: u64,
    /// Appended signed pricing reserve. Older event envelopes that predate the
    /// field remain decodable but cannot support reserve-range material moves.
    pub virtual_quote_reserves: Option<i128>,
}

/// Decodes the prefix shared by the pinned Pump buy and sell events.
///
/// Returning `Ok(None)` means the bytes belong to another Anchor event.
///
/// # Errors
///
/// Returns [`PumpDecodeError::DataTooShort`] when a matching event is truncated,
/// or [`PumpDecodeError::InvalidEventReserves`] when its emitted pre-swap reserves are zero.
pub fn parse_swap_event(data: &[u8]) -> Result<Option<PumpSwapEvent>, PumpDecodeError> {
    let kind = match data.get(..8) {
        Some(discriminator) if discriminator == BUY_EVENT_DISCRIMINATOR => PumpSwapKind::Buy,
        Some(discriminator) if discriminator == SELL_EVENT_DISCRIMINATOR => PumpSwapKind::Sell,
        _ => return Ok(None),
    };
    let pool_base_token_reserves = read_u64(data, EVENT_POOL_BASE_RESERVES_OFFSET)?;
    let pool_quote_token_reserves = read_u64(data, EVENT_POOL_QUOTE_RESERVES_OFFSET)?;
    if pool_base_token_reserves == 0 || pool_quote_token_reserves == 0 {
        return Err(PumpDecodeError::InvalidEventReserves);
    }
    Ok(Some(PumpSwapEvent {
        kind,
        pool: read_address(data, EVENT_POOL_OFFSET)?,
        base_amount: read_nonzero_u64(data, EVENT_BASE_AMOUNT_OFFSET)?,
        quote_amount: read_nonzero_u64(data, EVENT_USER_QUOTE_AMOUNT_OFFSET)?,
        pool_quote_reserve_delta: read_nonzero_u64(data, EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET)?,
        pool_base_token_reserves,
        pool_quote_token_reserves,
        virtual_quote_reserves: read_event_virtual_quote_reserves(data, kind)?,
    }))
}

fn read_event_virtual_quote_reserves(
    data: &[u8],
    kind: PumpSwapKind,
) -> Result<Option<i128>, PumpDecodeError> {
    let offset = match kind {
        PumpSwapKind::Sell => SELL_EVENT_VIRTUAL_QUOTE_RESERVES_OFFSET,
        PumpSwapKind::Buy => {
            let Some(length_bytes) =
                data.get(BUY_EVENT_IX_NAME_LENGTH_OFFSET..BUY_EVENT_IX_NAME_LENGTH_OFFSET + 4)
            else {
                return Ok(None);
            };
            let ix_name_len = usize::try_from(u32::from_le_bytes(
                length_bytes
                    .try_into()
                    .map_err(|_| PumpDecodeError::DataTooShort)?,
            ))
            .map_err(|_| PumpDecodeError::DataTooShort)?;
            BUY_EVENT_IX_NAME_LENGTH_OFFSET
                .checked_add(4)
                .and_then(|value| value.checked_add(ix_name_len))
                .and_then(|value| value.checked_add(BUY_EVENT_POST_IX_NAME_FIELDS_LEN))
                .ok_or(PumpDecodeError::DataTooShort)?
        }
    };
    let Some(value) = data.get(offset..offset.saturating_add(16)) else {
        return Ok(None);
    };
    Ok(Some(i128::from_le_bytes(
        value
            .try_into()
            .map_err(|_| PumpDecodeError::DataTooShort)?,
    )))
}

/// Decodes the pinned `PumpSwap` pool layout.
///
/// # Errors
///
/// Returns [`PumpDecodeError`] for an owner/layout mismatch or invalid field.
pub fn parse_pool(account: &AccountSnapshot) -> Result<PumpPoolSnapshot, PumpDecodeError> {
    validate(account, program_id(), POOL_DISCRIMINATOR)?;
    let virtual_reserves = read_i128(&account.data, VIRTUAL_QUOTE_RESERVES_OFFSET)?;
    let cashback = match account.data.get(CASHBACK_OFFSET).copied() {
        None | Some(0) => false,
        Some(1) => true,
        Some(_) => return Err(PumpDecodeError::InvalidBoolean),
    };
    Ok(PumpPoolSnapshot {
        address: account.address,
        slot: account.slot,
        local_sequence: account.local_sequence,
        base_mint: read_address(&account.data, BASE_MINT_OFFSET)?,
        quote_mint: read_address(&account.data, POOL_QUOTE_MINT_OFFSET)?,
        base_vault: read_address(&account.data, BASE_VAULT_OFFSET)?,
        quote_vault: read_address(&account.data, QUOTE_VAULT_OFFSET)?,
        coin_creator: read_address(&account.data, COIN_CREATOR_OFFSET)?,
        is_cashback_coin: cashback,
        virtual_quote_reserves: virtual_reserves
            .try_into()
            .map_err(|_| PumpDecodeError::InvalidVirtualReserves)?,
    })
}

/// Decodes only the immutable mint relationship required for a directory join.
///
/// # Errors
///
/// Returns [`PumpDecodeError`] for an owner, discriminator, or layout mismatch.
pub fn parse_pool_directory(
    account: &AccountSnapshot,
) -> Result<PumpPoolDirectorySnapshot, PumpDecodeError> {
    validate(account, program_id(), POOL_DISCRIMINATOR)?;
    Ok(PumpPoolDirectorySnapshot {
        address: account.address,
        base_mint: read_address(&account.data, BASE_MINT_OFFSET)?,
        quote_mint: read_address(&account.data, POOL_QUOTE_MINT_OFFSET)?,
    })
}

/// Decodes the pinned `PumpSwap` global configuration layout.
///
/// # Errors
///
/// Returns [`PumpDecodeError`] for an owner/layout mismatch or invalid field.
pub fn parse_global_config(
    account: &AccountSnapshot,
) -> Result<PumpGlobalSnapshot, PumpDecodeError> {
    validate(account, program_id(), GLOBAL_CONFIG_DISCRIMINATOR)?;
    Ok(PumpGlobalSnapshot {
        address: account.address,
        slot: account.slot,
        fees: PumpFees {
            lp_fee_bps: read_u64(&account.data, GLOBAL_LP_FEE_OFFSET)?
                .try_into()
                .map_err(|_| PumpDecodeError::InvalidFee)?,
            protocol_fee_bps: read_u64(&account.data, GLOBAL_PROTOCOL_FEE_OFFSET)?
                .try_into()
                .map_err(|_| PumpDecodeError::InvalidFee)?,
            creator_fee_bps: read_u64(&account.data, GLOBAL_CREATOR_FEE_OFFSET)?
                .try_into()
                .map_err(|_| PumpDecodeError::InvalidFee)?,
        },
        protocol_fee_recipient: read_address(&account.data, GLOBAL_PROTOCOL_RECIPIENTS_OFFSET)?,
        buyback_fee_recipient: read_address(&account.data, GLOBAL_BUYBACK_RECIPIENTS_OFFSET)?,
    })
}

fn validate(
    account: &AccountSnapshot,
    owner: Address,
    discriminator: [u8; 8],
) -> Result<(), PumpDecodeError> {
    if account.owner != owner {
        return Err(PumpDecodeError::InvalidOwner);
    }
    if account.data.get(..8) != Some(discriminator.as_slice()) {
        return Err(PumpDecodeError::InvalidDiscriminator);
    }
    Ok(())
}

fn read_address(data: &[u8], offset: usize) -> Result<Address, PumpDecodeError> {
    let value: [u8; 32] = data
        .get(offset..offset + 32)
        .ok_or(PumpDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| PumpDecodeError::DataTooShort)?;
    Ok(Address::new(value))
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64, PumpDecodeError> {
    let value = data
        .get(offset..offset + 8)
        .ok_or(PumpDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| PumpDecodeError::DataTooShort)?;
    Ok(u64::from_le_bytes(value))
}

fn read_nonzero_u64(data: &[u8], offset: usize) -> Result<u64, PumpDecodeError> {
    let value = read_u64(data, offset)?;
    if value == 0 {
        return Err(PumpDecodeError::InvalidEventAmounts);
    }
    Ok(value)
}

fn read_i128(data: &[u8], offset: usize) -> Result<i128, PumpDecodeError> {
    let value = data
        .get(offset..offset + 16)
        .ok_or(PumpDecodeError::DataTooShort)?
        .try_into()
        .map_err(|_| PumpDecodeError::DataTooShort)?;
    Ok(i128::from_le_bytes(value))
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum PumpDecodeError {
    #[error("Pump account is not owned by the pinned Pump program")]
    InvalidOwner,
    #[error("Pump account discriminator does not match the expected type")]
    InvalidDiscriminator,
    #[error("Pump account data is shorter than the pinned layout")]
    DataTooShort,
    #[error("Pump boolean field is not encoded as zero or one")]
    InvalidBoolean,
    #[error("Pump fee does not fit the supported representation")]
    InvalidFee,
    #[error("Pump virtual reserves are negative or too large")]
    InvalidVirtualReserves,
    #[error("Pump swap event contains zero pre-swap reserves")]
    InvalidEventReserves,
    #[error("Pump swap event contains a zero executed amount")]
    InvalidEventAmounts,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(data: Vec<u8>) -> AccountSnapshot {
        AccountSnapshot {
            address: Address::new([9; 32]),
            owner: program_id(),
            slot: 42,
            local_sequence: 3,
            data,
        }
    }

    fn put_address(data: &mut [u8], offset: usize, byte: u8) {
        data[offset..offset + 32].copy_from_slice(&[byte; 32]);
    }

    #[test]
    fn parses_pinned_pool_prefix_and_cashback() {
        let mut data = vec![0; POOL_PREFIX_LEN];
        data[..8].copy_from_slice(&POOL_DISCRIMINATOR);
        put_address(&mut data, BASE_MINT_OFFSET, 1);
        put_address(&mut data, POOL_QUOTE_MINT_OFFSET, 2);
        put_address(&mut data, BASE_VAULT_OFFSET, 3);
        put_address(&mut data, QUOTE_VAULT_OFFSET, 4);
        put_address(&mut data, COIN_CREATOR_OFFSET, 5);
        data[CASHBACK_OFFSET] = 1;
        data[VIRTUAL_QUOTE_RESERVES_OFFSET..VIRTUAL_QUOTE_RESERVES_OFFSET + 16]
            .copy_from_slice(&99_i128.to_le_bytes());
        let parsed = parse_pool(&account(data)).expect("fixture must parse");
        assert_eq!(parsed.base_mint, Address::new([1; 32]));
        assert!(parsed.is_cashback_coin);
        assert_eq!(parsed.virtual_quote_reserves, 99);
    }

    #[test]
    fn parses_pool_with_append_only_extension_bytes() {
        let mut data = vec![0; POOL_PREFIX_LEN + 64];
        data[..8].copy_from_slice(&POOL_DISCRIMINATOR);
        put_address(&mut data, BASE_MINT_OFFSET, 1);
        put_address(&mut data, POOL_QUOTE_MINT_OFFSET, 2);
        put_address(&mut data, BASE_VAULT_OFFSET, 3);
        put_address(&mut data, QUOTE_VAULT_OFFSET, 4);
        put_address(&mut data, COIN_CREATOR_OFFSET, 5);
        data[VIRTUAL_QUOTE_RESERVES_OFFSET..VIRTUAL_QUOTE_RESERVES_OFFSET + 16]
            .copy_from_slice(&99_i128.to_le_bytes());

        let parsed = parse_pool(&account(data)).expect("extended fixture must parse");
        assert_eq!(parsed.base_mint, Address::new([1; 32]));
        assert_eq!(parsed.quote_mint, Address::new([2; 32]));
        assert_eq!(parsed.virtual_quote_reserves, 99);
    }

    #[test]
    fn parses_directory_without_execution_fields() {
        let mut data = vec![0; POOL_DIRECTORY_PREFIX_LEN];
        data[..8].copy_from_slice(&POOL_DISCRIMINATOR);
        put_address(&mut data, BASE_MINT_OFFSET, 1);
        put_address(&mut data, POOL_QUOTE_MINT_OFFSET, 2);
        let parsed = parse_pool_directory(&account(data)).expect("directory prefix must parse");
        assert_eq!(parsed.base_mint, Address::new([1; 32]));
        assert_eq!(parsed.quote_mint, Address::new([2; 32]));
    }

    #[test]
    fn rejects_foreign_owner() {
        let mut fixture = account(vec![0; VIRTUAL_QUOTE_RESERVES_OFFSET + 16]);
        fixture.owner = Address::new([1; 32]);
        assert_eq!(parse_pool(&fixture), Err(PumpDecodeError::InvalidOwner));
    }

    #[test]
    fn parses_buy_and_sell_event_prefixes() {
        for (discriminator, expected_kind) in [
            (BUY_EVENT_DISCRIMINATOR, PumpSwapKind::Buy),
            (SELL_EVENT_DISCRIMINATOR, PumpSwapKind::Sell),
        ] {
            let mut data = vec![0; EVENT_POOL_OFFSET + 32];
            data[..8].copy_from_slice(&discriminator);
            data[EVENT_BASE_AMOUNT_OFFSET..EVENT_BASE_AMOUNT_OFFSET + 8]
                .copy_from_slice(&44_u64.to_le_bytes());
            data[EVENT_POOL_BASE_RESERVES_OFFSET..EVENT_POOL_BASE_RESERVES_OFFSET + 8]
                .copy_from_slice(&11_u64.to_le_bytes());
            data[EVENT_POOL_QUOTE_RESERVES_OFFSET..EVENT_POOL_QUOTE_RESERVES_OFFSET + 8]
                .copy_from_slice(&22_u64.to_le_bytes());
            data[EVENT_USER_QUOTE_AMOUNT_OFFSET..EVENT_USER_QUOTE_AMOUNT_OFFSET + 8]
                .copy_from_slice(&33_u64.to_le_bytes());
            data[EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET..EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET + 8]
                .copy_from_slice(&31_u64.to_le_bytes());
            put_address(&mut data, EVENT_POOL_OFFSET, 7);

            let event = parse_swap_event(&data).unwrap().unwrap();
            assert_eq!(event.kind, expected_kind);
            assert_eq!(event.pool, Address::new([7; 32]));
            assert_eq!(event.base_amount, 44);
            assert_eq!(event.quote_amount, 33);
            assert_eq!(event.pool_quote_reserve_delta, 31);
            assert_eq!(event.pool_base_token_reserves, 11);
            assert_eq!(event.pool_quote_token_reserves, 22);
            assert_eq!(event.virtual_quote_reserves, None);
        }
    }

    #[test]
    fn parses_sell_event_virtual_quote_reserves_extension() {
        let mut data = vec![0; SELL_EVENT_VIRTUAL_QUOTE_RESERVES_OFFSET + 16];
        data[..8].copy_from_slice(&SELL_EVENT_DISCRIMINATOR);
        data[EVENT_BASE_AMOUNT_OFFSET..EVENT_BASE_AMOUNT_OFFSET + 8]
            .copy_from_slice(&44_u64.to_le_bytes());
        data[EVENT_POOL_BASE_RESERVES_OFFSET..EVENT_POOL_BASE_RESERVES_OFFSET + 8]
            .copy_from_slice(&11_u64.to_le_bytes());
        data[EVENT_POOL_QUOTE_RESERVES_OFFSET..EVENT_POOL_QUOTE_RESERVES_OFFSET + 8]
            .copy_from_slice(&22_u64.to_le_bytes());
        data[EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET..EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET + 8]
            .copy_from_slice(&31_u64.to_le_bytes());
        data[EVENT_USER_QUOTE_AMOUNT_OFFSET..EVENT_USER_QUOTE_AMOUNT_OFFSET + 8]
            .copy_from_slice(&33_u64.to_le_bytes());
        put_address(&mut data, EVENT_POOL_OFFSET, 7);
        data[SELL_EVENT_VIRTUAL_QUOTE_RESERVES_OFFSET
            ..SELL_EVENT_VIRTUAL_QUOTE_RESERVES_OFFSET + 16]
            .copy_from_slice(&(-9_i128).to_le_bytes());

        let event = parse_swap_event(&data).unwrap().unwrap();
        assert_eq!(event.virtual_quote_reserves, Some(-9));
    }

    #[test]
    fn parses_buy_event_virtual_quote_reserves_after_variable_ix_name() {
        let ix_name = b"buy_exact_quote_in";
        let virtual_offset =
            BUY_EVENT_IX_NAME_LENGTH_OFFSET + 4 + ix_name.len() + BUY_EVENT_POST_IX_NAME_FIELDS_LEN;
        let mut data = vec![0; virtual_offset + 16];
        data[..8].copy_from_slice(&BUY_EVENT_DISCRIMINATOR);
        data[EVENT_BASE_AMOUNT_OFFSET..EVENT_BASE_AMOUNT_OFFSET + 8]
            .copy_from_slice(&44_u64.to_le_bytes());
        data[EVENT_POOL_BASE_RESERVES_OFFSET..EVENT_POOL_BASE_RESERVES_OFFSET + 8]
            .copy_from_slice(&11_u64.to_le_bytes());
        data[EVENT_POOL_QUOTE_RESERVES_OFFSET..EVENT_POOL_QUOTE_RESERVES_OFFSET + 8]
            .copy_from_slice(&22_u64.to_le_bytes());
        data[EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET..EVENT_POOL_QUOTE_RESERVE_DELTA_OFFSET + 8]
            .copy_from_slice(&31_u64.to_le_bytes());
        data[EVENT_USER_QUOTE_AMOUNT_OFFSET..EVENT_USER_QUOTE_AMOUNT_OFFSET + 8]
            .copy_from_slice(&33_u64.to_le_bytes());
        put_address(&mut data, EVENT_POOL_OFFSET, 7);
        data[BUY_EVENT_IX_NAME_LENGTH_OFFSET..BUY_EVENT_IX_NAME_LENGTH_OFFSET + 4]
            .copy_from_slice(&(u32::try_from(ix_name.len()).unwrap()).to_le_bytes());
        data[BUY_EVENT_IX_NAME_LENGTH_OFFSET + 4
            ..BUY_EVENT_IX_NAME_LENGTH_OFFSET + 4 + ix_name.len()]
            .copy_from_slice(ix_name);
        data[virtual_offset..virtual_offset + 16].copy_from_slice(&99_i128.to_le_bytes());

        let event = parse_swap_event(&data).unwrap().unwrap();
        assert_eq!(event.virtual_quote_reserves, Some(99));
    }

    #[test]
    fn ignores_unrelated_event_and_rejects_invalid_swap_event() {
        assert_eq!(parse_swap_event(&[0; 64]), Ok(None));
        assert_eq!(
            parse_swap_event(&BUY_EVENT_DISCRIMINATOR),
            Err(PumpDecodeError::DataTooShort)
        );
    }
}

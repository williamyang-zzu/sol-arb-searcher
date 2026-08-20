//! `PumpSwap` account decoding and public protocol interpretation.

use std::str::FromStr;

use arb_contracts::Address;
use thiserror::Error;

use crate::AccountSnapshot;

pub const POOL_DISCRIMINATOR: [u8; 8] = [241, 154, 109, 4, 17, 177, 109, 188];
pub const GLOBAL_CONFIG_DISCRIMINATOR: [u8; 8] = [149, 8, 156, 202, 160, 252, 176, 217];
pub const POOL_PREFIX_LEN: usize = 261;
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
    fn rejects_foreign_owner() {
        let mut fixture = account(vec![0; VIRTUAL_QUOTE_RESERVES_OFFSET + 16]);
        fixture.owner = Address::new([1; 32]);
        assert_eq!(parse_pool(&fixture), Err(PumpDecodeError::InvalidOwner));
    }
}

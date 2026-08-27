//! Legacy SPL Token and supported Token-2022 compatibility checks.

use std::str::FromStr;

use arb_contracts::Address;
use thiserror::Error;

use crate::AccountSnapshot;

/// Common SPL Token account prefix through the amount field.
pub const TOKEN_ACCOUNT_AMOUNT_PREFIX_LEN: usize = 72;
const TOKEN_ACCOUNT_AMOUNT_OFFSET: usize = 64;

#[must_use]
/// Returns the legacy SPL Token Program address.
///
/// # Panics
///
/// Panics only if the compile-time pinned address is malformed.
pub fn legacy_program_id() -> Address {
    Address::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
        .expect("hard-coded legacy token program id must be valid")
}

#[must_use]
/// Returns the supported Token-2022 Program address.
///
/// # Panics
///
/// Panics only if the compile-time pinned address is malformed.
pub fn token_2022_program_id() -> Address {
    Address::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")
        .expect("hard-coded Token-2022 program id must be valid")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SupportedTokenProgram {
    Legacy,
    Token2022,
}

/// Classifies a mint owner against the supported token Programs.
///
/// # Errors
///
/// Returns [`TokenCompatibilityError`] when the owner is unsupported.
pub fn classify_owner(owner: Address) -> Result<SupportedTokenProgram, TokenCompatibilityError> {
    if owner == legacy_program_id() {
        Ok(SupportedTokenProgram::Legacy)
    } else if owner == token_2022_program_id() {
        Ok(SupportedTokenProgram::Token2022)
    } else {
        Err(TokenCompatibilityError::UnsupportedProgram)
    }
}

/// Reads the fungible amount from the common base layout shared by legacy SPL
/// Token accounts and Token-2022 accounts.
///
/// Extensions are appended after the base account layout, so the amount field
/// remains at the same offset for both supported programs.
///
/// # Errors
///
/// Returns [`TokenCompatibilityError`] for an unsupported owner or truncated
/// account data.
pub fn token_account_amount(account: &AccountSnapshot) -> Result<u64, TokenCompatibilityError> {
    classify_owner(account.owner)?;
    let bytes: [u8; 8] = account
        .data
        .get(TOKEN_ACCOUNT_AMOUNT_OFFSET..TOKEN_ACCOUNT_AMOUNT_OFFSET + 8)
        .ok_or(TokenCompatibilityError::DataTooShort)?
        .try_into()
        .map_err(|_| TokenCompatibilityError::DataTooShort)?;
    Ok(u64::from_le_bytes(bytes))
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum TokenCompatibilityError {
    #[error("mint is not owned by a supported token program")]
    UnsupportedProgram,
    #[error("token account data is shorter than the common amount prefix")]
    DataTooShort,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_both_supported_programs() {
        assert_eq!(
            classify_owner(legacy_program_id()),
            Ok(SupportedTokenProgram::Legacy)
        );
        assert_eq!(
            classify_owner(token_2022_program_id()),
            Ok(SupportedTokenProgram::Token2022)
        );
    }

    #[test]
    fn reads_amount_from_legacy_and_token_2022_accounts() {
        for owner in [legacy_program_id(), token_2022_program_id()] {
            let mut data = vec![0; TOKEN_ACCOUNT_AMOUNT_PREFIX_LEN + 32];
            data[TOKEN_ACCOUNT_AMOUNT_OFFSET..TOKEN_ACCOUNT_AMOUNT_OFFSET + 8]
                .copy_from_slice(&42_u64.to_le_bytes());
            let account = AccountSnapshot {
                address: Address::new([1; 32]),
                owner,
                slot: 1,
                local_sequence: 0,
                data,
            };
            assert_eq!(token_account_amount(&account), Ok(42));
        }
    }
}

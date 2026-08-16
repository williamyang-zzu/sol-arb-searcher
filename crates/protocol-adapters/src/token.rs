//! Legacy SPL Token and supported Token-2022 compatibility checks.

use std::str::FromStr;

use arb_contracts::Address;
use thiserror::Error;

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

#[derive(Debug, Error, Eq, PartialEq)]
pub enum TokenCompatibilityError {
    #[error("mint is not owned by a supported token program")]
    UnsupportedProgram,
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
}

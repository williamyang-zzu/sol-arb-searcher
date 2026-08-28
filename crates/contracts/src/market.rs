//! Public identifiers and versioned snapshot references shared across processes.

use core::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// A transport-neutral Solana address.
#[derive(Clone, Copy, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Address([u8; 32]);

impl Address {
    #[must_use]
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn to_bytes(self) -> [u8; 32] {
        self.0
    }

    #[must_use]
    pub fn is_default(self) -> bool {
        self.0 == [0; 32]
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&bs58::encode(self.0).into_string())
    }
}

impl FromStr for Address {
    type Err = AddressError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let decoded = bs58::decode(value)
            .into_vec()
            .map_err(|_| AddressError::InvalidBase58)?;
        let bytes: [u8; 32] = decoded
            .try_into()
            .map_err(|_| AddressError::InvalidLength)?;
        Ok(Self(bytes))
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum AddressError {
    #[error("address is not valid base58")]
    InvalidBase58,
    #[error("address must decode to exactly 32 bytes")]
    InvalidLength,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct CandidateKey {
    pub target_mint: Address,
    pub pump_pool: Address,
    pub meteora_pool: Address,
}

impl CandidateKey {
    #[must_use]
    pub fn id(self) -> CandidateId {
        let mut hasher = Sha256::new();
        hasher.update(self.target_mint.to_bytes());
        hasher.update(self.pump_pool.to_bytes());
        hasher.update(self.meteora_pool.to_bytes());
        CandidateId(hasher.finalize().into())
    }
}

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct CandidateId(pub [u8; 32]);

impl fmt::Debug for CandidateId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "CandidateId({})",
            bs58::encode(self.0).into_string()
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SnapshotRef {
    pub source_slot: u64,
    pub version: u64,
    pub observed_at_unix_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_round_trip_is_exact() {
        let address = Address::new([7; 32]);
        assert_eq!(address.to_string().parse(), Ok(address));
    }

    #[test]
    fn candidate_id_is_stable_and_order_sensitive() {
        let first = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        let second = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([3; 32]),
            meteora_pool: Address::new([2; 32]),
        };
        assert_eq!(first.id(), first.id());
        assert_ne!(first.id(), second.id());
    }
}

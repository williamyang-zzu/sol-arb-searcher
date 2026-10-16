//! Transport-neutral execution request and attempt identity contracts.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::market::{Address, CandidateId, CandidateKey, SnapshotRef};

pub const CURRENT_SCHEMA_VERSION: u16 = 4;
pub const MAX_CANDIDATES_PER_UPDATE: usize = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ExecutionMode {
    PumpToMeteora,
    MeteoraToPump,
    BestDirection,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct ExecutionProfileId(pub u64);

/// Pool-side public accounts required to prepare an executor call.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MarketExecutionContext {
    pub target_token_program: Address,
    pub pump_is_cashback_coin: bool,
    pub pump_global_config: Address,
    pub pump_base_vault: Address,
    pub pump_quote_vault: Address,
    pub pump_protocol_fee_recipient: Address,
    pub pump_buyback_fee_recipient: Address,
    pub pump_coin_creator: Address,
    pub meteora_bitmap_extension: Option<Address>,
    pub meteora_reserve_x: Address,
    pub meteora_reserve_y: Address,
    pub meteora_oracle: Address,
    pub meteora_bin_arrays: Vec<Address>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CandidateUpdate {
    pub candidate_id: CandidateId,
    pub candidate_version: u64,
    pub execution_profile_id: ExecutionProfileId,
    pub key: CandidateKey,
    pub snapshot: SnapshotRef,
    pub valid_until_slot: u64,
    pub market: MarketExecutionContext,
}

impl CandidateUpdate {
    /// Validates identity, freshness, and execution-account shape.
    ///
    /// # Errors
    ///
    /// Returns [`ContractError`] when the request is stale or malformed.
    pub fn validate(&self, observed_slot: u64) -> Result<(), ContractError> {
        if self.candidate_id != self.key.id() {
            return Err(ContractError::CandidateIdMismatch);
        }
        if self.candidate_version == 0 || self.snapshot.version == 0 {
            return Err(ContractError::ZeroVersion);
        }
        if self.valid_until_slot < self.snapshot.source_slot
            || observed_slot > self.valid_until_slot
        {
            return Err(ContractError::ExpiredCandidate);
        }
        if self.market.meteora_bin_arrays.is_empty() || self.market.meteora_bin_arrays.len() > 4 {
            return Err(ContractError::InvalidBinArrayCount);
        }
        if self
            .market
            .meteora_bin_arrays
            .iter()
            .any(|key| key.is_default())
        {
            return Err(ContractError::DefaultAddress);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FeedPayload {
    Set(Vec<CandidateUpdate>),
    Clear,
    Heartbeat { observed_slot: u64 },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CandidateEnvelope {
    pub schema_version: u16,
    pub stream_epoch: u64,
    pub sequence: u64,
    pub source_health: crate::SourceHealth,
    pub payload: FeedPayload,
}

impl CandidateEnvelope {
    /// Validates the wire-contract and stream versions.
    ///
    /// # Errors
    ///
    /// Returns [`ContractError`] for an unsupported schema or zero version.
    pub fn validate_version(&self) -> Result<(), ContractError> {
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(ContractError::UnsupportedSchemaVersion(self.schema_version));
        }
        if self.stream_epoch == 0 || self.sequence == 0 {
            return Err(ContractError::ZeroVersion);
        }
        if let FeedPayload::Set(candidates) = &self.payload {
            if candidates.is_empty() || candidates.len() > MAX_CANDIDATES_PER_UPDATE {
                return Err(ContractError::InvalidCandidateBatchSize);
            }
            let mut identities = HashSet::with_capacity(candidates.len());
            if candidates
                .iter()
                .any(|candidate| !identities.insert(candidate.candidate_id))
            {
                return Err(ContractError::DuplicateCandidate);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum ContractError {
    #[error("unsupported schema version {0}")]
    UnsupportedSchemaVersion(u16),
    #[error("candidate id does not match candidate key")]
    CandidateIdMismatch,
    #[error("candidate or stream version must be non-zero")]
    ZeroVersion,
    #[error("candidate is expired or has an invalid validity range")]
    ExpiredCandidate,
    #[error("best-direction candidates require one to four bin arrays")]
    InvalidBinArrayCount,
    #[error("required address cannot be the default address")]
    DefaultAddress,
    #[error("candidate batch must contain between one and ten entries")]
    InvalidCandidateBatchSize,
    #[error("candidate batch contains a duplicate candidate")]
    DuplicateCandidate,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update() -> CandidateUpdate {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(9),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 2,
                observed_at_unix_ms: 3,
            },
            valid_until_slot: 110,
            market: MarketExecutionContext {
                target_token_program: Address::new([4; 32]),
                pump_is_cashback_coin: true,
                pump_global_config: Address::new([5; 32]),
                pump_base_vault: Address::new([6; 32]),
                pump_quote_vault: Address::new([7; 32]),
                pump_protocol_fee_recipient: Address::new([8; 32]),
                pump_buyback_fee_recipient: Address::new([9; 32]),
                pump_coin_creator: Address::new([10; 32]),
                meteora_bitmap_extension: None,
                meteora_reserve_x: Address::new([11; 32]),
                meteora_reserve_y: Address::new([12; 32]),
                meteora_oracle: Address::new([13; 32]),
                meteora_bin_arrays: vec![Address::new([14; 32])],
            },
        }
    }

    #[test]
    fn rejects_expired_candidate() {
        assert_eq!(update().validate(111), Err(ContractError::ExpiredCandidate));
    }

    #[test]
    fn validates_current_candidate() {
        assert_eq!(update().validate(105), Ok(()));
    }

    #[test]
    fn candidate_batch_is_bounded_and_unique() {
        let candidate = update();
        let envelope = CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: 1,
            sequence: 1,
            source_health: crate::SourceHealth::default(),
            payload: FeedPayload::Set(vec![candidate.clone(), candidate]),
        };
        assert_eq!(
            envelope.validate_version(),
            Err(ContractError::DuplicateCandidate)
        );

        let empty = CandidateEnvelope {
            payload: FeedPayload::Set(Vec::new()),
            ..envelope
        };
        assert_eq!(
            empty.validate_version(),
            Err(ContractError::InvalidCandidateBatchSize)
        );
    }
}

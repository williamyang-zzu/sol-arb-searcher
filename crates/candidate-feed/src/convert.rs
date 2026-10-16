use arb_contracts::{
    Address, CandidateEnvelope, CandidateId, CandidateKey, CandidateUpdate, ExecutionProfileId,
    FeedPayload, MarketExecutionContext, SnapshotRef,
};
use thiserror::Error;

use crate::pb;

fn bytes(address: Address) -> Vec<u8> {
    address.to_bytes().to_vec()
}

fn address(value: &[u8]) -> Result<Address, FeedConversionError> {
    let bytes: [u8; 32] = value
        .try_into()
        .map_err(|_| FeedConversionError::InvalidAddressLength)?;
    Ok(Address::new(bytes))
}

impl From<CandidateEnvelope> for pb::CandidateEnvelope {
    fn from(value: CandidateEnvelope) -> Self {
        let payload = match value.payload {
            FeedPayload::Set(candidates) => {
                pb::candidate_envelope::Payload::SetCandidates(pb::CandidateBatch {
                    candidates: candidates.into_iter().map(Into::into).collect(),
                })
            }
            FeedPayload::Clear => {
                pb::candidate_envelope::Payload::ClearCandidate(pb::ClearCandidate {})
            }
            FeedPayload::Heartbeat { observed_slot } => {
                pb::candidate_envelope::Payload::Heartbeat(pb::Heartbeat { observed_slot })
            }
        };
        Self {
            schema_version: u32::from(value.schema_version),
            stream_epoch: value.stream_epoch,
            sequence: value.sequence,
            source_ready: value.source_health.ready,
            source_slot: value.source_health.observed_slot,
            payload: Some(payload),
        }
    }
}

impl From<CandidateUpdate> for pb::CandidateUpdate {
    fn from(value: CandidateUpdate) -> Self {
        Self {
            candidate_id: value.candidate_id.0.to_vec(),
            candidate_version: value.candidate_version,
            execution_profile_id: value.execution_profile_id.0,
            target_mint: bytes(value.key.target_mint),
            pump_pool: bytes(value.key.pump_pool),
            meteora_pool: bytes(value.key.meteora_pool),
            source_slot: value.snapshot.source_slot,
            snapshot_version: value.snapshot.version,
            observed_at_unix_ms: value.snapshot.observed_at_unix_ms,
            valid_until_slot: value.valid_until_slot,
            market: Some(value.market.into()),
        }
    }
}

impl From<MarketExecutionContext> for pb::MarketExecutionContext {
    fn from(value: MarketExecutionContext) -> Self {
        Self {
            target_token_program: bytes(value.target_token_program),
            pump_is_cashback_coin: value.pump_is_cashback_coin,
            pump_global_config: bytes(value.pump_global_config),
            pump_base_vault: bytes(value.pump_base_vault),
            pump_quote_vault: bytes(value.pump_quote_vault),
            pump_protocol_fee_recipient: bytes(value.pump_protocol_fee_recipient),
            pump_buyback_fee_recipient: bytes(value.pump_buyback_fee_recipient),
            pump_coin_creator: bytes(value.pump_coin_creator),
            meteora_bitmap_extension: value.meteora_bitmap_extension.map(bytes),
            meteora_reserve_x: bytes(value.meteora_reserve_x),
            meteora_reserve_y: bytes(value.meteora_reserve_y),
            meteora_oracle: bytes(value.meteora_oracle),
            meteora_bin_arrays: value.meteora_bin_arrays.into_iter().map(bytes).collect(),
        }
    }
}

impl TryFrom<pb::CandidateEnvelope> for CandidateEnvelope {
    type Error = FeedConversionError;

    fn try_from(value: pb::CandidateEnvelope) -> Result<Self, Self::Error> {
        let schema_version = value
            .schema_version
            .try_into()
            .map_err(|_| FeedConversionError::InvalidSchemaVersion)?;
        let payload = match value.payload.ok_or(FeedConversionError::MissingPayload)? {
            pb::candidate_envelope::Payload::SetCandidates(batch) => FeedPayload::Set(
                batch
                    .candidates
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<_, _>>()?,
            ),
            pb::candidate_envelope::Payload::ClearCandidate(_) => FeedPayload::Clear,
            pb::candidate_envelope::Payload::Heartbeat(heartbeat) => FeedPayload::Heartbeat {
                observed_slot: heartbeat.observed_slot,
            },
        };
        Ok(Self {
            schema_version,
            stream_epoch: value.stream_epoch,
            sequence: value.sequence,
            source_health: arb_contracts::SourceHealth {
                ready: value.source_ready,
                observed_slot: value.source_slot,
            },
            payload,
        })
    }
}

impl TryFrom<pb::CandidateUpdate> for CandidateUpdate {
    type Error = FeedConversionError;

    fn try_from(value: pb::CandidateUpdate) -> Result<Self, Self::Error> {
        let candidate_id = CandidateId(
            value
                .candidate_id
                .try_into()
                .map_err(|_| FeedConversionError::InvalidCandidateIdLength)?,
        );
        let market = value.market.ok_or(FeedConversionError::MissingMarket)?;
        Ok(Self {
            candidate_id,
            candidate_version: value.candidate_version,
            execution_profile_id: ExecutionProfileId(value.execution_profile_id),
            key: CandidateKey {
                target_mint: address(&value.target_mint)?,
                pump_pool: address(&value.pump_pool)?,
                meteora_pool: address(&value.meteora_pool)?,
            },
            snapshot: SnapshotRef {
                source_slot: value.source_slot,
                version: value.snapshot_version,
                observed_at_unix_ms: value.observed_at_unix_ms,
            },
            valid_until_slot: value.valid_until_slot,
            market: market.try_into()?,
        })
    }
}

impl TryFrom<pb::MarketExecutionContext> for MarketExecutionContext {
    type Error = FeedConversionError;

    fn try_from(value: pb::MarketExecutionContext) -> Result<Self, Self::Error> {
        Ok(Self {
            target_token_program: address(&value.target_token_program)?,
            pump_is_cashback_coin: value.pump_is_cashback_coin,
            pump_global_config: address(&value.pump_global_config)?,
            pump_base_vault: address(&value.pump_base_vault)?,
            pump_quote_vault: address(&value.pump_quote_vault)?,
            pump_protocol_fee_recipient: address(&value.pump_protocol_fee_recipient)?,
            pump_buyback_fee_recipient: address(&value.pump_buyback_fee_recipient)?,
            pump_coin_creator: address(&value.pump_coin_creator)?,
            meteora_bitmap_extension: value
                .meteora_bitmap_extension
                .as_deref()
                .map(address)
                .transpose()?,
            meteora_reserve_x: address(&value.meteora_reserve_x)?,
            meteora_reserve_y: address(&value.meteora_reserve_y)?,
            meteora_oracle: address(&value.meteora_oracle)?,
            meteora_bin_arrays: value
                .meteora_bin_arrays
                .iter()
                .map(|value| address(value))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum FeedConversionError {
    #[error("address must contain exactly 32 bytes")]
    InvalidAddressLength,
    #[error("candidate id must contain exactly 32 bytes")]
    InvalidCandidateIdLength,
    #[error("schema version cannot be represented")]
    InvalidSchemaVersion,
    #[error("candidate envelope is missing a payload")]
    MissingPayload,
    #[error("candidate update is missing market context")]
    MissingMarket,
}

#[cfg(test)]
mod tests {
    use arb_contracts::{
        CandidateKey, FeedPayload, MarketExecutionContext, CURRENT_SCHEMA_VERSION,
    };

    use super::*;

    fn candidate_update() -> CandidateUpdate {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(7),
            key,
            snapshot: SnapshotRef {
                source_slot: 10,
                version: 1,
                observed_at_unix_ms: 20,
            },
            valid_until_slot: 30,
            market: MarketExecutionContext {
                target_token_program: Address::new([4; 32]),
                pump_is_cashback_coin: false,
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
    fn clear_envelope_round_trips() {
        let input = CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: 9,
            sequence: 4,
            source_health: arb_contracts::SourceHealth {
                ready: true,
                observed_slot: 100,
            },
            payload: FeedPayload::Clear,
        };
        let decoded = CandidateEnvelope::try_from(pb::CandidateEnvelope::from(input.clone()));
        assert_eq!(decoded, Ok(input));
    }

    #[test]
    fn candidate_batch_round_trips() {
        let input = CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: 9,
            sequence: 4,
            source_health: arb_contracts::SourceHealth::default(),
            payload: FeedPayload::Set(vec![candidate_update()]),
        };
        let decoded = CandidateEnvelope::try_from(pb::CandidateEnvelope::from(input.clone()));
        assert_eq!(decoded, Ok(input));
    }
}

use arb_contracts::{
    Address, CandidateId, CandidateKey, CandidateUpdate, ExecutionProfileId, ExecutionTrigger,
    MarketExecutionContext, ObservedRouteTelemetry, SnapshotRef, TradeValuation, TriggerEnvelope,
    TriggerEvidence, TriggerId, TriggerReason, TriggerVenue,
};
use thiserror::Error;

use crate::pb;

fn bytes(address: Address) -> Vec<u8> {
    address.to_bytes().to_vec()
}

fn address(value: &[u8]) -> Result<Address, TriggerConversionError> {
    let bytes: [u8; 32] = value
        .try_into()
        .map_err(|_| TriggerConversionError::InvalidAddressLength)?;
    Ok(Address::new(bytes))
}

impl From<TriggerEnvelope> for pb::TriggerEnvelope {
    fn from(value: TriggerEnvelope) -> Self {
        Self {
            target_failed: value.target_failed,
            schema_version: u32::from(value.schema_version),
            stream_epoch: value.stream_epoch,
            sequence: value.sequence,
            trigger: Some(value.trigger.into()),
        }
    }
}

impl From<ExecutionTrigger> for pb::ExecutionTrigger {
    fn from(value: ExecutionTrigger) -> Self {
        let observed_route = value.observed_route.unwrap_or(ObservedRouteTelemetry {
            observed_gap_bps: 0,
            pump_fee_bps: 0,
            meteora_fee_bps: 0,
            required_gap_bps: 0,
        });
        Self {
            evidence_kind: if value.evidence.is_predicted() { 2 } else { 1 },
            impact_state_slot: match value.evidence {
                TriggerEvidence::Predicted { state_slot, .. } => state_slot,
                TriggerEvidence::Executed => 0,
            },
            impact_state_version: match value.evidence {
                TriggerEvidence::Predicted { state_version, .. } => state_version,
                TriggerEvidence::Executed => 0,
            },
            instruction_index: match value.evidence {
                TriggerEvidence::Predicted {
                    instruction_index, ..
                } => instruction_index,
                TriggerEvidence::Executed => 0,
            },
            trigger_id: value.trigger_id.0.to_vec(),
            execution_profile_id: value.execution_profile_id.0,
            trigger_venue: match value.trigger_venue {
                TriggerVenue::Pump => 1,
                TriggerVenue::Meteora => 2,
            },
            trigger_slot: value.trigger_slot,
            observed_at_unix_ms: value.observed_at_unix_ms,
            valid_until_slot: value.valid_until_slot,
            candidate: Some(value.candidate.into()),
            trigger_signature: value.trigger_signature,
            trigger_trade_quote_lamports: value.trigger_trade_quote_lamports,
            trigger_price_move_bps: value.trigger_price_move_bps.unwrap_or(0),
            has_price_movement: value.trigger_price_move_bps.is_some(),
            reason_kind: if value.reason.is_large_trade() { 2 } else { 1 },
            valuation_basis: match value.reason {
                TriggerReason::PriceMovement => 0,
                TriggerReason::LargeTradeIntent {
                    valuation: TradeValuation::DeclaredWsolInput,
                } => 1,
                TriggerReason::LargeTradeIntent {
                    valuation: TradeValuation::LocalTokenInput,
                } => 2,
                TriggerReason::LargeTradeIntent {
                    valuation: TradeValuation::LocalTokenOutput,
                } => 3,
            },
            observed_gap_bps: observed_route.observed_gap_bps,
            pump_fee_bps: observed_route.pump_fee_bps,
            meteora_fee_bps: observed_route.meteora_fee_bps,
            required_gap_bps: observed_route.required_gap_bps,
            has_observed_route_telemetry: value.observed_route.is_some(),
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

impl TryFrom<pb::TriggerEnvelope> for TriggerEnvelope {
    type Error = TriggerConversionError;

    fn try_from(value: pb::TriggerEnvelope) -> Result<Self, Self::Error> {
        Ok(Self {
            target_failed: value.target_failed,
            schema_version: value
                .schema_version
                .try_into()
                .map_err(|_| TriggerConversionError::InvalidSchemaVersion)?,
            stream_epoch: value.stream_epoch,
            sequence: value.sequence,
            trigger: value
                .trigger
                .ok_or(TriggerConversionError::MissingTrigger)?
                .try_into()?,
        })
    }
}

impl TryFrom<pb::ExecutionTrigger> for ExecutionTrigger {
    type Error = TriggerConversionError;

    fn try_from(value: pb::ExecutionTrigger) -> Result<Self, Self::Error> {
        let trigger_id = TriggerId(
            value
                .trigger_id
                .try_into()
                .map_err(|_| TriggerConversionError::InvalidTriggerIdLength)?,
        );
        let trigger_venue = match value.trigger_venue {
            1 => TriggerVenue::Pump,
            2 => TriggerVenue::Meteora,
            _ => return Err(TriggerConversionError::InvalidTriggerVenue),
        };
        let observed_route = (value.has_observed_route_telemetry
            || value.observed_gap_bps != 0
            || value.pump_fee_bps != 0
            || value.meteora_fee_bps != 0
            || value.required_gap_bps != 0)
            .then_some(ObservedRouteTelemetry {
                observed_gap_bps: value.observed_gap_bps,
                pump_fee_bps: value.pump_fee_bps,
                meteora_fee_bps: value.meteora_fee_bps,
                required_gap_bps: value.required_gap_bps,
            });
        Ok(Self {
            evidence: match value.evidence_kind {
                1 if value.impact_state_slot == 0
                    && value.impact_state_version == 0
                    && value.instruction_index == 0 =>
                {
                    TriggerEvidence::Executed
                }
                2 => TriggerEvidence::Predicted {
                    state_slot: value.impact_state_slot,
                    state_version: value.impact_state_version,
                    instruction_index: value.instruction_index,
                },
                _ => return Err(TriggerConversionError::InvalidEvidence),
            },
            trigger_id,
            execution_profile_id: ExecutionProfileId(value.execution_profile_id),
            trigger_venue,
            trigger_slot: value.trigger_slot,
            observed_at_unix_ms: value.observed_at_unix_ms,
            trigger_signature: value.trigger_signature,
            trigger_trade_quote_lamports: value.trigger_trade_quote_lamports,
            trigger_price_move_bps: if value.has_price_movement {
                Some(value.trigger_price_move_bps)
            } else if value.trigger_price_move_bps == 0 {
                None
            } else {
                return Err(TriggerConversionError::InvalidEvidence);
            },
            reason: match (value.reason_kind, value.valuation_basis) {
                (1, 0) => TriggerReason::PriceMovement,
                (2, basis @ 1..=3) => TriggerReason::LargeTradeIntent {
                    valuation: match basis {
                        1 => TradeValuation::DeclaredWsolInput,
                        2 => TradeValuation::LocalTokenInput,
                        _ => TradeValuation::LocalTokenOutput,
                    },
                },
                _ => return Err(TriggerConversionError::InvalidEvidence),
            },
            observed_route,
            valid_until_slot: value.valid_until_slot,
            candidate: value
                .candidate
                .ok_or(TriggerConversionError::MissingCandidate)?
                .try_into()?,
        })
    }
}

impl TryFrom<pb::CandidateUpdate> for CandidateUpdate {
    type Error = TriggerConversionError;

    fn try_from(value: pb::CandidateUpdate) -> Result<Self, Self::Error> {
        let candidate_id = CandidateId(
            value
                .candidate_id
                .try_into()
                .map_err(|_| TriggerConversionError::InvalidCandidateIdLength)?,
        );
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
            market: value
                .market
                .ok_or(TriggerConversionError::MissingMarket)?
                .try_into()?,
        })
    }
}

impl TryFrom<pb::MarketExecutionContext> for MarketExecutionContext {
    type Error = TriggerConversionError;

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
                .map(|item| address(item))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum TriggerConversionError {
    #[error("address must contain exactly 32 bytes")]
    InvalidAddressLength,
    #[error("candidate id must contain exactly 32 bytes")]
    InvalidCandidateIdLength,
    #[error("trigger id must contain exactly 32 bytes")]
    InvalidTriggerIdLength,
    #[error("trigger venue is invalid")]
    InvalidTriggerVenue,
    #[error("trigger evidence origin is invalid or inconsistent")]
    InvalidEvidence,
    #[error("schema version cannot be represented")]
    InvalidSchemaVersion,
    #[error("trigger envelope is missing a trigger")]
    MissingTrigger,
    #[error("execution trigger is missing a candidate")]
    MissingCandidate,
    #[error("candidate update is missing market context")]
    MissingMarket,
}

#[cfg(test)]
mod tests {
    use arb_contracts::{TriggerContractError, CURRENT_TRIGGER_SCHEMA_VERSION};

    use super::*;

    fn trigger() -> ExecutionTrigger {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        ExecutionTrigger {
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([4; 32]),
            execution_profile_id: ExecutionProfileId(5),
            trigger_venue: TriggerVenue::Meteora,
            trigger_slot: 10,
            observed_at_unix_ms: 20,
            trigger_signature: "signature".to_owned(),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_price_move_bps: Some(700),
            observed_route: None,
            valid_until_slot: 15,
            candidate: CandidateUpdate {
                candidate_id: key.id(),
                candidate_version: 1,
                execution_profile_id: ExecutionProfileId(5),
                key,
                snapshot: SnapshotRef {
                    source_slot: 10,
                    version: 1,
                    observed_at_unix_ms: 20,
                },
                valid_until_slot: 15,
                market: MarketExecutionContext {
                    target_token_program: Address::new([6; 32]),
                    pump_is_cashback_coin: true,
                    pump_global_config: Address::new([7; 32]),
                    pump_base_vault: Address::new([8; 32]),
                    pump_quote_vault: Address::new([9; 32]),
                    pump_protocol_fee_recipient: Address::new([10; 32]),
                    pump_buyback_fee_recipient: Address::new([11; 32]),
                    pump_coin_creator: Address::new([12; 32]),
                    meteora_bitmap_extension: Some(Address::new([13; 32])),
                    meteora_reserve_x: Address::new([14; 32]),
                    meteora_reserve_y: Address::new([15; 32]),
                    meteora_oracle: Address::new([16; 32]),
                    meteora_bin_arrays: vec![Address::new([17; 32])],
                },
            },
        }
    }

    #[test]
    fn trigger_envelope_round_trips() {
        let input = TriggerEnvelope {
            target_failed: false,
            schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
            stream_epoch: 7,
            sequence: 8,
            trigger: trigger(),
        };
        let decoded = TriggerEnvelope::try_from(pb::TriggerEnvelope::from(input.clone()));
        assert_eq!(decoded, Ok(input));
    }

    #[test]
    fn predicted_evidence_and_target_failure_round_trip_without_becoming_executed() {
        let mut trigger = trigger();
        trigger.evidence = TriggerEvidence::Predicted {
            state_slot: 9,
            state_version: 4,
            instruction_index: 2,
        };
        let envelope = TriggerEnvelope {
            target_failed: true,
            schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
            stream_epoch: 1,
            sequence: 2,
            trigger,
        };
        assert!(envelope.validate(10).is_ok());
        assert_eq!(
            TriggerEnvelope::try_from(pb::TriggerEnvelope::from(envelope.clone())).unwrap(),
            envelope
        );
        let mut unknown = pb::TriggerEnvelope::from(envelope);
        unknown.trigger.as_mut().unwrap().evidence_kind = 99;
        assert!(TriggerEnvelope::try_from(unknown).is_err());
    }

    #[test]
    fn compatibility_observed_route_telemetry_round_trips() {
        let mut input = trigger();
        input.observed_route = Some(ObservedRouteTelemetry {
            observed_gap_bps: 300,
            pump_fee_bps: 10,
            meteora_fee_bps: 20,
            required_gap_bps: 200,
        });
        let decoded = ExecutionTrigger::try_from(pb::ExecutionTrigger::from(input.clone()));
        assert_eq!(decoded, Ok(input));
    }

    #[test]
    fn legacy_nonzero_route_fields_imply_telemetry_presence() {
        let mut wire = pb::ExecutionTrigger::from(trigger());
        wire.observed_gap_bps = 300;
        wire.pump_fee_bps = 10;
        wire.meteora_fee_bps = 20;
        wire.required_gap_bps = 200;
        wire.has_observed_route_telemetry = false;

        let decoded = ExecutionTrigger::try_from(wire).expect("legacy trigger should decode");
        assert_eq!(
            decoded.observed_route,
            Some(ObservedRouteTelemetry {
                observed_gap_bps: 300,
                pump_fee_bps: 10,
                meteora_fee_bps: 20,
                required_gap_bps: 200,
            })
        );
    }

    #[test]
    fn malformed_trigger_is_rejected_after_round_trip() {
        let mut value = pb::TriggerEnvelope::from(TriggerEnvelope {
            target_failed: false,
            schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
            stream_epoch: 7,
            sequence: 8,
            trigger: trigger(),
        });
        value.trigger.as_mut().unwrap().trigger_id.clear();
        assert_eq!(
            TriggerEnvelope::try_from(value),
            Err(TriggerConversionError::InvalidTriggerIdLength)
        );
        let _ = TriggerContractError::DefaultTriggerId;
    }
    #[test]
    fn typed_large_intent_roundtrip_rejects_unknown_reason_and_old_schema() {
        let mut value = trigger();
        value.reason = TriggerReason::LargeTradeIntent {
            valuation: TradeValuation::DeclaredWsolInput,
        };
        value.evidence = TriggerEvidence::Predicted {
            state_slot: 9,
            state_version: 3,
            instruction_index: 1,
        };
        value.trigger_price_move_bps = None;
        let wire = pb::ExecutionTrigger::from(value.clone());
        assert_eq!(ExecutionTrigger::try_from(wire.clone()).unwrap(), value);
        let mut unknown = wire.clone();
        unknown.valuation_basis = 0;
        assert!(ExecutionTrigger::try_from(unknown).is_err());
        let mut unknown = wire;
        unknown.reason_kind = 0;
        assert!(ExecutionTrigger::try_from(unknown).is_err());
        let old = TriggerEnvelope {
            target_failed: false,
            schema_version: 3,
            stream_epoch: 1,
            sequence: 1,
            trigger: value,
        };
        assert_eq!(
            old.validate(10),
            Err(TriggerContractError::UnsupportedSchemaVersion(3))
        );
    }
}

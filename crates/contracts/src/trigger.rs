//! Short-lived, transport-neutral execution-trigger contracts.

use core::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{CandidateUpdate, ContractError, ExecutionProfileId};

pub const CURRENT_TRIGGER_SCHEMA_VERSION: u16 = 4;

/// Evidence origin, independent of the eventual on-chain transaction envelope.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TriggerEvidence {
    #[default]
    Executed,
    Predicted {
        state_slot: u64,
        state_version: u64,
        instruction_index: u32,
    },
}

impl TriggerEvidence {
    #[must_use]
    pub const fn is_predicted(self) -> bool {
        matches!(self, Self::Predicted { .. })
    }
}

/// Admission semantics; an Entry intent is not an executed swap or a profit quote.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum TriggerReason {
    #[default]
    PriceMovement,
    LargeTradeIntent {
        valuation: TradeValuation,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TradeValuation {
    DeclaredWsolInput,
    LocalTokenInput,
    LocalTokenOutput,
}

impl TriggerReason {
    #[must_use]
    pub const fn is_large_trade(self) -> bool {
        matches!(self, Self::LargeTradeIntent { .. })
    }

    /// Total ordering for pending work; never compare SOL amounts with bps.
    #[must_use]
    pub const fn priority(self, quote_lamports: u64, movement: Option<u32>) -> (u8, u64) {
        match self {
            Self::LargeTradeIntent { .. } => (1, quote_lamports),
            Self::PriceMovement => (
                0,
                match movement {
                    Some(v) => v as u64,
                    None => 0,
                },
            ),
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct TriggerId(pub [u8; 32]);

impl TriggerId {
    #[must_use]
    pub fn is_default(self) -> bool {
        self.0 == [0; 32]
    }
}

impl fmt::Debug for TriggerId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "TriggerId({})",
            bs58::encode(self.0).into_string()
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TriggerVenue {
    Pump,
    Meteora,
}

/// Optional advisory evidence retained for compatibility with observed-gap
/// schedulers. Structural Material Event admission deliberately omits it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ObservedRouteTelemetry {
    pub observed_gap_bps: u32,
    pub pump_fee_bps: u32,
    pub meteora_fee_bps: u32,
    pub required_gap_bps: u32,
}

/// One short-lived activation for a bounded Executor-managed burst.
///
/// Each transaction built from this activation must still receive a distinct
/// attempt identity, submission nonce, message, and signature.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ExecutionTrigger {
    pub reason: TriggerReason,
    pub evidence: TriggerEvidence,
    pub trigger_id: TriggerId,
    pub execution_profile_id: ExecutionProfileId,
    pub trigger_venue: TriggerVenue,
    pub trigger_slot: u64,
    pub observed_at_unix_ms: u64,
    pub trigger_signature: String,
    pub trigger_trade_quote_lamports: u64,
    pub trigger_price_move_bps: Option<u32>,
    pub observed_route: Option<ObservedRouteTelemetry>,
    pub valid_until_slot: u64,
    pub candidate: CandidateUpdate,
}

impl ExecutionTrigger {
    /// Validates the event identity, profile, slot deadline and nested route.
    ///
    /// # Errors
    ///
    /// Returns a typed contract error when identity, telemetry, profile,
    /// validity or nested candidate invariants do not hold.
    pub fn validate(&self, observed_slot: u64) -> Result<(), TriggerContractError> {
        if let TriggerEvidence::Predicted {
            state_slot,
            state_version,
            ..
        } = self.evidence
        {
            // V1 uses a strictly earlier, known baseline, not ambiguous same-slot writes.
            if state_slot == 0
                || state_slot >= self.trigger_slot
                || state_version == 0
                || self.candidate.snapshot.source_slot < state_slot
            {
                return Err(TriggerContractError::InvalidTelemetry);
            }
        }
        if self.trigger_id.is_default() {
            return Err(TriggerContractError::DefaultTriggerId);
        }
        if self.trigger_signature.is_empty()
            || self.trigger_trade_quote_lamports == 0
            || match self.reason {
                TriggerReason::PriceMovement => self.trigger_price_move_bps.is_none_or(|v| v == 0),
                TriggerReason::LargeTradeIntent { .. } => {
                    !self.evidence.is_predicted()
                        || self.trigger_price_move_bps.is_some()
                        || self.observed_route.is_some()
                }
            }
            || self
                .observed_route
                .is_some_and(|route| route.observed_gap_bps < route.required_gap_bps)
        {
            return Err(TriggerContractError::InvalidTelemetry);
        }
        if self.execution_profile_id != self.candidate.execution_profile_id {
            return Err(TriggerContractError::ExecutionProfileMismatch);
        }
        if self.valid_until_slot < self.trigger_slot || observed_slot > self.valid_until_slot {
            return Err(TriggerContractError::ExpiredTrigger);
        }
        self.candidate
            .validate(observed_slot)
            .map_err(TriggerContractError::Candidate)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TriggerEnvelope {
    /// Cancels only unsent work associated with this exact predicted target.
    pub target_failed: bool,
    pub schema_version: u16,
    pub stream_epoch: u64,
    pub sequence: u64,
    pub trigger: ExecutionTrigger,
}

impl TriggerEnvelope {
    /// Validates the stream envelope and its nested execution trigger.
    ///
    /// # Errors
    ///
    /// Returns a typed contract error for an unsupported schema, zero stream
    /// coordinates, or an invalid nested trigger.
    pub fn validate(&self, observed_slot: u64) -> Result<(), TriggerContractError> {
        if self.schema_version != CURRENT_TRIGGER_SCHEMA_VERSION {
            return Err(TriggerContractError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        if self.stream_epoch == 0 || self.sequence == 0 {
            return Err(TriggerContractError::ZeroVersion);
        }
        if self.target_failed && !self.trigger.evidence.is_predicted() {
            return Err(TriggerContractError::InvalidTelemetry);
        }
        self.trigger.validate(observed_slot)
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum TriggerContractError {
    #[error("unsupported trigger schema version {0}")]
    UnsupportedSchemaVersion(u16),
    #[error("trigger stream epoch and sequence must be non-zero")]
    ZeroVersion,
    #[error("trigger id must not be the default value")]
    DefaultTriggerId,
    #[error("trigger and candidate execution profiles do not match")]
    ExecutionProfileMismatch,
    #[error("execution trigger telemetry is missing or internally inconsistent")]
    InvalidTelemetry,
    #[error("execution trigger is expired or has an invalid validity range")]
    ExpiredTrigger,
    #[error("nested candidate is invalid: {0}")]
    Candidate(ContractError),
}

#[cfg(test)]
mod tests {
    use crate::{Address, CandidateKey, MarketExecutionContext, SnapshotRef};

    use super::*;

    fn trigger() -> ExecutionTrigger {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        ExecutionTrigger {
            reason: crate::TriggerReason::PriceMovement,
            evidence: TriggerEvidence::Executed,
            trigger_id: TriggerId([9; 32]),
            execution_profile_id: ExecutionProfileId(7),
            trigger_venue: TriggerVenue::Pump,
            trigger_slot: 100,
            observed_at_unix_ms: 10,
            trigger_signature: "signature".to_owned(),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_price_move_bps: Some(700),
            observed_route: None,
            valid_until_slot: 105,
            candidate: CandidateUpdate {
                candidate_id: key.id(),
                candidate_version: 1,
                execution_profile_id: ExecutionProfileId(7),
                key,
                snapshot: SnapshotRef {
                    source_slot: 100,
                    version: 1,
                    observed_at_unix_ms: 10,
                },
                valid_until_slot: 105,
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
            },
        }
    }

    #[test]
    fn validates_live_trigger_and_rejects_expiry() {
        assert_eq!(trigger().validate(104), Ok(()));
        assert_eq!(
            trigger().validate(106),
            Err(TriggerContractError::ExpiredTrigger)
        );
    }

    #[test]
    fn predicted_baseline_must_be_strictly_pre_target_and_versioned() {
        let mut value = trigger();
        for (slot, version) in [(100, 1), (101, 1), (99, 0), (0, 1)] {
            value.evidence = TriggerEvidence::Predicted {
                state_slot: slot,
                state_version: version,
                instruction_index: 0,
            };
            assert!(value.validate(100).is_err());
        }
        value.evidence = TriggerEvidence::Predicted {
            state_slot: 99,
            state_version: 1,
            instruction_index: 0,
        };
        assert!(value.validate(100).is_ok());
        value.candidate.snapshot.source_slot = 98;
        assert!(value.validate(100).is_err());
        value.candidate.snapshot.source_slot = 100;
        value.evidence = TriggerEvidence::Executed;
        assert!(TriggerEnvelope {
            target_failed: true,
            schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
            stream_epoch: 1,
            sequence: 1,
            trigger: value
        }
        .validate(100)
        .is_err());
    }

    #[test]
    fn accepts_absent_observed_route_telemetry() {
        let value = trigger();
        assert_eq!(value.observed_route, None);
        assert_eq!(value.validate(104), Ok(()));
    }

    #[test]
    fn activating_event_timestamp_is_diagnostic_not_a_validity_deadline() {
        let mut value = trigger();
        value.observed_at_unix_ms = 0;
        assert_eq!(value.validate(104), Ok(()));
    }

    #[test]
    fn rejects_inconsistent_compatibility_telemetry() {
        let mut value = trigger();
        value.observed_route = Some(ObservedRouteTelemetry {
            observed_gap_bps: 99,
            pump_fee_bps: 10,
            meteora_fee_bps: 20,
            required_gap_bps: 100,
        });
        assert_eq!(
            value.validate(104),
            Err(TriggerContractError::InvalidTelemetry)
        );
    }

    #[test]
    fn rejects_zero_material_price_move() {
        let mut value = trigger();
        value.trigger_price_move_bps = Some(0);
        assert_eq!(
            value.validate(104),
            Err(TriggerContractError::InvalidTelemetry)
        );
    }
    #[test]
    fn large_intent_has_typed_amount_evidence_and_no_fake_movement() {
        let mut value = trigger();
        value.reason = TriggerReason::LargeTradeIntent {
            valuation: TradeValuation::LocalTokenInput,
        };
        value.evidence = TriggerEvidence::Predicted {
            state_slot: 99,
            state_version: 1,
            instruction_index: 2,
        };
        value.trigger_price_move_bps = None;
        assert!(value.validate(100).is_ok());
        let bytes = serde_json::to_vec(&value).unwrap();
        assert_eq!(
            serde_json::from_slice::<ExecutionTrigger>(&bytes).unwrap(),
            value
        );
        value.trigger_price_move_bps = Some(1);
        assert!(value.validate(100).is_err());
        value.trigger_price_move_bps = None;
        value.evidence = TriggerEvidence::Executed;
        assert!(value.validate(100).is_err());
        value.reason = TriggerReason::PriceMovement;
        assert!(value.validate(100).is_err());
    }
}

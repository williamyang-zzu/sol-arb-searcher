//! Versioned, transport-neutral operational events for the independent monitor.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Address, AttemptId, CandidateId, TriggerId};

pub const CURRENT_MONITOR_SCHEMA_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorProducer {
    Searcher,
    ExecutorClient,
    Monitor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorStage {
    TriggerPublished,
    TriggerReceived,
    TriggerExpired,
    AccountReadinessFailed,
    BuildSucceeded,
    BuildFailed,
    SimulationSucceeded,
    SimulationReverted,
    SimulationRpcFailed,
    BroadcastSubmitted,
    BroadcastAcknowledged,
    BroadcastUncertain,
    TransactionLanded,
    TransactionReverted,
    TransactionExpired,
}

impl MonitorStage {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TriggerPublished => "trigger-published",
            Self::TriggerReceived => "trigger-received",
            Self::TriggerExpired => "trigger-expired",
            Self::AccountReadinessFailed => "account-readiness-failed",
            Self::BuildSucceeded => "build-succeeded",
            Self::BuildFailed => "build-failed",
            Self::SimulationSucceeded => "simulation-succeeded",
            Self::SimulationReverted => "simulation-reverted",
            Self::SimulationRpcFailed => "simulation-rpc-failed",
            Self::BroadcastSubmitted => "broadcast-submitted",
            Self::BroadcastAcknowledged => "broadcast-acknowledged",
            Self::BroadcastUncertain => "broadcast-uncertain",
            Self::TransactionLanded => "transaction-landed",
            Self::TransactionReverted => "transaction-reverted",
            Self::TransactionExpired => "transaction-expired",
        }
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::SimulationSucceeded
                | Self::SimulationReverted
                | Self::SimulationRpcFailed
                | Self::TransactionLanded
                | Self::TransactionReverted
                | Self::TransactionExpired
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorErrorClass {
    AccountReadiness,
    Build,
    ProgramRollback,
    RpcRateLimited,
    RpcTransport,
    RpcResponse,
    SenderCapacity,
    Unknown,
}

impl MonitorErrorClass {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AccountReadiness => "account-readiness",
            Self::Build => "build",
            Self::ProgramRollback => "program-rollback",
            Self::RpcRateLimited => "rpc-rate-limited",
            Self::RpcTransport => "rpc-transport",
            Self::RpcResponse => "rpc-response",
            Self::SenderCapacity => "sender-capacity",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MonitorEventPayload {
    pub stage: MonitorStage,
    pub trigger_id: Option<TriggerId>,
    pub attempt_id: Option<AttemptId>,
    pub candidate_id: Option<CandidateId>,
    pub target_mint: Option<Address>,
    pub pump_pool: Option<Address>,
    pub meteora_pool: Option<Address>,
    pub signature: Option<String>,
    pub source_slot: Option<u64>,
    pub valid_until_slot: Option<u64>,
    pub blockhash_context_slot: Option<u64>,
    pub last_valid_block_height: Option<u64>,
    pub landed_slot: Option<u64>,
    pub transaction_index: Option<u32>,
    pub compute_units_consumed: Option<u64>,
    pub total_fee_lamports: Option<u64>,
    pub error_class: Option<MonitorErrorClass>,
    /// Bounded, sanitized operational label; never a raw RPC or Program log.
    pub normalized_error: Option<String>,
}

impl MonitorEventPayload {
    #[must_use]
    pub const fn new(stage: MonitorStage) -> Self {
        Self {
            stage,
            trigger_id: None,
            attempt_id: None,
            candidate_id: None,
            target_mint: None,
            pump_pool: None,
            meteora_pool: None,
            signature: None,
            source_slot: None,
            valid_until_slot: None,
            blockhash_context_slot: None,
            last_valid_block_height: None,
            landed_slot: None,
            transaction_index: None,
            compute_units_consumed: None,
            total_fee_lamports: None,
            error_class: None,
            normalized_error: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MonitorEvent {
    pub schema_version: u16,
    pub producer: MonitorProducer,
    pub boot_id: [u8; 16],
    pub sequence: u64,
    pub observed_at_unix_ms: u64,
    pub payload: MonitorEventPayload,
}

impl MonitorEvent {
    /// Validates only the public, storage-neutral event envelope.
    ///
    /// # Errors
    ///
    /// Returns a typed error for unsupported schemas, zero identities, invalid
    /// terminal metrics, or malformed public signatures.
    pub fn validate(&self) -> Result<(), MonitorContractError> {
        if self.schema_version != CURRENT_MONITOR_SCHEMA_VERSION {
            return Err(MonitorContractError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        if self.boot_id == [0; 16] || self.sequence == 0 || self.observed_at_unix_ms == 0 {
            return Err(MonitorContractError::ZeroEnvelopeIdentity);
        }
        if self.payload.signature.as_deref() == Some("") {
            return Err(MonitorContractError::EmptySignature);
        }
        if self.payload.normalized_error.as_ref().is_some_and(|label| {
            label.is_empty()
                || label.len() > 96
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        }) {
            return Err(MonitorContractError::InvalidNormalizedError);
        }
        if self.payload.stage.is_terminal()
            && self.payload.stage != MonitorStage::TransactionExpired
            && self.payload.stage != MonitorStage::SimulationRpcFailed
            && self.payload.signature.is_none()
        {
            return Err(MonitorContractError::MissingTerminalSignature);
        }
        Ok(())
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum MonitorContractError {
    #[error("unsupported monitor schema version {0}")]
    UnsupportedSchemaVersion(u16),
    #[error("monitor boot id, sequence and timestamp must be non-zero")]
    ZeroEnvelopeIdentity,
    #[error("monitor signature must not be empty")]
    EmptySignature,
    #[error("terminal monitor event is missing its public signature")]
    MissingTerminalSignature,
    #[error("normalized monitor error must be a bounded lowercase label")]
    InvalidNormalizedError,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> MonitorEvent {
        let mut payload = MonitorEventPayload::new(MonitorStage::SimulationSucceeded);
        payload.signature = Some("public-signature".to_owned());
        MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::ExecutorClient,
            boot_id: [7; 16],
            sequence: 1,
            observed_at_unix_ms: 10,
            payload,
        }
    }

    #[test]
    fn round_trip_preserves_versioned_event() {
        let event = event();
        let encoded = serde_json::to_vec(&event).unwrap();
        let decoded: MonitorEvent = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, event);
        assert_eq!(decoded.validate(), Ok(()));
    }

    #[test]
    fn rejects_unknown_schema_and_missing_terminal_signature() {
        let mut event = event();
        event.schema_version = CURRENT_MONITOR_SCHEMA_VERSION + 1;
        assert!(matches!(
            event.validate(),
            Err(MonitorContractError::UnsupportedSchemaVersion(_))
        ));
        event.schema_version = CURRENT_MONITOR_SCHEMA_VERSION;
        event.payload.signature = None;
        assert_eq!(
            event.validate(),
            Err(MonitorContractError::MissingTerminalSignature)
        );
    }
}

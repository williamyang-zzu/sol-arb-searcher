//! Versioned, transport-neutral operational events for the independent monitor.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Address, AttemptId, CandidateId, TriggerId, TriggerVenue};

pub const MIN_SUPPORTED_MONITOR_SCHEMA_VERSION: u16 = 1;
pub const CURRENT_MONITOR_SCHEMA_VERSION: u16 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorBroadcastMode {
    Rpc,
    HeliusSwqos,
}

impl MonitorBroadcastMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rpc => "rpc",
            Self::HeliusSwqos => "helius-swqos",
        }
    }
}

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
    ShredStatus,
    ShredPredicted,
    ShredConfirmed,
    ShredTargetFailed,
    MaterialEventDetected,
    CrossVenueRouteRejected,
    CrossVenueRouteSelected,
    TriggerPublished,
    TriggerReceived,
    TriggerExpired,
    AccountReadinessFailed,
    BurstStarted,
    BurstPendingReplaced,
    BurstPreempted,
    BurstEnded,
    BurstTickSkipped,
    BurstAttemptScheduled,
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
            Self::ShredStatus => "shred-status",
            Self::ShredPredicted => "shred-predicted",
            Self::ShredConfirmed => "shred-confirmed",
            Self::ShredTargetFailed => "shred-target-failed",
            Self::MaterialEventDetected => "material-event-detected",
            Self::CrossVenueRouteRejected => "cross-venue-route-rejected",
            Self::CrossVenueRouteSelected => "cross-venue-route-selected",
            Self::TriggerPublished => "trigger-published",
            Self::TriggerReceived => "trigger-received",
            Self::TriggerExpired => "trigger-expired",
            Self::AccountReadinessFailed => "account-readiness-failed",
            Self::BurstStarted => "burst-started",
            Self::BurstPendingReplaced => "burst-pending-replaced",
            Self::BurstPreempted => "burst-preempted",
            Self::BurstEnded => "burst-ended",
            Self::BurstTickSkipped => "burst-tick-skipped",
            Self::BurstAttemptScheduled => "burst-attempt-scheduled",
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

    #[must_use]
    pub const fn is_pre_execution_telemetry(self) -> bool {
        matches!(
            self,
            Self::ShredStatus
                | Self::ShredPredicted
                | Self::ShredConfirmed
                | Self::ShredTargetFailed
                | Self::MaterialEventDetected
                | Self::CrossVenueRouteRejected
                | Self::CrossVenueRouteSelected
                | Self::TriggerPublished
                | Self::TriggerReceived
                | Self::TriggerExpired
                | Self::AccountReadinessFailed
                | Self::BurstStarted
                | Self::BurstPendingReplaced
                | Self::BurstPreempted
                | Self::BurstEnded
                | Self::BurstTickSkipped
        )
    }

    #[must_use]
    pub const fn requires_material_event_identity(self) -> bool {
        matches!(
            self,
            Self::ShredPredicted
                | Self::ShredConfirmed
                | Self::ShredTargetFailed
                | Self::MaterialEventDetected
                | Self::CrossVenueRouteRejected
                | Self::CrossVenueRouteSelected
        )
    }

    #[must_use]
    pub const fn requires_schema_version_three(self) -> bool {
        matches!(
            self,
            Self::BurstStarted
                | Self::BurstPendingReplaced
                | Self::BurstPreempted
                | Self::BurstEnded
                | Self::BurstTickSkipped
                | Self::BurstAttemptScheduled
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorBurstEndReason {
    TargetFailed,
    Timeout,
    MaxTransactions,
    Preempted,
    ContextExpired,
    ExecutionContextFailure,
    Shutdown,
}

impl MonitorBurstEndReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::MaxTransactions => "max-transactions",
            Self::Preempted => "preempted",
            Self::ContextExpired => "context-expired",
            Self::ExecutionContextFailure => "execution-context-failure",
            Self::Shutdown => "shutdown",
            Self::TargetFailed => "target-failed",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorTradeSide {
    Buy,
    Sell,
}

impl MonitorTradeSide {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorRouteRejectionReason {
    TargetNotInUniverse,
    MissingPumpPool,
    MissingPumpFeeState,
    MissingMeteoraPair,
    MissingBothTrades,
    MissingPumpTrade,
    MissingMeteoraTrade,
    StaleTradePrice,
    NotionalMismatch,
    MissingMeteoraState,
    InvalidMeteoraFee,
    InsufficientObservedGap,
}

impl MonitorRouteRejectionReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TargetNotInUniverse => "target-not-in-universe",
            Self::MissingPumpPool => "missing-pump-pool",
            Self::MissingPumpFeeState => "missing-pump-fee-state",
            Self::MissingMeteoraPair => "missing-meteora-pair",
            Self::MissingBothTrades => "missing-both-trades",
            Self::MissingPumpTrade => "missing-pump-trade",
            Self::MissingMeteoraTrade => "missing-meteora-trade",
            Self::StaleTradePrice => "stale-trade-price",
            Self::NotionalMismatch => "notional-mismatch",
            Self::MissingMeteoraState => "missing-meteora-state",
            Self::InvalidMeteoraFee => "invalid-meteora-fee",
            Self::InsufficientObservedGap => "insufficient-observed-gap",
        }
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

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShredWireCounters {
    pub decoded_batches: u64,
    pub legacy_transactions: u64,
    pub v0_transactions: u64,
    pub v1_transactions: u64,
    pub skipped_v1_transactions: u64,
    pub padded_batches: u64,
    pub padding_bytes: u64,
    pub rejected_budget: u64,
    pub rejected_unsupported: u64,
    pub rejected_malformed: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct LargeTradeCounters {
    pub valued: u64,
    pub below_threshold: u64,
    pub amount_pass: u64,
    pub routed_intents: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShredCounters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large_trade: Option<LargeTradeCounters>,
    /// Additive Monitor v5 extension; absence in older records means unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire: Option<ShredWireCounters>,
    pub entry_batches: u64,
    pub decode_rejected: u64,
    pub transactions: u64,
    pub intents: u64,
    pub unknown_state: u64,
    pub unknown_impact: u64,
    pub non_material: u64,
    pub predicted_material: u64,
    pub queue_dropped: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MonitorEventPayload {
    #[serde(default)]
    pub trigger_reason: Option<crate::TriggerReason>,
    #[serde(default)]
    pub executed_trade_quote_lamports: Option<u64>,
    #[serde(default)]
    pub shred_receipt_lead_us: Option<i64>,
    #[serde(default)]
    pub shred_intent_ready_lead_us: Option<i64>,
    #[serde(default)]
    pub shred_counters: Option<ShredCounters>,
    #[serde(default)]
    pub trigger_evidence: Option<crate::TriggerEvidence>,
    #[serde(default)]
    pub shred_lead_ms: Option<i64>,
    #[serde(default)]
    pub executed_price_move_bps: Option<u32>,
    pub stage: MonitorStage,
    #[serde(default)]
    pub trigger_venue: Option<TriggerVenue>,
    #[serde(default)]
    pub trigger_pool: Option<Address>,
    #[serde(default)]
    pub trigger_slot: Option<u64>,
    #[serde(default)]
    pub trigger_signature: Option<String>,
    #[serde(default)]
    pub trigger_trade_side: Option<MonitorTradeSide>,
    #[serde(default)]
    pub trigger_trade_quote_lamports: Option<u64>,
    #[serde(default)]
    pub trigger_price_move_bps: Option<u32>,
    #[serde(default)]
    pub route_rejection_reason: Option<MonitorRouteRejectionReason>,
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
    #[serde(default)]
    pub burst_send_index: Option<u32>,
    #[serde(default)]
    pub elapsed_since_burst_start_ms: Option<u64>,
    #[serde(default)]
    pub burst_end_reason: Option<MonitorBurstEndReason>,
    #[serde(default)]
    pub gross_wsol_delta_lamports: Option<i64>,
    #[serde(default)]
    pub net_wsol_delta_after_tx_fee_lamports: Option<i64>,
    #[serde(default)]
    pub broadcast_mode: Option<MonitorBroadcastMode>,
    #[serde(default)]
    pub configured_tip_lamports: Option<u64>,
    #[serde(default)]
    pub paid_tip_lamports: Option<u64>,
    #[serde(default)]
    pub broadcast_ack_latency_ms: Option<u64>,
    #[serde(default)]
    pub net_wsol_delta_after_all_fees_lamports: Option<i64>,

    pub error_class: Option<MonitorErrorClass>,
    /// Bounded, sanitized operational label; never a raw RPC or Program log.
    pub normalized_error: Option<String>,
}

impl MonitorEventPayload {
    #[must_use]
    pub const fn new(stage: MonitorStage) -> Self {
        Self {
            stage,
            trigger_reason: None,
            executed_trade_quote_lamports: None,
            shred_receipt_lead_us: None,
            shred_intent_ready_lead_us: None,
            shred_counters: None,
            trigger_evidence: None,
            shred_lead_ms: None,
            executed_price_move_bps: None,
            trigger_venue: None,
            trigger_pool: None,
            trigger_slot: None,
            trigger_signature: None,
            trigger_trade_side: None,
            trigger_trade_quote_lamports: None,
            trigger_price_move_bps: None,
            route_rejection_reason: None,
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
            burst_send_index: None,
            elapsed_since_burst_start_ms: None,
            burst_end_reason: None,
            gross_wsol_delta_lamports: None,
            net_wsol_delta_after_tx_fee_lamports: None,
            broadcast_mode: None,
            configured_tip_lamports: None,
            paid_tip_lamports: None,
            broadcast_ack_latency_ms: None,
            net_wsol_delta_after_all_fees_lamports: None,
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
    #[allow(clippy::too_many_lines)] // Version gates and identity invariants are one auditable contract.
    pub fn validate(&self) -> Result<(), MonitorContractError> {
        if !(MIN_SUPPORTED_MONITOR_SCHEMA_VERSION..=CURRENT_MONITOR_SCHEMA_VERSION)
            .contains(&self.schema_version)
        {
            return Err(MonitorContractError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        if self.schema_version < 2 && self.payload.stage.is_pre_execution_telemetry() {
            return Err(MonitorContractError::StageRequiresSchemaVersionTwo);
        }
        if self.schema_version < 3 && self.payload.stage.requires_schema_version_three() {
            return Err(MonitorContractError::StageRequiresSchemaVersionThree);
        }
        if self.schema_version < 4
            && (self.payload.broadcast_mode.is_some()
                || self.payload.configured_tip_lamports.is_some()
                || self.payload.paid_tip_lamports.is_some()
                || self.payload.broadcast_ack_latency_ms.is_some()
                || self
                    .payload
                    .net_wsol_delta_after_all_fees_lamports
                    .is_some())
        {
            return Err(MonitorContractError::SenderRequiresSchemaVersionFour);
        }
        if self.schema_version < 6
            && (self.payload.trigger_reason.is_some()
                || self.payload.executed_trade_quote_lamports.is_some()
                || self.payload.shred_receipt_lead_us.is_some()
                || self.payload.shred_intent_ready_lead_us.is_some()
                || self
                    .payload
                    .shred_counters
                    .as_ref()
                    .is_some_and(|c| c.large_trade.is_some()))
        {
            return Err(MonitorContractError::IntentRequiresSchemaVersionSix);
        }
        if self
            .payload
            .trigger_reason
            .is_some_and(crate::TriggerReason::is_large_trade)
            && (self.payload.trigger_price_move_bps.is_some()
                || !self
                    .payload
                    .trigger_evidence
                    .is_some_and(crate::TriggerEvidence::is_predicted))
        {
            return Err(MonitorContractError::IncompleteMaterialEventIdentity);
        }
        if self.boot_id == [0; 16] || self.sequence == 0 || self.observed_at_unix_ms == 0 {
            return Err(MonitorContractError::ZeroEnvelopeIdentity);
        }
        if self.schema_version < 5
            && (self.payload.trigger_evidence.is_some()
                || self.payload.shred_lead_ms.is_some()
                || self.payload.executed_price_move_bps.is_some()
                || self.payload.shred_counters.is_some()
                || matches!(
                    self.payload.stage,
                    MonitorStage::ShredPredicted
                        | MonitorStage::ShredConfirmed
                        | MonitorStage::ShredTargetFailed
                        | MonitorStage::ShredStatus
                ))
        {
            return Err(MonitorContractError::EvidenceRequiresSchemaVersionFive);
        }
        if self.payload.signature.as_deref() == Some("") {
            return Err(MonitorContractError::EmptySignature);
        }
        if self.payload.trigger_signature.as_deref() == Some("") {
            return Err(MonitorContractError::EmptyTriggerSignature);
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
        if self.payload.stage.requires_material_event_identity()
            && (self.payload.trigger_id.is_none()
                || self.payload.target_mint.is_none()
                || self.payload.trigger_venue.is_none()
                || self.payload.trigger_pool.is_none()
                || self.payload.trigger_slot.is_none_or(|slot| slot == 0)
                || self.payload.trigger_signature.is_none()
                || self.payload.trigger_trade_side.is_none()
                || self
                    .payload
                    .trigger_trade_quote_lamports
                    .is_none_or(|amount| amount == 0)
                || (self.payload.trigger_price_move_bps.is_none()
                    && !self
                        .payload
                        .trigger_reason
                        .is_some_and(crate::TriggerReason::is_large_trade)))
        {
            return Err(MonitorContractError::IncompleteMaterialEventIdentity);
        }
        if self.payload.stage == MonitorStage::CrossVenueRouteRejected
            && self.payload.route_rejection_reason.is_none()
        {
            return Err(MonitorContractError::MissingRouteRejectionReason);
        }
        if self.payload.stage != MonitorStage::CrossVenueRouteRejected
            && self.payload.route_rejection_reason.is_some()
        {
            return Err(MonitorContractError::UnexpectedRouteRejectionReason);
        }
        if self.payload.stage == MonitorStage::CrossVenueRouteSelected
            && (self.payload.pump_pool.is_none() || self.payload.meteora_pool.is_none())
        {
            return Err(MonitorContractError::IncompleteSelectedRoute);
        }
        if (self.payload.stage == MonitorStage::BurstEnded
            || self.payload.stage == MonitorStage::BurstPreempted)
            != self.payload.burst_end_reason.is_some()
        {
            return Err(MonitorContractError::InvalidBurstEndReason);
        }
        Ok(())
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum MonitorContractError {
    #[error("large-trade intent fields require Monitor schema six")]
    IntentRequiresSchemaVersionSix,
    #[error("prediction evidence requires Monitor schema version five")]
    EvidenceRequiresSchemaVersionFive,
    #[error("Sender monitor telemetry requires schema version 4")]
    SenderRequiresSchemaVersionFour,
    #[error("unsupported monitor schema version {0}")]
    UnsupportedSchemaVersion(u16),
    #[error("pre-execution monitor telemetry requires schema version 2")]
    StageRequiresSchemaVersionTwo,
    #[error("burst monitor telemetry requires schema version 3")]
    StageRequiresSchemaVersionThree,
    #[error("monitor boot id, sequence and timestamp must be non-zero")]
    ZeroEnvelopeIdentity,
    #[error("monitor signature must not be empty")]
    EmptySignature,
    #[error("material trigger signature must not be empty")]
    EmptyTriggerSignature,
    #[error("terminal monitor event is missing its public signature")]
    MissingTerminalSignature,
    #[error("normalized monitor error must be a bounded lowercase label")]
    InvalidNormalizedError,
    #[error("material event telemetry is missing its public event identity")]
    IncompleteMaterialEventIdentity,
    #[error("rejected cross-venue route is missing its structured reason")]
    MissingRouteRejectionReason,
    #[error("route rejection reason is only valid for rejected cross-venue routes")]
    UnexpectedRouteRejectionReason,
    #[error("selected cross-venue route is missing a Pump or Meteora pool")]
    IncompleteSelectedRoute,
    #[error("burst end reason is missing or present on the wrong stage")]
    InvalidBurstEndReason,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_wire_metrics_preserve_old_monitor_v5_unknowns() {
        let old = serde_json::json!({
            "entry_batches": 10, "decode_rejected": 2, "transactions": 3,
            "intents": 1, "unknown_state": 0, "unknown_impact": 0,
            "non_material": 0, "predicted_material": 0, "queue_dropped": 1
        });
        let mut counters: ShredCounters = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(counters.wire, None);
        assert_eq!(serde_json::to_value(&counters).unwrap(), old);
        counters.wire = Some(ShredWireCounters {
            decoded_batches: 8,
            legacy_transactions: 3,
            v1_transactions: 7,
            skipped_v1_transactions: 7,
            ..Default::default()
        });
        let encoded = serde_json::to_vec(&counters).unwrap();
        assert_eq!(
            serde_json::from_slice::<ShredCounters>(&encoded).unwrap(),
            counters
        );
        // Existing serde consumers ignore additive fields; all original values survive.
        let mut value = serde_json::from_slice::<serde_json::Value>(&encoded).unwrap();
        value.as_object_mut().unwrap().remove("wire");
        assert_eq!(value, old);
    }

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
    fn sender_telemetry_is_versioned_and_old_events_remain_readable() {
        let mut event = event();
        event.payload.broadcast_mode = Some(MonitorBroadcastMode::HeliusSwqos);
        event.payload.configured_tip_lamports = Some(5_000);
        assert!(event.validate().is_ok());
        event.schema_version = 3;
        assert_eq!(
            event.validate(),
            Err(MonitorContractError::SenderRequiresSchemaVersionFour)
        );
        let mut value = serde_json::to_value(event).unwrap();
        for field in [
            "broadcast_mode",
            "configured_tip_lamports",
            "paid_tip_lamports",
            "broadcast_ack_latency_ms",
            "net_wsol_delta_after_all_fees_lamports",
        ] {
            value["payload"].as_object_mut().unwrap().remove(field);
        }
        let old: MonitorEvent = serde_json::from_value(value).unwrap();
        assert!(old.validate().is_ok());
        assert!(old.payload.paid_tip_lamports.is_none());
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

    #[test]
    fn material_event_telemetry_round_trips_and_requires_schema_two() {
        let mut payload = MonitorEventPayload::new(MonitorStage::CrossVenueRouteRejected);
        payload.trigger_id = Some(TriggerId([8; 32]));
        payload.target_mint = Some(Address::new([9; 32]));
        payload.trigger_venue = Some(TriggerVenue::Pump);
        payload.trigger_pool = Some(Address::new([10; 32]));
        payload.trigger_slot = Some(42);
        payload.trigger_signature = Some("public-trigger-signature".to_owned());
        payload.trigger_trade_side = Some(MonitorTradeSide::Buy);
        payload.trigger_trade_quote_lamports = Some(50_000_000);
        payload.trigger_price_move_bps = Some(700);
        payload.pump_pool = Some(Address::new([10; 32]));
        payload.meteora_pool = Some(Address::new([11; 32]));
        payload.route_rejection_reason = Some(MonitorRouteRejectionReason::InsufficientObservedGap);
        let mut event = MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::Searcher,
            boot_id: [12; 16],
            sequence: 2,
            observed_at_unix_ms: 20,
            payload,
        };
        assert_eq!(event.validate(), Ok(()));
        let encoded = serde_json::to_vec(&event).unwrap();
        assert_eq!(
            serde_json::from_slice::<MonitorEvent>(&encoded).unwrap(),
            event
        );

        event.schema_version = 1;
        assert_eq!(
            event.validate(),
            Err(MonitorContractError::StageRequiresSchemaVersionTwo)
        );
    }

    #[test]
    fn schema_one_execution_events_remain_valid() {
        let mut event = event();
        event.schema_version = MIN_SUPPORTED_MONITOR_SCHEMA_VERSION;
        assert_eq!(event.validate(), Ok(()));
    }

    #[test]
    fn burst_lifecycle_requires_schema_three_and_end_reason() {
        let mut event = event();
        event.payload = MonitorEventPayload::new(MonitorStage::BurstStarted);
        event.payload.trigger_id = Some(TriggerId([8; 32]));
        assert_eq!(event.validate(), Ok(()));
        event.schema_version = 2;
        assert_eq!(
            event.validate(),
            Err(MonitorContractError::StageRequiresSchemaVersionThree)
        );
        event.schema_version = CURRENT_MONITOR_SCHEMA_VERSION;
        event.payload.stage = MonitorStage::BurstEnded;
        assert_eq!(
            event.validate(),
            Err(MonitorContractError::InvalidBurstEndReason)
        );
        event.payload.burst_end_reason = Some(MonitorBurstEndReason::Timeout);
        assert_eq!(event.validate(), Ok(()));
    }
    #[test]
    fn zero_predicted_movement_is_valid_monitor_evidence_without_a_fake_positive_trigger() {
        let mut event = event();
        event.payload = MonitorEventPayload::new(MonitorStage::ShredPredicted);
        event.payload.trigger_id = Some(TriggerId([1; 32]));
        event.payload.target_mint = Some(Address::new([2; 32]));
        event.payload.trigger_venue = Some(TriggerVenue::Pump);
        event.payload.trigger_pool = Some(Address::new([3; 32]));
        event.payload.trigger_slot = Some(100);
        event.payload.trigger_signature = Some("public-target".into());
        event.payload.trigger_trade_side = Some(MonitorTradeSide::Buy);
        event.payload.trigger_trade_quote_lamports = Some(50_000_000);
        event.payload.trigger_price_move_bps = Some(0);
        event.payload.trigger_reason = Some(crate::TriggerReason::PriceMovement);
        event.payload.trigger_evidence = Some(crate::TriggerEvidence::Predicted {
            state_slot: 99,
            state_version: 1,
            instruction_index: 0,
        });
        assert!(event.validate().is_ok());
        let roundtrip: MonitorEvent =
            serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();
        assert_eq!(roundtrip.payload.trigger_price_move_bps, Some(0));
    }
}

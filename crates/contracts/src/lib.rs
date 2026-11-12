//! Versioned, transport-neutral contracts shared across processes.

pub mod account_preparation;
pub mod execution;
pub mod freshness;
pub mod market;
pub mod monitor;
pub mod outcome;
pub mod trigger;

pub use execution::{
    CandidateEnvelope, CandidateUpdate, ContractError, ExecutionMode, ExecutionProfileId,
    FeedPayload, MarketExecutionContext, CURRENT_SCHEMA_VERSION, MAX_CANDIDATES_PER_UPDATE,
};
pub use freshness::{SourceFreshnessPolicy, SourceHealth, SourceHealthSample};
pub use market::{Address, CandidateId, CandidateKey, SnapshotRef};
pub use monitor::{
    MonitorBurstEndReason, MonitorContractError, MonitorErrorClass, MonitorEvent,
    MonitorEventPayload, MonitorProducer, MonitorRouteRejectionReason, MonitorStage,
    MonitorTradeSide, CURRENT_MONITOR_SCHEMA_VERSION, MIN_SUPPORTED_MONITOR_SCHEMA_VERSION,
};
pub use outcome::{AttemptId, AttemptOutcome, TerminalState};
pub use trigger::{
    ExecutionTrigger, ObservedRouteTelemetry, TradeValuation, TriggerContractError,
    TriggerEnvelope, TriggerEvidence, TriggerId, TriggerReason, TriggerVenue,
    CURRENT_TRIGGER_SCHEMA_VERSION,
};

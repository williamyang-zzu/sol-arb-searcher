//! Versioned, transport-neutral contracts shared across processes.

pub mod execution;
pub mod market;
pub mod outcome;
pub mod trigger;

pub use execution::{
    CandidateEnvelope, CandidateUpdate, ContractError, ExecutionMode, ExecutionProfileId,
    FeedPayload, MarketExecutionContext, CURRENT_SCHEMA_VERSION, MAX_CANDIDATES_PER_UPDATE,
};
pub use market::{Address, CandidateId, CandidateKey, SnapshotRef};
pub use outcome::{AttemptId, AttemptOutcome, TerminalState};
pub use trigger::{
    ExecutionTrigger, TriggerContractError, TriggerEnvelope, TriggerId, TriggerVenue,
    CURRENT_TRIGGER_SCHEMA_VERSION,
};

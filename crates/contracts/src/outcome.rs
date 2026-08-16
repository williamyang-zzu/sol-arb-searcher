//! Broadcast receipt and terminal outcome contracts.

use serde::{Deserialize, Serialize};

use crate::market::{CandidateId, SnapshotRef};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct AttemptId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TerminalState {
    Success,
    Reverted,
    Expired,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AttemptOutcome {
    pub attempt_id: AttemptId,
    pub candidate_id: CandidateId,
    pub candidate_snapshot: SnapshotRef,
    pub signature: String,
    pub blockhash_context_slot: u64,
    pub broadcast_observed_slot: Option<u64>,
    pub landed_slot: Option<u64>,
    pub transaction_index: Option<u32>,
    pub terminal_state: TerminalState,
    pub compute_units_consumed: Option<u64>,
    pub total_fee_lamports: Option<u64>,
    pub normalized_error: Option<String>,
}

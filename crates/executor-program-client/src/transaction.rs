//! Versioned transaction-message construction inputs and validation.

use arb_contracts::{CandidateUpdate, ExecutionMode};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

use crate::{
    accounts::{ExecutorAccounts, ProgramIds},
    instruction::{build_instruction, ExecutionArgs, InstructionBuildError},
};

#[derive(Clone, Debug)]
pub struct RouteRequest {
    pub candidate: CandidateUpdate,
    pub mode: ExecutionMode,
    pub args: ExecutionArgs,
}

impl RouteRequest {
    /// Validates a candidate and builds the selected executor instruction.
    ///
    /// # Errors
    ///
    /// Returns [`RouteBuildError`] when the candidate is stale/malformed or
    /// its instruction arguments cannot be encoded safely.
    pub fn instruction(
        &self,
        trader: Pubkey,
        observed_slot: u64,
    ) -> Result<Instruction, RouteBuildError> {
        self.candidate
            .validate(observed_slot)
            .map_err(RouteBuildError::InvalidCandidate)?;
        let ids = ProgramIds::default();
        let accounts = ExecutorAccounts::derive(trader, &self.candidate, &ids);
        build_instruction(self.mode, self.args, &accounts, &ids)
            .map_err(RouteBuildError::Instruction)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RouteBuildError {
    #[error("candidate validation failed: {0}")]
    InvalidCandidate(arb_contracts::ContractError),
    #[error("instruction construction failed: {0}")]
    Instruction(InstructionBuildError),
}

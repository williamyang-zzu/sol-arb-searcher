//! Fixed-direction, best-direction, and dynamic-amount instruction construction.

use arb_contracts::ExecutionMode;
use solana_instruction::Instruction;
use thiserror::Error;

use crate::accounts::{ExecutorAccounts, ProgramIds};

pub const EXECUTE_BEST_DIRECTION_DISCRIMINATOR: [u8; 8] = [102, 145, 172, 21, 92, 79, 142, 114];
pub const EXECUTE_BEST_DIRECTION_DYNAMIC_DISCRIMINATOR: [u8; 8] =
    [92, 193, 91, 247, 64, 112, 238, 158];
pub const EXECUTE_METEORA_TO_PUMP_DISCRIMINATOR: [u8; 8] = [31, 179, 104, 254, 220, 251, 164, 169];
pub const EXECUTE_PUMP_TO_METEORA_DISCRIMINATOR: [u8; 8] = [135, 92, 142, 245, 71, 215, 35, 169];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixedExecutionArgs {
    pub wsol_amount_in: u64,
    pub min_profit_lamports: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DynamicExecutionArgs {
    pub min_wsol_amount_in: u64,
    pub max_wsol_amount_in: u64,
    pub min_profit_lamports: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionArgs {
    Fixed(FixedExecutionArgs),
    Dynamic(DynamicExecutionArgs),
}

/// Builds one pinned executor instruction and its complete account list.
///
/// # Errors
///
/// Returns [`InstructionBuildError`] when input or Bin Array cardinality is invalid.
pub fn build_instruction(
    mode: ExecutionMode,
    args: ExecutionArgs,
    accounts: &ExecutorAccounts,
    ids: &ProgramIds,
) -> Result<Instruction, InstructionBuildError> {
    let maximum = match mode {
        ExecutionMode::BestDirection => 4,
        ExecutionMode::PumpToMeteora | ExecutionMode::MeteoraToPump => 8,
    };
    if accounts.bin_arrays.is_empty() || accounts.bin_arrays.len() > maximum {
        return Err(InstructionBuildError::InvalidBinArrayCount {
            actual: accounts.bin_arrays.len(),
            maximum,
        });
    }
    let data = match args {
        ExecutionArgs::Fixed(args) => {
            if args.wsol_amount_in == 0 {
                return Err(InstructionBuildError::ZeroInput);
            }
            if args.min_profit_lamports == 0 {
                return Err(InstructionBuildError::ZeroMinimumProfit);
            }
            let discriminator = match mode {
                ExecutionMode::PumpToMeteora => EXECUTE_PUMP_TO_METEORA_DISCRIMINATOR,
                ExecutionMode::MeteoraToPump => EXECUTE_METEORA_TO_PUMP_DISCRIMINATOR,
                ExecutionMode::BestDirection => EXECUTE_BEST_DIRECTION_DISCRIMINATOR,
            };
            let mut data = Vec::with_capacity(24);
            data.extend_from_slice(&discriminator);
            data.extend_from_slice(&args.wsol_amount_in.to_le_bytes());
            data.extend_from_slice(&args.min_profit_lamports.to_le_bytes());
            data
        }
        ExecutionArgs::Dynamic(args) => {
            if mode != ExecutionMode::BestDirection {
                return Err(InstructionBuildError::DynamicRequiresBestDirection);
            }
            if args.min_wsol_amount_in == 0 || args.max_wsol_amount_in < args.min_wsol_amount_in {
                return Err(InstructionBuildError::InvalidDynamicRange);
            }
            if args.min_profit_lamports == 0 {
                return Err(InstructionBuildError::ZeroMinimumProfit);
            }
            let mut data = Vec::with_capacity(32);
            data.extend_from_slice(&EXECUTE_BEST_DIRECTION_DYNAMIC_DISCRIMINATOR);
            data.extend_from_slice(&args.min_wsol_amount_in.to_le_bytes());
            data.extend_from_slice(&args.max_wsol_amount_in.to_le_bytes());
            data.extend_from_slice(&args.min_profit_lamports.to_le_bytes());
            data
        }
    };
    Ok(Instruction {
        program_id: ids.executor,
        accounts: accounts.metas(ids),
        data,
    })
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum InstructionBuildError {
    #[error("WSOL input amount must be greater than zero")]
    ZeroInput,
    #[error("minimum profit must be greater than zero")]
    ZeroMinimumProfit,
    #[error("dynamic amount selection requires best-direction execution")]
    DynamicRequiresBestDirection,
    #[error("dynamic amount range must have a positive minimum no greater than its maximum")]
    InvalidDynamicRange,
    #[error("instruction has {actual} bin arrays, expected one through {maximum}")]
    InvalidBinArrayCount { actual: usize, maximum: usize },
}

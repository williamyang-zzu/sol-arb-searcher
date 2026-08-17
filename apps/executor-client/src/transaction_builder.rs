//! Builds compute-budgeted v0 transactions with reusable ALTs.

use arb_contracts::{CandidateUpdate, ExecutionMode};
use arb_executor_program_client::{
    instruction::ExecutionArgs,
    transaction::{RouteBuildError, RouteRequest},
};
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_hash::Hash;
use solana_instruction::Instruction;
use solana_message::{v0, AddressLookupTableAccount, VersionedMessage};
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;
use thiserror::Error;
use tokio::time::Instant;

use crate::signer::SigningKey;

#[derive(Clone, Debug)]
pub struct BlockhashSnapshot {
    pub blockhash: Hash,
    pub context_slot: u64,
    pub last_valid_block_height: u64,
    pub fetched_at: Instant,
}

#[derive(Clone, Copy, Debug)]
pub struct EnvelopeConfig {
    pub compute_unit_limit: u32,
    pub compute_unit_price_micro_lamports: u64,
}

#[derive(Clone, Debug)]
pub struct PreparedTransaction {
    pub signature: Signature,
    pub wire_bytes: Vec<u8>,
    pub blockhash_context_slot: u64,
    pub last_valid_block_height: u64,
}

/// Builds, signs, serializes, and packet-size-checks a v0 transaction.
///
/// # Errors
///
/// Returns an error for an invalid route, v0 compilation failure,
/// serialization failure, or an encoded transaction larger than 1,232 bytes.
pub fn build_and_sign(
    candidate: CandidateUpdate,
    mode: ExecutionMode,
    args: ExecutionArgs,
    envelope: EnvelopeConfig,
    lookup_table: &AddressLookupTableAccount,
    blockhash: &BlockhashSnapshot,
    signer: &SigningKey,
) -> Result<PreparedTransaction, TransactionBuildError> {
    let route = RouteRequest {
        candidate,
        mode,
        args,
    };
    let route_instruction = route
        .instruction(signer.pubkey(), blockhash.context_slot)
        .map_err(TransactionBuildError::Route)?;
    let instructions = [
        ComputeBudgetInstruction::set_compute_unit_price(
            envelope.compute_unit_price_micro_lamports,
        ),
        ComputeBudgetInstruction::set_compute_unit_limit(envelope.compute_unit_limit),
        route_instruction,
    ];
    build_and_sign_instructions(
        &instructions,
        std::slice::from_ref(lookup_table),
        blockhash,
        signer,
    )
}

/// Builds and signs an arbitrary v0 envelope for control-plane transactions.
///
/// # Errors
///
/// Returns an error when message compilation, signing serialization, or packet
/// size validation fails.
pub fn build_and_sign_instructions(
    instructions: &[Instruction],
    lookup_tables: &[AddressLookupTableAccount],
    blockhash: &BlockhashSnapshot,
    signer: &SigningKey,
) -> Result<PreparedTransaction, TransactionBuildError> {
    let message = v0::Message::try_compile(
        &signer.pubkey(),
        instructions,
        lookup_tables,
        blockhash.blockhash,
    )
    .map_err(|_| TransactionBuildError::MessageCompile)?;
    let message = VersionedMessage::V0(message);
    let signature = signer.sign_message(&message.serialize());
    let transaction = VersionedTransaction {
        signatures: vec![signature],
        message,
    };
    let wire_bytes =
        bincode::serialize(&transaction).map_err(|_| TransactionBuildError::Serialization)?;
    if wire_bytes.len() > 1_232 {
        return Err(TransactionBuildError::PacketTooLarge(wire_bytes.len()));
    }
    Ok(PreparedTransaction {
        signature,
        wire_bytes,
        blockhash_context_slot: blockhash.context_slot,
        last_valid_block_height: blockhash.last_valid_block_height,
    })
}

#[derive(Debug, Error)]
pub enum TransactionBuildError {
    #[error("executor route is invalid: {0}")]
    Route(RouteBuildError),
    #[error("v0 message compilation failed")]
    MessageCompile,
    #[error("signed transaction serialization failed")]
    Serialization,
    #[error("signed transaction is {0} bytes and exceeds the Solana packet limit")]
    PacketTooLarge(usize),
}

#[cfg(test)]
mod tests {
    use arb_contracts::{
        Address, CandidateKey, ExecutionProfileId, MarketExecutionContext, SnapshotRef,
    };
    use arb_executor_program_client::accounts::{ExecutorAccounts, ProgramIds};
    use solana_pubkey::Pubkey;

    use super::*;

    fn candidate() -> CandidateUpdate {
        let key = CandidateKey {
            target_mint: Address::new([1; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        CandidateUpdate {
            candidate_id: key.id(),
            candidate_version: 1,
            execution_profile_id: ExecutionProfileId(1),
            key,
            snapshot: SnapshotRef {
                source_slot: 100,
                version: 1,
                observed_at_unix_ms: 1,
            },
            valid_until_slot: 132,
            market: MarketExecutionContext {
                target_token_program: Address::new([4; 32]),
                pump_is_cashback_coin: true,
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
                meteora_bin_arrays: vec![Address::new([14; 32]), Address::new([15; 32])],
            },
        }
    }

    #[test]
    fn builds_signed_v0_transaction_with_reusable_alt() {
        let candidate = candidate();
        let signer = SigningKey::from_test_seed([42; 32]);
        let ids = ProgramIds::default();
        let accounts = ExecutorAccounts::derive(signer.pubkey(), &candidate, &ids);
        let addresses = accounts
            .metas(&ids)
            .into_iter()
            .filter(|meta| !meta.is_signer)
            .map(|meta| meta.pubkey)
            .collect();
        let alt = AddressLookupTableAccount {
            key: Pubkey::new_from_array([99; 32]),
            addresses,
        };
        let prepared = build_and_sign(
            candidate,
            ExecutionMode::BestDirection,
            ExecutionArgs {
                wsol_amount_in: 5_000_000,
                min_profit_lamports: 10_000,
            },
            EnvelopeConfig {
                compute_unit_limit: 300_000,
                compute_unit_price_micro_lamports: 300,
            },
            &alt,
            &BlockhashSnapshot {
                blockhash: Hash::new_from_array([7; 32]),
                context_slot: 110,
                last_valid_block_height: 200,
                fetched_at: Instant::now(),
            },
            &signer,
        )
        .unwrap();
        assert!(prepared.wire_bytes.len() < 1_232);
        assert_eq!(prepared.blockhash_context_slot, 110);
    }
}

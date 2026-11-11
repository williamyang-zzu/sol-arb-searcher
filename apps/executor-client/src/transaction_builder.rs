//! Builds compute-budgeted v0 transactions with reusable ALTs.

use arb_contracts::{CandidateUpdate, ExecutionMode};
use arb_executor_program_client::{
    accounts::ProgramIds,
    instruction::ExecutionArgs,
    transaction::{RouteBuildError, RouteRequest},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_hash::Hash;
use solana_instruction::Instruction;
use solana_message::{v0, AddressLookupTableAccount, VersionedMessage};
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;
use thiserror::Error;
use tokio::time::Instant;

use crate::sender::SenderTip;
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
    pub submission_nonce: SubmissionNonce,
    pub sender_tip: Option<SenderTip>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubmissionNonce(u128);

impl SubmissionNonce {
    #[must_use]
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn value(self) -> u128 {
        self.0
    }

    fn memo_bytes(self) -> Vec<u8> {
        URL_SAFE_NO_PAD.encode(self.0.to_le_bytes()).into_bytes()
    }
}

#[derive(Clone, Debug)]
pub struct PreparedTransaction {
    pub signature: Signature,
    pub wire_bytes: Vec<u8>,
    pub blockhash_context_slot: u64,
    pub last_valid_block_height: u64,
    pub sender_tip_lamports: u64,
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
    let mut instructions = vec![
        ComputeBudgetInstruction::set_compute_unit_price(
            envelope.compute_unit_price_micro_lamports,
        ),
        ComputeBudgetInstruction::set_compute_unit_limit(envelope.compute_unit_limit),
        route_instruction,
        Instruction::new_with_bytes(
            ProgramIds::default().memo_program,
            &envelope.submission_nonce.memo_bytes(),
            Vec::new(),
        ),
    ];
    if let Some(tip) = envelope.sender_tip {
        instructions.push(
            tip.instruction(signer.pubkey())
                .map_err(|_| TransactionBuildError::InvalidTip)?,
        );
    }
    let mut prepared = build_and_sign_instructions(
        &instructions,
        std::slice::from_ref(lookup_table),
        blockhash,
        signer,
    )?;
    prepared.sender_tip_lamports = envelope.sender_tip.map_or(0, |tip| tip.lamports);
    Ok(prepared)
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
        sender_tip_lamports: 0,
    })
}

#[derive(Debug, Error)]
pub enum TransactionBuildError {
    #[error("Sender tip envelope is invalid")]
    InvalidTip,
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
pub(crate) mod tests {
    use arb_contracts::{
        Address, CandidateKey, ExecutionProfileId, MarketExecutionContext, SnapshotRef,
    };
    use arb_executor_program_client::{
        accounts::{ExecutorAccounts, ProgramIds},
        instruction::{DynamicExecutionArgs, FixedExecutionArgs},
    };
    use solana_pubkey::Pubkey;

    use super::*;

    pub(crate) fn candidate() -> CandidateUpdate {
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
                meteora_bin_arrays: vec![
                    Address::new([14; 32]),
                    Address::new([15; 32]),
                    Address::new([16; 32]),
                    Address::new([17; 32]),
                ],
            },
        }
    }

    fn candidate_with_bin_arrays(count: usize) -> CandidateUpdate {
        let mut candidate = candidate();
        candidate.market.meteora_bin_arrays.truncate(count);
        candidate
    }

    pub(crate) fn reusable_alt(
        candidate: &CandidateUpdate,
        signer: &SigningKey,
    ) -> AddressLookupTableAccount {
        let ids = ProgramIds::default();
        let addresses = ExecutorAccounts::derive(signer.pubkey(), candidate, &ids)
            .metas(&ids)
            .into_iter()
            .filter(|meta| !meta.is_signer)
            .map(|meta| meta.pubkey)
            .collect();
        AddressLookupTableAccount {
            key: Pubkey::new_from_array([99; 32]),
            addresses,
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
            ExecutionArgs::Fixed(FixedExecutionArgs {
                wsol_amount_in: 5_000_000,
                min_profit_lamports: 10_000,
            }),
            EnvelopeConfig {
                compute_unit_limit: 300_000,
                compute_unit_price_micro_lamports: 300,
                submission_nonce: SubmissionNonce::new(1),
                sender_tip: None,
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

    #[test]
    fn tip_preserves_route_bytes_and_fits_fixed_dynamic_and_token_envelopes() {
        let signer = SigningKey::from_test_seed([42; 32]);
        let blockhash = BlockhashSnapshot {
            blockhash: Hash::new_from_array([7; 32]),
            context_slot: 110,
            last_valid_block_height: 200,
            fetched_at: Instant::now(),
        };
        let tip = SenderTip {
            recipient: crate::sender::TIP_ACCOUNTS[0].parse().unwrap(),
            lamports: 5_000,
        };
        for count in 1..=4 {
            for cashback in [false, true] {
                for token in [
                    ProgramIds::default().token_program,
                    "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
                        .parse()
                        .unwrap(),
                ] {
                    let mut candidate = candidate_with_bin_arrays(count);
                    candidate.market.pump_is_cashback_coin = cashback;
                    candidate.market.target_token_program = Address::new(token.to_bytes());
                    candidate.market.meteora_bitmap_extension = Some(Address::new([88; 32]));
                    let alt = reusable_alt(&candidate, &signer);
                    for mode in [
                        ExecutionMode::PumpToMeteora,
                        ExecutionMode::MeteoraToPump,
                        ExecutionMode::BestDirection,
                    ] {
                        for dynamic in [false, true] {
                            if dynamic && mode != ExecutionMode::BestDirection {
                                continue;
                            }
                            let args = if dynamic {
                                ExecutionArgs::Dynamic(DynamicExecutionArgs {
                                    min_wsol_amount_in: 5_000_000,
                                    max_wsol_amount_in: 250_000_000,
                                    min_profit_lamports: 10_000,
                                })
                            } else {
                                ExecutionArgs::Fixed(FixedExecutionArgs {
                                    wsol_amount_in: 5_000_000,
                                    min_profit_lamports: 10_000,
                                })
                            };
                            let build = |sender_tip| {
                                build_and_sign(
                                    candidate.clone(),
                                    mode,
                                    args,
                                    EnvelopeConfig {
                                        compute_unit_limit: 350_000,
                                        compute_unit_price_micro_lamports: 300,
                                        submission_nonce: SubmissionNonce::new(1),
                                        sender_tip,
                                    },
                                    &alt,
                                    &blockhash,
                                    &signer,
                                )
                                .unwrap()
                            };
                            let rpc = build(None);
                            let sender = build(Some(tip));
                            let old: VersionedTransaction =
                                bincode::deserialize(&rpc.wire_bytes).unwrap();
                            let new: VersionedTransaction =
                                bincode::deserialize(&sender.wire_bytes).unwrap();
                            assert_eq!(
                                old.message.instructions()[2].data,
                                new.message.instructions()[2].data
                            );
                            assert_eq!(new.message.instructions().len(), 5);
                            assert_eq!(new.signatures.len(), 1);
                            assert_eq!(sender.sender_tip_lamports, 5_000);
                            assert_eq!(rpc.sender_tip_lamports, 0);
                            assert_ne!(rpc.signature, sender.signature);
                            assert_eq!(sender.wire_bytes, build(Some(tip)).wire_bytes);
                            assert!(sender.wire_bytes.len() <= 1_232);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn submission_nonce_makes_new_sends_unique_and_replays_idempotent() {
        let candidate = candidate();
        let signer = SigningKey::from_test_seed([42; 32]);
        let ids = ProgramIds::default();
        let addresses = ExecutorAccounts::derive(signer.pubkey(), &candidate, &ids)
            .metas(&ids)
            .into_iter()
            .filter(|meta| !meta.is_signer)
            .map(|meta| meta.pubkey)
            .collect();
        let alt = AddressLookupTableAccount {
            key: Pubkey::new_from_array([99; 32]),
            addresses,
        };
        let blockhash = BlockhashSnapshot {
            blockhash: Hash::new_from_array([7; 32]),
            context_slot: 110,
            last_valid_block_height: 200,
            fetched_at: Instant::now(),
        };
        let build = |nonce| {
            build_and_sign(
                candidate.clone(),
                ExecutionMode::BestDirection,
                ExecutionArgs::Fixed(FixedExecutionArgs {
                    wsol_amount_in: 5_000_000,
                    min_profit_lamports: 10_000,
                }),
                EnvelopeConfig {
                    compute_unit_limit: 300_000,
                    compute_unit_price_micro_lamports: 300,
                    submission_nonce: SubmissionNonce::new(nonce),
                    sender_tip: None,
                },
                &alt,
                &blockhash,
                &signer,
            )
            .unwrap()
        };

        let first = build(7);
        let replay = build(7);
        let next = build(8);
        let unique_signatures: std::collections::HashSet<_> =
            (1..=120).map(|nonce| build(nonce).signature).collect();
        assert_eq!(first.signature, replay.signature);
        assert_eq!(first.wire_bytes, replay.wire_bytes);
        assert_ne!(first.signature, next.signature);
        assert_ne!(first.wire_bytes, next.wire_bytes);
        assert_eq!(unique_signatures.len(), 120);

        let transaction: VersionedTransaction = bincode::deserialize(&first.wire_bytes).unwrap();
        let VersionedMessage::V0(message) = transaction.message else {
            panic!("route transaction must remain a v0 message");
        };
        assert_eq!(message.instructions.len(), 4);
    }

    #[test]
    fn one_to_four_bin_array_supersets_fit_v0_packet_and_account_budget() {
        let signer = SigningKey::from_test_seed([42; 32]);
        let blockhash = BlockhashSnapshot {
            blockhash: Hash::new_from_array([7; 32]),
            context_slot: 110,
            last_valid_block_height: 200,
            fetched_at: Instant::now(),
        };
        let mut prior_wire_size = 0;
        for count in 1..=4 {
            let candidate = candidate_with_bin_arrays(count);
            let alt = reusable_alt(&candidate, &signer);
            let prepared = build_and_sign(
                candidate,
                ExecutionMode::BestDirection,
                ExecutionArgs::Fixed(FixedExecutionArgs {
                    wsol_amount_in: 5_000_000,
                    min_profit_lamports: 10_000,
                }),
                EnvelopeConfig {
                    compute_unit_limit: 300_000,
                    compute_unit_price_micro_lamports: 300,
                    submission_nonce: SubmissionNonce::new(count as u128),
                    sender_tip: None,
                },
                &alt,
                &blockhash,
                &signer,
            )
            .unwrap();
            let transaction: VersionedTransaction =
                bincode::deserialize(&prepared.wire_bytes).unwrap();
            let VersionedMessage::V0(message) = transaction.message else {
                panic!("route transaction must remain a v0 message");
            };
            let loaded_accounts: usize = message
                .address_table_lookups
                .iter()
                .map(|lookup| lookup.writable_indexes.len() + lookup.readonly_indexes.len())
                .sum();
            let total_accounts = message.account_keys.len() + loaded_accounts;
            assert!(prepared.wire_bytes.len() <= 1_232);
            assert!(total_accounts <= 64);
            assert!(prepared.wire_bytes.len() >= prior_wire_size);
            prior_wire_size = prepared.wire_bytes.len();
        }
    }

    #[test]
    fn dynamic_amount_instruction_fits_the_same_v0_account_budget() {
        let candidate = candidate();
        let signer = SigningKey::from_test_seed([42; 32]);
        let alt = reusable_alt(&candidate, &signer);
        let prepared = build_and_sign(
            candidate,
            ExecutionMode::BestDirection,
            ExecutionArgs::Dynamic(DynamicExecutionArgs {
                min_wsol_amount_in: 5_000_000,
                max_wsol_amount_in: 250_000_000,
                min_profit_lamports: 10_000,
            }),
            EnvelopeConfig {
                compute_unit_limit: 300_000,
                compute_unit_price_micro_lamports: 300,
                submission_nonce: SubmissionNonce::new(1),
                sender_tip: None,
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
        assert!(prepared.wire_bytes.len() <= 1_232);
    }
}

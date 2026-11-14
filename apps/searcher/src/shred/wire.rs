//! Pinned `EntryBatch` decoder with byte/count limits and no ledger dependency.
use super::view::{EntryTransaction, V1View};
use std::io::{Cursor, Read};

use arb_contracts::monitor::ShredWireCounters;
use bincode::Options;
use entry_wire_message::VersionedMessage as WireMessage;
use entry_wire_transaction::versioned::VersionedTransaction as WireTransaction;
use solana_transaction::versioned::VersionedTransaction;
use thiserror::Error;

pub const MAX_ENTRY_BYTES: usize = 2 * 1024 * 1024;
const MAX_ENTRIES: u64 = 4096;
const MAX_TRANSACTIONS: u64 = 4096;
const LEGACY_TRANSACTION_BYTES: usize = 1232;
const V1_TRANSACTION_BYTES: usize = entry_wire_message::v1::MAX_TRANSACTION_SIZE;
// A malicious sequence length is rejected before allocation by the official codec.
const MAX_SEQUENCE_ALLOCATION: usize = 64 * 1024;

#[derive(Debug, Eq, PartialEq)]
pub struct DecodedBatch {
    pub transactions: Vec<EntryTransaction>,
    pub counters: ShredWireCounters,
    pub observations: Vec<WireObservation>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct WireObservation {
    pub signature: Option<[u8; 64]>,
    pub version: &'static str,
}

type TransactionParts = (EntryTransaction, u8, Option<[u8; 64]>);

fn decode_transaction(cursor: &mut Cursor<&[u8]>) -> Result<TransactionParts, WireError> {
    let start = usize::try_from(cursor.position()).map_err(|_| WireError::Budget)?;
    let bytes = *cursor.get_ref();
    let remaining = bytes.get(start..).ok_or(WireError::Malformed)?;
    let discriminator = *remaining.first().ok_or(WireError::Malformed)?;
    let limit = match discriminator {
        0..=127 => LEGACY_TRANSACTION_BYTES,
        entry_wire_message::v1::V1_PREFIX => V1_TRANSACTION_BYTES,
        _ => return Err(WireError::Unsupported),
    };
    let mut input = &remaining[..remaining.len().min(limit)];
    let before = input.len();
    let config = wincode::config::Configuration::default()
        .with_preallocation_size_limit::<MAX_SEQUENCE_ALLOCATION>();
    // One cumulative reader limit for the whole transaction, not per nested field.
    let transaction: WireTransaction =
        wincode::config::deserialize_from(wincode::io::LimitReader::new(&mut input, limit), config)
            .map_err(|error| match error {
                wincode::ReadError::PreallocationSizeLimit { .. }
                | wincode::ReadError::LengthEncodingOverflow(_) => WireError::Budget,
                wincode::ReadError::Io(wincode::io::ReadError::ReadSizeLimit(_))
                    if before == limit =>
                {
                    WireError::Budget
                }
                wincode::ReadError::InvalidTagEncoding(_)
                | wincode::ReadError::Custom(
                    "invalid message version" | "invalid transaction discriminator",
                ) => WireError::Unsupported,
                _ => WireError::Malformed,
            })?;
    let consumed = before
        .checked_sub(input.len())
        .ok_or(WireError::Malformed)?;
    let end = start.checked_add(consumed).ok_or(WireError::Budget)?;
    cursor.set_position(u64::try_from(end).map_err(|_| WireError::Budget)?);
    let signature = transaction
        .signatures
        .first()
        .map(|s| <[u8; 64]>::try_from(s.as_ref()).expect("official signature is 64 bytes"));
    // Structural wire acceptance is separate from business sanitization. An invalid
    // instruction/header skips that transaction later, without losing valid peers.
    let version = match &transaction.message {
        WireMessage::Legacy(_) => 0,
        WireMessage::V0(_) => 1,
        WireMessage::V1(message) => {
            let valid = transaction.sanitize().is_ok();
            let writable = (0..message.account_keys.len())
                .map(|i| {
                    message.is_maybe_writable_with_reserved_addresses(
                        i,
                        None::<&std::collections::HashSet<entry_wire_message::Address>>,
                    )
                })
                .collect();
            let view = V1View {
                valid,
                signatures: transaction
                    .signatures
                    .iter()
                    .map(|s| {
                        solana_signature::Signature::from(
                            <[u8; 64]>::try_from(s.as_ref()).expect("official signature size"),
                        )
                    })
                    .collect(),
                keys: message
                    .account_keys
                    .iter()
                    .map(|a| solana_pubkey::Pubkey::new_from_array(a.to_bytes()))
                    .collect(),
                instructions: message
                    .instructions
                    .iter()
                    .map(
                        |ix| solana_message::compiled_instruction::CompiledInstruction {
                            program_id_index: ix.program_id_index,
                            accounts: ix.accounts.clone(),
                            data: ix.data.clone(),
                        },
                    )
                    .collect(),
                writable,
                lifetime: message.lifetime_specifier.to_bytes(),
                priority_fee: message.config.priority_fee,
                compute_unit_limit: message.config.compute_unit_limit,
                loaded_accounts_data_size_limit: message.config.loaded_accounts_data_size_limit,
                heap_size: message.config.heap_size,
            };
            return Ok((EntryTransaction::V1(view), 2, signature));
        }
    };
    // Only canonical, fully decoded legacy/v0 bytes cross back to the existing SDK.
    // Modern SDK objects never reach business logic, ALT resolution or contracts.
    let old = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(LEGACY_TRANSACTION_BYTES as u64)
        .reject_trailing_bytes()
        .deserialize(&remaining[..consumed])
        .map_err(|_| WireError::Malformed)?;
    Ok((EntryTransaction::LegacyOrV0(old), version, signature))
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum WireError {
    #[error("Entry message exceeds bounded size/count")]
    Budget,
    #[error("Entry format or transaction version unsupported")]
    Unsupported,
    #[error("Entry payload malformed, truncated or has nonzero trailing bytes")]
    Malformed,
}

fn u64_at(cursor: &mut Cursor<&[u8]>) -> Result<u64, WireError> {
    let mut bytes = [0; 8];
    cursor
        .read_exact(&mut bytes)
        .map_err(|_| WireError::Malformed)?;
    Ok(u64::from_le_bytes(bytes))
}

/// Decode the pinned nonempty `EntryBatch` format. Marker/future formats fail closed.
/// # Errors
/// Rejects unsupported versions, excessive budgets, truncation and trailing data.
pub fn decode_entries(bytes: &[u8]) -> Result<Vec<EntryTransaction>, WireError> {
    decode_batch(bytes).map(|batch| batch.transactions)
}

/// Decode atomically: no transaction or version count escapes a rejected batch.
/// # Errors
/// Rejects unknown formats, malformed transactions and any exhausted budget.
pub fn decode_batch(bytes: &[u8]) -> Result<DecodedBatch, WireError> {
    decode_observed_batch(bytes, false)
}

/// Observations escape only after full batch validation; no modern SDK types cross this boundary.
/// # Errors
/// Same bounded/atomic rejection as `decode_batch`.
pub fn decode_observed_batch(bytes: &[u8], observe: bool) -> Result<DecodedBatch, WireError> {
    if bytes.len() > MAX_ENTRY_BYTES {
        return Err(WireError::Budget);
    }
    let mut cursor = Cursor::new(bytes);
    let count = u64_at(&mut cursor)?;
    if count == 0 {
        return Err(WireError::Unsupported);
    }
    if count > MAX_ENTRIES {
        return Err(WireError::Budget);
    }
    let mut transactions = Vec::new();
    let mut counters = ShredWireCounters::default();
    let mut observations = Vec::new();
    let mut total = 0_u64;
    for _ in 0..count {
        let _num_hashes = u64_at(&mut cursor)?;
        let mut hash = [0; 32];
        cursor
            .read_exact(&mut hash)
            .map_err(|_| WireError::Malformed)?;
        let count = u64_at(&mut cursor)?;
        total = total.checked_add(count).ok_or(WireError::Budget)?;
        if total > MAX_TRANSACTIONS {
            return Err(WireError::Budget);
        }
        for _ in 0..count {
            let (transaction, version, signature) = decode_transaction(&mut cursor)?;
            if observe {
                observations.push(WireObservation {
                    signature,
                    version: match version {
                        0 => "legacy",
                        1 => "v0",
                        _ => "v1",
                    },
                });
            }
            match version {
                0 => counters.legacy_transactions += 1,
                1 => counters.v0_transactions += 1,
                _ => {
                    counters.v1_transactions += 1;
                    // Retained for historical Monitor v5 compatibility: V1 is no longer wire-skipped.
                }
            }
            transactions.push(transaction);
        }
    }
    let end = usize::try_from(cursor.position()).map_err(|_| WireError::Budget)?;
    let padding = bytes.get(end..).ok_or(WireError::Malformed)?;
    // Padding is checked only AFTER parsing every declared Entry and transaction.
    // The raw-message cap includes it. Never trim zeros from transaction contents.
    if padding.iter().any(|byte| *byte != 0) {
        return Err(WireError::Malformed);
    }
    counters.decoded_batches = 1;
    counters.padding_bytes = u64::try_from(padding.len()).map_err(|_| WireError::Budget)?;
    counters.padded_batches = u64::from(!padding.is_empty());
    Ok(DecodedBatch {
        transactions,
        counters,
        observations,
    })
}

/// Encodes controlled fixture batches in the same Entry wire layout.
/// # Panics
/// Only if serialization of a controlled fixture transaction fails.
#[must_use]
pub fn fixture_batch(transactions: &[VersionedTransaction]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    bytes.extend_from_slice(&[0; 32]);
    bytes.extend_from_slice(
        &u64::try_from(transactions.len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    for transaction in transactions {
        bytes.extend(bincode::serialize(transaction).expect("fixture transaction serialization"));
    }
    bytes
}

/// Build unsigned counterfactual fixtures with the official V1 codec. This is
/// for isolated local execution only: original signatures are retained but no
/// longer authenticate the modified message. Never used by production ingestion.
/// # Errors
/// Rejects other versions, malformed/overlong originals, invalid indices or budgets.
pub fn fixture_v1_instruction_data(
    original: &[u8],
    replacements: &[(usize, Vec<u8>)],
) -> Result<Vec<u8>, WireError> {
    if original.len() > V1_TRANSACTION_BYTES || replacements.len() > 8 {
        return Err(WireError::Budget);
    }
    let mut cursor = Cursor::new(original);
    let (view, _, _) = decode_transaction(&mut cursor)?;
    if usize::try_from(cursor.position()).ok() != Some(original.len()) {
        return Err(WireError::Malformed);
    }
    if !matches!(view, EntryTransaction::V1(_)) {
        return Err(WireError::Unsupported);
    }
    let mut tx: WireTransaction =
        wincode::deserialize(original).map_err(|_| WireError::Malformed)?;
    let WireMessage::V1(message) = &mut tx.message else {
        return Err(WireError::Unsupported);
    };
    let mut changed = std::collections::BTreeSet::new();
    for (index, data) in replacements {
        if data.len() > V1_TRANSACTION_BYTES || !changed.insert(*index) {
            return Err(WireError::Budget);
        }
        message
            .instructions
            .get_mut(*index)
            .ok_or(WireError::Malformed)?
            .data
            .clone_from(data);
    }
    tx.sanitize().map_err(|_| WireError::Malformed)?;
    let bytes = wincode::serialize(&tx).map_err(|_| WireError::Malformed)?;
    if bytes.len() > V1_TRANSACTION_BYTES {
        return Err(WireError::Budget);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use solana_message::{v0, Message, VersionedMessage};
    #[test]
    fn legacy_and_v0_batches_roundtrip_without_ledger_sdk() {
        for message in [
            VersionedMessage::Legacy(Message::default()),
            VersionedMessage::V0(v0::Message::default()),
        ] {
            let transaction = VersionedTransaction {
                signatures: vec![],
                message,
            };
            assert_eq!(
                decode_entries(&fixture_batch(std::slice::from_ref(&transaction))).unwrap(),
                vec![EntryTransaction::LegacyOrV0(transaction)]
            );
        }
    }
    #[test]
    fn counts_markers_truncation_and_trailing_bytes_fail_closed() {
        assert_eq!(
            decode_entries(&u64::MAX.to_le_bytes()),
            Err(WireError::Budget)
        );
        assert_eq!(
            decode_entries(&0_u64.to_le_bytes()),
            Err(WireError::Unsupported)
        );
        assert!(decode_entries(&fixture_batch(&[])[..20]).is_err());
        let mut bytes = fixture_batch(&[]);
        bytes.push(9);
        assert_eq!(decode_entries(&bytes), Err(WireError::Malformed));
    }
    fn v1(data_len: usize) -> Vec<u8> {
        wincode::serialize(&WireTransaction {
            signatures: vec![[0; 64].into()],
            message: WireMessage::V1(entry_wire_message::v1::Message {
                header: entry_wire_message::MessageHeader {
                    num_required_signatures: 1,
                    num_readonly_unsigned_accounts: 1,
                    ..Default::default()
                },
                account_keys: vec![[3; 32].into(), [4; 32].into()],
                config: entry_wire_message::v1::TransactionConfig::empty()
                    .with_priority_fee(77)
                    .with_compute_unit_limit(350_000)
                    .with_loaded_accounts_data_size_limit(10_000_000)
                    .with_heap_size(32_768),
                lifetime_specifier: [5; 32].into(),
                instructions: vec![
                    entry_wire_message::compiled_instruction::CompiledInstruction {
                        program_id_index: 1,
                        accounts: vec![0],
                        data: vec![0; data_len],
                    },
                ],
            }),
        })
        .unwrap()
    }

    #[test]
    fn controlled_v1_fixture_edits_preserve_envelope_and_fail_closed() {
        let original = v1(20);
        let changed = fixture_v1_instruction_data(&original, &[(0, vec![7; 24])]).unwrap();
        let mut cursor = Cursor::new(changed.as_slice());
        let (view, _, _) = decode_transaction(&mut cursor).unwrap();
        let EntryTransaction::V1(view) = view else {
            panic!("original version")
        };
        assert_eq!(view.instructions[0].data, vec![7; 24]);
        assert_eq!(
            view.signatures,
            vec![solana_signature::Signature::default()]
        );
        assert_eq!(view.lifetime, [5; 32]);
        assert_eq!(view.priority_fee, Some(77));
        assert_eq!(
            fixture_v1_instruction_data(&original, &[]).unwrap(),
            original
        );
        assert!(fixture_v1_instruction_data(&original, &[(1, vec![])]).is_err());
        assert!(fixture_v1_instruction_data(&original, &[(0, vec![]), (0, vec![])]).is_err());
        let mut padded = original.clone();
        padded.push(0);
        assert!(fixture_v1_instruction_data(&padded, &[]).is_err());
        assert!(fixture_v1_instruction_data(&original[..original.len() - 1], &[]).is_err());
    }

    fn raw_batch(transactions: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = fixture_batch(&[]);
        bytes[48..56].copy_from_slice(&u64::try_from(transactions.len()).unwrap().to_le_bytes());
        for tx in transactions {
            bytes.extend(tx);
        }
        bytes
    }

    #[test]
    fn official_mixed_versions_retain_v1_without_losing_order_or_old_sdk_bytes() {
        use solana_message::{compiled_instruction::CompiledInstruction, MessageHeader};
        let legacy = VersionedTransaction {
            signatures: vec![solana_signature::Signature::from([4; 64])],
            message: VersionedMessage::Legacy(Message {
                header: MessageHeader {
                    num_required_signatures: 1,
                    ..Default::default()
                },
                account_keys: vec![solana_pubkey::Pubkey::new_from_array([7; 32])],
                instructions: vec![CompiledInstruction {
                    program_id_index: 0,
                    accounts: vec![0],
                    data: vec![2, 0],
                }],
                ..Default::default()
            }),
        };
        let v0 = VersionedTransaction {
            signatures: legacy.signatures.clone(),
            message: VersionedMessage::V0(v0::Message {
                header: MessageHeader {
                    num_required_signatures: 1,
                    ..Default::default()
                },
                account_keys: vec![solana_pubkey::Pubkey::new_from_array([8; 32])],
                address_table_lookups: vec![v0::MessageAddressTableLookup {
                    account_key: solana_pubkey::Pubkey::new_from_array([9; 32]),
                    writable_indexes: vec![3, 0],
                    readonly_indexes: vec![5, 1],
                }],
                ..Default::default()
            }),
        };
        let large_v1 = v1(2200);
        assert!(large_v1.len() > LEGACY_TRANSACTION_BYTES);
        for position in 0..=2 {
            let mut txs = vec![
                bincode::serialize(&legacy).unwrap(),
                bincode::serialize(&v0).unwrap(),
            ];
            txs.insert(position, large_v1.clone());
            let decoded = decode_batch(&raw_batch(&txs)).unwrap();
            assert_eq!(decoded.transactions.len(), 3);
            assert!(matches!(
                decoded.transactions[position],
                EntryTransaction::V1(_)
            ));
            let standard = decoded
                .transactions
                .iter()
                .filter_map(|tx| match tx {
                    EntryTransaction::LegacyOrV0(tx) => Some(tx.clone()),
                    EntryTransaction::V1(_) => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(standard, vec![legacy.clone(), v0.clone()]);
            assert_eq!(
                (
                    decoded.counters.legacy_transactions,
                    decoded.counters.v0_transactions,
                    decoded.counters.v1_transactions,
                    decoded.counters.skipped_v1_transactions
                ),
                (1, 1, 1, 0)
            );
            for tx in &standard {
                assert!(txs.contains(&bincode::serialize(tx).unwrap()));
            }
        }
        let decoded = decode_batch(&raw_batch(&[large_v1])).unwrap();
        assert_eq!(decoded.transactions.len(), 1);
        assert_eq!(decoded.counters.skipped_v1_transactions, 0);
    }

    #[test]
    fn v1_projection_keeps_validated_budget_lifetime_and_account_permissions() {
        use crate::shred::view::TransactionView;
        let decoded = decode_batch(&raw_batch(&[v1(20)])).unwrap();
        let tx = &decoded.transactions[0];
        assert!(tx.validate().is_ok());
        assert!(tx.writable(0));
        assert!(!tx.writable(1));
        assert!(!tx.writable(255));
        let EntryTransaction::V1(view) = tx else {
            panic!("expected V1 view");
        };
        assert_eq!(view.priority_fee, Some(77));
        assert_eq!(view.compute_unit_limit, Some(350_000));
        assert_eq!(view.loaded_accounts_data_size_limit, Some(10_000_000));
        assert_eq!(view.heap_size, Some(32_768));
        assert_eq!(view.lifetime, [5; 32]);
    }

    #[test]
    fn padding_is_only_accepted_after_complete_declared_content() {
        // Canonical fields and instruction data already end in zeros.
        let tx = VersionedTransaction {
            signatures: vec![],
            message: VersionedMessage::Legacy(Message::default()),
        };
        let canonical = fixture_batch(std::slice::from_ref(&tx));
        for padding in [1, 155, 28712] {
            let mut bytes = canonical.clone();
            bytes.resize(bytes.len() + padding, 0);
            let decoded = decode_batch(&bytes).unwrap();
            assert_eq!(
                decoded.transactions,
                vec![EntryTransaction::LegacyOrV0(tx.clone())]
            );
            assert_eq!(
                decoded.counters.padding_bytes,
                u64::try_from(padding).unwrap()
            );
            assert_eq!(decoded.counters.padded_batches, 1);
            *bytes.last_mut().unwrap() = 1;
            assert_eq!(decode_batch(&bytes), Err(WireError::Malformed));
        }
        for length in 0..canonical.len() {
            assert!(decode_batch(&canonical[..length]).is_err());
        }
        let mut too_large = fixture_batch(&[]);
        too_large.resize(MAX_ENTRY_BYTES + 1, 0);
        assert_eq!(decode_batch(&too_large), Err(WireError::Budget));
    }

    #[test]
    fn multiple_entries_include_ticks_and_validate_the_entire_batch() {
        let mut bytes = fixture_batch(&[]);
        bytes[..8].copy_from_slice(&2_u64.to_le_bytes());
        bytes.extend_from_slice(&raw_batch(&[v1(0)])[8..]);
        let decoded = decode_batch(&bytes).unwrap();
        assert_eq!(decoded.counters.v1_transactions, 1);
        bytes.push(1);
        assert_eq!(decode_batch(&bytes), Err(WireError::Malformed));
        assert_eq!(
            decode_batch(&raw_batch(&[vec![0, 0x82]])),
            Err(WireError::Unsupported)
        );
        let supported = bincode::serialize(&VersionedTransaction {
            signatures: vec![],
            message: VersionedMessage::V0(v0::Message::default()),
        })
        .unwrap();
        let mut bad_v1 = v1(10);
        bad_v1.pop();
        for rejected in [vec![0x82], bad_v1] {
            assert!(decode_batch(&raw_batch(&[supported.clone(), rejected])).is_err());
        }
        for length in 0..v1(10).len() {
            assert!(decode_batch(&raw_batch(&[v1(10)[..length].to_vec()])).is_err());
        }
    }

    #[test]
    fn transaction_and_allocation_budgets_fail_closed() {
        let oversized_v1 = v1(5000);
        assert_eq!(
            decode_batch(&raw_batch(&[oversized_v1])),
            Err(WireError::Budget)
        );
        let mut too_many = fixture_batch(&[]);
        too_many[48..56].copy_from_slice(&(MAX_TRANSACTIONS + 1).to_le_bytes());
        assert_eq!(decode_batch(&too_many), Err(WireError::Budget));
        // Declares 65535 account keys; the official preallocation guard fires before allocation.
        assert_eq!(
            decode_batch(&raw_batch(&[vec![0, 0, 0, 0, 255, 255, 3]])),
            Err(WireError::Budget)
        );
        let mut entry_overflow = fixture_batch(&[]);
        entry_overflow[..8].copy_from_slice(&(MAX_ENTRIES + 1).to_le_bytes());
        assert_eq!(decode_batch(&entry_overflow), Err(WireError::Budget));
    }
    #[test]
    fn diagnostic_observations_include_v1_without_publishing_rejected_prefixes() {
        let old = VersionedTransaction {
            signatures: vec![solana_signature::Signature::from([7; 64])],
            message: VersionedMessage::Legacy(Message::default()),
        };
        let bytes = raw_batch(&[bincode::serialize(&old).unwrap(), v1(20)]);
        assert!(decode_batch(&bytes).unwrap().observations.is_empty());
        let observed = decode_observed_batch(&bytes, true).unwrap();
        assert_eq!(observed.transactions.len(), 2);
        assert_eq!(observed.transactions[0], EntryTransaction::LegacyOrV0(old));
        assert!(matches!(observed.transactions[1], EntryTransaction::V1(_)));
        assert_eq!(observed.observations.len(), 2);
        assert_eq!(observed.observations[0].signature, Some([7; 64]));
        assert_eq!(observed.observations[1].version, "v1");
        assert_eq!(observed.observations[1].signature, Some([0; 64]));
        let mut corrupt = bytes;
        corrupt.push(1);
        assert_eq!(
            decode_observed_batch(&corrupt, true),
            Err(WireError::Malformed)
        );
    }
}

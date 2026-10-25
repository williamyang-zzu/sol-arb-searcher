//! Pinned `EntryBatch` decoder with byte/count limits and no ledger dependency.
use std::io::{Cursor, Read};

use bincode::Options;
use solana_transaction::versioned::VersionedTransaction;
use thiserror::Error;

pub const MAX_ENTRY_BYTES: usize = 2 * 1024 * 1024;
const MAX_ENTRIES: u64 = 4096;
const MAX_TRANSACTIONS: u64 = 4096;

#[derive(Debug, Error, Eq, PartialEq)]
pub enum WireError {
    #[error("Entry message exceeds bounded size/count")]
    Budget,
    #[error("Entry format or transaction version unsupported")]
    Unsupported,
    #[error("Entry payload truncated or has trailing bytes")]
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
pub fn decode_entries(bytes: &[u8]) -> Result<Vec<VersionedTransaction>, WireError> {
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
            let transaction = bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(1232)
                .deserialize_from::<_, VersionedTransaction>(&mut cursor)
                .map_err(|_| WireError::Unsupported)?;
            transactions.push(transaction);
        }
    }
    if usize::try_from(cursor.position()).ok() != Some(bytes.len()) {
        return Err(WireError::Malformed);
    }
    Ok(transactions)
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
                vec![transaction]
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
}

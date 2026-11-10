//! Versioned-message resolution and conservative direct-swap extraction.
use super::diagnostics::Diagnostics;
use crate::rpc::RpcReconciler;
use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;
use arb_protocol_adapters::{
    impact::{ImpactError, SwapIntent},
    meteora, pump,
};
use solana_message::VersionedMessage;
use solana_transaction::versioned::VersionedTransaction;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct LookupCache {
    tables: BTreeMap<Address, (Instant, AccountSnapshot)>,
    diagnostics: Diagnostics,
}

impl LookupCache {
    #[must_use]
    pub fn diagnosed(diagnostics: Diagnostics) -> Self {
        Self {
            diagnostics,
            ..Self::default()
        }
    }
    /// # Errors
    /// Missing, stale, unactivated or malformed lookup tables are Unknown.
    pub async fn resolve(
        &mut self,
        transaction: &VersionedTransaction,
        slot: u64,
        rpc: &RpcReconciler,
    ) -> Result<Vec<Address>, ImpactError> {
        let _timer = self.diagnostics.timer("lookup-total");
        let signature = if self.diagnostics.enabled() {
            transaction.signatures.first().map(ToString::to_string)
        } else {
            None
        };
        let point = |stage| {
            if let Some(signature) = &signature {
                self.diagnostics.point(signature, slot, stage);
            }
        };
        let before = self.tables.len();
        self.tables
            .retain(|_, (at, _)| at.elapsed() < Duration::from_secs(30));
        self.diagnostics.count_n(
            "alt-cache-expired",
            before.saturating_sub(self.tables.len()),
        );
        if let VersionedMessage::V0(message) = &transaction.message {
            if message.address_table_lookups.len() > 8 {
                point("lookup-table-budget");
                return Err(ImpactError::Unsupported);
            }
            for lookup in &message.address_table_lookups {
                self.diagnostics.count(
                    if self
                        .tables
                        .contains_key(&Address::new(lookup.account_key.to_bytes()))
                    {
                        "alt-table-hit"
                    } else {
                        "alt-table-miss"
                    },
                );
            }
            let missing = message
                .address_table_lookups
                .iter()
                .map(|l| Address::new(l.account_key.to_bytes()))
                .filter(|a| !self.tables.contains_key(a))
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                self.diagnostics.count("alt-rpc-started");
                let timer = self.diagnostics.timer("alt-rpc");
                let response = rpc.accounts(missing, None, None).await;
                drop(timer);
                let (_, accounts) = if let Ok(value) = response {
                    self.diagnostics.count("alt-rpc-ok");
                    value
                } else {
                    self.diagnostics.count("alt-rpc-error");
                    point("lookup-rpc-error");
                    return Err(ImpactError::State);
                };
                for account in accounts {
                    if account.data.len() > 8_248 {
                        point("lookup-account-budget");
                        return Err(ImpactError::State);
                    }
                    while self.tables.len() >= 128 {
                        if let Some(key) =
                            self.tables.iter().min_by_key(|(_, v)| v.0).map(|(k, _)| *k)
                        {
                            self.diagnostics.count("alt-cache-evicted");
                            self.tables.remove(&key);
                        }
                    }
                    self.tables
                        .insert(account.address, (Instant::now(), account));
                }
            }
        }
        let tables = match &transaction.message {
            VersionedMessage::Legacy(_) => Vec::new(),
            VersionedMessage::V0(message) => message
                .address_table_lookups
                .iter()
                .filter_map(|l| {
                    self.tables
                        .get(&Address::new(l.account_key.to_bytes()))
                        .map(|(_, a)| a.clone())
                })
                .collect(),
        };
        let result = resolve_keys(transaction, slot, &tables);
        if result.is_err() {
            point("lookup-state-invalid");
            self.diagnostics
                .count("alt-cache-cleared-invalid-resolution");
            self.tables.clear();
        } // Appended address miss may be retried on a later event.
        result
    }
}

/// Cheap prefilter before any lookup RPC. Unknown CPI/program attribution stays
/// on the executed path instead of causing whole-chain ALT hydration.
#[must_use]
pub fn is_direct_target(transaction: &VersionedTransaction) -> bool {
    transaction.message.instructions().iter().any(|ix| {
        transaction
            .message
            .static_account_keys()
            .get(usize::from(ix.program_id_index))
            .is_some_and(|p| {
                p.to_bytes() == pump::program_id().to_bytes()
                    || p.to_bytes() == meteora::program_id().to_bytes()
            })
    })
}

/// Resolve v0 lookup addresses with activation/deactivation checks at the target slot.
/// # Errors
/// Never guess missing lookup addresses or accept malformed index/header data.
pub fn resolve_keys(
    transaction: &VersionedTransaction,
    slot: u64,
    tables: &[AccountSnapshot],
) -> Result<Vec<Address>, ImpactError> {
    transaction
        .sanitize()
        .map_err(|_| ImpactError::Unsupported)?;
    let mut keys = transaction
        .message
        .static_account_keys()
        .iter()
        .map(|p| Address::new(p.to_bytes()))
        .collect::<Vec<_>>();
    if let VersionedMessage::V0(message) = &transaction.message {
        if message.address_table_lookups.len() > 8 {
            return Err(ImpactError::Unsupported);
        }
        if message.address_table_lookups.is_empty() {
            return Ok(keys);
        }
        let mut writable = Vec::new();
        let mut readonly = Vec::new();
        for lookup in &message.address_table_lookups {
            let table = tables
                .iter()
                .find(|a| a.address.to_bytes() == lookup.account_key.to_bytes())
                .ok_or(ImpactError::State)?;
            if table.owner.to_bytes()
                != solana_address_lookup_table_interface::program::id().to_bytes()
            {
                return Err(ImpactError::State);
            }
            let table =
                solana_address_lookup_table_interface::state::AddressLookupTable::deserialize(
                    &table.data,
                )
                .map_err(|_| ImpactError::State)?;
            // Append-only addresses are safe only after activation; deactivated tables fallback.
            if table.meta.deactivation_slot != u64::MAX || table.meta.last_extended_slot >= slot {
                return Err(ImpactError::State);
            }
            for (indexes, result) in [
                (&lookup.writable_indexes, &mut writable),
                (&lookup.readonly_indexes, &mut readonly),
            ] {
                for index in indexes {
                    result.push(Address::new(
                        table
                            .addresses
                            .get(usize::from(*index))
                            .ok_or(ImpactError::State)?
                            .to_bytes(),
                    ));
                }
            }
        }
        keys.extend(writable);
        keys.extend(readonly);
    }
    if keys.len() > 256 {
        return Err(ImpactError::Unsupported);
    }
    Ok(keys)
}

/// V1 admits exactly one direct protocol swap. Aggregator/CPI and multi-swap
/// transactions fall back to the executed decoder; no signature-wide guessing.
/// # Errors
/// Rejects unknown programs, duplicate swaps, malformed indexes and state mutations.
pub fn extract(
    transaction: &VersionedTransaction,
    keys: &[Address],
) -> Result<(u32, SwapIntent), ImpactError> {
    let mut found = None;
    for (index, ix) in transaction.message.instructions().iter().enumerate() {
        let program = *keys
            .get(usize::from(ix.program_id_index))
            .ok_or(ImpactError::Unsupported)?;
        if program == pump::program_id() || program == meteora::program_id() {
            if found.is_some() {
                return Err(ImpactError::Unsupported);
            }
            let accounts = ix
                .accounts
                .iter()
                .map(|i| {
                    keys.get(usize::from(*i))
                        .copied()
                        .ok_or(ImpactError::Unsupported)
                })
                .collect::<Result<Vec<_>, _>>()?;
            found = Some((
                u32::try_from(index).map_err(|_| ImpactError::Unsupported)?,
                SwapIntent::decode(program, accounts, &ix.data)?,
            ));
        } else if !benign_program(program) {
            return Err(ImpactError::Unsupported);
        }
    }
    let result = found.ok_or(ImpactError::Unsupported)?;
    let dependencies = result.1.dependencies();
    // Auxiliary instructions must not mutate protocol pricing dependencies.
    // User funding/ATA setup can exist, but their success is not proven here.
    for (index, ix) in transaction.message.instructions().iter().enumerate() {
        if u32::try_from(index).ok() == Some(result.0) {
            continue;
        }
        if ix.accounts.iter().any(|i| {
            keys.get(usize::from(*i)).is_none_or(|a| {
                dependencies.contains(a)
                    && transaction.message.is_maybe_writable(usize::from(*i), None)
            })
        }) {
            return Err(ImpactError::Unsupported);
        }
    }
    Ok(result)
}

fn benign_program(program: Address) -> bool {
    [
        "11111111111111111111111111111111",
        "ComputeBudget111111111111111111111111111111",
        "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr",
        "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
        "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb",
        "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL",
    ]
    .iter()
    .any(|s| s.parse::<Address>().ok() == Some(program))
}

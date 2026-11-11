//! Bounded asynchronous ALT preparation. Parsing never owns an RPC handle.
use super::{diagnostics::Diagnostics, transaction::resolve_keys};
use crate::rpc::RpcReconciler;
use arb_contracts::Address;
use arb_protocol_adapters::{impact::ImpactError, AccountSnapshot};
use solana_message::VersionedMessage;
use solana_transaction::versioned::VersionedTransaction;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
const MAX_TABLES: usize = 128;
const TTL: Duration = Duration::from_secs(30);
type Tables = BTreeMap<Address, (Instant, AccountSnapshot)>;
pub struct LocalLookup {
    tables: Arc<RwLock<Tables>>,
    hints: mpsc::Sender<Vec<Address>>,
    diagnostics: Diagnostics,
}
impl LocalLookup {
    pub fn spawn(rpc: RpcReconciler, stats: Arc<super::runtime::ShredStats>) -> Self {
        let diagnostics = stats.diagnostics.clone();
        let tables = Arc::new(RwLock::new(Tables::new()));
        let (hints, mut receiver) = mpsc::channel::<Vec<Address>>(32);
        let cache = Arc::clone(&tables);
        let counters = diagnostics.clone();
        tokio::spawn(async move {
            let mut attempts = BTreeMap::<Address, Instant>::new();
            let mut next_start = Instant::now();
            while let Some(keys) = receiver.recv().await {
                let missing = {
                    let tables = cache.read().expect("lookup cache");
                    keys.into_iter()
                        .filter(|k| {
                            tables.get(k).is_none_or(|(at, _)| at.elapsed() >= TTL)
                                && attempts
                                    .get(k)
                                    .is_none_or(|at| at.elapsed() >= Duration::from_secs(5))
                        })
                        .collect::<Vec<_>>()
                };
                if missing.is_empty() {
                    continue;
                }
                tokio::time::sleep_until(next_start.into()).await;
                next_start = Instant::now() + Duration::from_millis(500);
                for key in &missing {
                    if attempts.len() >= MAX_TABLES {
                        if let Some(oldest) =
                            attempts.iter().min_by_key(|(_, at)| **at).map(|(k, _)| *k)
                        {
                            attempts.remove(&oldest);
                        }
                    }
                    attempts.insert(*key, Instant::now());
                }
                stats
                    .alt_background_started
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                counters.count("alt-background-rpc-started");
                let timer = counters.timer("alt-background-rpc");
                let result =
                    tokio::time::timeout(Duration::from_secs(1), rpc.accounts(missing, None, None))
                        .await;
                drop(timer);
                let Ok(Ok((_, accounts))) = result else {
                    stats
                        .alt_background_failed
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    counters.count("alt-background-rpc-failed");
                    continue;
                };
                let mut tables = cache.write().expect("lookup cache");
                tables.retain(|_, (at, _)| at.elapsed() < TTL);
                for account in accounts {
                    if account.data.len() > 8248 {
                        continue;
                    }
                    while tables.len() >= MAX_TABLES {
                        let oldest = tables
                            .iter()
                            .min_by_key(|(_, (at, _))| *at)
                            .map(|(key, _)| *key);
                        if let Some(key) = oldest {
                            tables.remove(&key);
                        } else {
                            break;
                        }
                    }
                    tables.insert(account.address, (Instant::now(), account));
                }
                stats
                    .alt_background_ok
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                counters.count("alt-background-rpc-ok");
            }
        });
        Self {
            tables,
            hints,
            diagnostics,
        }
    }
    pub fn resolve(
        &self,
        tx: &VersionedTransaction,
        slot: u64,
        received: Instant,
    ) -> Result<Vec<Address>, ImpactError> {
        let VersionedMessage::V0(message) = &tx.message else {
            return resolve_keys(tx, slot, &[]);
        };
        if message.address_table_lookups.len() > 8 {
            return Err(ImpactError::Unsupported);
        }
        let keys = message
            .address_table_lookups
            .iter()
            .map(|l| Address::new(l.account_key.to_bytes()))
            .collect::<BTreeSet<_>>();
        let Ok(tables) = self.tables.try_read() else {
            return Err(ImpactError::State);
        };
        let found = keys
            .iter()
            .filter_map(|key| {
                tables
                    .get(key)
                    .filter(|(at, _)| *at <= received && at.elapsed() < TTL)
                    .map(|(_, a)| a.clone())
            })
            .collect::<Vec<_>>();
        let result = resolve_keys(tx, slot, &found);
        let repair = if result.is_err() {
            if found.len() == keys.len() {
                keys.clone()
            } else {
                keys.iter()
                    .filter(|key| tables.get(key).is_none_or(|(at, _)| at.elapsed() >= TTL))
                    .copied()
                    .collect()
            }
        } else {
            BTreeSet::new()
        };
        drop(tables);
        if !repair.is_empty() {
            if let Ok(mut tables) = self.tables.try_write() {
                for key in &repair {
                    tables.remove(key);
                }
            }
            if self.hints.try_send(repair.into_iter().collect()).is_err() {
                self.diagnostics.count("alt-background-hint-dropped");
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solana_address_lookup_table_interface::state::{AddressLookupTable, LookupTableMeta};
    use solana_message::{v0, MessageHeader};
    use solana_pubkey::Pubkey;
    use solana_signature::Signature;
    use std::borrow::Cow;
    fn fixture() -> (VersionedTransaction, AccountSnapshot) {
        let key = Pubkey::new_from_array([7; 32]);
        let tx = VersionedTransaction {
            signatures: vec![Signature::from([8; 64])],
            message: VersionedMessage::V0(v0::Message {
                header: MessageHeader {
                    num_required_signatures: 1,
                    num_readonly_signed_accounts: 0,
                    num_readonly_unsigned_accounts: 0,
                },
                account_keys: vec![Pubkey::new_from_array([9; 32])],
                recent_blockhash: solana_hash::Hash::default(),
                instructions: vec![],
                address_table_lookups: vec![v0::MessageAddressTableLookup {
                    account_key: key,
                    writable_indexes: vec![0],
                    readonly_indexes: vec![1],
                }],
            }),
        };
        let table = AddressLookupTable {
            meta: LookupTableMeta {
                last_extended_slot: 90,
                ..LookupTableMeta::default()
            },
            addresses: Cow::Owned(vec![
                Pubkey::new_from_array([10; 32]),
                Pubkey::new_from_array([11; 32]),
            ]),
        };
        let account = AccountSnapshot {
            address: Address::new(key.to_bytes()),
            owner: Address::new(solana_address_lookup_table_interface::program::id().to_bytes()),
            slot: 95,
            local_sequence: 0,
            data: table.serialize_for_tests().unwrap(),
        };
        (tx, account)
    }
    #[test]
    fn local_alt_resolution_rejects_post_ingress_reads_without_deleting_them() {
        let (tx, account) = fixture();
        let received = Instant::now();
        let (hints, mut rx) = mpsc::channel(1);
        let lookup = LocalLookup {
            tables: Arc::new(RwLock::new(BTreeMap::from([(
                account.address,
                (received, account.clone()),
            )]))),
            hints,
            diagnostics: Diagnostics::default(),
        };
        assert!(lookup.resolve(&tx, 100, received).is_ok());
        // Same slot extension is never guessed.
        assert!(lookup.resolve(&tx, 90, received).is_err());
        assert!(rx.try_recv().is_ok());
        lookup
            .tables
            .write()
            .unwrap()
            .insert(account.address, (Instant::now(), account));
        assert!(lookup.resolve(&tx, 100, received).is_err());
        assert!(lookup.tables.read().unwrap().len() == 1);
        assert!(rx.try_recv().is_err());
        assert!(lookup.resolve(&tx, 100, Instant::now()).is_ok());
    }
    #[test]
    fn cold_alt_hints_are_bounded_and_never_wait_for_a_consumer() {
        let (tx, _) = fixture();
        let (hints, _rx) = mpsc::channel(1);
        let lookup = LocalLookup {
            tables: Arc::default(),
            hints,
            diagnostics: Diagnostics::default(),
        };
        for _ in 0..100 {
            assert!(lookup.resolve(&tx, 100, Instant::now()).is_err());
        }
        assert_eq!(lookup.hints.capacity(), 0);
    }
}

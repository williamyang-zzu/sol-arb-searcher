//! Synthetic pinned Entry transport/transaction acceptance. No provider or wallet.
use arb_contracts::Address;
use arb_protocol_adapters::{
    impact::{SwapIntent, PUMP_SELL},
    pump, AccountSnapshot,
};
use sol_arb_searcher::shred::{
    pb::{
        shredstream_proxy_server::{ShredstreamProxy, ShredstreamProxyServer},
        Entry, SubscribeEntriesRequest,
    },
    runtime::{IntentEvent, StateVersion},
    transaction, transport, wire,
};
use solana_address_lookup_table_interface::state::{AddressLookupTable, LookupTableMeta};
use solana_message::{
    compiled_instruction::CompiledInstruction, v0, Message, MessageHeader, VersionedMessage,
};
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;
use std::{borrow::Cow, time::Duration};
use tokio::{net::TcpListener, sync::mpsc};
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};
use tonic::{Request, Response, Status};

fn transaction() -> VersionedTransaction {
    let keys = (0..25)
        .map(|b| Pubkey::new_from_array([b + 1; 32]))
        .collect::<Vec<_>>();
    let mut keys = keys;
    keys[24] = Pubkey::new_from_array(pump::program_id().to_bytes());
    let mut data = PUMP_SELL.to_vec();
    data.extend_from_slice(&100_u64.to_le_bytes());
    data.extend_from_slice(&1_u64.to_le_bytes());
    VersionedTransaction {
        signatures: vec![Signature::from([9; 64])],
        message: VersionedMessage::Legacy(Message {
            header: MessageHeader {
                num_required_signatures: 1,
                num_readonly_signed_accounts: 0,
                num_readonly_unsigned_accounts: 1,
            },
            account_keys: keys,
            recent_blockhash: solana_hash::Hash::default(),
            instructions: vec![CompiledInstruction {
                program_id_index: 24,
                accounts: (1..=21).collect(),
                data,
            }],
        }),
    }
}

#[derive(Clone)]
struct Proxy {
    bytes: Vec<u8>,
}
#[tonic::async_trait]
impl ShredstreamProxy for Proxy {
    type SubscribeEntriesStream = ReceiverStream<Result<Entry, Status>>;
    async fn subscribe_entries(
        &self,
        _: Request<SubscribeEntriesRequest>,
    ) -> Result<Response<Self::SubscribeEntriesStream>, Status> {
        let (tx, rx) = mpsc::channel(1);
        tx.send(Ok(Entry {
            slot: 100,
            entries: self.bytes.clone(),
        }))
        .await
        .unwrap();
        Ok(Response::new(ReceiverStream::new(rx)))
    }
}

#[tokio::test]
async fn actual_grpc_service_path_carries_pinned_entry_bytes() {
    let tx = transaction();
    let mut bytes = wire::fixture_batch(std::slice::from_ref(&tx));
    let v1 = wincode::serialize(&entry_wire_transaction::versioned::VersionedTransaction {
        signatures: vec![],
        message: entry_wire_message::VersionedMessage::V1(
            entry_wire_message::v1::Message::default(),
        ),
    })
    .unwrap();
    bytes[48..56].copy_from_slice(&2_u64.to_le_bytes());
    bytes.splice(56..56, v1);
    bytes.extend_from_slice(&[0; 155]);
    let proxy = Proxy { bytes };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(ShredstreamProxyServer::new(proxy))
            .serve_with_incoming(TcpListenerStream::new(listener)),
    );
    let (sender, mut receiver) = mpsc::channel(1);
    let client = tokio::spawn(transport::run(format!("http://{addr}"), sender));
    let batch = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(batch.slot, 100);
    assert!(batch.received_at_unix_ms > 0);
    let decoded_batch = wire::decode_batch(&batch.bytes).unwrap();
    assert_eq!(decoded_batch.counters.skipped_v1_transactions, 1);
    assert_eq!(decoded_batch.counters.padding_bytes, 155);
    let decoded = decoded_batch.transactions;
    assert_eq!(decoded, vec![tx]);
    let keys = transaction::resolve_keys(&decoded[0], 100, &[]).unwrap();
    let (index, intent) = transaction::extract(&decoded[0], &keys).unwrap();
    assert_eq!(index, 0);
    assert_eq!(intent.pool(), Address::new([2; 32]));
    client.abort();
    server.abort();
}

#[test]
fn v0_alt_writable_then_readonly_order_and_activation_are_explicit() {
    let mut tx = transaction();
    let VersionedMessage::Legacy(message) = tx.message else {
        unreachable!()
    };
    let table_key = Pubkey::new_from_array([77; 32]);
    tx.message = VersionedMessage::V0(v0::Message {
        header: message.header,
        account_keys: message.account_keys,
        recent_blockhash: message.recent_blockhash,
        instructions: message.instructions,
        address_table_lookups: vec![v0::MessageAddressTableLookup {
            account_key: table_key,
            writable_indexes: vec![1],
            readonly_indexes: vec![0],
        }],
    });
    let mut table = AddressLookupTable {
        meta: LookupTableMeta::default(),
        addresses: Cow::Owned(vec![
            Pubkey::new_from_array([88; 32]),
            Pubkey::new_from_array([99; 32]),
        ]),
    };
    table.meta.last_extended_slot = 90;
    let mut account = AccountSnapshot {
        address: Address::new(table_key.to_bytes()),
        owner: Address::new(solana_address_lookup_table_interface::program::id().to_bytes()),
        slot: 95,
        local_sequence: 0,
        data: table.clone().serialize_for_tests().unwrap(),
    };
    let keys = transaction::resolve_keys(&tx, 100, &[account.clone()]).unwrap();
    assert_eq!(
        &keys[25..],
        &[Address::new([99; 32]), Address::new([88; 32])]
    );
    table.meta.last_extended_slot = 100;
    account.data = table.serialize_for_tests().unwrap();
    assert!(transaction::resolve_keys(&tx, 100, &[account.clone()]).is_err());
    account.owner = Address::new([42; 32]);
    assert!(transaction::resolve_keys(&tx, 101, &[account]).is_err());
    assert!(transaction::resolve_keys(&tx, 100, &[]).is_err());
}

#[test]
fn duplicate_swap_aggregator_and_bad_instruction_index_fall_back() {
    let mut tx = transaction();
    let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
    let VersionedMessage::Legacy(ref mut message) = tx.message else {
        unreachable!()
    };
    message.instructions.push(message.instructions[0].clone());
    assert!(transaction::extract(&tx, &keys).is_err());
    let VersionedMessage::Legacy(ref mut message) = tx.message else {
        unreachable!()
    };
    message.instructions.pop();
    message.instructions[0].program_id_index = 254;
    assert!(transaction::extract(&tx, &keys).is_err());
    assert!(!transaction::is_direct_target(&tx));
}

#[test]
fn same_slot_future_old_and_zero_version_state_cannot_authorize_prediction() {
    let tx = transaction();
    let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
    let (_, intent) = transaction::extract(&tx, &keys).unwrap();
    let event = IntentEvent {
        source_epoch: 1,
        slot: 100,
        signature: "controlled".to_owned(),
        instruction_index: 0,
        received_at: std::time::Instant::now(),
        received_at_unix_ms: 1,
        intent,
    };
    let mut state = StateVersion {
        slot: 99,
        version: 1,
        fetched_at: std::time::Instant::now(),
        accounts: vec![],
    };
    assert!(state.usable(&event, Duration::from_secs(2)));
    state.slot = 100;
    assert!(!state.usable(&event, Duration::from_secs(2)));
    state.slot = 101;
    assert!(!state.usable(&event, Duration::from_secs(2)));
    state.slot = 99;
    state.version = 0;
    assert!(!state.usable(&event, Duration::from_secs(2)));
    state.version = 1;
    state.fetched_at -= Duration::from_secs(3);
    assert!(!state.usable(&event, Duration::from_secs(2)));
}

#[test]
fn unknown_swap_discriminator_and_marker_batch_are_not_guessed() {
    assert!(SwapIntent::decode(
        pump::program_id(),
        vec![Address::new([1; 32]); 23],
        &[0; 24]
    )
    .is_err());
    assert!(wire::decode_entries(&0_u64.to_le_bytes()).is_err());
    let mut oversized = vec![0; wire::MAX_ENTRY_BYTES + 1];
    oversized[0] = 1;
    assert!(wire::decode_entries(&oversized).is_err());
}

/// Controlled pricing accounts for a direct sell. These are not a validator
/// bank and do not claim complete target-transaction execution/success.
fn pricing_fixture() -> (
    VersionedTransaction,
    std::collections::BTreeMap<Address, (Address, Vec<u8>)>,
) {
    use arb_protocol_adapters::token;
    use solana_instruction::{AccountMeta, Instruction};
    let mut keys = (1..=21).map(|b| Address::new([b; 32])).collect::<Vec<_>>();
    keys[4] = "So11111111111111111111111111111111111111112"
        .parse()
        .unwrap();
    keys[11] = token::legacy_program_id();
    keys[12] = token::legacy_program_id();
    keys[20] = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"
        .parse()
        .unwrap();
    keys[19] = Address::new(
        Pubkey::find_program_address(
            &[b"fee_config", &pump::program_id().to_bytes()],
            &Pubkey::new_from_array(keys[20].to_bytes()),
        )
        .0
        .to_bytes(),
    );
    let mut bank = std::collections::BTreeMap::new();
    let mut pool = vec![0; pump::POOL_PREFIX_LEN];
    pool[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
    for (offset, key) in [
        (43, keys[3]),
        (75, keys[4]),
        (139, keys[7]),
        (171, keys[8]),
        (211, Address::new([99; 32])),
    ] {
        pool[offset..offset + 32].copy_from_slice(&key.to_bytes());
    }
    bank.insert(keys[0], (pump::program_id(), pool));
    let mut global = vec![0; pump::GLOBAL_CONFIG_PREFIX_LEN];
    global[..8].copy_from_slice(&pump::GLOBAL_CONFIG_DISCRIMINATOR);
    for (offset, fee) in [(40, 30_u64), (48, 20), (313, 10)] {
        global[offset..offset + 8].copy_from_slice(&fee.to_le_bytes());
    }
    bank.insert(keys[2], (pump::program_id(), global));
    let mut mint = vec![0; 82];
    mint[45] = 1;
    mint[36..44].copy_from_slice(&1_000_000_000_u64.to_le_bytes());
    bank.insert(keys[3], (token::legacy_program_id(), mint));
    for (key, mint) in [(keys[7], keys[3]), (keys[8], keys[4])] {
        let mut vault = vec![0; 165];
        vault[..32].copy_from_slice(&mint.to_bytes());
        vault[32..64].copy_from_slice(&keys[0].to_bytes());
        vault[64..72].copy_from_slice(&1_000_000_000_u64.to_le_bytes());
        vault[108] = 1;
        bank.insert(key, (token::legacy_program_id(), vault));
    }
    let mut fees = vec![0; 73];
    fees[..8].copy_from_slice(&[143, 52, 146, 187, 219, 123, 76, 155]);
    for (offset, fee) in [(41, 30_u64), (49, 20), (57, 10)] {
        fees[offset..offset + 8].copy_from_slice(&fee.to_le_bytes());
    }
    bank.insert(keys[19], (keys[20], fees));
    let mut data = PUMP_SELL.to_vec();
    data.extend_from_slice(&100_000_000_u64.to_le_bytes());
    data.extend_from_slice(&1_u64.to_le_bytes());
    let payer = Pubkey::new_from_array(keys[1].to_bytes());
    let ix = Instruction {
        program_id: Pubkey::new_from_array(pump::program_id().to_bytes()),
        accounts: keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                if [2, 3, 4, 9, 11, 12, 13, 14, 15, 16, 18, 19, 20].contains(&i) {
                    AccountMeta::new_readonly(Pubkey::new_from_array(k.to_bytes()), false)
                } else {
                    AccountMeta::new(Pubkey::new_from_array(k.to_bytes()), i == 1)
                }
            })
            .collect(),
        data,
    };
    let message = Message::new(&[ix], Some(&payer));
    (
        VersionedTransaction {
            signatures: vec![Signature::from([8; 64])],
            message: VersionedMessage::Legacy(message),
        },
        bank,
    )
}

async fn request(socket: &mut tokio::net::TcpStream) -> serde_json::Value {
    use tokio::io::AsyncReadExt;
    let mut bytes = Vec::new();
    loop {
        let mut chunk = [0; 4096];
        let n = socket.read(&mut chunk).await.unwrap();
        assert!(n > 0);
        bytes.extend_from_slice(&chunk[..n]);
        if let Some(end) = bytes.windows(4).position(|v| v == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..end]);
            let size = headers
                .lines()
                .find_map(|l| {
                    l.split_once(':')
                        .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .map(|(_, v)| v.trim().parse::<usize>().unwrap())
                })
                .unwrap();
            if bytes.len() >= end + 4 + size {
                return serde_json::from_slice(&bytes[end + 4..end + 4 + size]).unwrap();
            }
        }
    }
}

#[test]
fn readonly_auxiliary_mint_reads_are_allowed_but_pricing_writes_are_not() {
    use solana_instruction::{AccountMeta, Instruction};
    let (tx, _) = pricing_fixture();
    let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
    let ix = &tx.message.instructions()[0];
    let primary = Instruction {
        program_id: Pubkey::new_from_array(pump::program_id().to_bytes()),
        data: ix.data.clone(),
        accounts: ix
            .accounts
            .iter()
            .map(|i| {
                let index = usize::from(*i);
                let key = Pubkey::new_from_array(keys[index].to_bytes());
                if tx.message.is_maybe_writable(index, None) {
                    AccountMeta::new(key, tx.message.is_signer(index))
                } else {
                    AccountMeta::new_readonly(key, tx.message.is_signer(index))
                }
            })
            .collect(),
    };
    let payer = tx.message.static_account_keys()[0];
    let mint = Pubkey::new_from_array([4; 32]);
    for writable in [false, true] {
        let aux = Instruction {
            program_id: "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap(),
            data: vec![1],
            accounts: vec![if writable {
                AccountMeta::new(mint, false)
            } else {
                AccountMeta::new_readonly(mint, false)
            }],
        };
        let tx = VersionedTransaction {
            signatures: vec![Signature::from([5; 64])],
            message: VersionedMessage::Legacy(Message::new(&[aux, primary.clone()], Some(&payer))),
        };
        let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
        assert_eq!(transaction::extract(&tx, &keys).is_ok(), !writable);
    }
}

#[tokio::test]
async fn entry_to_coherent_rpc_prediction_uses_real_workers_and_deduplicates_reconnects() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use sol_arb_searcher::{
        config::SnapshotRpcMode,
        material_event::MaterialEventPolicy,
        rpc::RpcReconciler,
        shred::{
            config::{ShredConfig, SignalMode},
            runtime::spawn,
        },
    };
    use tokio::io::AsyncWriteExt;
    let (tx, bank) = pricing_fixture();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rpc_url = format!("http://{}", listener.local_addr().unwrap());
    let rpc_task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let bank = bank.clone();
            tokio::spawn(async move {
                let input = request(&mut socket).await;
                assert_eq!(
                    input["method"], "getMultipleAccounts",
                    "only read-only account RPC is allowed"
                );
                let values=input["params"][0].as_array().unwrap().iter().map(|key|{let key:Address=key.as_str().unwrap().parse().unwrap();bank.get(&key).map_or(serde_json::Value::Null,|(owner,data)|serde_json::json!({"owner":owner.to_string(),"lamports":1,"executable":false,"data":[STANDARD.encode(data),"base64"]}))}).collect::<Vec<_>>();
                let body=serde_json::json!({"jsonrpc":"2.0","id":input["id"],"result":{"context":{"slot":99},"value":values}}).to_string();
                let response=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let entry_url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(ShredstreamProxyServer::new(Proxy {
                bytes: wire::fixture_batch(&[tx]),
            }))
            .serve_with_incoming(TcpListenerStream::new(listener)),
    );
    let rpc = RpcReconciler::new(
        rpc_url.clone(),
        rpc_url,
        Duration::from_secs(2),
        Duration::from_secs(2),
        SnapshotRpcMode::Standard,
        5000,
    )
    .unwrap();
    let config = ShredConfig {
        diagnostics_enabled: true,
        mode: SignalMode::Early,
        entry_url: Some(entry_url),
        max_age: Duration::from_secs(2),
        state_max_age: Duration::from_secs(2),
        state_max_lag_slots: 32,
        queue_capacity: 4,
        cache_capacity: 128,
        max_visited_bins: 256,
    };
    config.validate().unwrap();
    let mut handle = spawn(
        config,
        rpc,
        MaterialEventPolicy {
            minimum_quote_lamports: 1,
            minimum_price_move_bps: 1,
        },
    );
    let mut event = tokio::time::timeout(Duration::from_secs(2), handle.intents.recv())
        .await
        .unwrap()
        .unwrap();
    event.source_epoch = 7;
    handle.try_predict(event);
    assert_eq!(handle.stats.snapshot().queue_dropped, 0);
    let (epoch, signal) = tokio::time::timeout(Duration::from_secs(2), handle.signals.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(epoch, 7);
    assert!(signal.price_move_bps > 1000);
    assert!(matches!(
        signal.evidence,
        arb_contracts::TriggerEvidence::Predicted { state_slot: 99, .. }
    ));
    // The proxy closes after each frame; transport reconnects, parser must not retrigger.
    assert!(
        tokio::time::timeout(Duration::from_millis(700), handle.intents.recv())
            .await
            .is_err()
    );
    assert_eq!(handle.stats.snapshot().predicted_material, 1);
    server.abort();
    rpc_task.abort();
}

#[tokio::test]
async fn slow_alt_rpc_is_measured_once_and_does_not_add_retries_or_legacy_queries() {
    use sol_arb_searcher::{
        config::SnapshotRpcMode, rpc::RpcReconciler, shred::diagnostics::Diagnostics,
    };
    use tokio::io::AsyncWriteExt;
    let tx = transaction();
    let VersionedMessage::Legacy(message) = tx.message.clone() else {
        unreachable!()
    };
    let table = Pubkey::new_from_array([75; 32]);
    let mut v0 = tx.clone();
    v0.message = VersionedMessage::V0(v0::Message {
        header: message.header,
        account_keys: message.account_keys,
        recent_blockhash: message.recent_blockhash,
        instructions: message.instructions,
        address_table_lookups: vec![v0::MessageAddressTableLookup {
            account_key: table,
            writable_indexes: vec![],
            readonly_indexes: vec![0],
        }],
    });
    for rpc_error in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let input = request(&mut socket).await;
            assert_eq!(input["method"], "getMultipleAccounts");
            tokio::time::sleep(Duration::from_millis(20)).await;
            let body=if rpc_error {serde_json::json!({"jsonrpc":"2.0","id":input["id"],"error":{"code":-32016,"message":"controlled test error"}})} else {serde_json::json!({"jsonrpc":"2.0","id":input["id"],"result":{"context":{"slot":99},"value":[null]}})}.to_string();
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
        });
        let rpc = RpcReconciler::new(
            url.clone(),
            url,
            Duration::from_secs(2),
            Duration::from_secs(2),
            SnapshotRpcMode::Standard,
            100,
        )
        .unwrap();
        let diagnostic = Diagnostics::new(true);
        let mut cache = transaction::LookupCache::diagnosed(diagnostic.clone());
        assert!(cache.resolve(&v0, 100, &rpc).await.is_err());
        server.await.unwrap();
        assert!(cache.resolve(&tx, 100, &rpc).await.is_ok());
        let stats = diagnostic.snapshot().unwrap();
        assert_eq!(stats["counters"]["alt-rpc-started"], 1);
        assert_eq!(
            stats["counters"][if rpc_error {
                "alt-rpc-error"
            } else {
                "alt-rpc-ok"
            }],
            1
        );
        if !rpc_error {
            assert_eq!(stats["counters"]["alt-cache-cleared-invalid-resolution"], 1);
        }
        assert_eq!(stats["counters"]["alt-table-miss"], 1);
        assert_eq!(stats["latencies"]["lookup-total"]["count"], 2);
        assert!(stats["latencies"]["alt-rpc"]["max_us"].as_u64().unwrap() >= 20_000);
    }
}

#[derive(Clone)]
struct BurstProxy;
#[tonic::async_trait]
impl ShredstreamProxy for BurstProxy {
    type SubscribeEntriesStream = ReceiverStream<Result<Entry, Status>>;
    async fn subscribe_entries(
        &self,
        _: Request<SubscribeEntriesRequest>,
    ) -> Result<Response<Self::SubscribeEntriesStream>, Status> {
        let (tx, rx) = mpsc::channel(4);
        for slot in 100..103 {
            tx.send(Ok(Entry {
                slot,
                entries: wire::fixture_batch(&[]),
            }))
            .await
            .unwrap();
        }
        tokio::spawn(async move {
            tx.closed().await;
        });
        Ok(Response::new(ReceiverStream::new(rx)))
    }
}
#[tokio::test]
async fn raw_queue_full_is_counted_without_waiting_or_decoding_dropped_batches() {
    use sol_arb_searcher::shred::diagnostics::Diagnostics;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(ShredstreamProxyServer::new(BurstProxy))
            .serve_with_incoming(TcpListenerStream::new(listener)),
    );
    let (sender, mut receiver) = mpsc::channel(1);
    let diagnostics = Diagnostics::new(true);
    let client = tokio::spawn(transport::run_observed(url, sender, diagnostics.clone()));
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if diagnostics.snapshot().unwrap()["counters"]["raw-queue-full"] == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    client.abort();
    assert_eq!(receiver.try_recv().unwrap().slot, 100);
    assert!(receiver.try_recv().is_err());
    let stats = diagnostics.snapshot().unwrap();
    assert_eq!(stats["counters"]["raw-batch-received"], 3);
    assert_eq!(stats["counters"]["raw-batch-enqueued"], 1);
    server.abort();
}

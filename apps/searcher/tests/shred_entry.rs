#[path = "support/history_peer.rs"]
mod history_peer;
// Synthetic pinned Entry transport/transaction acceptance. No provider or wallet.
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
    transaction, transport,
    view::{EntryTransaction, TransactionView},
    wire,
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

#[test]
fn omitted_exact_quote_volume_survives_entry_wire_for_legacy_and_v0() {
    use arb_protocol_adapters::impact::PUMP_BUY_EXACT_QUOTE;
    let mut legacy = transaction();
    let VersionedMessage::Legacy(message) = &mut legacy.message else {
        unreachable!()
    };
    let ix = &mut message.instructions[0];
    ix.accounts = (1..=23).collect();
    ix.data[..8].copy_from_slice(&PUMP_BUY_EXACT_QUOTE);
    let modern = VersionedTransaction {
        signatures: legacy.signatures.clone(),
        message: VersionedMessage::V0(v0::Message {
            header: message.header,
            account_keys: message.account_keys.clone(),
            recent_blockhash: message.recent_blockhash,
            instructions: message.instructions.clone(),
            address_table_lookups: vec![],
        }),
    };
    let bytes = wire::fixture_batch(&[legacy, modern]);
    let decoded = wire::decode_entries(&bytes).unwrap();
    assert_eq!(decoded.len(), 2);
    for mut tx in decoded {
        let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
        assert!(transaction::extract(&tx, &keys).is_ok());
        let EntryTransaction::LegacyOrV0(ref mut standard) = tx else {
            panic!("expected older fixture");
        };
        let instruction = standard.message.instructions()[0].clone();
        match &mut standard.message {
            VersionedMessage::Legacy(message) => message.instructions.push(instruction),
            VersionedMessage::V0(message) => message.instructions.push(instruction),
        }
        assert!(transaction::extract(&tx, &keys).is_err());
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
    assert_eq!(decoded_batch.counters.skipped_v1_transactions, 0);
    assert_eq!(decoded_batch.counters.padding_bytes, 155);
    let decoded = decoded_batch.transactions;
    assert_eq!(decoded.len(), 2);
    assert!(matches!(decoded[0], EntryTransaction::V1(_)));
    assert_eq!(decoded[1], EntryTransaction::LegacyOrV0(tx));
    let keys = transaction::resolve_keys(&decoded[1], 100, &[]).unwrap();
    let (index, intent) = transaction::extract(&decoded[1], &keys).unwrap();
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
    assert!(!transaction::is_entry_target(&tx));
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
        fetched_at: event.received_at,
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
    keys[2] = Address::new(
        Pubkey::find_program_address(
            &[b"global_config"],
            &Pubkey::new_from_array(pump::program_id().to_bytes()),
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
    bank.insert(keys[4], (token::legacy_program_id(), mint.clone()));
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

/// The same controlled pool/cohort under a schema-pinned Jupiter V4 sell forwarding shape.
/// This is a generated fixture, not an execution replay of a historical target.
fn routed_pricing_transaction(direct: &VersionedTransaction) -> VersionedTransaction {
    use arb_protocol_adapters::{router, token};
    use solana_instruction::{AccountMeta, Instruction};
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect::<Vec<_>>();
    let mut a = vec![Address::new([200; 32]); 31];
    for (index, value) in [
        (0, source[1]),
        (1, source[5]),
        (2, source[6]),
        (3, source[3]),
        (4, source[4]),
        (5, token::legacy_program_id()),
        (6, token::legacy_program_id()),
        (7, router::program_id()),
        (
            8,
            "D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf"
                .parse()
                .unwrap(),
        ),
        (9, router::program_id()),
        (11, pump::program_id()),
        (12, source[0]),
        (13, source[1]),
        (14, source[2]),
        (15, source[3]),
        (16, source[4]),
        (17, source[5]),
        (18, source[6]),
        (19, source[7]),
        (20, source[8]),
        (21, token::legacy_program_id()),
        (22, token::legacy_program_id()),
        (28, pump::program_id()),
    ] {
        a[index] = value;
    }
    let mut data = router::ROUTE_V2.to_vec();
    data.extend_from_slice(&100_000_000_u64.to_le_bytes());
    data.extend_from_slice(&1_u64.to_le_bytes());
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.extend_from_slice(&0_u16.to_le_bytes());
    data.extend_from_slice(&1_u32.to_le_bytes());
    data.extend_from_slice(&[194, 0]);
    data.extend_from_slice(&10_000_u16.to_le_bytes());
    data.extend_from_slice(&[0, 1]);
    let payer = Pubkey::new_from_array(a[0].to_bytes());
    let ix = Instruction {
        program_id: Pubkey::new_from_array(router::program_id().to_bytes()),
        accounts: a
            .iter()
            .enumerate()
            .map(|(i, k)| AccountMeta::new(Pubkey::new_from_array(k.to_bytes()), i == 0))
            .collect(),
        data,
    };
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(&[ix], Some(&payer))),
    }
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
        let decoded = wire::decode_batch(&v1_batch(&tx, |_| {})).unwrap();
        let v1 = &decoded.transactions[0];
        let keys = transaction::resolve_keys(v1, 100, &[]).unwrap();
        assert_eq!(transaction::extract(v1, &keys).is_ok(), !writable);
    }
}

#[tokio::test]
async fn sealed_history_predicts_with_real_workers_without_event_time_rpc() {
    history_prediction(false).await;
}

#[tokio::test]
async fn v1_loopback_prediction_uses_prior_history_without_event_rpc() {
    history_prediction(true).await;
}

async fn history_prediction(use_v1: bool) {
    history_prediction_kind(use_v1, false).await;
}

#[tokio::test]
async fn v1_router_loopback_uses_full_impact_state_without_event_rpc() {
    history_prediction_kind(true, true).await;
}

#[tokio::test]
async fn new_router_prediction_is_observed_but_default_cannot_activate() {
    history_prediction_profile(
        true,
        false,
        Some((
            arb_protocol_adapters::large_trade::RouterProfile::PumpAppSell,
            false,
        )),
    )
    .await;
}

#[tokio::test]
async fn explicitly_admitted_router_keeps_original_ingress_and_zero_event_rpc() {
    history_prediction_profile(
        true,
        false,
        Some((
            arb_protocol_adapters::large_trade::RouterProfile::PumpAppSell,
            true,
        )),
    )
    .await;
}

#[tokio::test]
async fn new_axiom_buy_v1_is_material_but_cannot_activate_without_its_permission() {
    history_prediction_profile(
        true,
        false,
        Some((
            arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpBuy,
            false,
        )),
    )
    .await;
}

#[tokio::test]
async fn admitted_axiom_buy_v1_keeps_prior_cohort_ingress_and_zero_event_rpc() {
    history_prediction_profile(
        true,
        false,
        Some((
            arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpBuy,
            true,
        )),
    )
    .await;
}

#[tokio::test]
async fn split_buy_prior_cohort_is_local_and_default_permission_stays_closed() {
    use arb_protocol_adapters::large_trade::RouterProfile;
    for allowed in [false, true] {
        history_prediction_profile(
            false,
            false,
            Some((RouterProfile::JupiterPumpSplitBuy, allowed)),
        )
        .await;
    }
}

#[tokio::test]
async fn stbot_sell_prior_cohort_is_local_and_default_permission_stays_closed() {
    use arb_protocol_adapters::large_trade::RouterProfile;
    for allowed in [false, true] {
        history_prediction_profile(true, false, Some((RouterProfile::StbotPumpSell, allowed)))
            .await;
    }
}

#[tokio::test]
async fn sell_v2_profiles_keep_prior_cohort_permission_ingress_and_zero_event_rpc() {
    use arb_protocol_adapters::large_trade::RouterProfile;
    for profile in [RouterProfile::PumpSellV2, RouterProfile::JupiterPumpFeeSell] {
        for allowed in [false, true] {
            history_prediction_profile(true, false, Some((profile, allowed))).await;
        }
    }
}

#[tokio::test]
async fn isolated_buy_keeps_prior_cohort_and_independent_permission() {
    for allowed in [false, true] {
        history_prediction_profile(
            true,
            false,
            Some((
                arb_protocol_adapters::large_trade::RouterProfile::PumpIsolatedBuy,
                allowed,
            )),
        )
        .await;
    }
}

fn isolated_buy_pricing_transaction(direct: &VersionedTransaction) -> VersionedTransaction {
    use solana_instruction::{AccountMeta, Instruction};
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/isolated-buy-original.json"
    ))
    .unwrap();
    let row = &fixture["rows"][0];
    let main = &row["instructions"][4];
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source: Vec<_> = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect();
    let mut replacements = std::collections::BTreeMap::new();
    for (from, to) in [
        (0, 0),
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 4),
        (5, 5),
        (6, 6),
        (7, 7),
        (8, 8),
        (11, 11),
        (12, 12),
        (21, 19),
        (22, 20),
    ] {
        replacements.insert(
            main["accounts"][from]
                .as_str()
                .unwrap()
                .parse::<Address>()
                .unwrap(),
            source[to],
        );
    }
    let payer = Pubkey::new_from_array(source[1].to_bytes());
    let instructions: Vec<_> = (2..=5)
        .map(|index| {
            let ix = &row["instructions"][index];
            let mut data: Vec<_> = ix["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                .collect();
            if index == 4 {
                data[8..16].copy_from_slice(&100_000_000_u64.to_le_bytes());
                data[16..24].copy_from_slice(&1_u64.to_le_bytes());
            }
            Instruction {
                program_id: ix["program"].as_str().unwrap().parse().unwrap(),
                accounts: ix["accounts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let old = a.as_str().unwrap().parse::<Address>().unwrap();
                        let key = Pubkey::new_from_array(
                            replacements.get(&old).unwrap_or(&old).to_bytes(),
                        );
                        if ix["writable"][i] == true {
                            AccountMeta::new(key, key == payer)
                        } else {
                            AccountMeta::new_readonly(key, key == payer)
                        }
                    })
                    .collect(),
                data,
            }
        })
        .collect();
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(&instructions, Some(&payer))),
    }
}

fn sell_v2_pricing_transaction(direct: &VersionedTransaction, fee: bool) -> VersionedTransaction {
    use solana_instruction::{AccountMeta, Instruction};
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source: Vec<_> = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect();
    let program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let payer = Pubkey::new_from_array(source[1].to_bytes());
    let volume =
        Pubkey::find_program_address(&[b"user_volume_accumulator", payer.as_ref()], &program).0;
    let event = Pubkey::find_program_address(&[b"__event_authority"], &program).0;
    let mut compact = source[..9].to_vec();
    compact.extend([
        source[11],
        source[12],
        "11111111111111111111111111111111".parse().unwrap(),
        Address::new(volume.to_bytes()),
        source[19],
        Address::new([199; 32]),
        Address::new(event.to_bytes()),
        pump::program_id(),
    ]);
    let (program_id, accounts, data) = if fee {
        let jup = arb_protocol_adapters::router::program_id();
        let mut a = vec![jup; 31];
        a[..7].copy_from_slice(&[
            source[1], source[5], source[6], source[3], source[4], source[11], source[12],
        ]);
        a[8] = "D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf"
            .parse()
            .unwrap();
        a[10] = "6Wzuv7vLc6Vq8HJcHwwSCE9SKcdJiuoJmJm3EMFkWERN"
            .parse()
            .unwrap();
        a[11] = pump::program_id();
        a[12..29].copy_from_slice(&compact);
        a[29] = source[1];
        let mut d = vec![187, 100, 250, 204, 49, 196, 175, 20];
        d.extend(100_000_000_u64.to_le_bytes());
        d.extend(1_u64.to_le_bytes());
        d.extend(100_u16.to_le_bytes());
        d.extend(85_u16.to_le_bytes());
        d.extend([0, 0, 1, 0, 0, 0, 194, 0, 16, 39, 0, 1]);
        (Pubkey::new_from_array(jup.to_bytes()), a, d)
    } else {
        let mut d = vec![93, 246, 130, 60, 231, 233, 64, 178];
        d.extend(100_000_000_u64.to_le_bytes());
        d.extend(1_u64.to_le_bytes());
        (program, compact, d)
    };
    let ix = Instruction {
        program_id,
        accounts: accounts
            .into_iter()
            .map(|k| AccountMeta::new(Pubkey::new_from_array(k.to_bytes()), k == source[1]))
            .collect(),
        data,
    };
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(&[ix], Some(&payer))),
    }
}

// Generated input/cohort fixture, not a replay of the historical trading state.
#[allow(clippy::too_many_lines)] // Keep both original role maps and coherent generated message together.
fn split_prep_pricing_transaction(
    direct: &VersionedTransaction,
    split: bool,
) -> VersionedTransaction {
    use solana_instruction::{AccountMeta, Instruction};
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/split-prep-originals.json"
    ))
    .unwrap();
    let row = &fixture["rows"][usize::from(!split)];
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source: Vec<_> = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect();
    let main = &row["instructions"][if split { 4 } else { 3 }];
    let mut replacements = std::collections::BTreeMap::new();
    for (from, to) in if split {
        vec![
            (12, 0),
            (13, 1),
            (14, 2),
            (15, 3),
            (16, 4),
            (17, 5),
            (18, 6),
            (19, 7),
            (20, 8),
            (21, 11),
            (22, 12),
        ]
    } else {
        vec![
            (0, 0),
            (1, 1),
            (2, 2),
            (3, 3),
            (4, 4),
            (5, 5),
            (7, 7),
            (8, 8),
            (11, 11),
            (12, 12),
            (19, 19),
            (20, 20),
        ]
    } {
        replacements.insert(
            main["accounts"][from]
                .as_str()
                .unwrap()
                .parse::<Address>()
                .unwrap(),
            source[to],
        );
    }
    if !split {
        let temp = Pubkey::create_with_seed(
            &Pubkey::new_from_array(source[1].to_bytes()),
            "uK",
            &Pubkey::new_from_array(source[12].to_bytes()),
        )
        .unwrap();
        replacements.insert(
            main["accounts"][6].as_str().unwrap().parse().unwrap(),
            Address::new(temp.to_bytes()),
        );
    }
    let payer = Pubkey::new_from_array(source[1].to_bytes());
    let selected = if split { vec![4] } else { vec![2, 3, 4] };
    let instructions: Vec<_> = selected
        .into_iter()
        .map(|index| {
            let ix = &row["instructions"][index];
            let mut data: Vec<u8> = ix["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
                .collect();
            if index == if split { 4 } else { 3 } {
                data[8..16].copy_from_slice(&100_000_000u64.to_le_bytes());
                data[16..24].copy_from_slice(&1u64.to_le_bytes());
            }
            Instruction {
                program_id: ix["program"].as_str().unwrap().parse().unwrap(),
                accounts: ix["accounts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| {
                        let old: Address = v.as_str().unwrap().parse().unwrap();
                        let key = *replacements.get(&old).unwrap_or(&old);
                        let pk = Pubkey::new_from_array(key.to_bytes());
                        // Mint/global/program/config identities stay readonly.
                        if [
                            source[2], source[3], source[4], source[11], source[12], source[19],
                            source[20],
                        ]
                        .contains(&key)
                        {
                            AccountMeta::new_readonly(pk, false)
                        } else {
                            AccountMeta::new(pk, pk == payer)
                        }
                    })
                    .collect(),
                data,
            }
        })
        .collect();
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(&instructions, Some(&payer))),
    }
}

// Generated coherent state: original parallel role map, synthetic pool/pricing.
fn parallel_pricing_transaction(direct: &VersionedTransaction) -> VersionedTransaction {
    use solana_instruction::{AccountMeta, Instruction};
    let f: serde_json::Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap();
    let ix = &f["rows"][4]["instructions"][4];
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source: Vec<_> = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect();
    let mut replacements = std::collections::BTreeMap::new();
    for (from, to) in [
        (53, 0),
        (54, 1),
        (55, 2),
        (56, 3),
        (57, 4),
        (58, 5),
        (59, 6),
        (60, 7),
        (61, 8),
        (62, 11),
        (63, 12),
    ] {
        replacements.insert(
            ix["accounts"][from]
                .as_str()
                .unwrap()
                .parse::<Address>()
                .unwrap(),
            source[to],
        );
    }
    let payer = Pubkey::new_from_array(source[1].to_bytes());
    let mut data: Vec<_> = ix["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
        .collect();
    data[8..16].copy_from_slice(&100_000_007u64.to_le_bytes());
    data[16..24].copy_from_slice(&1u64.to_le_bytes());
    let instruction = Instruction {
        program_id: ix["program"].as_str().unwrap().parse().unwrap(),
        data,
        accounts: ix["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                let old = v.as_str().unwrap().parse::<Address>().unwrap();
                let key = *replacements.get(&old).unwrap_or(&old);
                let pk = Pubkey::new_from_array(key.to_bytes());
                if [
                    source[2], source[3], source[4], source[11], source[12], source[19], source[20],
                ]
                .contains(&key)
                {
                    AccountMeta::new_readonly(pk, false)
                } else {
                    AccountMeta::new(pk, pk == payer)
                }
            })
            .collect(),
    };
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(&[instruction], Some(&payer))),
    }
}

#[tokio::test]
async fn parallel_three_buy_is_local_default_off_and_invalidated_on_disconnect() {
    use arb_protocol_adapters::large_trade::RouterProfile;
    for allowed in [false, true] {
        history_prediction_profile(
            true,
            false,
            Some((RouterProfile::JupiterPumpParallelBuy, allowed)),
        )
        .await;
    }
}

#[tokio::test]
async fn pump_app_limit_sell_is_local_default_off_and_invalidated_on_disconnect() {
    for allowed in [false, true] {
        history_prediction_profile(
            true,
            false,
            Some((
                arb_protocol_adapters::large_trade::RouterProfile::PumpAppLimitSell,
                allowed,
            )),
        )
        .await;
    }
}

#[tokio::test]
async fn axiom_extended_buy_is_local_default_off_and_invalidated_on_disconnect() {
    for allowed in [false, true] {
        history_prediction_profile(
            true,
            false,
            Some((
                arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpExtendedBuy,
                allowed,
            )),
        )
        .await;
    }
}

#[tokio::test]
async fn direct_compact_buy_keeps_prior_cohort_default_off_and_zero_event_rpc() {
    for use_v1 in [false, true] {
        for allowed in [false, true] {
            history_prediction_profile(
                use_v1,
                false,
                Some((
                    arb_protocol_adapters::large_trade::RouterProfile::PumpBuyExactQuoteV2,
                    allowed,
                )),
            )
            .await;
        }
    }
}

async fn history_prediction_kind(use_v1: bool, routed: bool) {
    history_prediction_profile(use_v1, routed, None).await;
}

fn app_pricing_transaction(direct: &VersionedTransaction) -> VersionedTransaction {
    use arb_protocol_adapters::router::compat::PUMP_APP;
    use solana_instruction::{AccountMeta, Instruction};
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source: Vec<_> = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect();
    let mut accounts = vec![Address::new([200; 32]); 35];
    accounts[..19].copy_from_slice(&source[..19]);
    for (index, address) in [
        (13, "11111111111111111111111111111111".parse().unwrap()),
        (
            14,
            "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap(),
        ),
        (16, pump::program_id()),
        (22, source[19]),
        (23, source[20]),
        (24, source[12]),
        (28, source[6]),
    ] {
        accounts[index] = address;
    }
    let mut data = direct.message.instructions()[0].data.clone();
    data[..8].copy_from_slice(&[175, 5, 25, 129, 160, 216, 56, 157]);
    data.extend([0, 0]);
    let ix = Instruction {
        program_id: PUMP_APP.parse().unwrap(),
        accounts: accounts
            .iter()
            .enumerate()
            .map(|(i, k)| AccountMeta::new(Pubkey::new_from_array(k.to_bytes()), i == 1))
            .collect(),
        data,
    };
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(
            &[ix],
            Some(&Pubkey::new_from_array(source[1].to_bytes())),
        )),
    }
}

fn axiom_buy_pricing_transaction(direct: &VersionedTransaction) -> VersionedTransaction {
    use arb_protocol_adapters::router::compat::AXIOM;
    use solana_instruction::{AccountMeta, Instruction};
    let keys = transaction::resolve_keys(direct, 100, &[]).unwrap();
    let source: Vec<_> = direct.message.instructions()[0]
        .accounts
        .iter()
        .map(|i| keys[usize::from(*i)])
        .collect();
    let wrapper: Address = AXIOM.parse().unwrap();
    let mut a = vec![Address::new([200; 32]); 32];
    for (index, value) in [
        (0, source[1]),
        (1, source[6]),
        (3, "11111111111111111111111111111111".parse().unwrap()),
        (5, pump::program_id()),
        (6, source[0]),
        (7, source[6]),
        (8, source[2]),
        (9, source[3]),
        (10, source[4]),
        (11, source[5]),
        (12, source[1]),
        (13, source[7]),
        (14, source[8]),
        (15, source[11]),
        (16, source[12]),
        (17, "11111111111111111111111111111111".parse().unwrap()),
        (22, pump::program_id()),
        (24, source[12]),
        (25, source[1]),
    ] {
        a[index] = value;
    }
    for index in [4, 23, 26, 28, 29, 30, 31] {
        a[index] = wrapper;
    }
    let amount = 100_000_000_u64;
    let mut setup = vec![1];
    setup.extend(amount.to_le_bytes());
    setup.push(254);
    let mut data = vec![0];
    data.extend(amount.to_le_bytes());
    data.extend(1_u64.to_le_bytes());
    data.extend([0, 2, 53, 0, 50, 0]);
    let build = |accounts: Vec<Address>, data| Instruction {
        program_id: AXIOM.parse().unwrap(),
        accounts: accounts
            .iter()
            .map(|k| AccountMeta::new(Pubkey::new_from_array(k.to_bytes()), *k == source[1]))
            .collect(),
        data,
    };
    let setup_accounts = vec![a[12], a[7], a[10], a[16], a[17]];
    VersionedTransaction {
        signatures: direct.signatures.clone(),
        message: VersionedMessage::Legacy(Message::new(
            &[build(setup_accounts, setup), build(a, data)],
            Some(&Pubkey::new_from_array(source[1].to_bytes())),
        )),
    }
}

#[allow(clippy::too_many_lines)] // End-to-end coherent account plane and Entry worker acceptance.
async fn history_prediction_profile(
    use_v1: bool,
    routed: bool,
    new_profile: Option<(arb_protocol_adapters::large_trade::RouterProfile, bool)>,
) {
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
    use sol_arb_searcher::{
        coverage::CoveragePolicy,
        materializer::{MaterializationRequest, MaterializationScope, PairMaterializationRef},
        prewarm::{config::PrewarmConfig, transport::ConnectionConfig, PrewarmHandle},
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::io::AsyncWriteExt;
    use yellowstone_grpc_proto::geyser::geyser_server::GeyserServer;
    let (mut tx, mut bank) = pricing_fixture();
    if routed {
        tx = routed_pricing_transaction(&tx);
    } else if new_profile.is_some() {
        tx = if matches!(
            new_profile.unwrap().0,
            arb_protocol_adapters::large_trade::RouterProfile::PumpAppLimitSell
                | arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpExtendedBuy
                | arb_protocol_adapters::large_trade::RouterProfile::PumpBuyExactQuoteV2
        ) {
            use solana_instruction::{AccountMeta, Instruction};
            let extended = new_profile.unwrap().0
                == arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpExtendedBuy;
            let compact = new_profile.unwrap().0
                == arb_protocol_adapters::large_trade::RouterProfile::PumpBuyExactQuoteV2;
            let f: serde_json::Value = serde_json::from_str(if extended {
                include_str!(
                    "../../../crates/protocol-adapters/fixtures/axiom-extended-original.json"
                )
            } else if compact {
                include_str!(
                    "../../../crates/protocol-adapters/fixtures/pump-direct-buy-original.json"
                )
            } else {
                include_str!("../../../crates/protocol-adapters/fixtures/pump-limit-original.json")
            })
            .unwrap();
            let controlled: serde_json::Value = serde_json::from_str(if extended {
                include_str!(
                    "../../../crates/protocol-adapters/fixtures/axiom-extended-controlled.json"
                )
            } else if compact {
                include_str!(
                    "../../../crates/protocol-adapters/fixtures/pump-direct-buy-controlled.json"
                )
            } else {
                include_str!(
                    "../../../crates/protocol-adapters/fixtures/pump-limit-controlled.json"
                )
            })
            .unwrap();
            bank = controlled["rows"][0]["cohort"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| {
                    let address: Address = a["address"].as_str().unwrap().parse().unwrap();
                    let owner: Address = a["owner"].as_str().unwrap().parse().unwrap();
                    let bytes = a["data"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
                        .collect();
                    (address, (owner, bytes))
                })
                .collect();
            let root = &f["original"]["instructions"][if compact { 6 } else { 1 }];
            let payer: Pubkey = root["accounts"][usize::from(extended || compact)]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            let build = |root: &serde_json::Value| Instruction {
                program_id: root["program"].as_str().unwrap().parse().unwrap(),
                data: root["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
                    .collect(),
                accounts: root["accounts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(root["writable"].as_array().unwrap())
                    .map(|(a, w)| {
                        let key: Pubkey = a.as_str().unwrap().parse().unwrap();
                        if w.as_bool().unwrap() {
                            AccountMeta::new(key, key == payer)
                        } else {
                            AccountMeta::new_readonly(key, key == payer)
                        }
                    })
                    .collect(),
            };
            let ixs = if extended {
                vec![build(&f["original"]["instructions"][0]), build(root)]
            } else {
                vec![build(root)]
            };
            VersionedTransaction {
                signatures: vec![Signature::from([93; 64])],
                message: VersionedMessage::Legacy(Message::new(&ixs, Some(&payer))),
            }
        } else if matches!(
            new_profile.unwrap().0,
            arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpSplitBuy
                | arb_protocol_adapters::large_trade::RouterProfile::StbotPumpSell
        ) {
            split_prep_pricing_transaction(
                &tx,
                new_profile.unwrap().0
                    == arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpSplitBuy,
            )
        } else if new_profile.unwrap().0
            == arb_protocol_adapters::large_trade::RouterProfile::PumpIsolatedBuy
        {
            isolated_buy_pricing_transaction(&tx)
        } else if matches!(
            new_profile.unwrap().0,
            arb_protocol_adapters::large_trade::RouterProfile::PumpSellV2
                | arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpFeeSell
        ) {
            sell_v2_pricing_transaction(
                &tx,
                new_profile.unwrap().0
                    == arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpFeeSell,
            )
        } else if new_profile.unwrap().0
            == arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpParallelBuy
        {
            parallel_pricing_transaction(&tx)
        } else if new_profile.unwrap().0
            == arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpBuy
        {
            axiom_buy_pricing_transaction(&tx)
        } else {
            app_pricing_transaction(&tx)
        };
    }
    let tx_keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
    let (_, intent) = transaction::extract(&tx, &tx_keys).unwrap();
    let deps = intent.prediction_dependencies();
    let pool = intent.pool();
    let target = pump::parse_pool(&AccountSnapshot {
        address: pool,
        owner: pump::program_id(),
        slot: 99,
        local_sequence: 0,
        data: bank[&pool].1.clone(),
    })
    .unwrap()
    .base_mint;
    let rpc_calls = Arc::new(AtomicUsize::new(0));
    let calls = rpc_calls.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rpc_url = format!("http://{}", listener.local_addr().unwrap());
    let rpc_task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            calls.fetch_add(1, Ordering::SeqCst);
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
                bytes: if use_v1 {
                    v1_batch(&tx, |_| {})
                } else {
                    wire::fixture_batch(&[tx])
                },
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
    let amount_qualified = !use_v1
        || new_profile.is_some_and(|(p, _)| {
            matches!(
                p,
                arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpBuy
                    | arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpSplitBuy
                    | arb_protocol_adapters::large_trade::RouterProfile::StbotPumpSell
                    | arb_protocol_adapters::large_trade::RouterProfile::PumpSellV2
                    | arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpFeeSell
                    | arb_protocol_adapters::large_trade::RouterProfile::PumpIsolatedBuy
                    | arb_protocol_adapters::large_trade::RouterProfile::PumpAppLimitSell
                    | arb_protocol_adapters::large_trade::RouterProfile::AxiomPumpExtendedBuy
                    | arb_protocol_adapters::large_trade::RouterProfile::PumpBuyExactQuoteV2
            )
        });
    let config = ShredConfig {
        minimum_price_move_bps: 1,
        minimum_trade_quote_lamports: if amount_qualified {
            50_000_000
        } else {
            500_000_000
        },
        diagnostics_enabled: true,
        mode: SignalMode::Early,
        entry_url: Some(entry_url),
        max_age: Duration::from_secs(2),
        state_max_age: Duration::from_secs(2),
        state_max_lag_slots: 32,
        queue_capacity: 4,
        cache_capacity: 128,
        max_visited_bins: 256,
        router_early_allowlist: if new_profile.is_some_and(|(_, allowed)| allowed) {
            [new_profile.unwrap().0].into_iter().collect()
        } else {
            std::collections::BTreeSet::new()
        },
    };
    config.validate().unwrap();
    let peer = history_peer::HistoryPeer::default();
    let grpc_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let grpc_url = format!("http://{}", grpc_listener.local_addr().unwrap());
    let grpc_server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(TcpListenerStream::new(grpc_listener)),
    );
    let warm = PrewarmHandle::start(
        PrewarmConfig {
            enabled: true,
            ..PrewarmConfig::default()
        },
        ConnectionConfig {
            endpoint: grpc_url,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(250),
        },
        rpc.clone(),
        CoveragePolicy::default(),
        arb_contracts::SourceFreshnessPolicy {
            max_age: Duration::from_secs(5),
            max_lag_slots: 32,
        },
    )
    .unwrap();
    warm.enable_prediction_history(128).unwrap();
    warm.hint(
        MaterializationRequest {
            scope: MaterializationScope::PumpAnchored {
                target_mint: target,
                pump_pool: pool,
            },
            meteora_pairs: vec![PairMaterializationRef {
                address: Address::new([160; 32]),
                swap_count_1m: 0,
            }],
            min_context_slot: 95,
        },
        false,
    );
    warm.hint_prediction(pool, &deps);
    tokio::time::timeout(Duration::from_secs(3), async {
        while rpc_calls.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    peer.slot.store(99, Ordering::SeqCst);
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if warm
                .prediction_view(
                    &deps.iter().copied().collect(),
                    None,
                    100,
                    std::time::Instant::now(),
                    Duration::from_secs(2),
                    32,
                )
                .is_some()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let reads_before = rpc_calls.load(Ordering::SeqCst);
    let mut handle = spawn(
        config,
        rpc,
        MaterialEventPolicy {
            minimum_quote_lamports: 1,
            minimum_price_move_bps: 1,
        },
        Some(warm.clone()),
    );
    let mut event = tokio::time::timeout(Duration::from_secs(2), handle.intents.recv())
        .await
        .unwrap()
        .unwrap();
    event.source_epoch = 7;
    handle.try_predict(event);
    assert_eq!(handle.stats.snapshot().queue_dropped, 0);
    let (epoch, signal, router_may_activate) =
        tokio::time::timeout(Duration::from_secs(2), handle.signals.recv())
            .await
            .unwrap()
            .unwrap();
    assert_eq!(epoch, 7);
    assert_eq!(
        router_may_activate,
        new_profile.is_none_or(|(_, allowed)| allowed)
    );
    assert!(signal.price_move_bps.is_some_and(|bps| bps > 1));
    assert_eq!(signal.reason, arb_contracts::TriggerReason::PriceMovement);
    assert!(matches!(
        signal.evidence,
        arb_contracts::TriggerEvidence::Predicted { state_slot: 99, .. }
    ));
    assert_eq!(
        rpc_calls.load(Ordering::SeqCst),
        reads_before,
        "prediction must not request any RPC"
    );
    assert_eq!(handle.stats.local_state_hits.load(Ordering::Relaxed), 1);
    // The proxy closes after each frame; transport reconnects, parser must not retrigger.
    assert!(
        tokio::time::timeout(Duration::from_millis(700), handle.intents.recv())
            .await
            .is_err()
    );
    let counts = handle.stats.snapshot();
    assert_eq!(
        counts.predicted_material,
        u64::from(amount_qualified),
        "only amount-and-movement qualified estimates count as material"
    );
    let amount = counts.large_trade.unwrap();
    assert_eq!(amount.valued, 1);
    assert_eq!(amount.amount_pass, u64::from(amount_qualified));
    assert_eq!(amount.below_threshold, u64::from(!amount_qualified));
    peer.disconnect.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while warm
            .prediction_view(
                &deps.iter().copied().collect(),
                None,
                100,
                std::time::Instant::now(),
                Duration::from_secs(2),
                32,
            )
            .is_some()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    grpc_server.abort();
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

#[derive(Clone)]
struct ColdAltProxy {
    original: Vec<u8>,
    later: Vec<u8>,
    calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}
#[tonic::async_trait]
impl ShredstreamProxy for ColdAltProxy {
    type SubscribeEntriesStream = ReceiverStream<Result<Entry, Status>>;
    async fn subscribe_entries(
        &self,
        _: Request<SubscribeEntriesRequest>,
    ) -> Result<Response<Self::SubscribeEntriesStream>, Status> {
        let count = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.send(Ok(Entry {
            slot: 100,
            entries: if count < 2 {
                self.original.clone()
            } else {
                self.later.clone()
            },
        }))
        .await
        .unwrap();
        Ok(Response::new(ReceiverStream::new(rx)))
    }
}
#[tokio::test]
#[allow(clippy::too_many_lines)] // Verify real parser identity across cold RPC repair and gRPC reconnect.
async fn cold_alt_repair_serves_a_new_signature_but_never_retries_the_original() {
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
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::io::AsyncWriteExt;
    let (mut original, _) = pricing_fixture();
    let VersionedMessage::Legacy(message) = original.message else {
        unreachable!()
    };
    let table_key = Pubkey::new_from_array([77; 32]);
    original.message = VersionedMessage::V0(v0::Message {
        header: message.header,
        account_keys: message.account_keys,
        recent_blockhash: message.recent_blockhash,
        instructions: message.instructions,
        address_table_lookups: vec![v0::MessageAddressTableLookup {
            account_key: table_key,
            writable_indexes: vec![0],
            readonly_indexes: vec![],
        }],
    });
    let table = AddressLookupTable {
        meta: LookupTableMeta {
            last_extended_slot: 90,
            ..LookupTableMeta::default()
        },
        addresses: Cow::Owned(vec![Pubkey::new_from_array([78; 32])]),
    };
    let bytes = table.serialize_for_tests().unwrap();
    let account = AccountSnapshot {
        address: Address::new(table_key.to_bytes()),
        owner: Address::new(solana_address_lookup_table_interface::program::id().to_bytes()),
        slot: 95,
        local_sequence: 0,
        data: bytes.clone(),
    };
    let keys = transaction::resolve_keys(&original, 100, &[account]).unwrap();
    assert!(transaction::extract(&original, &keys).is_ok());
    let mut later = original.clone();
    later.signatures = vec![Signature::from([81; 64])];
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rpc_url = format!("http://{}", listener.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let queries = calls.clone();
    let rpc_server = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let bytes = bytes.clone();
            let queries = queries.clone();
            tokio::spawn(async move {
                let input = request(&mut socket).await;
                assert_eq!(input["method"], "getMultipleAccounts");
                queries.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                let body=serde_json::json!({"jsonrpc":"2.0","id":input["id"],"result":{"context":{"slot":95},"value":[{"owner":solana_address_lookup_table_interface::program::id().to_string(),"lamports":1,"executable":false,"data":[STANDARD.encode(bytes),"base64"]}]}}).to_string();
                let response=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let entry_url = format!("http://{}", listener.local_addr().unwrap());
    let proxy = ColdAltProxy {
        original: wire::fixture_batch(&[original.clone()]),
        later: wire::fixture_batch(&[later.clone()]),
        calls: Arc::default(),
    };
    let subscriptions = proxy.calls.clone();
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(ShredstreamProxyServer::new(proxy))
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
    let mut handle = spawn(
        ShredConfig {
            minimum_price_move_bps: 1,
            minimum_trade_quote_lamports: 5_000_000_000,
            mode: SignalMode::Shadow,
            diagnostics_enabled: true,
            entry_url: Some(entry_url),
            max_age: Duration::from_secs(1),
            state_max_age: Duration::from_secs(2),
            state_max_lag_slots: 32,
            queue_capacity: 4,
            cache_capacity: 128,
            max_visited_bins: 256,
            router_early_allowlist: std::collections::BTreeSet::new(),
        },
        rpc,
        MaterialEventPolicy {
            minimum_quote_lamports: 1,
            minimum_price_move_bps: 1,
        },
        None,
    );
    let event = tokio::time::timeout(Duration::from_secs(3), handle.intents.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.signature, later.signatures[0].to_string());
    assert_ne!(event.signature, original.signatures[0].to_string());
    assert!(subscriptions.load(Ordering::SeqCst) >= 3);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(handle.stats.snapshot().intents, 1);
    server.abort();
    rpc_server.abort();
}

fn v1_batch(
    tx: &VersionedTransaction,
    change: impl FnOnce(&mut entry_wire_message::v1::Message),
) -> Vec<u8> {
    let mut message = entry_wire_message::v1::Message {
        header: entry_wire_message::MessageHeader {
            num_required_signatures: tx.message.header().num_required_signatures,
            num_readonly_signed_accounts: tx.message.header().num_readonly_signed_accounts,
            num_readonly_unsigned_accounts: tx.message.header().num_readonly_unsigned_accounts,
        },
        config: entry_wire_message::v1::TransactionConfig::empty()
            .with_priority_fee(123)
            .with_compute_unit_limit(350_000)
            .with_loaded_accounts_data_size_limit(10_000_000)
            .with_heap_size(32768),
        lifetime_specifier: [17; 32].into(),
        account_keys: tx
            .message
            .static_account_keys()
            .iter()
            .map(|k| k.to_bytes().into())
            .collect(),
        instructions: tx
            .message
            .instructions()
            .iter()
            .map(
                |ix| entry_wire_message::compiled_instruction::CompiledInstruction {
                    program_id_index: ix.program_id_index,
                    accounts: ix.accounts.clone(),
                    data: ix.data.clone(),
                },
            )
            .collect(),
    };
    change(&mut message);
    let encoded = wincode::serialize(&entry_wire_transaction::versioned::VersionedTransaction {
        signatures: tx
            .signatures
            .iter()
            .map(|s| <[u8; 64]>::try_from(s.as_ref()).unwrap().into())
            .collect(),
        message: entry_wire_message::VersionedMessage::V1(message),
    })
    .unwrap();
    let mut bytes = wire::fixture_batch(&[]);
    bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
    bytes.extend(encoded);
    bytes
}

#[test]
fn v1_direct_swap_preserves_identity_instruction_and_existing_support_guards() {
    let original = transaction();
    let original_keys = transaction::resolve_keys(&original, 100, &[]).unwrap();
    let (expected_index, expected) = transaction::extract(&original, &original_keys).unwrap();
    let batch = wire::decode_batch(&v1_batch(&original, |_| {})).unwrap();
    assert_eq!(batch.counters.v1_transactions, 1);
    assert_eq!(batch.counters.skipped_v1_transactions, 0);
    let tx = &batch.transactions[0];
    assert!(matches!(tx, EntryTransaction::V1(_)));
    assert_eq!(tx.signatures(), original.signatures.as_slice());
    assert!(tx.lookups().is_empty());
    assert_eq!(tx.instructions(), original.message.instructions());
    let keys = transaction::resolve_keys(tx, 100, &[]).unwrap();
    assert_eq!(keys, original_keys);
    let (index, intent) = transaction::extract(tx, &keys).unwrap();
    assert_eq!(index, expected_index);
    assert_eq!(intent.pool(), expected.pool());
    assert_eq!(intent.dependencies(), expected.dependencies());
    for i in 0..keys.len() {
        assert_eq!(tx.writable(i), original.message.is_maybe_writable(i, None));
    }
    for mutate in [
        (|m: &mut entry_wire_message::v1::Message| m.instructions.push(m.instructions[0].clone()))
            as fn(&mut entry_wire_message::v1::Message),
        |m| m.account_keys[24] = [80; 32].into(),
        |m| m.instructions[0].data[0] ^= 1,
        |m| m.instructions[0].accounts[0] = 255,
        |m| m.account_keys[2] = m.account_keys[1],
    ] {
        let decoded = wire::decode_batch(&v1_batch(&original, mutate)).unwrap();
        let tx = &decoded.transactions[0];
        assert!(transaction::resolve_keys(tx, 100, &[])
            .and_then(|keys| transaction::extract(tx, &keys))
            .is_err());
    }
}

#[test]
fn v1_signature_header_mismatch_is_a_structural_batch_rejection() {
    assert_eq!(
        wire::decode_batch(&v1_batch(&transaction(), |m| m
            .header
            .num_required_signatures =
            2)),
        Err(wire::WireError::Malformed)
    );
}

#[test]
fn v1_meteora_both_direct_exact_in_variants_preserve_canonical_direction() {
    use arb_protocol_adapters::{
        impact::{METEORA_SWAP, METEORA_SWAP2},
        meteora,
    };
    use solana_instruction::{AccountMeta, Instruction};
    for discriminator in [METEORA_SWAP, METEORA_SWAP2] {
        for forward in [true, false] {
            let mut accounts = (1..=17)
                .map(|i| Pubkey::new_from_array([i; 32]))
                .collect::<Vec<_>>();
            let associated: Pubkey = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap();
            let direction = if forward { 6 } else { 7 };
            let token = if forward { 11 } else { 12 };
            accounts[4] = Pubkey::find_program_address(
                &[
                    accounts[10].as_ref(),
                    accounts[token].as_ref(),
                    accounts[direction].as_ref(),
                ],
                &associated,
            )
            .0;
            let mut data = discriminator.to_vec();
            data.extend_from_slice(&100_u64.to_le_bytes());
            data.extend_from_slice(&1_u64.to_le_bytes());
            if discriminator == METEORA_SWAP2 {
                data.extend_from_slice(&0_u32.to_le_bytes());
            }
            let ix = Instruction {
                program_id: Pubkey::new_from_array(meteora::program_id().to_bytes()),
                accounts: accounts
                    .iter()
                    .map(|a| AccountMeta::new(*a, false))
                    .collect(),
                data,
            };
            let old = VersionedTransaction {
                signatures: vec![Signature::from([9; 64])],
                message: VersionedMessage::Legacy(Message::new(
                    &[ix],
                    Some(&Pubkey::new_from_array([99; 32])),
                )),
            };
            let keys = transaction::resolve_keys(&old, 100, &[]).unwrap();
            let (index, intent) = transaction::extract(&old, &keys).unwrap();
            let batch = wire::decode_batch(&v1_batch(&old, |_| {})).unwrap();
            let tx = &batch.transactions[0];
            let v1_keys = transaction::resolve_keys(tx, 100, &[]).unwrap();
            let (v1_index, v1_intent) = transaction::extract(tx, &v1_keys).unwrap();
            assert_eq!(index, v1_index);
            assert_eq!(keys, v1_keys);
            assert_eq!(intent.pool(), v1_intent.pool());
            assert_eq!(intent.dependencies(), v1_intent.dependencies());
        }
    }
}

#[test]
fn routed_amount_intents_survive_legacy_v0_v1_and_reject_second_swap() {
    use arb_protocol_adapters::{large_trade::TargetIntent, router};
    use solana_instruction::{AccountMeta, Instruction};
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2.json"
    ))
    .unwrap();
    let row = &vectors["rows"][1];
    let keys: Vec<Pubkey> = row["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().parse().unwrap())
        .collect();
    let ix = Instruction {
        program_id: Pubkey::new_from_array(router::program_id().to_bytes()),
        accounts: keys
            .iter()
            .enumerate()
            .map(|(i, k)| AccountMeta::new(*k, i == 0))
            .collect(),
        data: row["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
            .collect(),
    };
    let legacy = VersionedTransaction {
        signatures: vec![Signature::from([12; 64])],
        message: VersionedMessage::Legacy(Message::new(&[ix], Some(&keys[0]))),
    };
    let VersionedMessage::Legacy(m) = &legacy.message else {
        unreachable!()
    };
    let v0 = VersionedTransaction {
        signatures: legacy.signatures.clone(),
        message: VersionedMessage::V0(v0::Message {
            header: m.header,
            account_keys: m.account_keys.clone(),
            recent_blockhash: m.recent_blockhash,
            instructions: m.instructions.clone(),
            address_table_lookups: vec![],
        }),
    };
    for batch in [
        wire::fixture_batch(&[legacy.clone(), v0]),
        v1_batch(&legacy, |_| {}),
    ] {
        for tx in wire::decode_batch(&batch).unwrap().transactions {
            assert!(transaction::is_entry_target(&tx));
            let resolved = transaction::resolve_keys(&tx, 468_183_816, &[]).unwrap();
            let (_, intent) = transaction::extract(&tx, &resolved).unwrap();
            assert!(matches!(intent, TargetIntent::Routed(_)));
            assert_eq!(intent.pool(), Address::new(keys[12].to_bytes()));
        }
    }
    let mut duplicate = legacy;
    let VersionedMessage::Legacy(m) = &mut duplicate.message else {
        unreachable!()
    };
    m.instructions.push(m.instructions[0].clone());
    let resolved = transaction::resolve_keys(&duplicate, 468_183_816, &[]).unwrap();
    assert!(transaction::extract(&duplicate, &resolved).is_err());
}

#[test]
fn impact_admission_rejects_deep_pool_large_orders_and_dust_but_admits_sub_five_sol_strong_swaps() {
    use sol_arb_searcher::{
        material_event::MaterialEventPolicy,
        shred::runtime::{predict_signal, IntentEvent, StateVersion},
    };
    let (tx, bank) = pricing_fixture();
    let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
    let (ix, intent) = transaction::extract(&tx, &keys).unwrap();
    let now = std::time::Instant::now();
    let event = IntentEvent {
        source_epoch: 1,
        slot: 100,
        signature: tx.signatures[0].to_string(),
        instruction_index: ix,
        received_at: now,
        received_at_unix_ms: 1,
        intent,
    };
    let state = StateVersion {
        slot: 99,
        version: 1,
        fetched_at: now,
        accounts: bank
            .into_iter()
            .map(|(address, (owner, data))| AccountSnapshot {
                address,
                owner,
                data,
                slot: 99,
                local_sequence: 0,
            })
            .collect(),
    };
    let policy = MaterialEventPolicy {
        minimum_quote_lamports: 50_000_000,
        minimum_price_move_bps: 100,
    };
    let valid = predict_signal(&event, &state, policy, 256)
        .unwrap()
        .unwrap();
    assert!(valid.trigger_trade_quote_lamports < 5_000_000_000);
    assert!(valid.trigger_trade_quote_lamports >= 50_000_000);
    assert!(valid.price_move_bps.unwrap() >= 100);
    let mut deep = state.clone();
    for a in &mut deep.accounts {
        if a.data.len() == 165 {
            a.data[64..72].copy_from_slice(&1_000_000_000_000u64.to_le_bytes());
        }
    }
    assert!(
        predict_signal(&event, &deep, policy, 256)
            .unwrap()
            .is_none(),
        "large notional with weak impact must not activate"
    );
    let dust_policy = MaterialEventPolicy {
        minimum_quote_lamports: 500_000_000,
        ..policy
    };
    assert!(
        predict_signal(&event, &state, dust_policy, 256)
            .unwrap()
            .is_none(),
        "strong impact below the amount floor must not activate"
    );
    let mut same = state.clone();
    same.slot = 100;
    assert!(predict_signal(&event, &same, policy, 256).is_err());
    let mut late = state.clone();
    late.fetched_at = now + Duration::from_millis(1);
    assert!(
        predict_signal(&event, &late, policy, 256).is_err(),
        "a post-ingress baseline cannot rescue the target"
    );
}

#[test]
fn parallel_buy_cannot_hide_auxiliary_writes_or_extra_business_calls() {
    let (direct, _) = pricing_fixture();
    let tx = parallel_pricing_transaction(&direct);
    let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
    let (_, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    let VersionedMessage::Legacy(message) = tx.message else {
        panic!("fixture")
    };
    for duplicate in [false, true] {
        let mut modified = message.clone();
        let mut extra = modified.instructions[0].clone();
        if !duplicate {
            // Known SystemProgram is benign only without a pricing-state write.
            let program = Pubkey::new_from_array([0; 32]);
            let index = modified
                .account_keys
                .iter()
                .position(|k| *k == program)
                .unwrap();
            extra.program_id_index = u8::try_from(index).unwrap();
            let pool_index = modified
                .account_keys
                .iter()
                .position(|k| k.to_bytes() == intent.pool().to_bytes())
                .unwrap();
            extra.accounts = vec![u8::try_from(pool_index).unwrap()];
            extra.data = vec![0];
        }
        modified.instructions.push(extra);
        let changed = VersionedTransaction {
            signatures: tx.signatures.clone(),
            message: VersionedMessage::Legacy(modified),
        };
        let keys = transaction::resolve_keys(&changed, 100, &[]).unwrap();
        assert!(transaction::extract_detailed(&changed, &keys).is_err());
    }
}

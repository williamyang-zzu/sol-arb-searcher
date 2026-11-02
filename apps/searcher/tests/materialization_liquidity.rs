//! On-demand route preflight acceptance against a loopback RPC; no operator
//! configuration, network provider, wallet, signer or transaction submission.
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use arb_contracts::{Address, CandidateKey};
use arb_protocol_adapters::{meteora, pump, token};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::{
    config::SnapshotRpcMode,
    coverage::CoveragePolicy,
    materializer::{
        classify_failure, materialize, MaterializationFailureClass, MaterializationRequest,
        MaterializationScope, PairMaterializationRef,
    },
    rpc::RpcReconciler,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn address(b: u8) -> Address {
    Address::new([b; 32])
}
fn wsol() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .unwrap()
}

struct Fixture {
    rpc: RpcReconciler,
    request: MaterializationRequest,
    first_live: Arc<AtomicBool>,
    truncated: Arc<AtomicBool>,
    drift: Arc<AtomicBool>,
    support_reads: Arc<AtomicUsize>,
    total_reads: Arc<AtomicUsize>,
    context_slot: Arc<std::sync::atomic::AtomicU64>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn fixture_bank(alternative_live: bool) -> HashMap<Address, (Address, Vec<u8>)> {
    let mint = address(1);
    let pump_address = address(2);
    let mut bank = HashMap::new();
    let mut pool = vec![0; pump::POOL_PREFIX_LEN];
    pool[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
    pool[43..75].copy_from_slice(&mint.to_bytes());
    pool[75..107].copy_from_slice(&wsol().to_bytes());
    bank.insert(pump_address, (pump::program_id(), pool));
    bank.insert(mint, (token::legacy_program_id(), Vec::new()));
    for b in [3u8, 4] {
        let pair = address(b);
        let mut data = vec![0; meteora::LB_PAIR_PREFIX_LEN];
        data[..8].copy_from_slice(&meteora::LB_PAIR_DISCRIMINATOR);
        data[8..10].copy_from_slice(&u16::from(b).to_le_bytes());
        data[76..80].copy_from_slice(&30_i32.to_le_bytes());
        data[80..82].copy_from_slice(&1_u16.to_le_bytes());
        data[88..120].copy_from_slice(&mint.to_bytes());
        data[120..152].copy_from_slice(&wsol().to_bytes());
        data[152..184].copy_from_slice(&address(b + 10).to_bytes());
        data[184..216].copy_from_slice(&address(b + 20).to_bytes());
        data[552..584].copy_from_slice(&address(b + 30).to_bytes());
        data[584 + 8 * 8..584 + 8 * 8 + 8].copy_from_slice(&1_u64.to_le_bytes());
        bank.insert(pair, (meteora::program_id(), data));
        for vault in [address(b + 10), address(b + 20)] {
            let mut data = vec![0; token::TOKEN_ACCOUNT_AMOUNT_PREFIX_LEN];
            data[64..72].copy_from_slice(&100_u64.to_le_bytes());
            bank.insert(vault, (token::legacy_program_id(), data));
        }
        let mut data = vec![0; meteora::BIN_ARRAY_ACCOUNT_LEN];
        data[..8].copy_from_slice(&meteora::BIN_ARRAY_DISCRIMINATOR);
        data[24..56].copy_from_slice(&pair.to_bytes());
        if b == 4 && alternative_live {
            // One output atom is enough for structural admission, deliberately
            // not enough to prove any configured swap amount or profit.
            let base = meteora::BIN_ARRAY_PREFIX_LEN + 30 * 144;
            data[base..base + 8].copy_from_slice(&1_u64.to_le_bytes());
        }
        bank.insert(
            meteora::bin_array_address(pair, 0),
            (meteora::program_id(), data),
        );
    }
    bank
}

async fn read_request(socket: &mut tokio::net::TcpStream) -> Option<Value> {
    let mut bytes = Vec::new();
    loop {
        let mut chunk = [0; 4096];
        let n = socket.read(&mut chunk).await.unwrap();
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..end]);
            let len: usize = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse().unwrap())
                })
                .unwrap();
            if bytes.len() >= end + 4 + len {
                return Some(serde_json::from_slice(&bytes[end + 4..end + 4 + len]).unwrap());
            }
        }
    }
}

fn fixture_request() -> MaterializationRequest {
    MaterializationRequest {
        scope: MaterializationScope::PumpAnchored {
            target_mint: address(1),
            pump_pool: address(2),
        },
        meteora_pairs: vec![3, 4]
            .into_iter()
            .map(|b| PairMaterializationRef {
                address: address(b),
                swap_count_1m: 0,
            })
            .collect(),
        min_context_slot: 100,
    }
}

#[allow(clippy::too_many_lines)] // One self-contained bounded HTTP protocol fixture.
async fn fixture(alternative_live: bool) -> Fixture {
    let total_reads = Arc::new(AtomicUsize::new(0));
    let context_slot = Arc::new(std::sync::atomic::AtomicU64::new(100));
    let bank = fixture_bank(alternative_live);
    let first_live = Arc::new(AtomicBool::new(false));
    let truncated = Arc::new(AtomicBool::new(false));
    let drift = Arc::new(AtomicBool::new(false));
    let support_reads = Arc::new(AtomicUsize::new(0));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let first = first_live.clone();
    let short = truncated.clone();
    let moved = drift.clone();
    let reads = support_reads.clone();
    let calls = total_reads.clone();
    let context = context_slot.clone();
    let bank = Arc::new(bank);
    let task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let calls = calls.clone();
            let context = context.clone();
            let bank = bank.clone();
            let first = first.clone();
            let short = short.clone();
            let moved = moved.clone();
            let reads = reads.clone();
            tokio::spawn(async move {
                let Some(req) = read_request(&mut socket).await else {
                    return;
                };
                assert_eq!(req["method"], "getMultipleAccounts");
                calls.fetch_add(1, Ordering::SeqCst);
                let len = usize::try_from(
                    req["params"][1]["dataSlice"]["length"]
                        .as_u64()
                        .unwrap_or(1_000_000),
                )
                .unwrap();
                if len == meteora::BIN_ARRAY_ACCOUNT_LEN {
                    reads.fetch_add(1, Ordering::SeqCst);
                }
                let values: Vec<_> = req["params"][0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|key| {
                        let key: Address = key.as_str().unwrap().parse().unwrap();
                        let Some((owner, original)) = bank.get(&key) else {
                            return Value::Null;
                        };
                        let mut data = original.clone();
                        if key == meteora::bin_array_address(address(3), 0) {
                            if first.load(Ordering::SeqCst) {
                                let id = if moved.load(Ordering::SeqCst) { 60 } else { 30 };
                                let base = meteora::BIN_ARRAY_PREFIX_LEN + id * 144;
                                data[base..base + 8].copy_from_slice(&1_u64.to_le_bytes());
                            }
                            if short.load(Ordering::SeqCst) {
                                data.truncate(meteora::BIN_ARRAY_PREFIX_LEN);
                            }
                        }
                        if len == meteora::BIN_ARRAY_ACCOUNT_LEN
                            && key == address(3)
                            && moved.load(Ordering::SeqCst)
                        {
                            data[76..80].copy_from_slice(&60_i32.to_le_bytes());
                        }
                        data.truncate(len);
                        json!({"data": [STANDARD.encode(data), "base64"],
                        "owner": owner.to_string(), "lamports": 1, "executable": false})
                    })
                    .collect();
                let body = json!({"jsonrpc":"2.0", "id":req["id"],
                    "result":{"context":{"slot":context.load(Ordering::SeqCst)}, "value":values}})
                .to_string();
                let response=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    let rpc = RpcReconciler::new(
        endpoint.clone(),
        endpoint,
        Duration::from_secs(3),
        Duration::from_secs(3),
        SnapshotRpcMode::Standard,
        5000,
    )
    .unwrap();
    let request = fixture_request();
    Fixture {
        rpc,
        request,
        first_live,
        truncated,
        drift,
        support_reads,
        total_reads,
        context_slot,
        task,
    }
}

#[tokio::test]
async fn empty_preferred_pool_falls_back_and_one_output_side_is_sufficient() {
    let mut f = fixture(true).await;
    let result = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap();
    assert_eq!(result.route.meteora_pair.address, address(4));
    assert_eq!(result.diagnostics.empty_quote_window_pairs, 1);
    assert_eq!(f.support_reads.load(Ordering::SeqCst), 2);
    f.request.retain_context_pair(CandidateKey {
        target_mint: address(1),
        pump_pool: address(2),
        meteora_pool: address(4),
    });
    let refreshed = materialize(&f.rpc, &f.request, CoveragePolicy::default(), false)
        .await
        .unwrap();
    assert_eq!(refreshed.route.meteora_pair.address, address(4));
    assert_eq!(f.support_reads.load(Ordering::SeqCst), 2); // no full-bin refresh gate
}

#[tokio::test]
async fn all_empty_rejects_but_a_later_independent_request_can_succeed() {
    let f = fixture(false).await;
    let error = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap_err();
    assert_eq!(
        classify_failure(&error),
        MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow
    );
    f.first_live.store(true, Ordering::SeqCst);
    let result = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap();
    assert_eq!(result.route.meteora_pair.address, address(3));
}

#[tokio::test]
async fn malformed_liquidity_is_not_classified_as_empty_and_exact_scope_stays_exact() {
    let mut f = fixture(true).await;
    f.truncated.store(true, Ordering::SeqCst);
    let error = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap_err();
    assert_eq!(
        classify_failure(&error),
        MaterializationFailureClass::InvalidBinLiquidityState
    );
    f.truncated.store(false, Ordering::SeqCst);
    f.request.scope = MaterializationScope::Exact(CandidateKey {
        target_mint: address(1),
        pump_pool: address(2),
        meteora_pool: address(3),
    });
    f.request.meteora_pairs.truncate(1);
    let error = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap_err();
    assert_eq!(
        classify_failure(&error),
        MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow
    );
}

#[tokio::test]
async fn background_context_refresh_retains_existing_behavior_without_a_new_pause_gate() {
    let f = fixture(false).await;
    let result = materialize(&f.rpc, &f.request, CoveragePolicy::default(), false)
        .await
        .unwrap();
    assert_eq!(result.route.meteora_pair.address, address(3));
    assert_eq!(f.support_reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn active_drift_is_evaluated_from_the_same_batch_as_bin_contents() {
    let f = fixture(false).await;
    f.first_live.store(true, Ordering::SeqCst);
    f.drift.store(true, Ordering::SeqCst);
    let result = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap();
    assert_eq!(result.route.meteora_pair.address, address(3));
    assert_eq!(result.route.coverage.observed_active_id, 60);
}

#[tokio::test]
async fn complete_local_view_uses_identical_preflight_without_an_rpc_handle() {
    use sol_arb_searcher::{
        materializer::{materialize_from, AccountReader},
        prewarm::cache::LocalView,
    };
    let f = fixture(true).await;
    let remote = materialize(&f.rpc, &f.request, CoveragePolicy::default(), true)
        .await
        .unwrap();
    let accounts = fixture_bank(true)
        .into_iter()
        .map(|(address, (owner, data))| {
            (
                address,
                Some(arb_protocol_adapters::AccountSnapshot {
                    address,
                    owner,
                    slot: 100,
                    local_sequence: 0,
                    data,
                }),
            )
        })
        .collect();
    let mut view = LocalView {
        context_slot: 100,
        accounts,
    };
    for b in [3, 4] {
        for index in
            sol_arb_searcher::coverage::coverage_array_indices(30, CoveragePolicy::default())
        {
            view.accounts
                .entry(meteora::bin_array_address(address(b), index))
                .or_insert(None);
        }
    }
    let reads = f.support_reads.load(Ordering::SeqCst);
    f.task.abort(); // even the fixture RPC is unavailable from here onward
    let local = materialize_from(
        AccountReader::Local(&view),
        &f.request,
        CoveragePolicy::default(),
        true,
    )
    .await
    .unwrap();
    assert_eq!(local.route, remote.route);
    assert_eq!(local.diagnostics, remote.diagnostics);
    assert_eq!(f.support_reads.load(Ordering::SeqCst), reads);
}

#[tokio::test]
async fn local_missing_dependency_is_unknown_not_an_empty_pool_or_a_cheaper_selection() {
    use sol_arb_searcher::{
        materializer::{materialize_from, AccountReader},
        prewarm::cache::{LocalView, MissingDependencies},
    };
    let accounts = fixture_bank(true)
        .into_iter()
        .filter(|(key, _)| *key != address(13))
        .map(|(address, (owner, data))| {
            (
                address,
                Some(arb_protocol_adapters::AccountSnapshot {
                    address,
                    owner,
                    data,
                    slot: 100,
                    local_sequence: 0,
                }),
            )
        })
        .collect();
    let view = LocalView {
        context_slot: 100,
        accounts,
    };
    let error = materialize_from(
        AccountReader::Local(&view),
        &fixture_request(),
        CoveragePolicy::default(),
        true,
    )
    .await
    .unwrap_err();
    assert!(error.downcast_ref::<MissingDependencies>().is_some());
    assert_ne!(
        classify_failure(&error),
        MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow
    );
}

#[path = "support/prewarm_peer.rs"]
mod prewarm_peer;

#[tokio::test]
async fn baseline_progress_survives_continuous_unrelated_filter_changes() {
    use sol_arb_searcher::prewarm::{
        config::PrewarmConfig, transport::ConnectionConfig, PrewarmHandle,
    };
    use yellowstone_grpc_proto::geyser::geyser_server::GeyserServer;
    let f = fixture(true).await;
    let peer = prewarm_peer::Provider::default();
    peer.slot.store(100, Ordering::SeqCst);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let warm = PrewarmHandle::start(
        PrewarmConfig {
            enabled: true,
            max_routes: 2,
            rpc_interval: Duration::from_millis(250),
            ..Default::default()
        },
        ConnectionConfig {
            endpoint,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(20),
        },
        f.rpc.clone(),
        CoveragePolicy::default(),
        arb_contracts::SourceFreshnessPolicy::default(),
    )
    .unwrap();
    warm.hint(f.request.clone(), false);
    let churn_handle = warm.clone();
    let churn = tokio::spawn(async move {
        for n in 0..1000_u16 {
            churn_handle.hint(
                MaterializationRequest {
                    scope: MaterializationScope::PumpAnchored {
                        target_mint: address(200),
                        pump_pool: address(201),
                    },
                    meteora_pairs: vec![PairMaterializationRef {
                        address: address(210 + u8::try_from(n % 30).unwrap()),
                        swap_count_1m: 0,
                    }],
                    min_context_slot: 100,
                },
                false,
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if warm.event_allowed(f.request.scope, address(2), 101, std::time::Instant::now()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(!churn.is_finished()); // preparation succeeded while membership was still changing
    let (_, view) = warm.view(&f.request).unwrap();
    assert_eq!(view.context_slot, 100);
    assert!(warm.counters().baseline_reads > 0);
    assert!(peer.requests.lock().unwrap().len() > 3);
    assert_eq!(peer.calls.load(Ordering::SeqCst), 1);
    churn.abort();
    server.abort();
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // One closed-world scenario proves installation, gRPC-only advancement and recovery.
async fn live_prewarm_worker_installs_full_cohort_hits_locally_and_recovers_closed() {
    use sol_arb_searcher::prewarm::{
        config::PrewarmConfig, transport::ConnectionConfig, PrewarmHandle,
    };
    use yellowstone_grpc_proto::geyser::geyser_server::GeyserServer;
    let f = fixture(true).await;
    let peer = prewarm_peer::Provider::default();
    peer.slot.store(100, Ordering::SeqCst);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let config = PrewarmConfig {
        enabled: true,
        update_interval: Duration::from_millis(250),
        rpc_interval: Duration::from_millis(250),
        ..Default::default()
    };
    let warm = PrewarmHandle::start(
        config,
        ConnectionConfig {
            endpoint,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(20),
        },
        f.rpc.clone(),
        CoveragePolicy::default(),
        arb_contracts::SourceFreshnessPolicy::default(),
    )
    .unwrap();
    let first_event = std::time::Instant::now();
    warm.hint(f.request.clone(), false);
    assert!(!warm.event_allowed(f.request.scope, address(2), 100, first_event));
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if warm.event_allowed(f.request.scope, address(2), 101, std::time::Instant::now()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let (epoch, view) = warm.view(&f.request).unwrap();
    assert_eq!(view.context_slot, 100);
    assert!(warm.valid_epoch(epoch));
    assert!(!warm.event_allowed(f.request.scope, address(2), 100, first_event));
    let before = f.total_reads.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(f.total_reads.load(Ordering::SeqCst), before); // no polling RPC for an intact cohort
    assert_eq!(peer.calls.load(Ordering::SeqCst), 1);
    // RPC remains at 100. Only the full gRPC stream advances state to the event's 101.
    let mut event_request = f.request.clone();
    event_request.scope = MaterializationScope::Exact(CandidateKey {
        target_mint: address(1),
        pump_pool: address(2),
        meteora_pool: address(3),
    });
    event_request
        .meteora_pairs
        .retain(|p| p.address == address(3));
    event_request.min_context_slot = 101;
    assert!(warm.view(&event_request).is_none());
    let bin_address = meteora::bin_array_address(address(3), 0);
    let mut bin_data = fixture_bank(true).remove(&bin_address).unwrap().1;
    let offset = meteora::BIN_ARRAY_PREFIX_LEN + 30 * 144;
    bin_data[offset..offset + 8].copy_from_slice(&1_u64.to_le_bytes());
    let waiting = warm.clone();
    let awaited_request = event_request.clone();
    let catchup = tokio::spawn(async move {
        waiting
            .view_after_catchup(&awaited_request, 101, Duration::from_millis(500))
            .await
    });
    tokio::time::sleep(Duration::from_millis(40)).await;
    peer.writes
        .lock()
        .unwrap()
        .push(yellowstone_grpc_proto::prelude::SubscribeUpdate {
            update_oneof: Some(
                yellowstone_grpc_proto::prelude::subscribe_update::UpdateOneof::Account(
                    yellowstone_grpc_proto::prelude::SubscribeUpdateAccount {
                        slot: 101,
                        account: Some(
                            yellowstone_grpc_proto::prelude::SubscribeUpdateAccountInfo {
                                pubkey: bin_address.to_bytes().to_vec(),
                                owner: meteora::program_id().to_bytes().to_vec(),
                                data: bin_data,
                                lamports: 1,
                                write_version: 999,
                                ..Default::default()
                            },
                        ),
                        ..Default::default()
                    },
                ),
            ),
            ..Default::default()
        });
    peer.slot.store(101, Ordering::SeqCst);
    let (_, current) = catchup.await.unwrap().unwrap();
    assert_eq!(warm.counters().catchup_ready, 1);
    assert!(warm.counters().shared_views > 0);
    let local = sol_arb_searcher::materializer::materialize_from(
        sol_arb_searcher::materializer::AccountReader::Local(&current),
        &event_request,
        CoveragePolicy::default(),
        true,
    )
    .await
    .unwrap();
    assert_eq!(local.route.meteora_pair.address, address(3));
    assert_eq!(local.route.context_slot, 101);
    assert_eq!(f.context_slot.load(Ordering::SeqCst), 100);
    assert_eq!(f.total_reads.load(Ordering::SeqCst), before);
    peer.disconnect.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while warm.valid_epoch(epoch) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(warm.view(&f.request).is_none());
    // Restored transport is not enough. A newer confirmed baseline and FIFO fence must repair state.
    f.context_slot.store(102, Ordering::SeqCst);
    peer.slot.store(102, Ordering::SeqCst);
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if warm
                .view(&f.request)
                .is_some_and(|(new_epoch, v)| new_epoch != epoch && v.context_slot == 102)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(peer.calls.load(Ordering::SeqCst), 2);
    assert!(f.total_reads.load(Ordering::SeqCst) > before);
    assert!(warm.counters().baseline_reads >= 3);
    server.abort();
}

#[tokio::test]
async fn complete_future_baseline_is_not_polled_while_waiting_for_account_execution() {
    use sol_arb_searcher::prewarm::{
        config::PrewarmConfig, transport::ConnectionConfig, PrewarmHandle,
    };
    use yellowstone_grpc_proto::geyser::geyser_server::GeyserServer;
    let f = fixture(true).await;
    f.context_slot.store(105, Ordering::SeqCst);
    let peer = prewarm_peer::Provider::default();
    peer.slot.store(100, Ordering::SeqCst);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let warm = PrewarmHandle::start(
        PrewarmConfig {
            enabled: true,
            rpc_interval: Duration::from_millis(250),
            ..Default::default()
        },
        ConnectionConfig {
            endpoint,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(20),
        },
        f.rpc.clone(),
        CoveragePolicy::default(),
        arb_contracts::SourceFreshnessPolicy::default(),
    )
    .unwrap();
    warm.hint(f.request.clone(), false);
    tokio::time::timeout(Duration::from_secs(3), async {
        while f.total_reads.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(warm.view(&f.request).is_none());
    // Exceeds the existing five-second baseline retry delay. The intact future
    // bank must wait for FIFO progress instead of repeatedly moving the bank ahead.
    tokio::time::sleep(Duration::from_millis(5500)).await;
    assert_eq!(f.total_reads.load(Ordering::SeqCst), 1);
    peer.slot.store(105, Ordering::SeqCst);
    tokio::time::timeout(Duration::from_secs(10), async {
        while !warm.event_allowed(f.request.scope, address(2), 106, std::time::Instant::now()) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(warm.view(&f.request).unwrap().1.context_slot, 105);
    assert_eq!(peer.calls.load(Ordering::SeqCst), 1);
    server.abort();
}

#[tokio::test]
async fn progressive_cohort_completes_before_unrelated_cold_baselines_drain() {
    use sol_arb_searcher::prewarm::{
        config::PrewarmConfig, transport::ConnectionConfig, PrewarmHandle,
    };
    use yellowstone_grpc_proto::geyser::geyser_server::GeyserServer;
    let f = fixture(true).await;
    let peer = prewarm_peer::Provider::default();
    peer.slot.store(100, Ordering::SeqCst);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let warm = PrewarmHandle::start(
        PrewarmConfig {
            enabled: true,
            max_routes: 64,
            rpc_interval: Duration::from_millis(250),
            ..Default::default()
        },
        ConnectionConfig {
            endpoint,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(20),
        },
        f.rpc.clone(),
        CoveragePolicy::default(),
        arb_contracts::SourceFreshnessPolicy::default(),
    )
    .unwrap();
    warm.hint(f.request.clone(), false);
    for n in 100..163_u8 {
        warm.hint(
            MaterializationRequest {
                scope: MaterializationScope::PumpAnchored {
                    target_mint: address(n),
                    pump_pool: address(n),
                },
                meteora_pairs: f.request.meteora_pairs.clone(),
                min_context_slot: 100,
            },
            false,
        );
    }
    // One successful cohort needs staged reserves/Bin/mint dependencies. It must
    // finish within its preparation lease without draining 63 unrelated first reads.
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if warm.event_allowed(f.request.scope, address(2), 101, std::time::Instant::now()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(warm.view(&f.request).is_some());
    assert!(warm.counters().baseline_reads < 16);
    assert_eq!(peer.calls.load(Ordering::SeqCst), 1);
    server.abort();
}

#[path = "support/local_only.rs"]
mod local_only;

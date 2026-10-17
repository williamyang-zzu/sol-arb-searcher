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

async fn fixture(alternative_live: bool) -> Fixture {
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
    let bank = Arc::new(bank);
    let task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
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
                let len =
                    usize::try_from(req["params"][1]["dataSlice"]["length"].as_u64().unwrap())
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
                    "result":{"context":{"slot":100}, "value":values}})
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

//! Real process assembly acceptance against loopback RPC/Geyser only.
use arb_protocol_adapters::{meteora, pump};
use futures_util::{stream, Stream, StreamExt};
use serde_json::{json, Value};
use std::{
    fmt::Write as _,
    io::BufRead,
    pin::Pin,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::mpsc,
};
use tonic::{Request, Response, Status, Streaming};
use yellowstone_grpc_proto::{
    geyser::geyser_server::{Geyser, GeyserServer},
    prelude::*,
};

type UpdateReceiver = mpsc::Receiver<Result<SubscribeUpdate, Status>>;

#[derive(Clone)]
struct Provider {
    frames: Arc<Mutex<Option<UpdateReceiver>>>,
    requests: Arc<Mutex<Vec<Option<u64>>>>,
}

fn fence(slot: u64) -> SubscribeUpdate {
    SubscribeUpdate {
        update_oneof: Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot {
            slot,
            status: SlotStatus::SlotCompleted as i32,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn pool_update(slot: u64) -> SubscribeUpdate {
    let mut data = vec![0; pump::POOL_PREFIX_LEN];
    data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
    SubscribeUpdate {
        filters: vec!["pump_pool".to_owned()],
        update_oneof: Some(subscribe_update::UpdateOneof::Account(
            SubscribeUpdateAccount {
                account: Some(SubscribeUpdateAccountInfo {
                    pubkey: vec![3; 32],
                    owner: pump::program_id().to_bytes().to_vec(),
                    data,
                    write_version: slot,
                    ..Default::default()
                }),
                slot,
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

#[tonic::async_trait]
impl Geyser for Provider {
    type SubscribeStream = Pin<Box<dyn Stream<Item = Result<SubscribeUpdate, Status>> + Send>>;
    async fn subscribe(
        &self,
        request: Request<Streaming<SubscribeRequest>>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let first = request.into_inner().message().await?.unwrap();
        assert_eq!(
            first.accounts_data_slice,
            sol_arb_searcher::yellowstone::subscription_request(None).accounts_data_slice
        );
        self.requests.lock().unwrap().push(first.from_slot);
        let output: Self::SubscribeStream = if first.from_slot.is_some() {
            Box::pin(
                stream::iter([Ok(pool_update(2690)), Ok(fence(2692))]).chain(stream::pending()),
            )
        } else {
            let rx = self
                .frames
                .lock()
                .unwrap()
                .take()
                .expect("unexpected Snapshot reconnect");
            Box::pin(stream::unfold(rx, |mut rx| async {
                rx.recv().await.map(|item| (item, rx))
            }))
        };
        Ok(Response::new(output))
    }
    async fn subscribe_replay_info(
        &self,
        _: Request<SubscribeReplayInfoRequest>,
    ) -> Result<Response<SubscribeReplayInfoResponse>, Status> {
        Ok(Response::new(SubscribeReplayInfoResponse {
            first_available: Some(900),
        }))
    }
    async fn get_slot(
        &self,
        _: Request<GetSlotRequest>,
    ) -> Result<Response<GetSlotResponse>, Status> {
        Ok(Response::new(GetSlotResponse { slot: 2690 }))
    }
    async fn ping(&self, _: Request<PingRequest>) -> Result<Response<PongResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_latest_blockhash(
        &self,
        _: Request<GetLatestBlockhashRequest>,
    ) -> Result<Response<GetLatestBlockhashResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_block_height(
        &self,
        _: Request<GetBlockHeightRequest>,
    ) -> Result<Response<GetBlockHeightResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn is_blockhash_valid(
        &self,
        _: Request<IsBlockhashValidRequest>,
    ) -> Result<Response<IsBlockhashValidResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_version(
        &self,
        _: Request<GetVersionRequest>,
    ) -> Result<Response<GetVersionResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn await_log(log: &Arc<Mutex<String>>, expected: &str) {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if log.lock().unwrap().contains(expected) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "missing {expected}; mock process log: {}",
            log.lock().unwrap()
        )
    });
}

async fn rpc(
    listener: tokio::net::TcpListener,
    scans: Arc<AtomicUsize>,
    head: Option<Arc<AtomicU64>>,
) {
    loop {
        let (mut socket, _) = listener.accept().await.unwrap();
        let scans = scans.clone();
        let head = head.clone();
        tokio::spawn(async move {
            let mut bytes = Vec::new();
            let request: Value = loop {
                let mut chunk = [0; 4096];
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    return;
                }
                bytes.extend_from_slice(&chunk[..n]);
                if let Some(boundary) = bytes.windows(4).position(|b| b == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..boundary]);
                    let length: usize = headers
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap();
                    if bytes.len() >= boundary + 4 + length {
                        break serde_json::from_slice(&bytes[boundary + 4..boundary + 4 + length])
                            .unwrap();
                    }
                }
            };
            let account = |data: Vec<u8>, owner: String| json!({"data":[base64::Engine::encode(&base64::engine::general_purpose::STANDARD,data),"base64"],"owner":owner,"lamports":1,"executable":false,"rentEpoch":0});
            let result = match request["method"].as_str().unwrap() {
                "getSlot" => json!(head
                    .as_ref()
                    .map_or(1100, |head| head.load(Ordering::SeqCst))),
                "getMultipleAccounts" => {
                    let mut data = vec![0; pump::GLOBAL_CONFIG_PREFIX_LEN];
                    data[..8].copy_from_slice(&pump::GLOBAL_CONFIG_DISCRIMINATOR);
                    json!({"context":{"slot":1100},"value":[account(data,pump::program_id().to_string())]})
                }
                "getProgramAccounts" => {
                    scans.fetch_add(1, Ordering::SeqCst);
                    let mint = arb_contracts::Address::new([2; 32]).to_bytes();
                    let wsol = "So11111111111111111111111111111111111111112"
                        .parse::<arb_contracts::Address>()
                        .unwrap()
                        .to_bytes();
                    let (key, data, owner) = if request["params"][0]
                        == pump::program_id().to_string()
                    {
                        let mut data = vec![0; pump::POOL_DIRECTORY_PREFIX_LEN];
                        data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
                        data[43..75].copy_from_slice(&mint);
                        data[pump::POOL_QUOTE_MINT_OFFSET..pump::POOL_QUOTE_MINT_OFFSET + 32]
                            .copy_from_slice(&wsol);
                        (
                            arb_contracts::Address::new([3; 32]),
                            data,
                            pump::program_id(),
                        )
                    } else {
                        let mut data = vec![0; meteora::LB_PAIR_DIRECTORY_PREFIX_LEN];
                        data[..8].copy_from_slice(&meteora::LB_PAIR_DISCRIMINATOR);
                        data[80..82].copy_from_slice(&1_u16.to_le_bytes());
                        data[meteora::LB_PAIR_TOKEN_X_OFFSET..meteora::LB_PAIR_TOKEN_X_OFFSET + 32]
                            .copy_from_slice(&mint);
                        data[meteora::LB_PAIR_TOKEN_Y_OFFSET..meteora::LB_PAIR_TOKEN_Y_OFFSET + 32]
                            .copy_from_slice(&wsol);
                        (
                            arb_contracts::Address::new([4; 32]),
                            data,
                            meteora::program_id(),
                        )
                    };
                    json!({"context":{"slot":1100},"value":[{"pubkey":key.to_string(),"account":account(data,owner.to_string())}]})
                }
                method => panic!("unexpected mock RPC: {method}"),
            };
            let body = json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string();
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
            socket.write_all(response.as_bytes()).await.unwrap();
        });
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // Keep the actual process lifetime and ordered recovery assertions together.
async fn real_searcher_waits_for_snapshot_fence_then_replays_without_rpc_scan() {
    let grpc_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let grpc_address = grpc_listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel(8);
    let provider = Provider {
        frames: Arc::new(Mutex::new(Some(rx))),
        requests: Arc::new(Mutex::new(Vec::new())),
    };
    let incoming = stream::unfold(grpc_listener, |listener| async {
        Some((listener.accept().await.map(|(socket, _)| socket), listener))
    });
    let grpc_task = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(provider.clone()))
            .serve_with_incoming(incoming),
    );
    let rpc_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rpc_address = rpc_listener.local_addr().unwrap();
    let scans = Arc::new(AtomicUsize::new(0));
    let rpc_task = tokio::spawn(rpc(rpc_listener, scans.clone(), None));
    let live_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let live_address = live_listener.local_addr().unwrap();
    let head = Arc::new(AtomicU64::new(2590));
    let live_task = tokio::spawn(rpc(live_listener, scans.clone(), Some(head.clone())));
    let path = std::env::temp_dir().join(format!(
        "arb-recovery-process-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    let log = Arc::new(Mutex::new(String::new()));
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sol-arb-searcher"))
            .env_clear()
            .current_dir(&path)
            .env("SEARCHER_RPC_URL", format!("http://{live_address}"))
            .env("SEARCHER_SNAPSHOT_RPC_URL", format!("http://{rpc_address}"))
            .env("SEARCHER_GRPC_URL", format!("http://{grpc_address}"))
            .env("SEARCHER_SNAPSHOT_RPC_MODE", "standard")
            .env("CANDIDATE_FEED_BIND", "127.0.0.1:0")
            .env("SEARCHER_CHECKPOINT_PATH", path.join("checkpoint.bin"))
            .env("MONITOR_ENABLED", "false")
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let stdout_log = log.clone();
    let reader = std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines() {
            writeln!(stdout_log.lock().unwrap(), "{}", line.unwrap()).unwrap();
        }
    });
    tx.send(Ok(fence(1000))).await.unwrap();
    await_log(&log, "snapshot applied; waiting for consumer catch-up").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!log
        .lock()
        .unwrap()
        .contains("consumer catch-up completed; synchronized"));
    assert_eq!(scans.load(Ordering::SeqCst), 3);
    tx.send(Ok(fence(1100))).await.unwrap();
    await_log(&log, "consumer catch-up completed; synchronized").await;
    // A native Synced marker at an old snapshot fence is not trade readiness.
    await_log(&log, "consumer-slot-lag").await;
    assert!(!log.lock().unwrap().contains("reason=\"ready\""));
    tx.send(Ok(fence(2590))).await.unwrap();
    await_log(&log, "reason=\"ready\"").await;
    // Repeated/absent fences must not keep an otherwise connected stream live.
    await_log(&log, "consumer-stalled").await;
    tx.send(Err(Status::unavailable("controlled disconnect")))
        .await
        .unwrap();
    await_log(
        &log,
        "runtime directory replay applied without snapshot RPC",
    )
    .await;
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if log
                .lock()
                .unwrap()
                .matches("consumer catch-up completed; synchronized")
                .count()
                == 2
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(*provider.requests.lock().unwrap(), vec![None, Some(2558)]);
    assert_eq!(scans.load(Ordering::SeqCst), 3);
    drop(child);
    reader.join().unwrap();
    grpc_task.abort();
    rpc_task.abort();
    live_task.abort();
    std::fs::remove_dir_all(path).unwrap();
}

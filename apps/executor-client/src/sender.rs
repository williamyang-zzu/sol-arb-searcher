//! Optional Sender submission envelope. RPC reads and control transactions stay separate.

use std::{
    fmt,
    future::{poll_fn, Future},
    pin::Pin,
    sync::Arc,
    task::Poll,
    time::Duration,
};

use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::{Client, Url};
use serde_json::{json, Value};
use solana_instruction::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;
use tokio::{task::JoinHandle, time::Instant};

use crate::transaction_builder::PreparedTransaction;

pub const MIN_SWQOS_TIP_LAMPORTS: u64 = 5_000;
pub const TIP_ACCOUNTS: [&str; 10] = [
    "4ACfpUFoaSD9bfPdeu6DBt89gB6ENTeHBXCAi87NhDEE",
    "D2L6yPZ2FmmmTKPgzaMKdhu6EWZcTpLy1Vhx8uvZe7NZ",
    "9bnz4RShgq1hAnLnZbP8kbgBg1kEmcJBYQq3gQbmnSta",
    "5VY91ws6B2hMmBFRsXkoAAdsPHBJwRfBht4DXox3xkwn",
    "2nyhqdwKcJZR2vcqCyrYsaPVdAnFoJjiksCXJ7hfEYgD",
    "2q5pghRs6arqVjRvT5gfgWfWcHWmw1ZuCzphgd5KfWGJ",
    "wyvPkWjVZz1M8fHQnMMCDTQDbkManefNNhweYk5WkcF",
    "3KCKozbAaF75qEU33jtzozcJ29yJuaLJTy2jFdzUY8bT",
    "4vieeGHPYPG2MmyPRcYjdiDmmhN3ww7hsFNap8pVN3Ey",
    "4TQLFNWK8AovT1gFvda5jfw2oJeRMKEmw7aH6MGBJ3or",
];

#[derive(Clone)]
pub struct SenderConfig {
    endpoint: Url,
    pub tip_lamports: u64,
}

impl fmt::Debug for SenderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SenderConfig")
            .field("endpoint", &"[redacted]")
            .field("tip_lamports", &self.tip_lamports)
            .finish()
    }
}

impl SenderConfig {
    /// Validates production SWQoS-only configuration without retaining raw errors.
    ///
    /// # Errors
    /// Rejects unknown modes, insecure/non-Helius URLs, missing authentication,
    /// conflicting routing parameters, insufficient tip or zero priority price.
    pub fn parse(mode: &str, endpoint: Option<&str>, tip: u64, price: u64) -> Result<Option<Self>> {
        Self::parse_with_ams_http(mode, endpoint, tip, price, false)
    }

    /// Allows plaintext only for the explicitly authorized official AMS origin.
    /// The default parser remains HTTPS-only; no automatic downgrade is attempted.
    ///
    /// # Errors
    /// Rejects every other HTTP origin and preserves authentication/routing/fee guards.
    pub fn parse_with_ams_http(
        mode: &str,
        endpoint: Option<&str>,
        tip: u64,
        price: u64,
        allow_ams_http: bool,
    ) -> Result<Option<Self>> {
        if mode == "rpc" {
            return Ok(None);
        }
        if mode != "helius-swqos" {
            bail!("EXECUTOR_BROADCAST_MODE must be rpc or helius-swqos; Max is not enabled");
        }
        let url = Url::parse(endpoint.unwrap_or_default())
            .map_err(|_| anyhow!("HELIUS_SENDER_URL is missing or invalid [endpoint redacted]"))?;
        let hosts = [
            "sender.helius-rpc.com",
            "slc-sender.helius-rpc.com",
            "ewr-sender.helius-rpc.com",
            "lon-sender.helius-rpc.com",
            "fra-sender.helius-rpc.com",
            "ams-sender.helius-rpc.com",
            "sg-sender.helius-rpc.com",
            "tyo-sender.helius-rpc.com",
        ];
        let routing: Vec<_> = url
            .query_pairs()
            .filter(|(key, _)| key == "swqos_only")
            .collect();
        let keys: Vec<_> = url
            .query_pairs()
            .filter(|(key, _)| key == "api-key")
            .collect();
        let permitted_origin = match url.scheme() {
            "https" => {
                hosts.contains(&url.host_str().unwrap_or_default())
                    && url.port().is_none_or(|port| port == 443)
            }
            "http" => {
                allow_ams_http
                    && url.host_str() == Some("ams-sender.helius-rpc.com")
                    && url.port().is_none_or(|port| port == 80)
            }
            _ => false,
        };
        if !permitted_origin
            || url.path() != "/fast"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || routing.len() != 1
            || routing[0].1 != "true"
            || keys.len() != 1
            || keys[0].1.trim().is_empty()
        {
            bail!("HELIUS_SENDER_URL requires an allowed HTTPS origin or explicitly enabled AMS HTTP, /fast, one api-key and swqos_only=true [endpoint redacted]");
        }
        if !(MIN_SWQOS_TIP_LAMPORTS..=9_223_372_036_854_775_807).contains(&tip) || price == 0 {
            bail!("SWQoS-only requires tip >= 5000 lamports and nonzero CU price");
        }
        Ok(Some(Self {
            endpoint: url,
            tip_lamports: tip,
        }))
    }

    /// Selects a pinned public recipient without hot-path RPC.
    /// # Panics
    /// Panics only if a compiled-in public account is invalid; covered by a unit test.
    #[must_use]
    pub fn tip(&self, nonce: u128) -> SenderTip {
        let index = usize::try_from(nonce % TIP_ACCOUNTS.len() as u128).expect("bounded tip index");
        SenderTip {
            recipient: TIP_ACCOUNTS[index]
                .parse()
                .expect("pinned public tip account"),
            lamports: self.tip_lamports,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SenderTip {
    pub recipient: Pubkey,
    pub lamports: u64,
}

impl SenderTip {
    /// Builds an allowlisted System transfer without introducing another signer.
    ///
    /// # Errors
    /// Rejects a non-allowlisted destination or insufficient tip.
    pub fn instruction(self, payer: Pubkey) -> Result<Instruction> {
        if self.lamports < MIN_SWQOS_TIP_LAMPORTS || !is_tip_account(&self.recipient.to_string()) {
            bail!("invalid Sender tip envelope");
        }
        let mut data = 2_u32.to_le_bytes().to_vec();
        data.extend_from_slice(&self.lamports.to_le_bytes());
        Ok(Instruction {
            program_id: Pubkey::default(),
            accounts: vec![
                AccountMeta::new(payer, true),
                AccountMeta::new(self.recipient, false),
            ],
            data,
        })
    }
}

#[must_use]
pub fn is_tip_account(address: &str) -> bool {
    TIP_ACCOUNTS.contains(&address)
}

#[derive(Clone)]
pub struct SenderTransport {
    config: SenderConfig,
    client: Client,
}

impl SenderTransport {
    /// Builds a persistent, no-redirect Sender client.
    ///
    /// # Errors
    /// Returns a sanitized client configuration failure.
    pub fn new(config: SenderConfig, timeout: Duration) -> Result<Self> {
        let client = Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| anyhow!("Sender client initialization failed"))?;
        Ok(Self { config, client })
    }

    /// Submits once; the caller retains the original signature on uncertain ACK.
    ///
    /// # Errors
    /// All failures are sanitized, including nested HTTP errors and RPC messages.
    pub async fn broadcast(&self, transaction: &PreparedTransaction) -> Result<String> {
        if transaction.sender_tip_lamports != self.config.tip_lamports {
            bail!("Sender transaction is missing the configured tip");
        }
        let response = self
            .client
            .post(self.config.endpoint.clone())
            .json(&json!({
                "jsonrpc":"2.0", "id":transaction.signature.to_string(), "method":"sendTransaction",
                "params":[STANDARD.encode(&transaction.wire_bytes), {
                    "encoding":"base64", "skipPreflight":true, "maxRetries":0
                }]
            }))
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    anyhow!("Sender transport timeout [endpoint redacted]")
                } else {
                    anyhow!("Sender transport failed [endpoint redacted]")
                }
            })?;
        if !response.status().is_success() {
            bail!("Sender returned HTTP {}", response.status().as_u16());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|_| anyhow!("Sender returned invalid JSON"))?;
        if let Some(error) = body.get("error") {
            bail!(
                "Sender RPC error {}",
                error["code"].as_i64().unwrap_or_default()
            );
        }
        let signature = body["result"]
            .as_str()
            .ok_or_else(|| anyhow!("Sender response is malformed"))?;
        if signature != transaction.signature.to_string() {
            bail!("Sender returned an unexpected transaction signature");
        }
        Ok(signature.to_owned())
    }

    /// Keeps the same origin warm off the submission lane. Drop stops the task.
    #[must_use]
    pub fn warm(&self) -> ConnectionWarmer {
        let transport = Arc::new(self.clone());
        ConnectionWarmer(tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut ping = transport.config.endpoint.clone();
            ping.set_path("/ping");
            ping.set_query(None);
            loop {
                interval.tick().await;
                let warmed = match transport.client.get(ping.clone()).send().await {
                    Ok(response) if response.status().is_success() => {
                        response.bytes().await.is_ok()
                    }
                    _ => false,
                };
                if !warmed {
                    tracing::debug!("Sender connection warming failed [endpoint redacted]");
                }
            }
        }))
    }
}

pub struct ConnectionWarmer(JoinHandle<()>);

/// One process-owned request-start clock, retained across burst preemption.
/// Admission never waits or queues work, and response futures remain concurrent.
pub struct CadenceGate {
    interval: Duration,
    next_start: Instant,
}

pub type SubmissionCompletion<T> = Pin<Box<dyn Future<Output = T> + Send>>;

impl CadenceGate {
    /// # Errors
    /// Rejects a sub-millisecond/zero interval.
    pub fn new(interval: Duration) -> Result<Self> {
        if interval.as_millis() == 0 {
            bail!("Sender cadence interval must be positive");
        }
        Ok(Self {
            interval,
            next_start: Instant::now(),
        })
    }

    #[must_use]
    pub fn allows(&self, now: Instant) -> bool {
        now >= self.next_start
    }

    fn submitted(&mut self, now: Instant) {
        self.next_start = now + self.interval;
    }

    #[must_use]
    pub fn next_start(&self) -> Instant {
        self.next_start
    }

    /// Starts one request on the owner task, then hands off only its completion.
    /// A late task cannot consume spacing before the HTTP future is first polled.
    /// A rejected future is dropped without polling, journaling or sending it.
    /// `None` preserves ordinary RPC's existing asynchronous start behavior.
    pub async fn start<F>(
        gate: Option<&mut Self>,
        request: F,
    ) -> Option<SubmissionCompletion<F::Output>>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let Some(gate) = gate else {
            return Some(Box::pin(request));
        };
        if !gate.allows(Instant::now()) {
            return None;
        }
        let mut request = Box::pin(request);
        // Poll exactly once before advancing the clock. No sleep, ACK wait or
        // detached worker can intervene between admission and this first poll.
        let initial = poll_fn(|cx| Poll::Ready(request.as_mut().poll(cx))).await;
        gate.submitted(Instant::now());
        Some(Box::pin(async move {
            match initial {
                Poll::Ready(output) => output,
                Poll::Pending => request.await,
            }
        }))
    }
}

impl Drop for ConnectionWarmer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[must_use]
pub fn elapsed_ms(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn late_submission_cannot_use_the_next_bucket_six_ms_later() {
        let mut gate = CadenceGate::new(Duration::from_millis(20)).unwrap();
        tokio::time::advance(Duration::from_millis(34)).await;
        gate.submitted(Instant::now());
        tokio::time::advance(Duration::from_millis(6)).await;
        assert!(!gate.allows(Instant::now()));
        tokio::time::advance(Duration::from_millis(14)).await;
        assert!(gate.allows(Instant::now()));
    }

    #[tokio::test(start_paused = true)]
    async fn preemption_cannot_restart_the_global_submission_clock() {
        let mut gate = CadenceGate::new(Duration::from_millis(100)).unwrap();
        assert!(gate.allows(Instant::now()));
        gate.submitted(Instant::now());
        tokio::time::advance(Duration::from_millis(10)).await;
        assert!(!gate.allows(Instant::now()));
        tokio::time::advance(Duration::from_millis(90)).await;
        assert!(gate.allows(Instant::now()));
        gate.submitted(Instant::now());
        tokio::time::advance(Duration::from_secs(3)).await;
        assert!(gate.allows(Instant::now()));
        gate.submitted(Instant::now());
        assert!(
            !gate.allows(Instant::now()),
            "missed intervals must not cause catch-up sends"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn denied_submission_is_never_polled_or_queued() {
        let mut gate = CadenceGate::new(Duration::from_millis(20)).unwrap();
        // Even a synchronous rejection consumes one submission interval.
        let completion = CadenceGate::start(Some(&mut gate), async { Err::<(), _>(429) })
            .await
            .unwrap();
        assert_eq!(completion.await, Err(429));
        let (sent, received) = tokio::sync::oneshot::channel();
        assert!(CadenceGate::start(Some(&mut gate), async move {
            sent.send(()).unwrap();
        })
        .await
        .is_none());
        assert!(received.await.is_err(), "denied work must be dropped");
        tokio::time::advance(Duration::from_secs(3)).await;
        assert!(gate.allows(Instant::now()));
        let completion = CadenceGate::start(Some(&mut gate), async {}).await.unwrap();
        completion.await;
        assert!(
            !gate.allows(Instant::now()),
            "idle time is not burst credit"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn fifty_tps_starts_overlap_ack_without_compressed_windows() {
        let mut gate = CadenceGate::new(Duration::from_millis(20)).unwrap();
        let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let finished = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut tasks = tokio::task::JoinSet::new();
        for index in 0..120 {
            tokio::time::sleep_until(gate.next_start()).await;
            // One late wake must not consume the next interval's spacing.
            if index == 2 {
                tokio::time::advance(Duration::from_millis(14)).await;
            }
            let starts = starts.clone();
            let finished_for_request = finished.clone();
            let completion = CadenceGate::start(Some(&mut gate), async move {
                starts.lock().unwrap().push(Instant::now());
                tokio::time::sleep(Duration::from_millis(450)).await;
                finished_for_request.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })
            .await
            .unwrap();
            if index == 10 {
                assert_eq!(finished.load(std::sync::atomic::Ordering::SeqCst), 0);
            }
            tasks.spawn(completion);
        }
        while let Some(result) = tasks.join_next().await {
            result.unwrap();
        }
        let starts = starts.lock().unwrap();
        assert_eq!(starts.len(), 120);
        assert!(starts
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= Duration::from_millis(20)));
        assert!(starts
            .windows(51)
            .all(|window| window[50] - window[0] >= Duration::from_secs(1)));
        assert_eq!(starts[119] - starts[0], Duration::from_millis(2_394));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn slow_initial_poll_does_not_consume_submission_spacing() {
        let mut gate = CadenceGate::new(Duration::from_millis(20)).unwrap();
        let started = Instant::now();
        let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let first_starts = starts.clone();
        let first = CadenceGate::start(Some(&mut gate), async move {
            std::thread::sleep(Duration::from_millis(40));
            first_starts.lock().unwrap().push(Instant::now());
            tokio::time::sleep(Duration::from_millis(200)).await;
        })
        .await
        .unwrap();
        let after_initial_poll = Instant::now();
        assert!(after_initial_poll - started >= Duration::from_millis(40));
        assert!(gate.next_start() >= starts.lock().unwrap()[0] + Duration::from_millis(20));
        assert!(!gate.allows(after_initial_poll));
        let first = tokio::spawn(first);
        tokio::time::sleep_until(gate.next_start()).await;
        assert!(!first.is_finished(), "ACK must not serialize requests");
        CadenceGate::start(Some(&mut gate), async {})
            .await
            .unwrap()
            .await;
        first.await.unwrap();
    }

    #[tokio::test]
    async fn ordinary_rpc_keeps_deferred_unpaced_start() {
        let (sent, mut received) = tokio::sync::oneshot::channel();
        let request = CadenceGate::start(None, async move { sent.send(()).unwrap() })
            .await
            .unwrap();
        assert!(matches!(
            received.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
        request.await;
        received.await.unwrap();
    }
    use solana_signature::Signature;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        sync::Semaphore,
        task::JoinSet,
    };

    fn prepared(index: u8) -> PreparedTransaction {
        PreparedTransaction {
            signature: Signature::from([index; 64]),
            wire_bytes: vec![index],
            blockhash_context_slot: 1,
            last_valid_block_height: 2,
            sender_tip_lamports: 5_000,
        }
    }

    fn local_config(address: std::net::SocketAddr) -> SenderConfig {
        SenderConfig {
            endpoint: Url::parse(&format!(
                "http://{address}/fast?api-key=fixture-only&swqos_only=true"
            ))
            .unwrap(),
            tip_lamports: 5_000,
        }
    }

    async fn read_body(stream: &mut TcpStream) -> Value {
        let mut bytes = Vec::new();
        let boundary;
        let length;
        loop {
            let mut chunk = [0; 2048];
            let count = stream.read(&mut chunk).await.unwrap();
            assert!(count > 0);
            bytes.extend_from_slice(&chunk[..count]);
            if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                boundary = index + 4;
                length = String::from_utf8_lossy(&bytes[..index])
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap();
                break;
            }
        }
        while bytes.len() < boundary + length {
            let mut chunk = [0; 2048];
            let count = stream.read(&mut chunk).await.unwrap();
            assert!(count > 0);
            bytes.extend_from_slice(&chunk[..count]);
        }
        serde_json::from_slice(&bytes[boundary..boundary + length]).unwrap()
    }

    async fn respond(stream: &mut TcpStream, status: u16, body: &Value) {
        let body = body.to_string();
        stream.write_all(format!("HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
    }

    #[tokio::test]
    async fn sender_errors_do_not_retry_or_expose_response_credentials() {
        for (status, result) in [
            (429, json!({"secret":"fixture-only"})),
            (
                200,
                json!({"error":{"code":-32602,"message":"https://private.example/?api-key=fixture-only"}}),
            ),
            (200, json!({"result":Signature::from([99;64]).to_string()})),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let transport = SenderTransport::new(
                local_config(listener.local_addr().unwrap()),
                Duration::from_secs(2),
            )
            .unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let body = read_body(&mut stream).await;
                assert_eq!(body["params"][1]["maxRetries"], 0);
                assert_eq!(body["params"][1]["skipPreflight"], true);
                respond(&mut stream, status, &result).await;
                assert!(
                    tokio::time::timeout(Duration::from_millis(30), listener.accept())
                        .await
                        .is_err()
                );
            });
            let error = transport.broadcast(&prepared(1)).await.unwrap_err();
            assert!(!format!("{error:#}").contains("fixture-only"));
            assert!(!format!("{error:#}").contains("private.example"));
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn authenticated_http_never_follows_redirects() {
        let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let transport = SenderTransport::new(
            local_config(origin.local_addr().unwrap()),
            Duration::from_secs(2),
        )
        .unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = origin.accept().await.unwrap();
            let _ = read_body(&mut stream).await;
            let location = format!(
                "http://{}/fast?api-key=fixture-only&swqos_only=true",
                destination.local_addr().unwrap()
            );
            stream
                .write_all(
                    format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
                )
                .await
                .unwrap();
            assert!(
                tokio::time::timeout(Duration::from_millis(50), destination.accept())
                    .await
                    .is_err(),
                "credentials/transaction must not be forwarded to a redirect target"
            );
            assert!(
                tokio::time::timeout(Duration::from_millis(30), origin.accept())
                    .await
                    .is_err(),
                "a redirect must not cause a submission retry"
            );
        });
        let error = transport.broadcast(&prepared(1)).await.unwrap_err();
        assert_eq!(error.to_string(), "Sender returned HTTP 307");
        assert!(!format!("{error:#}").contains("fixture-only"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn ten_tps_overlaps_slow_ack_and_rpc_control_stays_on_rpc() {
        let sender_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let sender_config = local_config(sender_listener.local_addr().unwrap());
        let rpc_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rpc_url = format!("http://{}", rpc_listener.local_addr().unwrap());
        let rpc_server = tokio::spawn(async move {
            for method in ["getSlot", "sendTransaction"] {
                let (mut stream, _) = rpc_listener.accept().await.unwrap();
                let body = read_body(&mut stream).await;
                assert_eq!(body["method"], method);
                let result = if method == "getSlot" {
                    json!(10)
                } else {
                    json!(prepared(99).signature.to_string())
                };
                respond(&mut stream, 200, &json!({"result":result})).await;
            }
        });
        let sender_server = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            let mut signatures = std::collections::HashSet::new();
            for _ in 0..10 {
                let (mut stream, _) = sender_listener.accept().await.unwrap();
                let body = read_body(&mut stream).await;
                assert_eq!(body["method"], "sendTransaction");
                assert!(signatures.insert(body["id"].as_str().unwrap().to_owned()));
                tasks.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                    respond(&mut stream, 200, &json!({"result":body["id"]})).await;
                });
            }
            while let Some(result) = tasks.join_next().await {
                result.unwrap();
            }
        });
        let rpc = crate::broadcaster::RpcTransport::new(rpc_url, Duration::from_secs(3))
            .unwrap()
            .with_sender(Some(sender_config), Duration::from_secs(3))
            .unwrap();
        assert_eq!(rpc.current_slot().await.unwrap(), 10);
        rpc.broadcast(&prepared(99)).await.unwrap();
        let semaphore = Arc::new(Semaphore::new(10));
        let mut requests = JoinSet::new();
        let mut gate = CadenceGate::new(Duration::from_millis(100)).unwrap();
        let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut peak = 0;
        for index in 0..10_u8 {
            tokio::time::sleep_until(gate.next_start()).await;
            let permit = semaphore.clone().try_acquire_owned().unwrap();
            peak = peak.max(10 - semaphore.available_permits());
            let transport = rpc.clone();
            let starts = starts.clone();
            let completion = CadenceGate::start(Some(&mut gate), async move {
                let _permit = permit;
                starts.lock().unwrap().push(Instant::now());
                transport
                    .broadcast_arbitrage(&prepared(index))
                    .await
                    .unwrap();
            })
            .await
            .unwrap();
            requests.spawn(completion);
        }
        assert!(peak >= 4, "must not wait for previous ACK");
        while let Some(result) = requests.join_next().await {
            result.unwrap();
        }
        rpc_server.await.unwrap();
        sender_server.await.unwrap();
        assert!(starts
            .lock()
            .unwrap()
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= Duration::from_millis(100)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn fifty_tps_loopback_http_uses_paced_starts_with_concurrent_ack() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let transport = SenderTransport::new(
            local_config(listener.local_addr().unwrap()),
            Duration::from_secs(3),
        )
        .unwrap();
        let (release_first_ack, hold_first_ack) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let mut replies = JoinSet::new();
            let mut signatures = std::collections::HashSet::new();
            let mut hold_first_ack = Some(hold_first_ack);
            for index in 0..60 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let body = read_body(&mut stream).await;
                assert_eq!(body["method"], "sendTransaction");
                assert!(signatures.insert(body["id"].as_str().unwrap().to_owned()));
                let hold_ack = if index == 0 {
                    hold_first_ack.take()
                } else {
                    None
                };
                replies.spawn(async move {
                    if let Some(hold_ack) = hold_ack {
                        hold_ack.await.unwrap();
                    }
                    tokio::time::sleep(Duration::from_millis(450)).await;
                    respond(&mut stream, 200, &json!({"result": body["id"]})).await;
                });
            }
            while let Some(result) = replies.join_next().await {
                result.unwrap();
            }
        });
        let mut gate = CadenceGate::new(Duration::from_millis(20)).unwrap();
        let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut requests = JoinSet::new();
        let first_acknowledged = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut release_first_ack = Some(release_first_ack);
        for index in 0..60_u8 {
            tokio::time::sleep_until(gate.next_start()).await;
            let transport = transport.clone();
            let starts = starts.clone();
            let acknowledged = first_acknowledged.clone();
            let completion = CadenceGate::start(Some(&mut gate), async move {
                starts.lock().unwrap().push(Instant::now());
                let result = transport.broadcast(&prepared(index)).await.unwrap();
                if index == 0 {
                    acknowledged.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                result
            })
            .await
            .unwrap();
            requests.spawn(completion);
            if index == 10 {
                assert!(
                    !first_acknowledged.load(std::sync::atomic::Ordering::SeqCst),
                    "do not await the first ACK"
                );
                release_first_ack.take().unwrap().send(()).unwrap();
            }
        }
        let mut acknowledged = 0;
        while let Some(result) = requests.join_next().await {
            result.unwrap();
            acknowledged += 1;
        }
        server.await.unwrap();
        let starts = starts.lock().unwrap();
        assert_eq!(acknowledged, 60);
        assert_eq!(starts.len(), 60);
        assert!(starts
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= Duration::from_millis(20)));
        assert!(starts
            .windows(51)
            .all(|window| window[50] - window[0] >= Duration::from_secs(1)));
    }

    #[test]
    fn configuration_fails_closed_and_debug_is_redacted() {
        let good = "https://sender.helius-rpc.com/fast?api-key=fixture-only&swqos_only=true";
        let config = SenderConfig::parse("helius-swqos", Some(good), 5_000, 300)
            .unwrap()
            .unwrap();
        assert!(!format!("{config:?}").contains("fixture-only"));
        assert!(SenderConfig::parse("rpc", Some("ignored"), 0, 0)
            .unwrap()
            .is_none());
        for bad in ["http://sender.helius-rpc.com/fast?api-key=fixture-only&swqos_only=true",
            "https://sender.helius-rpc.com/fast?swqos_only=true",
            "https://sender.helius-rpc.com/fast?api-key=fixture-only",
            "https://sender.helius-rpc.com/fast?api-key=fixture-only&swqos_only=false",
            "https://other.example/fast?api-key=fixture-only&swqos_only=true",
            "https://sender.helius-rpc.com/fast?api-key=fixture-only&swqos_only=true&swqos_only=false"] {
            let error = SenderConfig::parse("helius-swqos", Some(bad), 5_000, 300).unwrap_err();
            assert!(!format!("{error:#}").contains("fixture-only"));
        }
        assert!(SenderConfig::parse("helius-swqos", Some(good), 4_999, 300).is_err());
        assert!(SenderConfig::parse("helius-swqos", Some(good), 5_000, 0).is_err());
        assert!(SenderConfig::parse("helius-max", Some(good), 1_000_000, 300).is_err());
    }

    #[test]
    fn ams_http_is_explicit_and_existing_https_remains_valid() {
        let http = "http://ams-sender.helius-rpc.com/fast?api-key=fixture-only&swqos_only=true";
        assert!(SenderConfig::parse("helius-swqos", Some(http), 5_000, 300).is_err());
        for url in [
            http,
            "http://ams-sender.helius-rpc.com:80/fast?api-key=fixture-only&swqos_only=true",
        ] {
            let config =
                SenderConfig::parse_with_ams_http("helius-swqos", Some(url), 5_000, 300, true)
                    .unwrap()
                    .unwrap();
            assert_eq!(config.endpoint.scheme(), "http");
            assert_eq!(config.tip_lamports, 5_000);
            assert!(!format!("{config:?}").contains("fixture-only"));
        }
        for allow in [false, true] {
            for host in [
                "sender.helius-rpc.com",
                "ams-sender.helius-rpc.com",
                "fra-sender.helius-rpc.com",
            ] {
                let https = format!("https://{host}/fast?api-key=fixture-only&swqos_only=true");
                assert!(SenderConfig::parse_with_ams_http(
                    "helius-swqos",
                    Some(&https),
                    5_000,
                    300,
                    allow
                )
                .unwrap()
                .is_some());
            }
        }
        assert!(
            SenderConfig::parse_with_ams_http("rpc", Some("ignored"), 0, 0, true)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn ams_http_permission_cannot_escape_origin_path_or_port() {
        for origin in [
            "http://sender.helius-rpc.com",
            "http://fra-sender.helius-rpc.com",
            "http://127.0.0.1",
            "http://ams-sender.helius-rpc.com.evil.example",
            "http://ams-sender.helius-rpc.com.",
            "http://ams-sender.helius-rpc.com:443",
            "http://ams-sender.helius-rpc.com:8080",
            "https://ams-sender.helius-rpc.com:80",
            "http://user@ams-sender.helius-rpc.com",
            "http://user:fixture-only@ams-sender.helius-rpc.com",
            "ftp://ams-sender.helius-rpc.com",
        ] {
            let url = format!("{origin}/fast?api-key=fixture-only&swqos_only=true");
            let error =
                SenderConfig::parse_with_ams_http("helius-swqos", Some(&url), 5_000, 300, true)
                    .unwrap_err();
            assert!(!format!("{error:#}").contains("fixture-only"));
        }
        for tail in [
            "/ping?api-key=fixture-only&swqos_only=true",
            "/fast/extra?api-key=fixture-only&swqos_only=true",
            "/fast?api-key=fixture-only&swqos_only=true#fragment",
        ] {
            let url = format!("http://ams-sender.helius-rpc.com{tail}");
            assert!(SenderConfig::parse_with_ams_http(
                "helius-swqos",
                Some(&url),
                5_000,
                300,
                true
            )
            .is_err());
        }
    }

    #[test]
    fn ams_http_keeps_authentication_swqos_and_fee_requirements() {
        let base = "http://ams-sender.helius-rpc.com/fast";
        for query in [
            "",
            "?swqos_only=true",
            "?api-key=&swqos_only=true",
            "?api-key=%20&swqos_only=true",
            "?api-key=fixture-only",
            "?api-key=fixture-only&swqos_only=false",
            "?api-key=fixture-only&api-key=another-fixture&swqos_only=true",
            "?api-key=fixture-only&swqos_only=true&swqos_only=true",
        ] {
            let url = format!("{base}{query}");
            let error =
                SenderConfig::parse_with_ams_http("helius-swqos", Some(&url), 5_000, 300, true)
                    .unwrap_err();
            assert!(!format!("{error:#}").contains("fixture-only"));
        }
        let good = format!("{base}?api-key=fixture-only&swqos_only=true");
        for (tip, price) in [(4_999, 300), (5_000, 0), (u64::MAX, 300)] {
            assert!(SenderConfig::parse_with_ams_http(
                "helius-swqos",
                Some(&good),
                tip,
                price,
                true
            )
            .is_err());
        }
        assert!(
            SenderConfig::parse_with_ams_http("helius-max", Some(&good), 1_000_000, 300, true)
                .is_err()
        );
    }

    #[test]
    fn tip_destinations_are_pinned_and_invalid_transfers_are_rejected() {
        for account in TIP_ACCOUNTS {
            assert!(account.parse::<Pubkey>().is_ok());
        }
        assert!(SenderTip {
            recipient: Pubkey::new_unique(),
            lamports: 5_000
        }
        .instruction(Pubkey::new_unique())
        .is_err());
    }
}

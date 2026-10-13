//! Optional Sender submission envelope. RPC reads and control transactions stay separate.

use std::{fmt, sync::Arc, time::Duration};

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
        if url.scheme() != "https"
            || !hosts.contains(&url.host_str().unwrap_or_default())
            || url.path() != "/fast"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.port().is_some_and(|port| port != 443)
            || routing.len() != 1
            || routing[0].1 != "true"
            || keys.len() != 1
            || keys[0].1.trim().is_empty()
        {
            bail!("HELIUS_SENDER_URL requires official HTTPS /fast, one api-key and swqos_only=true [endpoint redacted]");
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

/// One submission per global interval bucket, even when a burst is preempted.
/// This is non-blocking and never queues missed work.
pub struct CadenceGate {
    epoch: Instant,
    interval_ms: u128,
    last_bucket: Option<u128>,
}

impl CadenceGate {
    /// # Errors
    /// Rejects a sub-millisecond/zero interval.
    pub fn new(interval: Duration) -> Result<Self> {
        if interval.as_millis() == 0 {
            bail!("Sender cadence interval must be positive");
        }
        Ok(Self {
            epoch: Instant::now(),
            interval_ms: interval.as_millis(),
            last_bucket: None,
        })
    }

    #[must_use]
    pub fn allows(&self, now: Instant) -> bool {
        let bucket = now.saturating_duration_since(self.epoch).as_millis() / self.interval_ms;
        self.last_bucket.is_none_or(|last| bucket > last)
    }

    pub fn submitted(&mut self, now: Instant) {
        self.last_bucket =
            Some(now.saturating_duration_since(self.epoch).as_millis() / self.interval_ms);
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
    async fn preemption_cannot_restart_the_global_submission_bucket() {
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
        let start = Instant::now();
        let mut peak = 0;
        for index in 0..10_u8 {
            tokio::time::sleep_until(start + Duration::from_millis(u64::from(index) * 100)).await;
            let permit = semaphore.clone().try_acquire_owned().unwrap();
            peak = peak.max(10 - semaphore.available_permits());
            let transport = rpc.clone();
            requests.spawn(async move {
                let _permit = permit;
                transport
                    .broadcast_arbitrage(&prepared(index))
                    .await
                    .unwrap();
            });
        }
        assert!(peak >= 4, "must not wait for previous ACK");
        while let Some(result) = requests.join_next().await {
            result.unwrap();
        }
        rpc_server.await.unwrap();
        sender_server.await.unwrap();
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

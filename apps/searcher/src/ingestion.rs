//! Receives public-chain updates and normalizes their provenance.

use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::{
    sync::{mpsc, watch},
    time::sleep,
};

use crate::swap_observation::{decode_successful_swap_logs, SwapObservation};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChainEvent {
    Account(AccountSnapshot),
    TokenProgram {
        mint: Address,
        program: Address,
    },
    Activity {
        slot: u64,
        signature: String,
        program: Address,
    },
    ReplayComplete {
        target_slot: u64,
    },
    /// Connection/replay boundaries share the FIFO account lane so a watch
    /// notification cannot overtake account application.
    ConnectionStarted {
        connection_id: u64,
        mode: StartupMode,
    },
    AppliedSlotFence {
        connection_id: u64,
        completed_slot: u64,
    },
    GapDetected(ContinuityFailure),
    TokenProgramLookupFailed,
    TokenProgramOwnerMissing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContinuityFailure {
    DeadSlot,
    StreamDisconnected,
    QueueOverflow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionPlan {
    pub generation: u64,
    /// When true, the real-time source forwards every pinned support-account
    /// write during reconciliation. When false, Yellowstone keeps the same
    /// broad provider subscription but forwards only `support_accounts`
    /// locally; WSS ignores this provider-specific optimization.
    pub broad_support_accounts: bool,
    pub support_accounts: Vec<Address>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResumeRequest {
    pub checkpoint_slot: u64,
    pub overlap_slots: u64,
    pub max_replay_slots: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StartupMode {
    #[default]
    Pending,
    Snapshot,
    Replay {
        checkpoint_slot: u64,
        from_slot: u64,
        target_slot: u64,
    },
}

impl SubscriptionPlan {
    #[must_use]
    pub fn bootstrap(generation: u64) -> Self {
        Self {
            generation,
            broad_support_accounts: true,
            support_accounts: Vec::new(),
        }
    }

    #[must_use]
    pub fn targeted(generation: u64, mut support_accounts: Vec<Address>) -> Self {
        support_accounts.sort_unstable();
        support_accounts.dedup();
        Self {
            generation,
            broad_support_accounts: false,
            support_accounts,
        }
    }
}

#[async_trait]
pub trait RealtimeSource: Send + Sync {
    /// Runs the selected real-time source until the downstream pipeline closes.
    ///
    /// # Errors
    ///
    /// Returns an error only when the source supervisor cannot continue.
    #[allow(clippy::too_many_arguments)] // Explicit bounded lanes keep source ownership auditable.
    async fn run(
        &self,
        events: mpsc::Sender<ChainEvent>,
        swaps: mpsc::Sender<SwapObservation>,
        slots: watch::Sender<u64>,
        ready: watch::Sender<bool>,
        subscriptions: watch::Receiver<SubscriptionPlan>,
        startup_mode: watch::Sender<StartupMode>,
        resume: Option<ResumeRequest>,
    ) -> Result<()>;

    fn transport_name(&self) -> &'static str;
}

pub struct WssRealtimeSource {
    endpoint: String,
}

impl WssRealtimeSource {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self { endpoint }
    }
}

#[async_trait]
impl RealtimeSource for WssRealtimeSource {
    async fn run(
        &self,
        events: mpsc::Sender<ChainEvent>,
        swaps: mpsc::Sender<SwapObservation>,
        slots: watch::Sender<u64>,
        ready: watch::Sender<bool>,
        _subscriptions: watch::Receiver<SubscriptionPlan>,
        startup_mode: watch::Sender<StartupMode>,
        _resume: Option<ResumeRequest>,
    ) -> Result<()> {
        let event_source = HeliusWssSource::new(self.endpoint.clone());
        let slot_source = HeliusSlotSource::new(self.endpoint.clone());
        startup_mode.send_replace(StartupMode::Snapshot);
        tokio::select! {
            result = event_source.run(events, swaps, ready) => result,
            () = slot_source.run(slots) => Err(anyhow!("WSS slot source stopped unexpectedly")),
        }
    }

    fn transport_name(&self) -> &'static str {
        "wss"
    }
}

pub struct HeliusWssSource {
    endpoint: String,
    sequence: AtomicU64,
}

/// Maintains a dedicated, coalescing slot control stream so high-volume market
/// notifications cannot delay freshness updates behind the event queue.
pub struct HeliusSlotSource {
    endpoint: String,
}

impl HeliusSlotSource {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self { endpoint }
    }

    pub async fn run(&self, sender: watch::Sender<u64>) {
        let mut reconnect_delay = Duration::from_millis(250);
        loop {
            if let Err(error) = self.run_connection(&sender).await {
                tracing::warn!(
                    error = %sanitize_error(&error),
                    "slot control stream disconnected"
                );
            }
            sleep(reconnect_delay).await;
            reconnect_delay = (reconnect_delay * 2).min(Duration::from_secs(8));
        }
    }

    async fn run_connection(&self, sender: &watch::Sender<u64>) -> Result<()> {
        let (stream, _) = connect_async(&self.endpoint)
            .await
            .context("failed to connect to configured slot WSS endpoint")?;
        let (mut sink, mut source) = stream.split();
        sink.send(Message::Text(
            slot_subscription_request().to_string().into(),
        ))
        .await?;
        while let Some(message) = source.next().await {
            match message? {
                Message::Text(text) => {
                    let message: Value = serde_json::from_str(&text)?;
                    if message.get("method").and_then(Value::as_str) == Some("slotNotification") {
                        let slot = message["params"]["result"]["slot"]
                            .as_u64()
                            .ok_or_else(|| anyhow!("slot notification is missing slot"))?;
                        sender.send_replace(slot);
                    }
                }
                Message::Ping(payload) => sink.send(Message::Pong(payload)).await?,
                Message::Close(_) => return Err(anyhow!("slot WSS peer closed the stream")),
                _ => {}
            }
        }
        Err(anyhow!("slot WSS stream ended"))
    }
}

impl HeliusWssSource {
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self {
            endpoint,
            sequence: AtomicU64::new(0),
        }
    }

    /// Runs the reconnecting WSS ingestion loop until the receiver closes.
    ///
    /// # Errors
    ///
    /// Returns an error only when the local normalized-event pipeline cannot
    /// continue; endpoint-bearing transport errors are redacted internally.
    pub async fn run(
        &self,
        sender: mpsc::Sender<ChainEvent>,
        swaps: mpsc::Sender<SwapObservation>,
        ready: watch::Sender<bool>,
    ) -> Result<()> {
        let mut reconnect_delay = Duration::from_millis(250);
        loop {
            ready.send_replace(false);
            match self.run_connection(&sender, &swaps, &ready).await {
                Ok(()) => return Ok(()),
                Err(error) => {
                    ready.send_replace(false);
                    tracing::warn!(error = %sanitize_error(&error), "WSS stream disconnected");
                    if sender
                        .send(ChainEvent::GapDetected(
                            ContinuityFailure::StreamDisconnected,
                        ))
                        .await
                        .is_err()
                    {
                        return Ok(());
                    }
                    sleep(reconnect_delay).await;
                    reconnect_delay = (reconnect_delay * 2).min(Duration::from_secs(8));
                }
            }
        }
    }

    async fn run_connection(
        &self,
        sender: &mpsc::Sender<ChainEvent>,
        swaps: &mpsc::Sender<SwapObservation>,
        ready: &watch::Sender<bool>,
    ) -> Result<()> {
        let (stream, _) = connect_async(&self.endpoint)
            .await
            .context("failed to connect to configured WSS endpoint")?;
        let (mut sink, mut source) = stream.split();
        for request in subscription_requests() {
            sink.send(Message::Text(request.to_string().into())).await?;
        }
        let mut acknowledgements = BTreeSet::new();
        while let Some(message) = source.next().await {
            match message? {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(&text)?;
                    if let Some(id) = subscription_acknowledgement(&value) {
                        acknowledgements.insert(id);
                        if acknowledgements.len() == subscription_requests().len() {
                            ready.send_replace(true);
                        }
                    }
                    if let Some(event) = self.parse_message(&text)? {
                        sender
                            .send(event)
                            .await
                            .map_err(|_| anyhow!("ingestion receiver closed"))?;
                    }
                    for observation in Self::parse_swap_message(&value)? {
                        swaps.try_send(observation).map_err(|error| match error {
                            mpsc::error::TrySendError::Full(_) => {
                                anyhow!("normalized swap queue overflow")
                            }
                            mpsc::error::TrySendError::Closed(_) => {
                                anyhow!("normalized swap receiver closed")
                            }
                        })?;
                    }
                }
                Message::Ping(payload) => sink.send(Message::Pong(payload)).await?,
                Message::Close(_) => return Err(anyhow!("WSS peer closed the stream")),
                _ => {}
            }
        }
        Err(anyhow!("WSS stream ended"))
    }

    fn parse_message(&self, text: &str) -> Result<Option<ChainEvent>> {
        let message: Value = serde_json::from_str(text)?;
        if let Some(error) = message.get("error") {
            let code = error
                .get("code")
                .and_then(Value::as_i64)
                .unwrap_or_default();
            return Err(anyhow!("WSS subscription RPC error {code}"));
        }
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return Ok(None);
        };
        let result = &message["params"]["result"];
        match method {
            "programNotification" | "accountNotification" => {
                let slot = result["context"]["slot"]
                    .as_u64()
                    .ok_or_else(|| anyhow!("account notification is missing slot"))?;
                let value = &result["value"];
                let pubkey = value
                    .get("pubkey")
                    .and_then(Value::as_str)
                    .or_else(|| message["params"].get("pubkey").and_then(Value::as_str))
                    .ok_or_else(|| anyhow!("account notification is missing pubkey"))?;
                let account = value.get("account").unwrap_or(value);
                let owner = account["owner"]
                    .as_str()
                    .ok_or_else(|| anyhow!("account notification is missing owner"))?;
                let encoded = account["data"]
                    .as_array()
                    .and_then(|parts| parts.first())
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("account notification is missing base64 data"))?;
                let data = STANDARD.decode(encoded)?;
                Ok(Some(ChainEvent::Account(AccountSnapshot {
                    address: pubkey.parse()?,
                    owner: owner.parse()?,
                    slot,
                    local_sequence: self.sequence.fetch_add(1, Ordering::Relaxed) + 1,
                    data,
                })))
            }
            "logsNotification" => {
                let slot = result["context"]["slot"]
                    .as_u64()
                    .ok_or_else(|| anyhow!("logs notification is missing slot"))?;
                let signature = result["value"]["signature"]
                    .as_str()
                    .ok_or_else(|| anyhow!("logs notification is missing signature"))?;
                let logs = result["value"]["logs"]
                    .as_array()
                    .ok_or_else(|| anyhow!("logs notification is missing logs"))?;
                let program = if logs.iter().any(|line| {
                    line.as_str()
                        .is_some_and(|line| line.contains(&pump::program_id().to_string()))
                }) {
                    pump::program_id()
                } else {
                    meteora::program_id()
                };
                Ok(Some(ChainEvent::Activity {
                    slot,
                    signature: signature.to_owned(),
                    program,
                }))
            }
            _ => Ok(None),
        }
    }

    fn parse_swap_message(message: &Value) -> Result<Vec<SwapObservation>> {
        if message.get("method").and_then(Value::as_str) != Some("logsNotification") {
            return Ok(Vec::new());
        }
        let result = &message["params"]["result"];
        if !result["value"]["err"].is_null() {
            return Ok(Vec::new());
        }
        let slot = result["context"]["slot"]
            .as_u64()
            .ok_or_else(|| anyhow!("logs notification is missing slot"))?;
        let signature = result["value"]["signature"]
            .as_str()
            .ok_or_else(|| anyhow!("logs notification is missing signature"))?;
        let logs = result["value"]["logs"]
            .as_array()
            .ok_or_else(|| anyhow!("logs notification is missing logs"))?
            .iter()
            .map(|line| {
                line.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| anyhow!("logs notification contains a non-string log"))
            })
            .collect::<Result<Vec<_>>>()?;
        decode_successful_swap_logs(slot, 0, Instant::now(), signature, &logs)
    }
}

fn subscription_acknowledgement(message: &Value) -> Option<u64> {
    if message.get("error").is_some() || !message.get("result").is_some_and(Value::is_u64) {
        return None;
    }
    message
        .get("id")
        .and_then(Value::as_u64)
        .filter(|id| (1..=7).contains(id))
}

fn subscription_requests() -> Vec<Value> {
    let pump_discriminator = bs58::encode(pump::POOL_DISCRIMINATOR).into_string();
    let pump_global_discriminator = bs58::encode(pump::GLOBAL_CONFIG_DISCRIMINATOR).into_string();
    let meteora_pair_discriminator = bs58::encode(meteora::LB_PAIR_DISCRIMINATOR).into_string();
    let meteora_bin_discriminator = bs58::encode(meteora::BIN_ARRAY_DISCRIMINATOR).into_string();
    let meteora_bitmap_discriminator =
        bs58::encode(meteora::BITMAP_EXTENSION_DISCRIMINATOR).into_string();
    vec![
        program_subscription(
            1,
            pump::program_id(),
            &pump_discriminator,
            pump::POOL_PREFIX_LEN,
        ),
        program_subscription(
            2,
            pump::program_id(),
            &pump_global_discriminator,
            pump::GLOBAL_CONFIG_PREFIX_LEN,
        ),
        program_subscription(
            3,
            meteora::program_id(),
            &meteora_pair_discriminator,
            meteora::LB_PAIR_PREFIX_LEN,
        ),
        program_subscription(
            4,
            meteora::program_id(),
            &meteora_bin_discriminator,
            meteora::BIN_ARRAY_PREFIX_LEN,
        ),
        program_subscription(
            5,
            meteora::program_id(),
            &meteora_bitmap_discriminator,
            meteora::BITMAP_EXTENSION_PREFIX_LEN,
        ),
        logs_subscription(6, pump::program_id()),
        logs_subscription(7, meteora::program_id()),
    ]
}

fn slot_subscription_request() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"slotSubscribe"})
}

fn program_subscription(
    id: u64,
    program: Address,
    discriminator: &str,
    prefix_len: usize,
) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "programSubscribe",
        "params": [program.to_string(), {
            "commitment": "processed",
            "encoding": "base64",
            "dataSlice": {"offset": 0, "length": prefix_len},
            "filters": [{"memcmp": {"offset": 0, "bytes": discriminator}}]
        }]
    })
}

fn logs_subscription(id: u64, program: Address) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "logsSubscribe",
        "params": [{"mentions": [program.to_string()]}, {"commitment": "processed"}]
    })
}

fn sanitize_error(error: &anyhow::Error) -> String {
    let message = error.to_string();
    if message.contains("http://") || message.contains("https://") || message.contains("wss://") {
        "stream transport error [endpoint redacted]".to_owned()
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yellowstone_grpc_proto::prelude::{SubscribeUpdateAccount, SubscribeUpdateAccountInfo};

    #[test]
    fn subscription_filters_are_pinned() {
        let requests = subscription_requests();
        assert_eq!(requests.len(), 7);
        assert_eq!(requests[0]["params"][0], pump::program_id().to_string());
        assert_eq!(requests[1]["params"][0], pump::program_id().to_string());
        assert_eq!(requests[2]["params"][0], meteora::program_id().to_string());
        assert_eq!(
            requests[0]["params"][1]["dataSlice"]["length"],
            pump::POOL_PREFIX_LEN
        );
        assert_eq!(
            requests[2]["params"][1]["dataSlice"]["length"],
            meteora::LB_PAIR_PREFIX_LEN
        );
        assert_eq!(
            requests[3]["params"][1]["dataSlice"]["length"],
            meteora::BIN_ARRAY_PREFIX_LEN
        );
        assert_eq!(slot_subscription_request()["method"], "slotSubscribe");
    }

    #[test]
    fn targeted_support_plan_is_canonical() {
        let first = Address::new([1; 32]);
        let second = Address::new([2; 32]);
        let plan = SubscriptionPlan::targeted(7, vec![second, first, second]);
        assert_eq!(plan.generation, 7);
        assert!(!plan.broad_support_accounts);
        assert_eq!(plan.support_accounts, vec![first, second]);
    }

    #[test]
    fn transport_error_redacts_endpoints() {
        let error = anyhow!("failed wss://example.invalid/?api-key=secret");
        let sanitized = sanitize_error(&error);
        assert!(!sanitized.contains("secret"));
        assert!(!sanitized.contains("example.invalid"));
    }

    #[test]
    fn subscription_rpc_errors_are_not_silently_ignored() {
        let source = HeliusWssSource::new("wss://example.invalid".to_owned());
        let error = source
            .parse_message(r#"{"jsonrpc":"2.0","error":{"code":-32005},"id":1}"#)
            .unwrap_err();
        assert_eq!(error.to_string(), "WSS subscription RPC error -32005");
        assert!(!error.to_string().contains("example.invalid"));
    }

    #[test]
    fn accepts_only_expected_subscription_acknowledgements() {
        assert_eq!(
            subscription_acknowledgement(&json!({"jsonrpc":"2.0","result":99,"id":7})),
            Some(7)
        );
        assert_eq!(
            subscription_acknowledgement(&json!({"jsonrpc":"2.0","result":99,"id":8})),
            None
        );
        assert_eq!(
            subscription_acknowledgement(&json!({"jsonrpc":"2.0","error":{"code":-32005},"id":1})),
            None
        );
    }

    #[test]
    fn wss_and_yellowstone_account_fixtures_normalize_identically() {
        let address = Address::new([1; 32]);
        let owner = pump::program_id();
        let data = pump::POOL_DISCRIMINATOR.to_vec();
        let encoded = STANDARD.encode(&data);
        let source = HeliusWssSource::new("wss://example.invalid".to_owned());
        let message = json!({
            "method": "programNotification",
            "params": {"result": {
                "context": {"slot": 42},
                "value": {
                    "pubkey": address.to_string(),
                    "account": {
                        "owner": owner.to_string(),
                        "data": [encoded, "base64"]
                    }
                }
            }}
        });
        let Some(ChainEvent::Account(wss)) = source.parse_message(&message.to_string()).unwrap()
        else {
            panic!("fixture must normalize to an account");
        };
        let yellowstone = crate::yellowstone::normalize_account(SubscribeUpdateAccount {
            account: Some(SubscribeUpdateAccountInfo {
                pubkey: address.to_bytes().to_vec(),
                lamports: 0,
                owner: owner.to_bytes().to_vec(),
                executable: false,
                rent_epoch: 0,
                data,
                write_version: 1,
                txn_signature: None,
            }),
            slot: 42,
            is_startup: false,
        })
        .unwrap();
        assert_eq!(wss, yellowstone);
    }
}

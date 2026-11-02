//! Independently recoverable full-account subscription. Membership never reconnects.
use crate::yellowstone::normalize_account;
use anyhow::{bail, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;
use futures_util::{SinkExt, StreamExt};
use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};
use tokio::sync::{mpsc, watch};
use yellowstone_grpc_client::{ClientTlsConfig, GeyserGrpcClient};
use yellowstone_grpc_proto::prelude::{
    subscribe_update::UpdateOneof, CommitmentLevel, SlotStatus, SubscribeRequest,
    SubscribeRequestFilterAccounts, SubscribeRequestFilterSlots, SubscribeRequestPing,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Plan {
    pub generation: u64,
    pub accounts: BTreeSet<Address>,
}
impl Plan {
    #[must_use]
    pub fn label(&self) -> String {
        format!("prewarm-{}", self.generation)
    }
    #[must_use]
    pub fn request(&self) -> SubscribeRequest {
        let label = self.label();
        let accounts = if self.accounts.is_empty() {
            HashMap::new()
        } else {
            HashMap::from([(
                label.clone(),
                SubscribeRequestFilterAccounts {
                    account: self.accounts.iter().map(ToString::to_string).collect(),
                    ..Default::default()
                },
            )])
        };
        SubscribeRequest {
            accounts,
            slots: HashMap::from([(
                label,
                SubscribeRequestFilterSlots {
                    filter_by_commitment: Some(false),
                    interslot_updates: Some(true),
                },
            )]),
            commitment: Some(CommitmentLevel::Processed as i32),
            ..Default::default()
        }
    }
}
#[derive(Debug)]
pub enum Event {
    Connected {
        epoch: u64,
    },
    Account {
        account: AccountSnapshot,
        deleted: bool,
    },
    // Normalized execution-complete fence: SlotProcessed, never SlotCompleted
    // (the latter only reports that all shreds have been received).
    Completed {
        generation: u64,
        slot: u64,
    },
    Gap,
}
#[derive(Clone)]
pub struct ConnectionConfig {
    pub endpoint: String,
    pub token: Option<String>,
    pub timeout: Duration,
    pub update_interval: Duration,
}

/// Long-lived transport owner. All diagnostics intentionally omit provider text.
/// # Panics
/// Exhausting the connection epoch fails closed.
pub async fn run(
    config: ConnectionConfig,
    mut plans: watch::Receiver<Plan>,
    events: mpsc::Sender<Event>,
    healthy: watch::Sender<Option<u64>>,
) {
    let mut failures = 0_u32;
    let mut epoch = 0_u64;
    loop {
        healthy.send_replace(None);
        let started = tokio::time::Instant::now();
        epoch = epoch
            .checked_add(1)
            .expect("prewarm transport epoch exhausted");
        let result = connection(&config, &mut plans, &events, &healthy, epoch).await;
        healthy.send_replace(None);
        if events.send(Event::Gap).await.is_err() {
            break;
        }
        let reason = result.err().map_or("stream-ended", |e| {
            let s = format!("{e:#}").to_ascii_lowercase();
            if e.chain()
                .filter_map(|e| e.downcast_ref::<tonic::Status>())
                .any(|status| status.code() == tonic::Code::ResourceExhausted)
                || s.contains("429")
                || s.contains("resource exhausted")
                || s.contains("resourceexhausted")
            {
                "rate-limited"
            } else if s.contains("compression") || s.contains("flag") || s.contains("content-type")
            {
                "protocol-response"
            } else if s.contains("queue overflow") {
                "queue-overflow"
            } else if s.contains("dead slot") {
                "dead-slot"
            } else {
                "transport-or-continuity"
            }
        });
        if started.elapsed() >= Duration::from_secs(60) {
            failures = 0;
        }
        failures = failures.saturating_add(1);
        // Deterministic bounded jitter needs no dependency and never logs endpoint data.
        let seconds = 2_u64.saturating_pow(failures.min(6)).min(60);
        let delay = Duration::from_millis(seconds * 1000 + u64::from(failures % 7) * 137);
        tracing::warn!(
            reason,
            retry_ms = delay.as_millis(),
            "prewarm stream disconnected"
        );
        if plans.has_changed().is_err() || events.is_closed() {
            break;
        }
        tokio::time::sleep(delay).await;
    }
}

async fn connection(
    config: &ConnectionConfig,
    plans: &mut watch::Receiver<Plan>,
    events: &mpsc::Sender<Event>,
    healthy: &watch::Sender<Option<u64>>,
    epoch: u64,
) -> Result<()> {
    let mut client = GeyserGrpcClient::build_from_shared(config.endpoint.clone())?
        .x_token(config.token.clone())?
        .connect_timeout(config.timeout)
        .tcp_nodelay(true)
        .http2_keep_alive_interval(Duration::from_secs(10))
        .keep_alive_while_idle(true)
        .max_decoding_message_size(2 * 1024 * 1024)
        .tls_config(ClientTlsConfig::new().with_native_roots())?
        .connect()
        .await?;
    let mut sent = plans.borrow_and_update().clone();
    let mut previous_generation = None;
    let (mut sink, mut stream) = tokio::time::timeout(
        config.timeout,
        client.subscribe_with_request(Some(sent.request())),
    )
    .await
    .context("prewarm subscribe timeout")??;
    events
        .try_send(Event::Connected { epoch })
        .context("prewarm event queue unavailable")?;
    healthy.send_replace(Some(epoch));
    tracing::info!(
        generation = sent.generation,
        accounts = sent.accounts.len(),
        "prewarm stream opened"
    );
    let mut updates = tokio::time::interval(config.update_interval);
    updates.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    updates.tick().await;
    let mut keepalive = tokio::time::interval(Duration::from_secs(10));
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_received = tokio::time::Instant::now();
    let mut ping_pending = None::<tokio::time::Instant>;
    loop {
        tokio::select! {
            _ = updates.tick() => {
                let desired = plans.borrow_and_update().clone();
                if desired != sent {
                    sink.send(desired.request()).await?;
                    tracing::info!(generation=desired.generation, accounts=desired.accounts.len(), "prewarm filters sent on existing stream");
                    previous_generation=Some(sent.generation);
                    sent = desired;
                }
            }
            _ = keepalive.tick() => {
                if last_received.elapsed() > Duration::from_secs(30) { bail!("prewarm receive timeout"); }
                if ping_pending.is_some_and(|at|at.elapsed()>Duration::from_secs(30)) {bail!("prewarm control timeout");}
                if ping_pending.is_none() {sink.send(ping()).await?;ping_pending=Some(tokio::time::Instant::now());}
            }
            message = stream.next() => {
                let update = message.context("prewarm stream ended")??;
                last_received = tokio::time::Instant::now();
                match update.update_oneof {
                    Some(UpdateOneof::Account(a)) => {
                        if !update.filters.iter().any(|f| filter_generation(f).is_some_and(|g| g == sent.generation || Some(g)==previous_generation)) { continue; }
                        let deleted = a.account.as_ref().is_some_and(|a| a.lamports == 0);
                        let account = normalize_account(a)?;
                        if !sent.accounts.contains(&account.address) { continue; }
                        if account.data.len() > 16 * 1024 { bail!("oversized prewarm account"); }
                        events.try_send(Event::Account {account, deleted}).context("prewarm account queue overflow")?;
                    }
                    Some(UpdateOneof::Slot(s)) => {
                        if s.status == SlotStatus::SlotDead as i32 { bail!("prewarm dead slot"); }
                        if s.status == SlotStatus::SlotProcessed as i32 {
                            let Some(generation) = update.filters.iter().filter_map(|f| filter_generation(f)).filter(|g| *g == sent.generation || Some(*g)==previous_generation).max() else { continue; };
                            events.try_send(Event::Completed { generation, slot: s.slot })
                                .context("prewarm slot queue overflow")?;
                        }
                    }
                    Some(UpdateOneof::Pong(_)) => ping_pending=None,
                    Some(UpdateOneof::Ping(_)) => {
                        if ping_pending.is_none() {sink.send(ping()).await?;ping_pending=Some(tokio::time::Instant::now());}
                    },
                    _ => {}
                }
            }
        }
    }
}
fn ping() -> SubscribeRequest {
    SubscribeRequest {
        ping: Some(SubscribeRequestPing { id: 1 }),
        ..Default::default()
    }
}

fn filter_generation(label: &str) -> Option<u64> {
    label.strip_prefix("prewarm-")?.parse().ok()
}

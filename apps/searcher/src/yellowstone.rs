//! Yellowstone gRPC implementation of the public real-time ingestion boundary.

use std::{
    collections::{HashMap, HashSet},
    error::Error as StdError,
    fmt,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    sync::{mpsc, watch},
    time::{interval, sleep, MissedTickBehavior},
};
use tonic::{Code, Status};
use yellowstone_grpc_client::{
    ClientTlsConfig, GeyserGrpcBuilderError, GeyserGrpcClient, GeyserGrpcClientError,
};
use yellowstone_grpc_proto::prelude::{
    subscribe_request_filter_accounts_filter::Filter as AccountFilter,
    subscribe_request_filter_accounts_filter_memcmp::Data as MemcmpData,
    subscribe_update::UpdateOneof, CommitmentLevel, SlotStatus, SubscribeRequest,
    SubscribeRequestAccountsDataSlice, SubscribeRequestFilterAccounts,
    SubscribeRequestFilterAccountsFilter, SubscribeRequestFilterAccountsFilterMemcmp,
    SubscribeRequestFilterSlots, SubscribeRequestFilterTransactions, SubscribeRequestPing,
    SubscribeUpdateAccount, SubscribeUpdateTransaction,
};

use crate::ingestion::{
    ChainEvent, ContinuityFailure, RealtimeSource, ResumeRequest, StartupMode, SubscriptionPlan,
};
use crate::recovery::{runtime_resume_request, AppliedReplayCursor};
use crate::swap_observation::{
    decode_successful_swap_logs_isolated, decode_swap_cpi_event, prefer_meteora_swap2_per_call,
    EventDecodeFailure, SwapDecodeBatch, SwapObservation, ANCHOR_EVENT_CPI_TAG,
};

const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);
const FILTER_DIAGNOSTICS_INTERVAL: Duration = Duration::from_secs(10);
const REPLAY_SETTLE_SLOTS: u64 = 2;

#[cfg(test)]
#[path = "yellowstone_recovery_tests.rs"]
mod recovery_tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FailureStage {
    Connect,
    ReplayCapability,
    Subscribe,
    SubscriptionControl,
    KeepaliveSend,
    StreamReceive,
    PingResponseSend,
    AccountDecode,
    TransactionDecode,
    EventQueue,
    SwapQueue,
    SlotContinuity,
}

impl FailureStage {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::ReplayCapability => "replay_capability",
            Self::Subscribe => "subscribe",
            Self::SubscriptionControl => "subscription_control",
            Self::KeepaliveSend => "keepalive_send",
            Self::StreamReceive => "stream_receive",
            Self::PingResponseSend => "ping_response_send",
            Self::AccountDecode => "account_decode",
            Self::TransactionDecode => "transaction_decode",
            Self::EventQueue => "event_queue",
            Self::SwapQueue => "swap_queue",
            Self::SlotContinuity => "slot_continuity",
        }
    }
}

#[derive(Debug)]
struct StagedFailure {
    stage: FailureStage,
    source: anyhow::Error,
}

impl fmt::Display for StagedFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Yellowstone operation failed at a classified stage")
    }
}

impl StdError for StagedFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(self.source.as_ref())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LocalFailure {
    StreamEnded,
    EventQueueOverflow,
    SwapQueueOverflow,
    EventReceiverClosed,
    SwapReceiverClosed,
    SubscriptionControlClosed,
    DeadSlot,
    ReplayTimeout,
    AccountPayloadIncomplete,
}

impl fmt::Display for LocalFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("classified local Yellowstone pipeline failure")
    }
}

impl StdError for LocalFailure {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FailureReason {
    LocalQueueOverflow,
    LocalReceiverClosed,
    LocalControlClosed,
    RemoteStreamEnded,
    RemoteRateLimited,
    RemoteUnavailable,
    RemoteCancelled,
    RemoteAuthentication,
    GrpcDeadlineExceeded,
    Http2Transport,
    KeepaliveFailure,
    PeerOrNetworkClosed,
    ConnectTimeout,
    Transport,
    ProtocolDecode,
    ChainContinuity,
    ReplayTimeout,
    Unknown,
}

impl FailureReason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::LocalQueueOverflow => "local_queue_overflow",
            Self::LocalReceiverClosed => "local_receiver_closed",
            Self::LocalControlClosed => "local_control_closed",
            Self::RemoteStreamEnded => "remote_stream_ended",
            Self::RemoteRateLimited => "remote_rate_limited",
            Self::RemoteUnavailable => "remote_unavailable",
            Self::RemoteCancelled => "remote_cancelled",
            Self::RemoteAuthentication => "remote_authentication",
            Self::GrpcDeadlineExceeded => "grpc_deadline_exceeded",
            Self::Http2Transport => "http2_transport",
            Self::KeepaliveFailure => "keepalive_failure",
            Self::PeerOrNetworkClosed => "peer_or_network_closed",
            Self::ConnectTimeout => "connect_timeout",
            Self::Transport => "transport",
            Self::ProtocolDecode => "protocol_decode",
            Self::ChainContinuity => "chain_continuity",
            Self::ReplayTimeout => "replay_timeout",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FailureDiagnostic {
    stage: FailureStage,
    reason: FailureReason,
    grpc_code: Option<Code>,
    detail: &'static str,
    event_source: &'static str,
    payload_shape: &'static str,
}

#[derive(Debug, Default)]
struct NormalizedTransaction {
    observations: Vec<SwapObservation>,
    rejected_events: Vec<FailureDiagnostic>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReplayDecision {
    Snapshot,
    Replay { from_slot: u64, target_slot: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AccountDelivery {
    ForwardStatic,
    ForwardSupport,
    DropUntrackedSupport,
    DropUnsupported,
}

impl AccountDelivery {
    const fn should_forward(self) -> bool {
        matches!(self, Self::ForwardStatic | Self::ForwardSupport)
    }
}

struct LocalAccountFilter {
    broad_support_accounts: bool,
    support_accounts: HashSet<Address>,
}

impl LocalAccountFilter {
    fn for_startup(plan: &SubscriptionPlan, replay_decision: ReplayDecision) -> Self {
        if replay_decision == ReplayDecision::Snapshot {
            Self::from_plan(&SubscriptionPlan::bootstrap(plan.generation))
        } else {
            Self::from_plan(plan)
        }
    }

    fn from_plan(plan: &SubscriptionPlan) -> Self {
        Self {
            broad_support_accounts: plan.broad_support_accounts,
            support_accounts: plan.support_accounts.iter().copied().collect(),
        }
    }

    fn replace(&mut self, plan: &SubscriptionPlan) {
        self.broad_support_accounts = plan.broad_support_accounts;
        self.support_accounts.clear();
        self.support_accounts
            .extend(plan.support_accounts.iter().copied());
    }

    fn classify(&self, account: &AccountSnapshot) -> AccountDelivery {
        let discriminator = account.data.get(..8);
        if account.owner == pump::program_id() {
            if discriminator == Some(pump::POOL_DISCRIMINATOR.as_slice())
                || discriminator == Some(pump::GLOBAL_CONFIG_DISCRIMINATOR.as_slice())
            {
                AccountDelivery::ForwardStatic
            } else {
                AccountDelivery::DropUnsupported
            }
        } else if account.owner == meteora::program_id() {
            if discriminator == Some(meteora::LB_PAIR_DISCRIMINATOR.as_slice()) {
                AccountDelivery::ForwardStatic
            } else if discriminator == Some(meteora::BIN_ARRAY_DISCRIMINATOR.as_slice())
                || discriminator == Some(meteora::BITMAP_EXTENSION_DISCRIMINATOR.as_slice())
            {
                if self.broad_support_accounts || self.support_accounts.contains(&account.address) {
                    AccountDelivery::ForwardSupport
                } else {
                    AccountDelivery::DropUntrackedSupport
                }
            } else {
                AccountDelivery::DropUnsupported
            }
        } else {
            AccountDelivery::DropUnsupported
        }
    }
}

#[derive(Default)]
struct LocalFilterDiagnostics {
    received: u64,
    forwarded_static: u64,
    forwarded_support: u64,
    dropped_untracked_support: u64,
    dropped_unsupported: u64,
}

impl LocalFilterDiagnostics {
    fn observe(&mut self, delivery: AccountDelivery) {
        self.received = self.received.saturating_add(1);
        match delivery {
            AccountDelivery::ForwardStatic => {
                self.forwarded_static = self.forwarded_static.saturating_add(1);
            }
            AccountDelivery::ForwardSupport => {
                self.forwarded_support = self.forwarded_support.saturating_add(1);
            }
            AccountDelivery::DropUntrackedSupport => {
                self.dropped_untracked_support = self.dropped_untracked_support.saturating_add(1);
            }
            AccountDelivery::DropUnsupported => {
                self.dropped_unsupported = self.dropped_unsupported.saturating_add(1);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct TargetOutcome {
    pub connection_id: u64,
    pub signature: String,
    pub slot: u64,
    pub failed: bool,
}

pub struct YellowstoneSource {
    target_outcomes: Option<mpsc::Sender<TargetOutcome>>,
    endpoint: String,
    x_token: Option<String>,
    connect_timeout: Duration,
    runtime_cursor: Option<watch::Receiver<Option<AppliedReplayCursor>>>,
    connection_epoch: Option<watch::Sender<u64>>,
    replay_overlap_slots: u64,
    max_replay_slots: u64,
    replay_timeout: Duration,
}

impl YellowstoneSource {
    /// Creates a source without logging or exposing provider configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the endpoint is empty or uses an unsupported URL
    /// scheme.
    pub fn new(endpoint: &str, x_token: Option<String>, connect_timeout: Duration) -> Result<Self> {
        Ok(Self {
            target_outcomes: None,
            endpoint: normalize_endpoint(endpoint)?,
            x_token,
            connect_timeout,
            runtime_cursor: None,
            connection_epoch: None,
            replay_overlap_slots: 32,
            max_replay_slots: 4096,
            replay_timeout: Duration::from_secs(30),
        })
    }

    /// Enables consumer-fenced runtime replay without changing the wire schema.
    #[must_use]
    pub fn with_target_outcomes(mut self, outcomes: Option<mpsc::Sender<TargetOutcome>>) -> Self {
        self.target_outcomes = outcomes;
        self
    }

    fn subscription(&self, from_slot: Option<u64>) -> SubscribeRequest {
        let mut request = subscription_request(from_slot);
        if self.target_outcomes.is_some() {
            for filter in request.transactions.values_mut() {
                filter.failed = None;
            }
        }
        request
    }

    /// Enables consumer-fenced runtime replay without changing the wire schema.
    #[must_use]
    pub fn with_runtime_replay(
        mut self,
        cursor: watch::Receiver<Option<AppliedReplayCursor>>,
        connection_epoch: watch::Sender<u64>,
        overlap_slots: u64,
        max_replay_slots: u64,
        timeout: Duration,
    ) -> Self {
        self.runtime_cursor = Some(cursor);
        self.connection_epoch = Some(connection_epoch);
        self.replay_overlap_slots = overlap_slots;
        self.max_replay_slots = max_replay_slots;
        self.replay_timeout = timeout;
        self
    }

    #[allow(clippy::too_many_lines)] // Keep one connection's replay and stream state transitions together.
    #[allow(clippy::too_many_arguments)] // Mirrors independently bounded source/control lanes.
    async fn run_connection(
        &self,
        events: &mpsc::Sender<ChainEvent>,
        swaps: &mpsc::Sender<SwapObservation>,
        slots: &watch::Sender<u64>,
        ready: &watch::Sender<bool>,
        subscriptions: &mut watch::Receiver<SubscriptionPlan>,
        startup_mode: &watch::Sender<StartupMode>,
        resume: Option<ResumeRequest>,
        connection_id: u64,
    ) -> Result<()> {
        let mut client = self
            .connect()
            .await
            .map_err(|error| staged(FailureStage::Connect, error))?;
        let mut replay_decision = if let Some(resume) = resume {
            let replay_info = client
                .subscribe_replay_info()
                .await
                .map_err(|error| staged(FailureStage::ReplayCapability, error));
            let current_slot = client
                .get_slot(Some(CommitmentLevel::Processed))
                .await
                .map_err(|error| staged(FailureStage::ReplayCapability, error));
            match (replay_info, current_slot) {
                (Ok(info), Ok(current)) => {
                    let decision = decide_replay(resume, info.first_available, current.slot);
                    tracing::info!(
                        checkpoint_slot = resume.checkpoint_slot,
                        current_slot = current.slot,
                        replay_first_available = info.first_available,
                        decision = ?decision,
                        fallback_reason = replay_fallback_reason(resume, info.first_available, current.slot),
                        "Yellowstone replay eligibility evaluated"
                    );
                    decision
                }
                (Err(error), _) | (_, Err(error)) => {
                    let diagnostic = diagnose_failure(&error);
                    tracing::warn!(
                        checkpoint_slot = resume.checkpoint_slot,
                        stage = diagnostic.stage.as_str(),
                        reason = diagnostic.reason.as_str(),
                        grpc_code = grpc_code_name(diagnostic.grpc_code),
                        detail = diagnostic.detail,
                        event_source = diagnostic.event_source,
                        payload_shape = diagnostic.payload_shape,
                        "Yellowstone replay capability lookup unavailable; snapshot fallback selected"
                    );
                    ReplayDecision::Snapshot
                }
            }
        } else {
            ReplayDecision::Snapshot
        };
        let initial_plan = subscriptions.borrow_and_update().clone();
        let mut local_filter = LocalAccountFilter::for_startup(&initial_plan, replay_decision);
        let requested_from_slot = match replay_decision {
            ReplayDecision::Snapshot => None,
            ReplayDecision::Replay { from_slot, .. } => Some(from_slot),
        };
        let subscription = client
            .subscribe_with_request(Some(self.subscription(requested_from_slot)))
            .await;
        let (mut request_sink, mut stream) = match subscription {
            Ok(subscription) => subscription,
            Err(_) if matches!(replay_decision, ReplayDecision::Replay { .. }) => {
                tracing::warn!(
                    reason = "replay_subscription_rejected",
                    "Yellowstone snapshot fallback selected"
                );
                replay_decision = ReplayDecision::Snapshot;
                local_filter.replace(&SubscriptionPlan::bootstrap(initial_plan.generation));
                let mut fallback_client = self
                    .connect()
                    .await
                    .map_err(|error| staged(FailureStage::Connect, error))?;
                fallback_client
                    .subscribe_with_request(Some(self.subscription(None)))
                    .await
                    .map_err(|error| staged(FailureStage::Subscribe, error))?
            }
            Err(error) => return Err(staged(FailureStage::Subscribe, error)),
        };
        let mode = match replay_decision {
            ReplayDecision::Snapshot => StartupMode::Snapshot,
            ReplayDecision::Replay {
                from_slot,
                target_slot,
            } => StartupMode::Replay {
                checkpoint_slot: resume
                    .expect("replay decision requires a resume request")
                    .checkpoint_slot,
                from_slot,
                target_slot,
            },
        };
        startup_mode.send_replace(mode);
        if let Some(epoch) = &self.connection_epoch {
            epoch.send_replace(connection_id);
        }
        events
            .send(ChainEvent::ConnectionStarted {
                connection_id,
                mode,
            })
            .await
            .map_err(|_| {
                staged(
                    FailureStage::EventQueue,
                    anyhow!(LocalFailure::EventReceiverClosed),
                )
            })?;
        ready.send_replace(true);

        let mut replay_target = match replay_decision {
            ReplayDecision::Replay { target_slot, .. } => Some(target_slot),
            ReplayDecision::Snapshot => None,
        };
        let replay_live_floor = replay_target;
        let replay_deadline = tokio::time::Instant::now() + self.replay_timeout;

        let mut keepalive = interval(KEEPALIVE_INTERVAL);
        keepalive.set_missed_tick_behavior(MissedTickBehavior::Delay);
        keepalive.tick().await;
        let mut filter_diagnostics_tick = interval(FILTER_DIAGNOSTICS_INTERVAL);
        filter_diagnostics_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        filter_diagnostics_tick.tick().await;
        let mut filter_diagnostics = LocalFilterDiagnostics::default();
        loop {
            tokio::select! {
                changed = subscriptions.changed() => {
                    changed.map_err(|_| staged(
                        FailureStage::SubscriptionControl,
                        LocalFailure::SubscriptionControlClosed,
                    ))?;
                    let plan = subscriptions.borrow_and_update().clone();
                    local_filter.replace(&plan);
                    tracing::info!(
                        generation = plan.generation,
                        support_accounts = plan.support_accounts.len(),
                        broad_support_accounts = plan.broad_support_accounts,
                        "Yellowstone local support-account filter updated"
                    );
                }
                _ = keepalive.tick() => {
                    request_sink
                        .send(ping_request())
                        .await
                        .map_err(|error| staged(FailureStage::KeepaliveSend, error))?;
                }
                _ = filter_diagnostics_tick.tick() => {
                    let diagnostics = std::mem::take(&mut filter_diagnostics);
                    tracing::info!(
                        received = diagnostics.received,
                        forwarded_static = diagnostics.forwarded_static,
                        forwarded_support = diagnostics.forwarded_support,
                        dropped_untracked_support = diagnostics.dropped_untracked_support,
                        dropped_unsupported = diagnostics.dropped_unsupported,
                        tracked_support_accounts = local_filter.support_accounts.len(),
                        broad_support_accounts = local_filter.broad_support_accounts,
                        "Yellowstone local account filter activity"
                    );
                }
                update = stream.next() => {
                    let update = update
                        .ok_or_else(|| staged(FailureStage::StreamReceive, LocalFailure::StreamEnded))?
                        .map_err(|error| staged(FailureStage::StreamReceive, error))?;
                    match update.update_oneof {
                        Some(UpdateOneof::Account(account)) => {
                            validate_subscribed_payload(&update.filters, &account)
                                .map_err(|error| staged(FailureStage::AccountDecode, error))?;
                            let account = normalize_account(account)
                                .map_err(|error| staged(FailureStage::AccountDecode, error))?;
                            let delivery = local_filter.classify(&account);
                            filter_diagnostics.observe(delivery);
                            if delivery.should_forward() {
                                try_emit(events, ChainEvent::Account(account))
                                    .map_err(|error| staged(FailureStage::EventQueue, error))?;
                            }
                        }
                        Some(UpdateOneof::Transaction(transaction)) => {
                            if replay_allows_swap(replay_target, replay_live_floor, transaction.slot) {
                                if let Some(sender) = &self.target_outcomes {
                                    if let Some(info) = transaction.transaction.as_ref() {
                                        if let Some(meta) = info.meta.as_ref() {
                                            // Never forward raw error bytes, endpoint or provider status text.
                                            let outcome = TargetOutcome { connection_id, signature: bs58::encode(&info.signature).into_string(), slot: transaction.slot, failed: meta.err.is_some() };
                                            // Losing a known failure must fail closed, not leave a predicted burst running.
                                            sender.try_send(outcome).map_err(|_| staged(FailureStage::EventQueue, LocalFailure::EventQueueOverflow))?;
                                        }
                                    }
                                }
                            }
                            let ingress_observed_at = Instant::now();
                            let normalized = normalize_transaction(&transaction, ingress_observed_at)
                                .map_err(|error| staged(FailureStage::TransactionDecode, error))?;
                            for diagnostic in normalized.rejected_events {
                                tracing::warn!(
                                    stage = diagnostic.stage.as_str(),
                                    reason = diagnostic.reason.as_str(),
                                    detail = diagnostic.detail,
                                    event_source = diagnostic.event_source,
                                    payload_shape = diagnostic.payload_shape,
                                    "Yellowstone protocol event rejected without interrupting stream"
                                );
                            }
                            // Historical replay repairs account state only. It
                            // cannot authorize a new activation in another lane.
                            for observation in normalized.observations.into_iter().filter(|observation| {
                                replay_allows_swap(replay_target, replay_live_floor, observation.slot())
                            }) {
                                try_emit_swap(swaps, observation)
                                    .map_err(|error| staged(FailureStage::SwapQueue, error))?;
                            }
                        }
                        Some(UpdateOneof::Slot(slot)) => {
                            if slot_continuity_failure(slot.status).is_some() {
                                return Err(staged(FailureStage::SlotContinuity, LocalFailure::DeadSlot));
                            }
                            slots.send_if_modified(|current| {
                                if slot.slot > *current {
                                    *current = slot.slot;
                                    true
                                } else {
                                    false
                                }
                            });
                            if slot.status == SlotStatus::SlotCompleted as i32 {
                                try_emit(events, ChainEvent::AppliedSlotFence {
                                    connection_id, completed_slot: slot.slot,
                                }).map_err(|error| staged(FailureStage::EventQueue, error))?;
                            }
                            if slot.status == SlotStatus::SlotCompleted as i32 && replay_target.is_some_and(|target| {
                                slot.slot >= target.saturating_add(REPLAY_SETTLE_SLOTS)
                            }) {
                                let target_slot = replay_target
                                    .take()
                                    .expect("checked replay target must be present");
                                try_emit(events, ChainEvent::ReplayComplete { target_slot })
                                    .map_err(|error| staged(FailureStage::EventQueue, error))?;
                            }
                        }
                        Some(UpdateOneof::Ping(_)) => {
                            request_sink
                                .send(ping_request())
                                .await
                                .map_err(|error| staged(FailureStage::PingResponseSend, error))?;
                        }
                        Some(_) | None => {}
                    }
                }
                () = tokio::time::sleep_until(replay_deadline), if replay_target.is_some() => {
                    return Err(staged(FailureStage::ReplayCapability, LocalFailure::ReplayTimeout));
                }
            }
        }
    }

    async fn connect(
        &self,
    ) -> Result<yellowstone_grpc_client::GeyserGrpcClient<impl tonic::service::Interceptor>> {
        GeyserGrpcClient::build_from_shared(self.endpoint.clone())
            .context("invalid configured Yellowstone endpoint")?
            .x_token(self.x_token.clone())
            .context("invalid configured Yellowstone authorization token")?
            .connect_timeout(self.connect_timeout)
            .timeout(self.connect_timeout)
            .tcp_nodelay(true)
            .http2_keep_alive_interval(KEEPALIVE_INTERVAL)
            .keep_alive_while_idle(true)
            .tls_config(ClientTlsConfig::new().with_native_roots())
            .context("failed to configure Yellowstone TLS")?
            .connect()
            .await
            .context("failed to connect to configured Yellowstone endpoint")
    }
}

#[async_trait]
impl RealtimeSource for YellowstoneSource {
    async fn run(
        &self,
        events: mpsc::Sender<ChainEvent>,
        swaps: mpsc::Sender<SwapObservation>,
        slots: watch::Sender<u64>,
        ready: watch::Sender<bool>,
        mut subscriptions: watch::Receiver<SubscriptionPlan>,
        startup_mode: watch::Sender<StartupMode>,
        mut resume: Option<ResumeRequest>,
    ) -> Result<()> {
        let mut reconnect_delay = Duration::from_millis(250);
        let mut connection_attempt = 0_u64;
        loop {
            connection_attempt = connection_attempt.saturating_add(1);
            let connection_started_at = Instant::now();
            ready.send_replace(false);
            startup_mode.send_replace(StartupMode::Pending);
            if let Err(error) = self
                .run_connection(
                    &events,
                    &swaps,
                    &slots,
                    &ready,
                    &mut subscriptions,
                    &startup_mode,
                    resume,
                    connection_attempt,
                )
                .await
            {
                if connection_started_at.elapsed() >= Duration::from_secs(30) {
                    reconnect_delay = Duration::from_millis(250);
                }
                // Only an ordinary failure of a fully synchronized connection
                // can use its consumer-acknowledged cursor. Replay failures,
                // decoding/control failures and queue overflow use snapshots.
                let diagnostic = diagnose_failure(&error);
                let cursor = self
                    .runtime_cursor
                    .as_ref()
                    .and_then(|cursor| *cursor.borrow());
                resume = if diagnostic.stage == FailureStage::StreamReceive
                    || diagnostic.stage == FailureStage::KeepaliveSend
                    || diagnostic.stage == FailureStage::PingResponseSend
                {
                    runtime_resume_request(
                        cursor,
                        connection_attempt,
                        self.replay_overlap_slots,
                        self.max_replay_slots,
                    )
                } else {
                    None
                };
                ready.send_replace(false);
                tracing::warn!(
                    stage = diagnostic.stage.as_str(),
                    reason = diagnostic.reason.as_str(),
                    grpc_code = grpc_code_name(diagnostic.grpc_code),
                    detail = diagnostic.detail,
                    event_source = diagnostic.event_source,
                    payload_shape = diagnostic.payload_shape,
                    connection_attempt,
                    connection_uptime_ms = elapsed_millis(connection_started_at.elapsed()),
                    event_queue_available = events.capacity(),
                    event_queue_capacity = events.max_capacity(),
                    swap_queue_available = swaps.capacity(),
                    swap_queue_capacity = swaps.max_capacity(),
                    consumer_cursor_slot = cursor.map(|c| c.completed_slot),
                    consumer_cursor_connection = cursor.map(|c| c.connection_id),
                    recovery_method = if resume.is_some() {
                        "replay_requested"
                    } else {
                        "snapshot"
                    },
                    recovery_reason = if resume.is_some() {
                        "eligible_consumer_cursor"
                    } else if !matches!(
                        diagnostic.stage,
                        FailureStage::StreamReceive
                            | FailureStage::KeepaliveSend
                            | FailureStage::PingResponseSend
                    ) {
                        "unsafe_failure_stage"
                    } else if cursor.is_none() {
                        "consumer_cursor_absent"
                    } else {
                        "consumer_connection_mismatch"
                    },
                    "Yellowstone stream disconnected"
                );
                let failure = continuity_failure_for_error(&error);
                if events.send(ChainEvent::GapDetected(failure)).await.is_err() {
                    return Ok(());
                }
            }
            sleep(reconnect_delay).await;
            reconnect_delay = (reconnect_delay * 2).min(Duration::from_secs(8));
        }
    }

    fn transport_name(&self) -> &'static str {
        "yellowstone"
    }
}

fn decide_replay(
    request: ResumeRequest,
    first_available: Option<u64>,
    current_slot: u64,
) -> ReplayDecision {
    let from_slot = request
        .checkpoint_slot
        .saturating_sub(request.overlap_slots);
    let gap = current_slot.saturating_sub(request.checkpoint_slot);
    if current_slot < request.checkpoint_slot
        || gap > request.max_replay_slots
        || first_available.is_none_or(|first| first > from_slot)
    {
        ReplayDecision::Snapshot
    } else {
        ReplayDecision::Replay {
            from_slot,
            target_slot: current_slot,
        }
    }
}

fn replay_fallback_reason(
    request: ResumeRequest,
    first_available: Option<u64>,
    current: u64,
) -> &'static str {
    if current < request.checkpoint_slot {
        "provider_head_behind_cursor"
    } else if current.saturating_sub(request.checkpoint_slot) > request.max_replay_slots {
        "replay_range_exceeded"
    } else if first_available.is_none() {
        "retention_watermark_unavailable"
    } else if first_available.is_some_and(|first| {
        first
            > request
                .checkpoint_slot
                .saturating_sub(request.overlap_slots)
    }) {
        "retention_gap"
    } else {
        "none"
    }
}

fn replay_allows_swap(target: Option<u64>, live_floor: Option<u64>, slot: u64) -> bool {
    target.is_none() && live_floor.is_none_or(|floor| slot > floor)
}

fn normalize_endpoint(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        bail!("Yellowstone endpoint must not be empty");
    }
    if value.starts_with("https://") || value.starts_with("http://") {
        return Ok(value.to_owned());
    }
    if value.contains("://") {
        bail!("Yellowstone endpoint uses an unsupported URL scheme");
    }
    Ok(format!("https://{value}"))
}

#[allow(clippy::zero_sized_map_values)] // Generated protobuf maps use empty message values.
#[must_use]
pub fn subscription_request(from_slot: Option<u64>) -> SubscribeRequest {
    let accounts = HashMap::from([
        account_subscription("pump_pool", pump::program_id(), pump::POOL_DISCRIMINATOR),
        account_subscription(
            "pump_global",
            pump::program_id(),
            pump::GLOBAL_CONFIG_DISCRIMINATOR,
        ),
        account_subscription(
            "meteora_pair",
            meteora::program_id(),
            meteora::LB_PAIR_DISCRIMINATOR,
        ),
        account_subscription(
            "meteora_bin_array",
            meteora::program_id(),
            meteora::BIN_ARRAY_DISCRIMINATOR,
        ),
        account_subscription(
            "meteora_bitmap",
            meteora::program_id(),
            meteora::BITMAP_EXTENSION_DISCRIMINATOR,
        ),
    ]);
    SubscribeRequest {
        accounts,
        slots: HashMap::from([(
            "slots".to_owned(),
            SubscribeRequestFilterSlots {
                filter_by_commitment: Some(false),
                interslot_updates: Some(true),
            },
        )]),
        transactions: HashMap::from([
            transaction_subscription("pump_swaps", pump::program_id()),
            transaction_subscription("meteora_swaps", meteora::program_id()),
        ]),
        transactions_status: HashMap::new(),
        blocks: HashMap::new(),
        blocks_meta: HashMap::new(),
        entry: HashMap::new(),
        commitment: Some(CommitmentLevel::Processed as i32),
        accounts_data_slice: account_prefix_slices(),
        ping: None,
        from_slot,
    }
}

/// Yellowstone skips an entire slice if its end exceeds account length. A
/// contiguous staircase preserves offsets and small account prefixes without
/// inflating every `BinArray` to its full on-chain length.
pub(crate) fn account_prefix_slices() -> Vec<SubscribeRequestAccountsDataSlice> {
    let mut ends = vec![
        meteora::BIN_ARRAY_PREFIX_LEN,
        pump::POOL_DIRECTORY_PREFIX_LEN,
        meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
        pump::POOL_CORE_PREFIX_LEN,
        pump::POOL_CASHBACK_PREFIX_LEN,
        pump::POOL_PREFIX_LEN,
        pump::GLOBAL_CONFIG_PREFIX_LEN,
        meteora::LB_PAIR_PREFIX_LEN,
        meteora::SUPPORT_ACCOUNT_PREFIX_LEN,
    ];
    ends.sort_unstable();
    ends.dedup();
    let mut start = 0;
    ends.into_iter()
        .map(|end| {
            let slice = SubscribeRequestAccountsDataSlice {
                offset: start as u64,
                length: (end - start) as u64,
            };
            start = end;
            slice
        })
        .collect()
}

/// Validates provider-labelled pinned accounts before acknowledging their slot.
///
/// # Errors
/// Returns a redacted integrity failure for missing/mismatched required data.
pub fn validate_subscribed_payload(
    filters: &[String],
    update: &SubscribeUpdateAccount,
) -> Result<()> {
    let Some(account) = update.account.as_ref() else {
        return Err(anyhow!(LocalFailure::AccountPayloadIncomplete));
    };
    for name in filters {
        let expected = match name.as_str() {
            "pump_pool" => Some((
                pump::program_id(),
                pump::POOL_DISCRIMINATOR,
                pump::POOL_DIRECTORY_PREFIX_LEN,
            )),
            "pump_global" => Some((
                pump::program_id(),
                pump::GLOBAL_CONFIG_DISCRIMINATOR,
                pump::GLOBAL_CONFIG_PREFIX_LEN,
            )),
            "meteora_pair" => Some((
                meteora::program_id(),
                meteora::LB_PAIR_DISCRIMINATOR,
                meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
            )),
            "meteora_bin_array" => Some((
                meteora::program_id(),
                meteora::BIN_ARRAY_DISCRIMINATOR,
                meteora::BIN_ARRAY_PREFIX_LEN,
            )),
            "meteora_bitmap" => Some((
                meteora::program_id(),
                meteora::BITMAP_EXTENSION_DISCRIMINATOR,
                meteora::BITMAP_EXTENSION_PREFIX_LEN,
            )),
            _ => None,
        };
        if let Some((owner, discriminator, minimum)) = expected {
            if account.owner != owner.to_bytes()
                || account.data.len() < minimum
                || account.data.get(..8) != Some(discriminator.as_slice())
            {
                return Err(anyhow!(LocalFailure::AccountPayloadIncomplete));
            }
        }
    }
    Ok(())
}

fn transaction_subscription(
    name: &str,
    program: Address,
) -> (String, SubscribeRequestFilterTransactions) {
    (
        name.to_owned(),
        SubscribeRequestFilterTransactions {
            vote: Some(false),
            failed: Some(false),
            signature: None,
            account_include: vec![program.to_string()],
            account_exclude: Vec::new(),
            account_required: Vec::new(),
        },
    )
}

fn account_subscription(
    name: &str,
    owner: Address,
    discriminator: [u8; 8],
) -> (String, SubscribeRequestFilterAccounts) {
    (
        name.to_owned(),
        SubscribeRequestFilterAccounts {
            account: Vec::new(),
            owner: vec![owner.to_string()],
            filters: vec![SubscribeRequestFilterAccountsFilter {
                filter: Some(AccountFilter::Memcmp(
                    SubscribeRequestFilterAccountsFilterMemcmp {
                        offset: 0,
                        data: Some(MemcmpData::Bytes(discriminator.to_vec())),
                    },
                )),
            }],
            nonempty_txn_signature: None,
        },
    )
}

#[allow(clippy::zero_sized_map_values)] // Generated protobuf maps use empty message values.
fn ping_request() -> SubscribeRequest {
    SubscribeRequest {
        accounts: HashMap::new(),
        slots: HashMap::new(),
        transactions: HashMap::new(),
        transactions_status: HashMap::new(),
        blocks: HashMap::new(),
        blocks_meta: HashMap::new(),
        entry: HashMap::new(),
        commitment: None,
        accounts_data_slice: Vec::new(),
        ping: Some(SubscribeRequestPing { id: 1 }),
        from_slot: None,
    }
}

pub(crate) fn normalize_account(update: SubscribeUpdateAccount) -> Result<AccountSnapshot> {
    let account = update
        .account
        .ok_or_else(|| anyhow!("Yellowstone account update is missing account data"))?;
    Ok(AccountSnapshot {
        address: parse_address(&account.pubkey, "account pubkey")?,
        owner: parse_address(&account.owner, "account owner")?,
        slot: update.slot,
        local_sequence: account.write_version,
        data: account.data,
    })
}

#[allow(clippy::too_many_lines)] // Keep transaction-source precedence and call scoping auditable.
fn normalize_transaction(
    update: &SubscribeUpdateTransaction,
    ingress_observed_at: Instant,
) -> Result<NormalizedTransaction> {
    let info = update
        .transaction
        .as_ref()
        .ok_or_else(|| anyhow!("Yellowstone transaction update is missing transaction data"))?;
    let Some(meta) = info.meta.as_ref() else {
        return Ok(NormalizedTransaction::default());
    };
    if meta.err.is_some() {
        return Ok(NormalizedTransaction::default());
    }
    let signature = bs58::encode(&info.signature).into_string();
    let log_batch = if meta.log_messages_none {
        SwapDecodeBatch::default()
    } else {
        decode_successful_swap_logs_isolated(
            update.slot,
            info.index,
            ingress_observed_at,
            &signature,
            &meta.log_messages,
        )
    };
    let mut log_observations = log_batch.observations;
    let mut rejected_events = log_batch
        .rejected_events
        .into_iter()
        .map(diagnose_rejected_event)
        .collect::<Vec<_>>();
    let Some(message) = info
        .transaction
        .as_ref()
        .and_then(|transaction| transaction.message.as_ref())
    else {
        return Ok(NormalizedTransaction {
            observations: log_observations,
            rejected_events,
        });
    };
    let account_keys: Vec<&[u8]> = message
        .account_keys
        .iter()
        .chain(&meta.loaded_writable_addresses)
        .chain(&meta.loaded_readonly_addresses)
        .map(Vec::as_slice)
        .collect();
    let mut scoped_cpi_observations = Vec::new();
    let mut event_ordinal = 0_u32;
    let mut next_call_scope = 0_u64;
    for group in &meta.inner_instructions {
        let outer_scope = usize::try_from(group.index)
            .ok()
            .and_then(|index| message.instructions.get(index))
            .and_then(|instruction| usize::try_from(instruction.program_id_index).ok())
            .and_then(|index| account_keys.get(index))
            .and_then(|bytes| <[u8; 32]>::try_from(*bytes).ok())
            .map(Address::new)
            .filter(|program| *program == meteora::program_id())
            .map(|_| {
                let scope = next_call_scope;
                next_call_scope = next_call_scope.saturating_add(1);
                scope
            });
        let mut invocation_stack = vec![(1_u32, outer_scope)];
        for instruction in &group.instructions {
            let stack_height = instruction.stack_height.unwrap_or(2);
            while invocation_stack
                .last()
                .is_some_and(|(height, _)| *height >= stack_height)
            {
                invocation_stack.pop();
            }
            let parent_meteora_scope = invocation_stack.iter().rev().find_map(|(_, scope)| *scope);
            let Ok(program_index) = usize::try_from(instruction.program_id_index) else {
                continue;
            };
            let Some(program_bytes) = account_keys.get(program_index) else {
                continue;
            };
            let Ok(program_bytes) = <[u8; 32]>::try_from(*program_bytes) else {
                continue;
            };
            let program = Address::new(program_bytes);
            let is_protocol_event = (program == pump::program_id()
                || program == meteora::program_id())
                && instruction.data.starts_with(&ANCHOR_EVENT_CPI_TAG);
            match decode_swap_cpi_event(
                update.slot,
                info.index,
                ingress_observed_at,
                &signature,
                event_ordinal,
                program,
                &instruction.data,
            ) {
                Ok(Some(observation)) => {
                    scoped_cpi_observations.push((parent_meteora_scope, observation));
                    event_ordinal = event_ordinal.saturating_add(1);
                }
                Ok(None) => {}
                Err(error) if is_protocol_event => {
                    rejected_events.push(diagnose_rejected_event(error));
                    event_ordinal = event_ordinal.saturating_add(1);
                }
                Err(error) => return Err(error),
            }
            let own_scope = (program == meteora::program_id()
                && !instruction.data.starts_with(&ANCHOR_EVENT_CPI_TAG))
            .then(|| {
                let scope = next_call_scope;
                next_call_scope = next_call_scope.saturating_add(1);
                scope
            });
            invocation_stack.push((stack_height, own_scope));
        }
    }
    let mut cpi_observations = prefer_meteora_swap2_per_call(scoped_cpi_observations);
    // Anchor self-CPI carries the same event more reliably than text logs. Use
    // it as the source of truth per protocol, while retaining logs as a
    // protocol-local fallback when no self-CPI event was delivered.
    let cpi_has_pump = cpi_observations.iter().any(SwapObservation::is_pump);
    let cpi_has_meteora = cpi_observations.iter().any(|event| !event.is_pump());
    cpi_observations.extend(log_observations.drain(..).filter(|event| {
        if event.is_pump() {
            !cpi_has_pump
        } else {
            !cpi_has_meteora
        }
    }));
    Ok(NormalizedTransaction {
        observations: cpi_observations,
        rejected_events,
    })
}

fn diagnose_rejected_event(error: anyhow::Error) -> FailureDiagnostic {
    diagnose_failure(&staged(FailureStage::TransactionDecode, error))
}

fn parse_address(bytes: &[u8], field: &str) -> Result<Address> {
    let value: [u8; 32] = bytes
        .try_into()
        .with_context(|| format!("Yellowstone {field} must contain 32 bytes"))?;
    Ok(Address::new(value))
}

fn try_emit(sender: &mpsc::Sender<ChainEvent>, event: ChainEvent) -> Result<()> {
    sender.try_send(event).map_err(|error| match error {
        mpsc::error::TrySendError::Full(_) => LocalFailure::EventQueueOverflow.into(),
        mpsc::error::TrySendError::Closed(_) => LocalFailure::EventReceiverClosed.into(),
    })
}

fn try_emit_swap(sender: &mpsc::Sender<SwapObservation>, event: SwapObservation) -> Result<()> {
    sender.try_send(event).map_err(|error| match error {
        mpsc::error::TrySendError::Full(_) => LocalFailure::SwapQueueOverflow.into(),
        mpsc::error::TrySendError::Closed(_) => LocalFailure::SwapReceiverClosed.into(),
    })
}

fn staged(stage: FailureStage, source: impl Into<anyhow::Error>) -> anyhow::Error {
    anyhow::Error::new(StagedFailure {
        stage,
        source: source.into(),
    })
}

fn diagnose_failure(error: &anyhow::Error) -> FailureDiagnostic {
    let stage = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<StagedFailure>())
        .map_or(FailureStage::StreamReceive, |failure| failure.stage);
    if let Some(local) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<LocalFailure>())
    {
        let (reason, detail) = match local {
            LocalFailure::EventQueueOverflow | LocalFailure::SwapQueueOverflow => {
                (FailureReason::LocalQueueOverflow, "queue_full")
            }
            LocalFailure::EventReceiverClosed | LocalFailure::SwapReceiverClosed => {
                (FailureReason::LocalReceiverClosed, "receiver_closed")
            }
            LocalFailure::SubscriptionControlClosed => {
                (FailureReason::LocalControlClosed, "control_closed")
            }
            LocalFailure::StreamEnded => (FailureReason::RemoteStreamEnded, "end_of_stream"),
            LocalFailure::DeadSlot => (FailureReason::ChainContinuity, "dead_slot"),
            LocalFailure::ReplayTimeout => (FailureReason::ReplayTimeout, "catch_up_deadline"),
            LocalFailure::AccountPayloadIncomplete => {
                (FailureReason::ProtocolDecode, "account_payload_incomplete")
            }
        };
        return FailureDiagnostic {
            stage,
            reason,
            grpc_code: None,
            detail,
            event_source: "none",
            payload_shape: "none",
        };
    }
    if let Some(status) = find_grpc_status(error) {
        return FailureDiagnostic {
            stage,
            reason: classify_grpc_status(stage, status),
            grpc_code: Some(status.code()),
            detail: "none",
            event_source: "none",
            payload_shape: "none",
        };
    }
    let reason = if stage == FailureStage::KeepaliveSend || stage == FailureStage::PingResponseSend
    {
        FailureReason::KeepaliveFailure
    } else if chain_contains(error, &["http2", "http/2", "h2 protocol"]) {
        FailureReason::Http2Transport
    } else if chain_contains(
        error,
        &[
            "connection reset",
            "broken pipe",
            "connection closed",
            "unexpected eof",
            "channel closed",
        ],
    ) {
        FailureReason::PeerOrNetworkClosed
    } else if chain_contains(error, &["timed out", "timeout", "deadline"])
        && stage == FailureStage::Connect
    {
        FailureReason::ConnectTimeout
    } else if has_transport_error(error) {
        FailureReason::Transport
    } else if matches!(
        stage,
        FailureStage::AccountDecode | FailureStage::TransactionDecode
    ) {
        FailureReason::ProtocolDecode
    } else {
        FailureReason::Unknown
    };
    let event_context = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<EventDecodeFailure>());
    FailureDiagnostic {
        stage,
        reason,
        grpc_code: None,
        detail: if reason == FailureReason::ProtocolDecode {
            protocol_decode_detail(error)
        } else {
            "none"
        },
        event_source: event_context.map_or("none", |context| context.source_kind.as_str()),
        payload_shape: event_context.map_or("none", |context| context.payload_shape.as_str()),
    }
}

fn protocol_decode_detail(error: &anyhow::Error) -> &'static str {
    for cause in error.chain() {
        if let Some(error) = cause.downcast_ref::<pump::PumpDecodeError>() {
            return match error {
                pump::PumpDecodeError::DataTooShort => "pump_event_truncated",
                pump::PumpDecodeError::InvalidEventReserves => "pump_event_reserves",
                pump::PumpDecodeError::InvalidEventAmounts => "pump_event_amounts",
                pump::PumpDecodeError::InvalidBoolean => "pump_event_boolean",
                pump::PumpDecodeError::InvalidOwner
                | pump::PumpDecodeError::InvalidDiscriminator
                | pump::PumpDecodeError::InvalidFee
                | pump::PumpDecodeError::InvalidVirtualReserves => "pump_decode_other",
            };
        }
        if let Some(error) = cause.downcast_ref::<meteora::MeteoraDecodeError>() {
            return match error {
                meteora::MeteoraDecodeError::DataTooShort => "meteora_event_truncated",
                meteora::MeteoraDecodeError::InvalidBoolean => "meteora_event_boolean",
                meteora::MeteoraDecodeError::ZeroConsumedEventInput => {
                    "meteora_event_zero_consumed_input"
                }
                meteora::MeteoraDecodeError::ZeroEventOutput => "meteora_event_zero_output",
                meteora::MeteoraDecodeError::InvalidOwner
                | meteora::MeteoraDecodeError::InvalidDiscriminator
                | meteora::MeteoraDecodeError::ArithmeticOverflow
                | meteora::MeteoraDecodeError::InvalidLiquidityState => "meteora_decode_other",
            };
        }
        if cause.downcast_ref::<base64::DecodeError>().is_some() {
            return "anchor_event_base64";
        }
    }
    "transaction_shape_or_other"
}

fn find_grpc_status(error: &anyhow::Error) -> Option<&Status> {
    error.chain().find_map(|cause| {
        if let Some(status) = cause.downcast_ref::<Status>() {
            return Some(status);
        }
        cause
            .downcast_ref::<GeyserGrpcClientError>()
            .and_then(|error| match error {
                GeyserGrpcClientError::TonicStatus(status) => Some(status),
                GeyserGrpcClientError::SubscribeSendError(_) => None,
            })
    })
}

fn classify_grpc_status(stage: FailureStage, status: &Status) -> FailureReason {
    if contains_any(status.message(), &["http2", "http/2", "h2 protocol"]) {
        return FailureReason::Http2Transport;
    }
    if contains_any(
        status.message(),
        &[
            "connection reset",
            "broken pipe",
            "connection closed",
            "unexpected eof",
        ],
    ) {
        return FailureReason::PeerOrNetworkClosed;
    }
    match status.code() {
        Code::ResourceExhausted => FailureReason::RemoteRateLimited,
        Code::Unavailable => FailureReason::RemoteUnavailable,
        Code::Cancelled => FailureReason::RemoteCancelled,
        Code::Unauthenticated | Code::PermissionDenied => FailureReason::RemoteAuthentication,
        Code::DeadlineExceeded if stage == FailureStage::Connect => FailureReason::ConnectTimeout,
        Code::DeadlineExceeded => FailureReason::GrpcDeadlineExceeded,
        _ => FailureReason::Unknown,
    }
}

fn has_transport_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.downcast_ref::<tonic::transport::Error>().is_some()
            || cause
                .downcast_ref::<GeyserGrpcBuilderError>()
                .is_some_and(|error| matches!(error, GeyserGrpcBuilderError::TonicError(_)))
    })
}

fn chain_contains(error: &anyhow::Error, needles: &[&str]) -> bool {
    error
        .chain()
        .any(|cause| contains_any(&cause.to_string(), needles))
}

fn contains_any(value: &str, needles: &[&str]) -> bool {
    let value = value.to_ascii_lowercase();
    needles.iter().any(|needle| value.contains(needle))
}

const fn grpc_code_name(code: Option<Code>) -> &'static str {
    match code {
        None => "none",
        Some(Code::Ok) => "ok",
        Some(Code::Cancelled) => "cancelled",
        Some(Code::Unknown) => "unknown",
        Some(Code::InvalidArgument) => "invalid_argument",
        Some(Code::DeadlineExceeded) => "deadline_exceeded",
        Some(Code::NotFound) => "not_found",
        Some(Code::AlreadyExists) => "already_exists",
        Some(Code::PermissionDenied) => "permission_denied",
        Some(Code::ResourceExhausted) => "resource_exhausted",
        Some(Code::FailedPrecondition) => "failed_precondition",
        Some(Code::Aborted) => "aborted",
        Some(Code::OutOfRange) => "out_of_range",
        Some(Code::Unimplemented) => "unimplemented",
        Some(Code::Internal) => "internal",
        Some(Code::Unavailable) => "unavailable",
        Some(Code::DataLoss) => "data_loss",
        Some(Code::Unauthenticated) => "unauthenticated",
    }
}

fn elapsed_millis(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

fn slot_continuity_failure(status: i32) -> Option<ContinuityFailure> {
    (status == SlotStatus::SlotDead as i32).then_some(ContinuityFailure::DeadSlot)
}

fn continuity_failure_for_error(error: &anyhow::Error) -> ContinuityFailure {
    match diagnose_failure(error).reason {
        FailureReason::LocalQueueOverflow => ContinuityFailure::QueueOverflow,
        FailureReason::ChainContinuity => ContinuityFailure::DeadSlot,
        _ => ContinuityFailure::StreamDisconnected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use yellowstone_grpc_proto::prelude::{
        CompiledInstruction, InnerInstruction, InnerInstructions, Message,
        SubscribeUpdateAccountInfo, SubscribeUpdateTransaction, SubscribeUpdateTransactionInfo,
        Transaction, TransactionError, TransactionStatusMeta,
    };

    fn meteora_event_instruction(
        kind: meteora::MeteoraSwapKind,
        pool: Address,
        stack_height: u32,
    ) -> InnerInstruction {
        let (mut event, discriminator) = match kind {
            meteora::MeteoraSwapKind::Swap => (
                vec![0; meteora::SWAP_EVENT_LEN],
                meteora::SWAP_EVENT_DISCRIMINATOR,
            ),
            meteora::MeteoraSwapKind::Swap2 => (
                vec![0; meteora::SWAP2_EVENT_LEN],
                meteora::SWAP2_EVENT_DISCRIMINATOR,
            ),
        };
        event[..8].copy_from_slice(&discriminator);
        event[8..40].copy_from_slice(&pool.to_bytes());
        event[72..76].copy_from_slice(&(-351_i32).to_le_bytes());
        event[76..80].copy_from_slice(&(-351_i32).to_le_bytes());
        match kind {
            meteora::MeteoraSwapKind::Swap => {
                event[80..88].copy_from_slice(&10_u64.to_le_bytes());
                event[88..96].copy_from_slice(&9_u64.to_le_bytes());
                event[96] = 1;
            }
            meteora::MeteoraSwapKind::Swap2 => {
                event[80] = 1;
                event[97..105].copy_from_slice(&10_u64.to_le_bytes());
                event[113..121].copy_from_slice(&9_u64.to_le_bytes());
            }
        }
        InnerInstruction {
            program_id_index: 1,
            accounts: Vec::new(),
            data: ANCHOR_EVENT_CPI_TAG.into_iter().chain(event).collect(),
            stack_height: Some(stack_height),
        }
    }

    fn pump_event_instruction(
        pool: Address,
        base_amount: u64,
        stack_height: u32,
    ) -> InnerInstruction {
        let mut event = vec![0; 8 + 14 * 8 + 32];
        event[..8].copy_from_slice(&pump::BUY_EVENT_DISCRIMINATOR);
        event[16..24].copy_from_slice(&base_amount.to_le_bytes());
        event[8 + 5 * 8..8 + 6 * 8].copy_from_slice(&10_u64.to_le_bytes());
        event[8 + 6 * 8..8 + 7 * 8].copy_from_slice(&20_u64.to_le_bytes());
        event[8 + 12 * 8..8 + 13 * 8].copy_from_slice(&2_u64.to_le_bytes());
        event[8 + 13 * 8..8 + 14 * 8].copy_from_slice(&3_u64.to_le_bytes());
        event[8 + 14 * 8..8 + 14 * 8 + 32].copy_from_slice(&pool.to_bytes());
        InnerInstruction {
            program_id_index: 1,
            accounts: Vec::new(),
            data: ANCHOR_EVENT_CPI_TAG.into_iter().chain(event).collect(),
            stack_height: Some(stack_height),
        }
    }

    #[test]
    fn builds_pinned_static_subscription() {
        let request = subscription_request(None);
        assert_eq!(request.accounts.len(), 5);
        assert_eq!(request.transactions.len(), 2);
        assert_eq!(
            request.transactions["pump_swaps"].account_include,
            vec![pump::program_id().to_string()]
        );
        assert_eq!(request.slots.len(), 1);
        let slices = &request.accounts_data_slice;
        assert_eq!(slices.first().unwrap().offset, 0);
        for pair in slices.windows(2) {
            assert_eq!(pair[0].offset + pair[0].length, pair[1].offset);
        }
        assert_eq!(
            slices.last().unwrap().offset + slices.last().unwrap().length,
            meteora::SUPPORT_ACCOUNT_PREFIX_LEN as u64
        );
        assert!(request.accounts.contains_key("pump_pool"));
        assert!(request.accounts.contains_key("meteora_pair"));
    }

    // Exact pinned 6.1.0 FilterAccountsDataSlice::get_slice semantics. Keeping
    // this tiny fixture avoids pulling the plugin/validator dependency tree
    // into a client test. External acceptance also checks the real provider.
    fn provider_slice(source: &[u8], slices: &[SubscribeRequestAccountsDataSlice]) -> Vec<u8> {
        let mut data = Vec::new();
        for slice in slices {
            let start = usize::try_from(slice.offset).unwrap();
            let end = usize::try_from(slice.offset + slice.length).unwrap();
            if source.len() >= end {
                data.extend_from_slice(&source[start..end]);
            }
        }
        data
    }

    #[test]
    fn staircase_preserves_pinned_layouts_without_offset_holes() {
        let slices = account_prefix_slices();
        for length in [
            meteora::BIN_ARRAY_PREFIX_LEN,
            pump::POOL_DIRECTORY_PREFIX_LEN,
            meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
            pump::POOL_CORE_PREFIX_LEN,
            pump::POOL_CASHBACK_PREFIX_LEN,
            pump::POOL_PREFIX_LEN,
            pump::GLOBAL_CONFIG_PREFIX_LEN,
            meteora::LB_PAIR_PREFIX_LEN,
            meteora::BITMAP_EXTENSION_PREFIX_LEN,
        ] {
            let source: Vec<u8> = (0..length)
                .map(|n| u8::try_from(n % 251).unwrap())
                .collect();
            assert_eq!(provider_slice(&source, &slices), source);
        }
        let large = vec![7; 10_000];
        assert_eq!(
            provider_slice(&large, &slices).len(),
            meteora::SUPPORT_ACCOUNT_PREFIX_LEN
        );
        let old = [SubscribeRequestAccountsDataSlice {
            offset: 0,
            length: 1576,
        }];
        assert!(provider_slice(&vec![0; pump::POOL_PREFIX_LEN], &old).is_empty());
    }

    #[test]
    fn sliced_current_pool_retains_cashback_and_virtual_reserves() {
        let mut data = vec![0; pump::POOL_PREFIX_LEN];
        data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
        // The public adapter owns all offsets; fixture mirrors the pinned IDL.
        data[pump::POOL_CASHBACK_PREFIX_LEN - 1] = 1;
        data[pump::POOL_CASHBACK_PREFIX_LEN..pump::POOL_PREFIX_LEN]
            .copy_from_slice(&99_i128.to_le_bytes());
        let account = AccountSnapshot {
            address: Address::new([1; 32]),
            owner: pump::program_id(),
            slot: 1,
            local_sequence: 1,
            data: provider_slice(&data, &account_prefix_slices()),
        };
        let parsed = pump::parse_pool(&account).unwrap();
        assert!(parsed.is_cashback_coin);
        assert_eq!(parsed.virtual_quote_reserves, 99);
    }

    #[test]
    fn known_empty_payload_is_integrity_failure_not_silent_overdelivery() {
        let update = SubscribeUpdateAccount {
            account: Some(SubscribeUpdateAccountInfo {
                owner: pump::program_id().to_bytes().to_vec(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let error = validate_subscribed_payload(&["pump_pool".to_owned()], &update).unwrap_err();
        let diagnostic = diagnose_failure(&staged(FailureStage::AccountDecode, error));
        assert_eq!(diagnostic.detail, "account_payload_incomplete");
        assert_eq!(diagnostic.reason, FailureReason::ProtocolDecode);
    }

    #[test]
    fn known_labels_require_matching_owner_discriminator_and_complete_prefix() {
        for (name, owner, discriminator, length) in [
            (
                "pump_pool",
                pump::program_id(),
                pump::POOL_DISCRIMINATOR,
                pump::POOL_DIRECTORY_PREFIX_LEN,
            ),
            (
                "pump_global",
                pump::program_id(),
                pump::GLOBAL_CONFIG_DISCRIMINATOR,
                pump::GLOBAL_CONFIG_PREFIX_LEN,
            ),
            (
                "meteora_pair",
                meteora::program_id(),
                meteora::LB_PAIR_DISCRIMINATOR,
                meteora::LB_PAIR_DIRECTORY_PREFIX_LEN,
            ),
            (
                "meteora_bin_array",
                meteora::program_id(),
                meteora::BIN_ARRAY_DISCRIMINATOR,
                meteora::BIN_ARRAY_PREFIX_LEN,
            ),
            (
                "meteora_bitmap",
                meteora::program_id(),
                meteora::BITMAP_EXTENSION_DISCRIMINATOR,
                meteora::BITMAP_EXTENSION_PREFIX_LEN,
            ),
        ] {
            let filters = vec![name.to_owned()];
            let mut data = vec![0; length];
            data[..8].copy_from_slice(&discriminator);
            let valid = SubscribeUpdateAccount {
                account: Some(SubscribeUpdateAccountInfo {
                    owner: owner.to_bytes().to_vec(),
                    data,
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert!(validate_subscribed_payload(&filters, &valid).is_ok());
            let mut invalid = valid.clone();
            invalid.account.as_mut().unwrap().data.pop();
            assert!(validate_subscribed_payload(&filters, &invalid).is_err());
            let mut invalid = valid.clone();
            invalid.account.as_mut().unwrap().data[0] ^= 1;
            assert!(validate_subscribed_payload(&filters, &invalid).is_err());
            let mut invalid = valid;
            invalid.account.as_mut().unwrap().owner = vec![0; 32];
            assert!(validate_subscribed_payload(&filters, &invalid).is_err());
        }
    }

    #[test]
    fn wire_subscription_stays_broad_when_local_filter_is_targeted() {
        let request = subscription_request(Some(42));
        assert_eq!(request.from_slot, Some(42));
        assert_eq!(request.accounts.len(), 5);
        assert!(request.accounts.contains_key("meteora_bin_array"));
        assert!(request.accounts.contains_key("meteora_bitmap"));
        assert!(request
            .accounts
            .keys()
            .all(|name| !name.starts_with("meteora_support_")));
    }

    #[test]
    fn targeted_local_filter_forwards_static_and_tracked_support_accounts() {
        let tracked = Address::new([7; 32]);
        let untracked = Address::new([8; 32]);
        let filter = LocalAccountFilter::from_plan(&SubscriptionPlan::targeted(1, vec![tracked]));
        let pair = account_snapshot(
            untracked,
            meteora::program_id(),
            meteora::LB_PAIR_DISCRIMINATOR,
        );
        let tracked_array = account_snapshot(
            tracked,
            meteora::program_id(),
            meteora::BIN_ARRAY_DISCRIMINATOR,
        );
        let untracked_array = account_snapshot(
            untracked,
            meteora::program_id(),
            meteora::BIN_ARRAY_DISCRIMINATOR,
        );
        assert_eq!(filter.classify(&pair), AccountDelivery::ForwardStatic);
        assert_eq!(
            filter.classify(&tracked_array),
            AccountDelivery::ForwardSupport
        );
        assert_eq!(
            filter.classify(&untracked_array),
            AccountDelivery::DropUntrackedSupport
        );
    }

    #[test]
    fn broad_local_filter_forwards_all_pinned_support_accounts() {
        let filter = LocalAccountFilter::from_plan(&SubscriptionPlan::bootstrap(0));
        let account = account_snapshot(
            Address::new([8; 32]),
            meteora::program_id(),
            meteora::BITMAP_EXTENSION_DISCRIMINATOR,
        );
        assert_eq!(filter.classify(&account), AccountDelivery::ForwardSupport);
    }

    #[test]
    fn local_filter_replacement_changes_only_support_account_coverage() {
        let first = Address::new([7; 32]);
        let second = Address::new([8; 32]);
        let mut filter = LocalAccountFilter::from_plan(&SubscriptionPlan::bootstrap(0));
        filter.replace(&SubscriptionPlan::targeted(1, vec![first]));
        assert_eq!(filter.support_accounts.len(), 1);
        assert!(filter.support_accounts.contains(&first));
        assert!(!filter.support_accounts.contains(&second));
        assert!(!filter.broad_support_accounts);
        filter.replace(&SubscriptionPlan::targeted(2, vec![second]));
        assert_eq!(filter.support_accounts.len(), 1);
        assert!(!filter.support_accounts.contains(&first));
        assert!(filter.support_accounts.contains(&second));
    }

    #[test]
    fn replay_starts_from_checkpoint_support_but_snapshot_starts_broad() {
        let tracked = Address::new([7; 32]);
        let plan = SubscriptionPlan::targeted(1, vec![tracked]);
        let replay = LocalAccountFilter::for_startup(
            &plan,
            ReplayDecision::Replay {
                from_slot: 40,
                target_slot: 42,
            },
        );
        assert!(!replay.broad_support_accounts);
        assert!(replay.support_accounts.contains(&tracked));

        let snapshot = LocalAccountFilter::for_startup(&plan, ReplayDecision::Snapshot);
        assert!(snapshot.broad_support_accounts);
        assert!(snapshot.support_accounts.is_empty());
    }

    fn account_snapshot(
        address: Address,
        owner: Address,
        discriminator: [u8; 8],
    ) -> AccountSnapshot {
        AccountSnapshot {
            address,
            owner,
            slot: 42,
            local_sequence: 1,
            data: discriminator.to_vec(),
        }
    }

    #[test]
    fn normalizes_account_write_version_as_source_sequence() {
        let update = SubscribeUpdateAccount {
            account: Some(SubscribeUpdateAccountInfo {
                pubkey: vec![1; 32],
                lamports: 0,
                owner: pump::program_id().to_bytes().to_vec(),
                executable: false,
                rent_epoch: 0,
                data: pump::POOL_DISCRIMINATOR.to_vec(),
                write_version: 77,
                txn_signature: None,
            }),
            slot: 42,
            is_startup: false,
        };
        let normalized = normalize_account(update).unwrap();
        assert_eq!(normalized.slot, 42);
        assert_eq!(normalized.local_sequence, 77);
        assert_eq!(normalized.owner, pump::program_id());
    }

    #[test]
    fn drops_provider_overdelivery_outside_pinned_account_schemas() {
        let recognized = account_snapshot(
            Address::new([1; 32]),
            pump::program_id(),
            pump::POOL_DISCRIMINATOR,
        );
        let unrelated = AccountSnapshot {
            data: [9_u8; 8].to_vec(),
            ..recognized.clone()
        };
        let filter = LocalAccountFilter::from_plan(&SubscriptionPlan::bootstrap(0));
        assert_eq!(filter.classify(&recognized), AccountDelivery::ForwardStatic);
        assert_eq!(
            filter.classify(&unrelated),
            AccountDelivery::DropUnsupported
        );
    }

    #[test]
    fn decodes_successful_swap_from_transaction_logs() {
        let pool = Address::new([7; 32]);
        let mut event = vec![0; meteora::SWAP_EVENT_LEN];
        event[..8].copy_from_slice(&meteora::SWAP_EVENT_DISCRIMINATOR);
        event[8..40].copy_from_slice(&pool.to_bytes());
        event[80..88].copy_from_slice(&10_u64.to_le_bytes());
        event[88..96].copy_from_slice(&9_u64.to_le_bytes());
        event[96] = 1;
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: None,
                meta: Some(TransactionStatusMeta {
                    log_messages: vec![
                        format!("Program {} invoke [1]", meteora::program_id()),
                        format!(
                            "Program data: {}",
                            base64::engine::general_purpose::STANDARD.encode(event)
                        ),
                        format!("Program {} success", meteora::program_id()),
                    ],
                    ..TransactionStatusMeta::default()
                }),
                index: 0,
            }),
            slot: 99,
        };
        let normalized = normalize_transaction(&update, Instant::now()).unwrap();
        assert!(normalized.rejected_events.is_empty());
        assert_eq!(normalized.observations.len(), 1);
        assert!(matches!(
            &normalized.observations[0],
            SwapObservation::Meteora { slot: 99, pool: observed, .. } if *observed == pool
        ));
    }

    #[test]
    fn decodes_anchor_self_cpi_swap_from_inner_instruction_data() {
        let pool = Address::new([7; 32]);
        let mut event = vec![0; meteora::SWAP2_EVENT_LEN];
        event[..8].copy_from_slice(&meteora::SWAP2_EVENT_DISCRIMINATOR);
        event[8..40].copy_from_slice(&pool.to_bytes());
        event[80] = 1;
        event[97..105].copy_from_slice(&10_u64.to_le_bytes());
        event[105..113].copy_from_slice(&2_u64.to_le_bytes());
        event[113..121].copy_from_slice(&7_u64.to_le_bytes());
        let encoded_log = base64::engine::general_purpose::STANDARD.encode(&event);
        let instruction_data: Vec<_> = crate::swap_observation::ANCHOR_EVENT_CPI_TAG
            .into_iter()
            .chain(event)
            .collect();
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: Some(Transaction {
                    signatures: Vec::new(),
                    message: Some(Message {
                        header: None,
                        account_keys: vec![Address::new([1; 32]).to_bytes().to_vec()],
                        recent_blockhash: Vec::new(),
                        instructions: Vec::new(),
                        versioned: true,
                        address_table_lookups: Vec::new(),
                    }),
                }),
                meta: Some(TransactionStatusMeta {
                    log_messages: vec![
                        format!("Program {} invoke [1]", meteora::program_id()),
                        format!("Program data: {encoded_log}"),
                        format!("Program {} success", meteora::program_id()),
                    ],
                    inner_instructions: vec![InnerInstructions {
                        index: 0,
                        instructions: vec![InnerInstruction {
                            // Static keys are followed by loaded writable keys.
                            program_id_index: 1,
                            accounts: Vec::new(),
                            data: instruction_data,
                            stack_height: Some(2),
                        }],
                    }],
                    loaded_writable_addresses: vec![meteora::program_id().to_bytes().to_vec()],
                    ..TransactionStatusMeta::default()
                }),
                index: 0,
            }),
            slot: 99,
        };
        let normalized = normalize_transaction(&update, Instant::now()).unwrap();
        // The same Anchor event is present in logs and self-CPI, but is counted once.
        assert!(normalized.rejected_events.is_empty());
        assert_eq!(normalized.observations.len(), 1);
        assert!(matches!(
            &normalized.observations[0],
            SwapObservation::Meteora { slot: 99, pool: observed, .. } if *observed == pool
        ));
    }

    #[test]
    fn self_cpi_prefers_swap2_per_bottom_level_call_without_collapsing_two_calls() {
        let pool = Address::new([7; 32]);
        let actual_call = || InnerInstruction {
            program_id_index: 1,
            accounts: Vec::new(),
            data: vec![9],
            stack_height: Some(2),
        };
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: Some(Transaction {
                    signatures: Vec::new(),
                    message: Some(Message {
                        header: None,
                        account_keys: vec![Address::new([1; 32]).to_bytes().to_vec()],
                        recent_blockhash: Vec::new(),
                        instructions: vec![CompiledInstruction {
                            program_id_index: 0,
                            accounts: Vec::new(),
                            data: Vec::new(),
                        }],
                        versioned: true,
                        address_table_lookups: Vec::new(),
                    }),
                }),
                meta: Some(TransactionStatusMeta {
                    inner_instructions: vec![InnerInstructions {
                        index: 0,
                        instructions: vec![
                            actual_call(),
                            meteora_event_instruction(meteora::MeteoraSwapKind::Swap, pool, 3),
                            meteora_event_instruction(meteora::MeteoraSwapKind::Swap2, pool, 3),
                            actual_call(),
                            meteora_event_instruction(meteora::MeteoraSwapKind::Swap, pool, 3),
                            meteora_event_instruction(meteora::MeteoraSwapKind::Swap2, pool, 3),
                        ],
                    }],
                    loaded_writable_addresses: vec![meteora::program_id().to_bytes().to_vec()],
                    ..TransactionStatusMeta::default()
                }),
                index: 0,
            }),
            slot: 99,
        };
        let normalized = normalize_transaction(&update, Instant::now()).unwrap();
        assert!(normalized.rejected_events.is_empty());
        assert_eq!(normalized.observations.len(), 2);
        assert!(normalized.observations.iter().all(|event| matches!(
            event,
            SwapObservation::Meteora {
                kind: meteora::MeteoraSwapKind::Swap2,
                ..
            }
        )));
    }

    #[test]
    fn failed_transaction_never_produces_swap_observations() {
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: None,
                meta: Some(TransactionStatusMeta {
                    err: Some(TransactionError::default()),
                    log_messages: vec!["Program data: ignored".to_owned()],
                    ..TransactionStatusMeta::default()
                }),
                index: 0,
            }),
            slot: 99,
        };
        assert!(normalize_transaction(&update, Instant::now())
            .unwrap()
            .observations
            .is_empty());
    }

    #[test]
    fn missing_transaction_structure_remains_fail_closed() {
        let update = SubscribeUpdateTransaction {
            transaction: None,
            slot: 99,
        };

        assert!(normalize_transaction(&update, Instant::now()).is_err());
    }

    #[test]
    fn malformed_pump_event_is_rejected_without_dropping_later_valid_event() {
        let pool = Address::new([7; 32]);
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: Some(Transaction {
                    signatures: Vec::new(),
                    message: Some(Message {
                        header: None,
                        account_keys: vec![Address::new([1; 32]).to_bytes().to_vec()],
                        recent_blockhash: Vec::new(),
                        instructions: vec![CompiledInstruction {
                            program_id_index: 0,
                            accounts: Vec::new(),
                            data: Vec::new(),
                        }],
                        versioned: true,
                        address_table_lookups: Vec::new(),
                    }),
                }),
                meta: Some(TransactionStatusMeta {
                    inner_instructions: vec![InnerInstructions {
                        index: 0,
                        instructions: vec![
                            pump_event_instruction(pool, 0, 2),
                            pump_event_instruction(pool, 4, 2),
                        ],
                    }],
                    loaded_writable_addresses: vec![pump::program_id().to_bytes().to_vec()],
                    ..TransactionStatusMeta::default()
                }),
                index: 0,
            }),
            slot: 99,
        };

        let normalized = normalize_transaction(&update, Instant::now()).unwrap();

        assert_eq!(normalized.rejected_events.len(), 1);
        assert_eq!(
            normalized.rejected_events[0],
            FailureDiagnostic {
                stage: FailureStage::TransactionDecode,
                reason: FailureReason::ProtocolDecode,
                grpc_code: None,
                detail: "pump_event_amounts",
                event_source: "anchor_self_cpi",
                payload_shape: "other",
            }
        );
        assert_eq!(normalized.observations.len(), 1);
        assert!(matches!(
            &normalized.observations[0],
            SwapObservation::Pump {
                pool: observed,
                id: crate::swap_observation::SwapEventId {
                    event_ordinal: 1,
                    ..
                },
                ..
            } if *observed == pool
        ));
    }

    #[test]
    fn malformed_pump_self_cpi_retains_valid_log_fallback() {
        let pool = Address::new([7; 32]);
        let valid_event = pump_event_instruction(pool, 4, 2);
        let encoded_log = base64::engine::general_purpose::STANDARD
            .encode(&valid_event.data[ANCHOR_EVENT_CPI_TAG.len()..]);
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: Some(Transaction {
                    signatures: Vec::new(),
                    message: Some(Message {
                        header: None,
                        account_keys: vec![Address::new([1; 32]).to_bytes().to_vec()],
                        recent_blockhash: Vec::new(),
                        instructions: vec![CompiledInstruction {
                            program_id_index: 0,
                            accounts: Vec::new(),
                            data: Vec::new(),
                        }],
                        versioned: true,
                        address_table_lookups: Vec::new(),
                    }),
                }),
                meta: Some(TransactionStatusMeta {
                    log_messages: vec![
                        format!("Program {} invoke [1]", pump::program_id()),
                        format!("Program data: {encoded_log}"),
                        format!("Program {} success", pump::program_id()),
                    ],
                    inner_instructions: vec![InnerInstructions {
                        index: 0,
                        instructions: vec![pump_event_instruction(pool, 0, 2)],
                    }],
                    loaded_writable_addresses: vec![pump::program_id().to_bytes().to_vec()],
                    ..TransactionStatusMeta::default()
                }),
                index: 0,
            }),
            slot: 99,
        };

        let normalized = normalize_transaction(&update, Instant::now()).unwrap();

        assert_eq!(normalized.rejected_events.len(), 1);
        assert_eq!(normalized.observations.len(), 1);
        assert!(matches!(
            &normalized.observations[0],
            SwapObservation::Pump { pool: observed, .. } if *observed == pool
        ));
    }

    #[test]
    fn queue_overflow_is_fail_closed() {
        let (sender, _receiver) = mpsc::channel(1);
        sender
            .try_send(ChainEvent::GapDetected(ContinuityFailure::DeadSlot))
            .unwrap();
        let error = try_emit(
            &sender,
            ChainEvent::GapDetected(ContinuityFailure::QueueOverflow),
        )
        .unwrap_err();
        let error = staged(FailureStage::EventQueue, error);
        assert_eq!(
            diagnose_failure(&error),
            FailureDiagnostic {
                stage: FailureStage::EventQueue,
                reason: FailureReason::LocalQueueOverflow,
                grpc_code: None,
                detail: "queue_full",
                event_source: "none",
                payload_shape: "none",
            }
        );
        assert_eq!(
            continuity_failure_for_error(&error),
            ContinuityFailure::QueueOverflow
        );
    }

    #[test]
    fn grpc_status_is_reduced_to_safe_stage_code_and_reason() {
        let error = staged(
            FailureStage::StreamReceive,
            Status::resource_exhausted("provider-specific private detail"),
        );
        assert_eq!(
            diagnose_failure(&error),
            FailureDiagnostic {
                stage: FailureStage::StreamReceive,
                reason: FailureReason::RemoteRateLimited,
                grpc_code: Some(Code::ResourceExhausted),
                detail: "none",
                event_source: "none",
                payload_shape: "none",
            }
        );
        assert!(!error.to_string().contains("provider-specific"));
    }

    #[test]
    fn transport_shapes_distinguish_http2_keepalive_and_connect_timeout() {
        let http2 = staged(
            FailureStage::StreamReceive,
            Status::internal("h2 protocol error"),
        );
        assert_eq!(
            diagnose_failure(&http2).reason,
            FailureReason::Http2Transport
        );

        let keepalive = staged(FailureStage::KeepaliveSend, anyhow!("request sink closed"));
        assert_eq!(
            diagnose_failure(&keepalive).reason,
            FailureReason::KeepaliveFailure
        );

        let timeout = staged(FailureStage::Connect, anyhow!("operation timed out"));
        assert_eq!(
            diagnose_failure(&timeout).reason,
            FailureReason::ConnectTimeout
        );
    }

    #[test]
    fn protocol_decode_detail_is_typed_and_redacted() {
        let error = staged(
            FailureStage::TransactionDecode,
            meteora::MeteoraDecodeError::ZeroConsumedEventInput,
        );
        assert_eq!(
            diagnose_failure(&error),
            FailureDiagnostic {
                stage: FailureStage::TransactionDecode,
                reason: FailureReason::ProtocolDecode,
                grpc_code: None,
                detail: "meteora_event_zero_consumed_input",
                event_source: "none",
                payload_shape: "none",
            }
        );
    }

    #[test]
    fn dead_slots_and_disconnects_require_continuity_recovery() {
        assert_eq!(
            slot_continuity_failure(SlotStatus::SlotDead as i32),
            Some(ContinuityFailure::DeadSlot)
        );
        assert_eq!(
            slot_continuity_failure(SlotStatus::SlotProcessed as i32),
            None
        );
        assert_eq!(
            continuity_failure_for_error(&anyhow!("stream ended")),
            ContinuityFailure::StreamDisconnected
        );
    }

    #[test]
    fn endpoint_normalization_accepts_host_port_without_exposing_it() {
        assert_eq!(
            normalize_endpoint("grpc.example:443").unwrap(),
            "https://grpc.example:443"
        );
        assert!(normalize_endpoint("ftp://grpc.example").is_err());
    }

    #[test]
    fn replay_requires_the_entire_bounded_interval() {
        let request = ResumeRequest {
            checkpoint_slot: 1_000,
            overlap_slots: 32,
            max_replay_slots: 500,
        };
        assert_eq!(
            decide_replay(request, Some(900), 1_100),
            ReplayDecision::Replay {
                from_slot: 968,
                target_slot: 1_100,
            }
        );
        assert_eq!(
            decide_replay(request, Some(969), 1_100),
            ReplayDecision::Snapshot
        );
        assert_eq!(
            decide_replay(request, Some(900), 1_501),
            ReplayDecision::Snapshot
        );
        assert_eq!(
            decide_replay(request, None, 1_100),
            ReplayDecision::Snapshot
        );
        assert_eq!(
            decide_replay(request, Some(900), 999),
            ReplayDecision::Snapshot
        );
    }

    #[test]
    fn replay_never_admits_historical_swaps_even_after_completion() {
        assert!(!replay_allows_swap(Some(1100), Some(1100), 1102));
        assert!(!replay_allows_swap(None, Some(1100), 1099));
        assert!(!replay_allows_swap(None, Some(1100), 1100));
        assert!(replay_allows_swap(None, Some(1100), 1101));
        assert!(replay_allows_swap(None, None, 100));
    }
}

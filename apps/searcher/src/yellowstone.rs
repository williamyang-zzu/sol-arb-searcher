//! Yellowstone gRPC implementation of the public real-time ingestion boundary.

use std::{collections::HashMap, time::Duration};

use anyhow::{anyhow, bail, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    sync::{mpsc, watch},
    time::{interval, sleep, MissedTickBehavior},
};
use yellowstone_grpc_client::{ClientTlsConfig, GeyserGrpcClient};
use yellowstone_grpc_proto::prelude::{
    subscribe_request_filter_accounts_filter::Filter as AccountFilter,
    subscribe_request_filter_accounts_filter_memcmp::Data as MemcmpData,
    subscribe_update::UpdateOneof, CommitmentLevel, SlotStatus, SubscribeRequest,
    SubscribeRequestAccountsDataSlice, SubscribeRequestFilterAccounts,
    SubscribeRequestFilterAccountsFilter, SubscribeRequestFilterAccountsFilterMemcmp,
    SubscribeRequestFilterSlots, SubscribeRequestPing, SubscribeUpdateAccount,
};

use crate::ingestion::{
    ChainEvent, ContinuityFailure, RealtimeSource, ResumeRequest, StartupMode, SubscriptionPlan,
};

const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);
const MAX_ACCOUNT_PREFIX_LEN: u64 = meteora::SUPPORT_ACCOUNT_PREFIX_LEN as u64;
const SUPPORT_ACCOUNTS_PER_FILTER: usize = 100;
const REPLAY_SETTLE_SLOTS: u64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReplayDecision {
    Snapshot,
    Replay { from_slot: u64, target_slot: u64 },
}

pub struct YellowstoneSource {
    endpoint: String,
    x_token: Option<String>,
    connect_timeout: Duration,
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
            endpoint: normalize_endpoint(endpoint)?,
            x_token,
            connect_timeout,
        })
    }

    #[allow(clippy::too_many_lines)] // Keep one connection's replay and stream state transitions together.
    async fn run_connection(
        &self,
        events: &mpsc::Sender<ChainEvent>,
        slots: &watch::Sender<u64>,
        ready: &watch::Sender<bool>,
        subscriptions: &mut watch::Receiver<SubscriptionPlan>,
        startup_mode: &watch::Sender<StartupMode>,
        resume: Option<ResumeRequest>,
    ) -> Result<()> {
        let mut client = self.connect().await?;
        let mut replay_decision = if let Some(resume) = resume {
            if let (Ok(info), Ok(current)) = (
                client.subscribe_replay_info().await,
                client.get_slot(Some(CommitmentLevel::Processed)).await,
            ) {
                let decision = decide_replay(resume, info.first_available, current.slot);
                tracing::info!(
                    checkpoint_slot = resume.checkpoint_slot,
                    current_slot = current.slot,
                    replay_first_available = info.first_available,
                    decision = ?decision,
                    "Yellowstone replay eligibility evaluated"
                );
                decision
            } else {
                tracing::warn!(
                    checkpoint_slot = resume.checkpoint_slot,
                    "Yellowstone replay capability lookup unavailable; snapshot fallback selected"
                );
                ReplayDecision::Snapshot
            }
        } else {
            ReplayDecision::Snapshot
        };
        let initial_plan = subscriptions.borrow_and_update().clone();
        let requested_from_slot = match replay_decision {
            ReplayDecision::Snapshot => None,
            ReplayDecision::Replay { from_slot, .. } => Some(from_slot),
        };
        let subscription = client
            .subscribe_with_request(Some(subscription_request(
                &initial_plan,
                requested_from_slot,
            )))
            .await;
        let (mut request_sink, mut stream) = match subscription {
            Ok(subscription) => subscription,
            Err(_) if matches!(replay_decision, ReplayDecision::Replay { .. }) => {
                replay_decision = ReplayDecision::Snapshot;
                let mut fallback_client = self.connect().await?;
                fallback_client
                    .subscribe_with_request(Some(subscription_request(&initial_plan, None)))
                    .await
                    .context("Yellowstone snapshot-mode subscription rejected")?
            }
            Err(error) => return Err(error).context("Yellowstone subscription rejected"),
        };
        startup_mode.send_replace(match replay_decision {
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
        });
        ready.send_replace(true);

        let mut replay_target = match replay_decision {
            ReplayDecision::Replay { target_slot, .. } => Some(target_slot),
            ReplayDecision::Snapshot => None,
        };

        let mut keepalive = interval(KEEPALIVE_INTERVAL);
        keepalive.set_missed_tick_behavior(MissedTickBehavior::Delay);
        keepalive.tick().await;
        loop {
            tokio::select! {
                changed = subscriptions.changed() => {
                    changed.context("Yellowstone subscription plan channel closed")?;
                    let plan = subscriptions.borrow_and_update().clone();
                    request_sink
                        .send(subscription_request(&plan, None))
                        .await
                        .context("Yellowstone subscription replacement failed")?;
                    tracing::info!(
                        generation = plan.generation,
                        support_accounts = plan.support_accounts.len(),
                        broad_support_accounts = plan.broad_support_accounts,
                        "Yellowstone account subscription replaced"
                    );
                }
                _ = keepalive.tick() => {
                    request_sink
                        .send(ping_request())
                        .await
                        .context("Yellowstone keepalive send failed")?;
                }
                update = stream.next() => {
                    let update = update
                        .ok_or_else(|| anyhow!("Yellowstone stream ended"))?
                        .context("Yellowstone stream status failure")?;
                    match update.update_oneof {
                        Some(UpdateOneof::Account(account)) => {
                            let account = normalize_account(account)?;
                            if supported_account_envelope(&account) {
                                try_emit(events, ChainEvent::Account(account))?;
                            }
                        }
                        Some(UpdateOneof::Slot(slot)) => {
                            if let Some(failure) = slot_continuity_failure(slot.status) {
                                try_emit(
                                    events,
                                    ChainEvent::GapDetected(failure),
                                )?;
                            } else {
                                slots.send_if_modified(|current| {
                                    if slot.slot > *current {
                                        *current = slot.slot;
                                        true
                                    } else {
                                        false
                                    }
                                });
                                if replay_target.is_some_and(|target| {
                                    slot.slot >= target.saturating_add(REPLAY_SETTLE_SLOTS)
                                }) {
                                    let target_slot = replay_target
                                        .take()
                                        .expect("checked replay target must be present");
                                    try_emit(
                                        events,
                                        ChainEvent::ReplayComplete { target_slot },
                                    )?;
                                }
                            }
                        }
                        Some(UpdateOneof::Ping(_)) => {
                            request_sink
                                .send(ping_request())
                                .await
                                .context("Yellowstone ping response failed")?;
                        }
                        // Program-wide transaction feeds are intentionally not part of the
                        // state queue until a route-aware, independently bounded consumer exists.
                        Some(_) | None => {}
                    }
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
        slots: watch::Sender<u64>,
        ready: watch::Sender<bool>,
        mut subscriptions: watch::Receiver<SubscriptionPlan>,
        startup_mode: watch::Sender<StartupMode>,
        mut resume: Option<ResumeRequest>,
    ) -> Result<()> {
        let mut reconnect_delay = Duration::from_millis(250);
        loop {
            ready.send_replace(false);
            startup_mode.send_replace(StartupMode::Pending);
            if let Err(error) = self
                .run_connection(
                    &events,
                    &slots,
                    &ready,
                    &mut subscriptions,
                    &startup_mode,
                    resume,
                )
                .await
            {
                if *startup_mode.borrow() != StartupMode::Pending {
                    resume = None;
                }
                ready.send_replace(false);
                tracing::warn!(
                    error_class = classify_error(&error),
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
fn subscription_request(plan: &SubscriptionPlan, from_slot: Option<u64>) -> SubscribeRequest {
    let mut accounts = HashMap::from([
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
    ]);
    if plan.broad_support_accounts {
        accounts.extend([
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
    } else {
        for (index, addresses) in plan
            .support_accounts
            .chunks(SUPPORT_ACCOUNTS_PER_FILTER)
            .enumerate()
        {
            accounts.insert(
                format!("meteora_support_{index}"),
                exact_account_subscription(addresses),
            );
        }
    }
    SubscribeRequest {
        accounts,
        slots: HashMap::from([(
            "slots".to_owned(),
            SubscribeRequestFilterSlots {
                filter_by_commitment: Some(false),
                interslot_updates: Some(false),
            },
        )]),
        transactions: HashMap::new(),
        transactions_status: HashMap::new(),
        blocks: HashMap::new(),
        blocks_meta: HashMap::new(),
        entry: HashMap::new(),
        commitment: Some(CommitmentLevel::Processed as i32),
        accounts_data_slice: vec![SubscribeRequestAccountsDataSlice {
            offset: 0,
            length: MAX_ACCOUNT_PREFIX_LEN,
        }],
        ping: None,
        from_slot,
    }
}

fn exact_account_subscription(addresses: &[Address]) -> SubscribeRequestFilterAccounts {
    SubscribeRequestFilterAccounts {
        account: addresses.iter().map(ToString::to_string).collect(),
        owner: Vec::new(),
        filters: Vec::new(),
        nonempty_txn_signature: None,
    }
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

#[cfg(test)]
fn normalize_transaction(
    filters: &[String],
    update: &yellowstone_grpc_proto::prelude::SubscribeUpdateTransaction,
) -> Result<Vec<ChainEvent>> {
    let info = update
        .transaction
        .as_ref()
        .ok_or_else(|| anyhow!("Yellowstone transaction update is missing transaction data"))?;
    let signature = bs58::encode(&info.signature).into_string();
    let message = info
        .transaction
        .as_ref()
        .and_then(|transaction| transaction.message.as_ref());
    let has_program = |program: Address, filter: &str| {
        filters.iter().any(|value| value == filter)
            || message.is_some_and(|message| {
                message
                    .account_keys
                    .iter()
                    .any(|key| key.as_slice() == program.to_bytes())
            })
    };
    let mut events = Vec::with_capacity(2);
    if has_program(pump::program_id(), "pump_activity") {
        events.push(ChainEvent::Activity {
            slot: update.slot,
            signature: signature.clone(),
            program: pump::program_id(),
        });
    }
    if has_program(meteora::program_id(), "meteora_activity") {
        events.push(ChainEvent::Activity {
            slot: update.slot,
            signature,
            program: meteora::program_id(),
        });
    }
    Ok(events)
}

fn parse_address(bytes: &[u8], field: &str) -> Result<Address> {
    let value: [u8; 32] = bytes
        .try_into()
        .with_context(|| format!("Yellowstone {field} must contain 32 bytes"))?;
    Ok(Address::new(value))
}

fn try_emit(sender: &mpsc::Sender<ChainEvent>, event: ChainEvent) -> Result<()> {
    sender.try_send(event).map_err(|error| match error {
        mpsc::error::TrySendError::Full(_) => anyhow!("normalized event queue overflow"),
        mpsc::error::TrySendError::Closed(_) => anyhow!("normalized event receiver closed"),
    })
}

fn supported_account_envelope(account: &AccountSnapshot) -> bool {
    let discriminator = account.data.get(..8);
    if account.owner == pump::program_id() {
        discriminator == Some(pump::POOL_DISCRIMINATOR.as_slice())
            || discriminator == Some(pump::GLOBAL_CONFIG_DISCRIMINATOR.as_slice())
    } else if account.owner == meteora::program_id() {
        discriminator == Some(meteora::LB_PAIR_DISCRIMINATOR.as_slice())
            || discriminator == Some(meteora::BIN_ARRAY_DISCRIMINATOR.as_slice())
            || discriminator == Some(meteora::BITMAP_EXTENSION_DISCRIMINATOR.as_slice())
    } else {
        false
    }
}

fn classify_error(error: &anyhow::Error) -> &'static str {
    match error.root_cause().to_string().as_str() {
        "normalized event queue overflow" => "queue_overflow",
        "normalized event receiver closed" => "receiver_closed",
        _ => "transport_or_protocol",
    }
}

fn slot_continuity_failure(status: i32) -> Option<ContinuityFailure> {
    (status == SlotStatus::SlotDead as i32).then_some(ContinuityFailure::DeadSlot)
}

fn continuity_failure_for_error(error: &anyhow::Error) -> ContinuityFailure {
    if classify_error(error) == "queue_overflow" {
        ContinuityFailure::QueueOverflow
    } else {
        ContinuityFailure::StreamDisconnected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yellowstone_grpc_proto::prelude::{
        Message, SubscribeUpdateAccountInfo, SubscribeUpdateTransaction,
        SubscribeUpdateTransactionInfo, Transaction,
    };

    #[test]
    fn builds_pinned_static_subscription() {
        let request = subscription_request(&SubscriptionPlan::bootstrap(0), None);
        assert_eq!(request.accounts.len(), 5);
        assert!(request.transactions.is_empty());
        assert_eq!(request.slots.len(), 1);
        assert_eq!(
            request.accounts_data_slice[0].length,
            MAX_ACCOUNT_PREFIX_LEN
        );
        assert!(request.accounts.contains_key("pump_pool"));
        assert!(request.accounts.contains_key("meteora_pair"));
    }

    #[test]
    fn targeted_support_subscription_is_canonical_and_chunked() {
        let addresses = (0_u8..=100)
            .map(|byte| Address::new([byte; 32]))
            .chain(std::iter::once(Address::new([0; 32])))
            .collect();
        let plan = SubscriptionPlan::targeted(1, addresses);
        let request = subscription_request(&plan, Some(42));
        assert_eq!(request.from_slot, Some(42));
        assert_eq!(request.accounts.len(), 5);
        assert!(!request.accounts.contains_key("meteora_bin_array"));
        assert!(!request.accounts.contains_key("meteora_bitmap"));
        assert_eq!(request.accounts["meteora_support_0"].account.len(), 100);
        assert_eq!(request.accounts["meteora_support_1"].account.len(), 1);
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
        let recognized = AccountSnapshot {
            address: Address::new([1; 32]),
            owner: pump::program_id(),
            slot: 42,
            local_sequence: 1,
            data: pump::POOL_DISCRIMINATOR.to_vec(),
        };
        let unrelated = AccountSnapshot {
            data: [9_u8; 8].to_vec(),
            ..recognized.clone()
        };
        assert!(supported_account_envelope(&recognized));
        assert!(!supported_account_envelope(&unrelated));
    }

    #[test]
    fn detects_activity_from_transaction_message_without_filter_labels() {
        let update = SubscribeUpdateTransaction {
            transaction: Some(SubscribeUpdateTransactionInfo {
                signature: vec![9; 64],
                is_vote: false,
                transaction: Some(Transaction {
                    signatures: Vec::new(),
                    message: Some(Message {
                        header: None,
                        account_keys: vec![meteora::program_id().to_bytes().to_vec()],
                        recent_blockhash: Vec::new(),
                        instructions: Vec::new(),
                        versioned: false,
                        address_table_lookups: Vec::new(),
                    }),
                }),
                meta: None,
                index: 0,
            }),
            slot: 99,
        };
        let events = normalize_transaction(&[], &update).unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(
            &events[0],
            ChainEvent::Activity { slot: 99, program, .. } if *program == meteora::program_id()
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
        assert_eq!(classify_error(&error), "queue_overflow");
        assert_eq!(
            continuity_failure_for_error(&error),
            ContinuityFailure::QueueOverflow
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
}

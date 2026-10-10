//! Read-only capability probe for a Yellowstone gRPC provider.
//!
//! The probe reports only aggregate capabilities and counters. It never emits
//! the configured endpoint, authorization token, account addresses, or
//! transaction signatures.

use std::{collections::HashMap, env, time::Duration};

use anyhow::{bail, Context, Result};
use arb_protocol_adapters::{meteora, pump};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::time::{sleep_until, timeout_at, Instant};
use yellowstone_grpc_client::{ClientTlsConfig, GeyserGrpcClient};
use yellowstone_grpc_proto::prelude::{
    subscribe_request_filter_accounts_filter::Filter as AccountFilter,
    subscribe_request_filter_accounts_filter_memcmp::Data as MemcmpData,
    subscribe_update::UpdateOneof, CommitmentLevel, SlotStatus, SubscribeRequest,
    SubscribeRequestAccountsDataSlice, SubscribeRequestFilterAccounts,
    SubscribeRequestFilterAccountsFilter, SubscribeRequestFilterAccountsFilterMemcmp,
    SubscribeRequestFilterSlots, SubscribeRequestFilterTransactions,
};

const DEFAULT_PROBE_SECS: u64 = 20;
const REPLAY_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Default, Serialize)]
struct StreamCounters {
    accounts: u64,
    slots: u64,
    completed_slots: u64,
    transactions: u64,
    pings: u64,
    pongs: u64,
    unknown: u64,
    highest_slot: u64,
    static_account_updates: u64,
    valid_static_payloads: u64,
    invalid_static_payloads: u64,
}

#[derive(Debug, Default, Serialize)]
struct ProbeReport {
    production_subscription: bool,
    provider_head_slot: Option<u64>,
    stream_lag_slots: Option<u64>,
    health: Capability,
    ping: Capability,
    version: Capability,
    get_slot: Capability,
    replay_info: Capability,
    replay_first_available: Option<u64>,
    stream_opened: Capability,
    dynamic_filter_sent: Capability,
    dynamic_filter_observed: Capability,
    from_slot_accepted: Capability,
    replay_event_observed: Capability,
    replay_completed_fence_observed: Capability,
    counters: StreamCounters,
    core_streams_observed: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Capability {
    Supported,
    Unsupported,
    #[default]
    NotTested,
}

impl From<bool> for Capability {
    fn from(value: bool) -> Self {
        if value {
            Self::Supported
        } else {
            Self::Unsupported
        }
    }
}

#[tokio::main]
#[allow(clippy::too_many_lines)] // Keep the one-shot capability sequence auditable in one path.
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let endpoint = required("SEARCHER_GRPC_URL")?;
    let token = env::var("SEARCHER_GRPC_X_TOKEN")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let probe_secs = parse_u64("SEARCHER_GRPC_PROBE_SECS", DEFAULT_PROBE_SECS)?;
    let production_subscription =
        env::var("SEARCHER_GRPC_PROBE_PRODUCTION").as_deref() == Ok("true");
    let replay_timeout = if production_subscription {
        let milliseconds = parse_u64("SEARCHER_RUNTIME_REPLAY_TIMEOUT_MS", 30_000)?;
        if !(1..=120_000).contains(&milliseconds) {
            bail!("SEARCHER_RUNTIME_REPLAY_TIMEOUT_MS must be between 1 and 120000");
        }
        Duration::from_millis(milliseconds)
    } else {
        REPLAY_TIMEOUT
    };
    if !(4..=120).contains(&probe_secs) {
        bail!("SEARCHER_GRPC_PROBE_SECS must be between 4 and 120");
    }

    let mut client = connect(endpoint.clone(), token.clone()).await?;
    let mut report = ProbeReport {
        production_subscription,
        health: client.health_check().await.is_ok().into(),
        ping: client.ping(1).await.is_ok().into(),
        version: client.get_version().await.is_ok().into(),
        ..ProbeReport::default()
    };
    let current_slot = if let Ok(response) = client.get_slot(Some(CommitmentLevel::Processed)).await
    {
        report.get_slot = Capability::Supported;
        Some(response.slot)
    } else {
        report.get_slot = Capability::Unsupported;
        None
    };
    if let Ok(response) = client.subscribe_replay_info().await {
        report.replay_info = Capability::Supported;
        report.replay_first_available = response.first_available;
    } else {
        report.replay_info = Capability::Unsupported;
    }

    let Ok((mut request_sink, mut stream)) = client
        .subscribe_with_request(Some(if production_subscription {
            sol_arb_searcher::yellowstone::subscription_request(None)
        } else {
            subscription_request(Protocol::Pump, None)
        }))
        .await
    else {
        report.stream_opened = Capability::Unsupported;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    };
    report.stream_opened = Capability::Supported;

    let started = Instant::now();
    let dynamic_at = started + Duration::from_secs(probe_secs / 2);
    let deadline = started + Duration::from_secs(probe_secs);
    let mut dynamic_sleep = Box::pin(sleep_until(dynamic_at));
    let mut deadline_sleep = Box::pin(sleep_until(deadline));

    loop {
        tokio::select! {
            () = &mut dynamic_sleep, if !production_subscription && report.dynamic_filter_sent != Capability::Supported => {
                if request_sink
                    .send(subscription_request(Protocol::Meteora, None))
                    .await
                    .is_ok()
                {
                    report.dynamic_filter_sent = Capability::Supported;
                } else {
                    report.dynamic_filter_sent = Capability::Unsupported;
                    break;
                }
            }
            () = &mut deadline_sleep => break,
            update = stream.next() => {
                let Some(update) = update else {
                    break;
                };
                let Ok(update) = update else {
                    break;
                };
                if report.dynamic_filter_sent == Capability::Supported
                    && (update.filters.iter().any(|filter| filter.starts_with("meteora_"))
                        || is_meteora_update(update.update_oneof.as_ref()))
                {
                    report.dynamic_filter_observed = Capability::Supported;
                }
                observe_update(update.update_oneof.as_ref(), &mut report.counters);
                if let Some(UpdateOneof::Account(account)) = update.update_oneof.as_ref() {
                    if update.filters.iter().any(|filter| matches!(filter.as_str(), "pump_pool" | "pump_global" | "meteora_pair")) {
                        report.counters.static_account_updates += 1;
                        if sol_arb_searcher::yellowstone::validate_subscribed_payload(&update.filters, account).is_ok() {
                            report.counters.valid_static_payloads += 1;
                        } else {report.counters.invalid_static_payloads += 1;}
                    }
                }
            }
        }
    }

    let current_slot = if current_slot.is_some() {
        client
            .get_slot(Some(CommitmentLevel::Processed))
            .await
            .ok()
            .map(|response| response.slot)
    } else {
        None
    };
    if let Ok(response) = client.subscribe_replay_info().await {
        report.replay_first_available = response.first_available;
    }
    report.provider_head_slot = current_slot;
    report.stream_lag_slots =
        current_slot.map(|head| head.saturating_sub(report.counters.highest_slot));
    if let Some(current_slot) = current_slot {
        let requested_slot = current_slot.saturating_sub(32);
        if report
            .replay_first_available
            .is_some_and(|first| first <= requested_slot)
        {
            let mut replay_client = connect(endpoint, token).await?;
            if let Ok((_sink, mut replay_stream)) = replay_client
                .subscribe_with_request(Some(if production_subscription {
                    sol_arb_searcher::yellowstone::subscription_request(Some(requested_slot))
                } else {
                    subscription_request(Protocol::Pump, Some(requested_slot))
                }))
                .await
            {
                report.from_slot_accepted = Capability::Supported;
                let replay_deadline = Instant::now() + replay_timeout;
                loop {
                    if let Ok(Some(Ok(update))) =
                        timeout_at(replay_deadline, replay_stream.next()).await
                    {
                        let Some(slot) = update_slot(update.update_oneof.as_ref()) else {
                            continue;
                        };
                        if slot >= requested_slot && slot <= current_slot {
                            report.replay_event_observed = Capability::Supported;
                        }
                        if matches!(update.update_oneof.as_ref(), Some(UpdateOneof::Slot(update))
                            if update.status == SlotStatus::SlotCompleted as i32 && update.slot >= current_slot.saturating_add(2))
                        {
                            report.replay_completed_fence_observed = Capability::Supported;
                        }
                        if report.replay_event_observed == Capability::Supported
                            && report.replay_completed_fence_observed == Capability::Supported
                        {
                            break;
                        }
                    } else {
                        if report.replay_event_observed != Capability::Supported {
                            report.replay_event_observed = Capability::Unsupported;
                        }
                        if report.replay_completed_fence_observed != Capability::Supported {
                            report.replay_completed_fence_observed = Capability::Unsupported;
                        }
                        break;
                    }
                }
            } else {
                report.from_slot_accepted = Capability::Unsupported;
            }
        }
    }

    report.core_streams_observed = report.counters.accounts > 0
        && report.counters.slots > 0
        && report.counters.transactions > 0;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[derive(Clone, Copy)]
enum Protocol {
    Pump,
    Meteora,
}

#[allow(clippy::zero_sized_map_values)] // Generated protobuf maps use empty message values.
fn subscription_request(protocol: Protocol, from_slot: Option<u64>) -> SubscribeRequest {
    let (prefix, owner, discriminator) = match protocol {
        Protocol::Pump => ("pump", pump::program_id(), pump::POOL_DISCRIMINATOR),
        Protocol::Meteora => (
            "meteora",
            meteora::program_id(),
            meteora::LB_PAIR_DISCRIMINATOR,
        ),
    };
    let account_filter = SubscribeRequestFilterAccountsFilter {
        filter: Some(AccountFilter::Memcmp(
            SubscribeRequestFilterAccountsFilterMemcmp {
                offset: 0,
                data: Some(MemcmpData::Bytes(discriminator.to_vec())),
            },
        )),
    };
    SubscribeRequest {
        accounts: HashMap::from([(
            format!("{prefix}_accounts"),
            SubscribeRequestFilterAccounts {
                account: Vec::new(),
                owner: vec![owner.to_string()],
                filters: vec![account_filter],
                nonempty_txn_signature: None,
            },
        )]),
        slots: HashMap::from([(
            "slots".to_owned(),
            SubscribeRequestFilterSlots {
                filter_by_commitment: Some(false),
                interslot_updates: Some(true),
            },
        )]),
        transactions: HashMap::from([(
            format!("{prefix}_transactions"),
            SubscribeRequestFilterTransactions {
                vote: Some(false),
                failed: None,
                signature: None,
                account_include: vec![owner.to_string()],
                account_exclude: Vec::new(),
                account_required: Vec::new(),
            },
        )]),
        transactions_status: HashMap::new(),
        blocks: HashMap::new(),
        blocks_meta: HashMap::new(),
        entry: HashMap::new(),
        commitment: Some(CommitmentLevel::Processed as i32),
        accounts_data_slice: vec![SubscribeRequestAccountsDataSlice {
            offset: 0,
            length: 8,
        }],
        ping: None,
        from_slot,
    }
}

fn observe_update(update: Option<&UpdateOneof>, counters: &mut StreamCounters) {
    let slot = update_slot(update);
    if let Some(slot) = slot {
        counters.highest_slot = counters.highest_slot.max(slot);
    }
    match update {
        Some(UpdateOneof::Account(_)) => counters.accounts = counters.accounts.saturating_add(1),
        Some(UpdateOneof::Slot(update)) => {
            counters.slots = counters.slots.saturating_add(1);
            if update.status == SlotStatus::SlotCompleted as i32 {
                counters.completed_slots = counters.completed_slots.saturating_add(1);
            }
        }
        Some(UpdateOneof::Transaction(_)) => {
            counters.transactions = counters.transactions.saturating_add(1);
        }
        Some(UpdateOneof::Ping(_)) => counters.pings = counters.pings.saturating_add(1),
        Some(UpdateOneof::Pong(_)) => counters.pongs = counters.pongs.saturating_add(1),
        Some(_) | None => counters.unknown = counters.unknown.saturating_add(1),
    }
}

fn update_slot(update: Option<&UpdateOneof>) -> Option<u64> {
    match update {
        Some(UpdateOneof::Account(update)) => Some(update.slot),
        Some(UpdateOneof::Slot(update)) => Some(update.slot),
        Some(UpdateOneof::Transaction(update)) => Some(update.slot),
        Some(UpdateOneof::TransactionStatus(update)) => Some(update.slot),
        Some(UpdateOneof::Block(update)) => Some(update.slot),
        Some(UpdateOneof::BlockMeta(update)) => Some(update.slot),
        Some(UpdateOneof::Entry(update)) => Some(update.slot),
        Some(UpdateOneof::Ping(_) | UpdateOneof::Pong(_)) | None => None,
    }
}

fn is_meteora_update(update: Option<&UpdateOneof>) -> bool {
    match update {
        Some(UpdateOneof::Account(update)) => update.account.as_ref().is_some_and(|account| {
            account.owner == meteora::program_id().to_bytes()
                && account.data.as_slice() == meteora::LB_PAIR_DISCRIMINATOR
        }),
        Some(UpdateOneof::Transaction(update)) => update
            .transaction
            .as_ref()
            .and_then(|info| info.transaction.as_ref())
            .and_then(|transaction| transaction.message.as_ref())
            .is_some_and(|message| {
                message
                    .account_keys
                    .iter()
                    .any(|key| key.as_slice() == meteora::program_id().to_bytes())
            }),
        _ => false,
    }
}

async fn connect(
    endpoint: String,
    token: Option<String>,
) -> Result<yellowstone_grpc_client::GeyserGrpcClient<impl tonic::service::Interceptor>> {
    GeyserGrpcClient::build_from_shared(endpoint)
        .map_err(|_| anyhow::anyhow!("invalid configured Yellowstone endpoint [redacted]"))?
        .x_token(token)
        .map_err(|_| anyhow::anyhow!("invalid Yellowstone authorization token [redacted]"))?
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(10))
        .tcp_nodelay(true)
        .http2_keep_alive_interval(Duration::from_secs(10))
        .keep_alive_while_idle(true)
        .tls_config(ClientTlsConfig::new().with_native_roots())
        .map_err(|_| anyhow::anyhow!("failed to configure Yellowstone TLS"))?
        .connect()
        .await
        .map_err(|_| anyhow::anyhow!("Yellowstone connection failed [details redacted]"))
}

fn required(name: &'static str) -> Result<String> {
    env::var(name).with_context(|| format!("missing required environment variable {name}"))
}

fn parse_u64(name: &'static str, default: u64) -> Result<u64> {
    env::var(name).ok().map_or(Ok(default), |value| {
        value
            .parse()
            .with_context(|| format!("invalid value for {name}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_filters_are_narrow_and_replaceable() {
        let pump_request = subscription_request(Protocol::Pump, None);
        assert_eq!(pump_request.accounts.len(), 1);
        assert_eq!(pump_request.transactions.len(), 1);
        assert_eq!(pump_request.slots.len(), 1);
        assert!(pump_request.accounts.contains_key("pump_accounts"));
        assert!(pump_request.transactions.contains_key("pump_transactions"));

        let meteora_request = subscription_request(Protocol::Meteora, Some(42));
        assert!(meteora_request.accounts.contains_key("meteora_accounts"));
        assert!(meteora_request
            .transactions
            .contains_key("meteora_transactions"));
        assert_eq!(meteora_request.from_slot, Some(42));
        assert_eq!(meteora_request.accounts_data_slice[0].length, 8);
    }

    #[test]
    fn report_schema_contains_only_aggregate_capabilities() {
        let encoded = serde_json::to_string(&ProbeReport::default()).unwrap();
        assert!(encoded.contains("core_streams_observed"));
        assert!(!encoded.contains("endpoint"));
        assert!(!encoded.contains("token"));
        assert!(!encoded.contains("signature"));
        assert!(!encoded.contains("account_address"));
    }

    #[test]
    fn dynamic_filter_observation_uses_public_account_envelope() {
        use yellowstone_grpc_proto::prelude::{SubscribeUpdateAccount, SubscribeUpdateAccountInfo};

        let update = UpdateOneof::Account(SubscribeUpdateAccount {
            account: Some(SubscribeUpdateAccountInfo {
                pubkey: vec![0; 32],
                lamports: 0,
                owner: meteora::program_id().to_bytes().to_vec(),
                executable: false,
                rent_epoch: 0,
                data: meteora::LB_PAIR_DISCRIMINATOR.to_vec(),
                write_version: 1,
                txn_signature: None,
            }),
            slot: 42,
            is_startup: false,
        });
        assert!(is_meteora_update(Some(&update)));
    }
}

//! Controlled transport acceptance; no runtime configuration or external RPC.
use super::*;
use futures_util::{stream, Stream};
use std::{
    pin::Pin,
    sync::{Arc, Mutex},
};
use tonic::{Request, Response, Streaming};
use yellowstone_grpc_proto::{
    geyser::geyser_server::{Geyser, GeyserServer},
    prelude::*,
};

#[derive(Clone, Copy)]
enum Scenario {
    Replay,
    Unsupported,
    RetentionGap,
    RejectedSubscription,
    Timeout,
    DeadSlot,
    EmptyAccountPayload,
}

#[derive(Clone)]
struct Provider {
    scenario: Scenario,
    requests: Arc<Mutex<Vec<Option<u64>>>>,
    fail_first: Arc<tokio::sync::Notify>,
}

fn completed(slot: u64, status: SlotStatus) -> SubscribeUpdate {
    SubscribeUpdate {
        update_oneof: Some(UpdateOneof::Slot(SubscribeUpdateSlot {
            slot,
            parent: Some(slot.saturating_sub(1)),
            status: status as i32,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn account_update(slot: u64) -> SubscribeUpdate {
    let mut data = vec![0; pump::POOL_PREFIX_LEN];
    data[..8].copy_from_slice(&pump::POOL_DISCRIMINATOR);
    SubscribeUpdate {
        filters: vec!["pump_pool".to_owned()],
        update_oneof: Some(UpdateOneof::Account(SubscribeUpdateAccount {
            account: Some(SubscribeUpdateAccountInfo {
                pubkey: vec![1; 32],
                owner: pump::program_id().to_bytes().to_vec(),
                data,
                write_version: slot,
                ..Default::default()
            }),
            slot,
            ..Default::default()
        })),
        ..Default::default()
    }
}

#[tonic::async_trait]
impl Geyser for Provider {
    type SubscribeStream =
        Pin<Box<dyn Stream<Item = std::result::Result<SubscribeUpdate, Status>> + Send>>;

    async fn subscribe(
        &self,
        request: Request<Streaming<SubscribeRequest>>,
    ) -> std::result::Result<Response<Self::SubscribeStream>, Status> {
        let first = request
            .into_inner()
            .message()
            .await?
            .ok_or_else(|| Status::invalid_argument("missing request"))?;
        assert_eq!(first.slots["slots"].interslot_updates, Some(true));
        let attempt = {
            let mut requests = self.requests.lock().unwrap();
            requests.push(first.from_slot);
            requests.len()
        };
        if first.from_slot.is_some() && matches!(self.scenario, Scenario::RejectedSubscription) {
            return Err(Status::out_of_range("controlled replay rejection"));
        }
        let output: Self::SubscribeStream = if attempt == 1 {
            let fail = self.fail_first.clone();
            let scenario = self.scenario;
            Box::pin(
                stream::iter([
                    Ok(account_update(1000)),
                    Ok(completed(1000, SlotStatus::SlotCompleted)),
                ])
                .chain(stream::once(async move {
                    fail.notified().await;
                    if matches!(scenario, Scenario::DeadSlot) {
                        Ok(completed(1001, SlotStatus::SlotDead))
                    } else if matches!(scenario, Scenario::EmptyAccountPayload) {
                        let mut update = account_update(1001);
                        update.filters = vec!["pump_pool".to_owned()];
                        if let Some(UpdateOneof::Account(account)) = update.update_oneof.as_mut() {
                            account.account.as_mut().unwrap().data.clear();
                        }
                        Ok(update)
                    } else {
                        Err(Status::unavailable("controlled transport disconnect"))
                    }
                }))
                .chain(stream::pending()),
            )
        } else if first.from_slot.is_some() && !matches!(self.scenario, Scenario::Timeout) {
            Box::pin(
                stream::iter([
                    Ok(account_update(1100)),
                    Ok(completed(1102, SlotStatus::SlotCompleted)),
                ])
                .chain(stream::pending()),
            )
        } else {
            Box::pin(stream::pending())
        };
        Ok(Response::new(output))
    }

    async fn subscribe_replay_info(
        &self,
        _: Request<SubscribeReplayInfoRequest>,
    ) -> std::result::Result<Response<SubscribeReplayInfoResponse>, Status> {
        if matches!(self.scenario, Scenario::Unsupported) {
            return Err(Status::unimplemented("replay unavailable"));
        }
        Ok(Response::new(SubscribeReplayInfoResponse {
            first_available: Some(if matches!(self.scenario, Scenario::RetentionGap) {
                969
            } else {
                900
            }),
        }))
    }
    async fn get_slot(
        &self,
        _: Request<GetSlotRequest>,
    ) -> std::result::Result<Response<GetSlotResponse>, Status> {
        Ok(Response::new(GetSlotResponse { slot: 1100 }))
    }
    async fn ping(
        &self,
        _: Request<PingRequest>,
    ) -> std::result::Result<Response<PongResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_latest_blockhash(
        &self,
        _: Request<GetLatestBlockhashRequest>,
    ) -> std::result::Result<Response<GetLatestBlockhashResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_block_height(
        &self,
        _: Request<GetBlockHeightRequest>,
    ) -> std::result::Result<Response<GetBlockHeightResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn is_blockhash_valid(
        &self,
        _: Request<IsBlockhashValidRequest>,
    ) -> std::result::Result<Response<IsBlockhashValidResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_version(
        &self,
        _: Request<GetVersionRequest>,
    ) -> std::result::Result<Response<GetVersionResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
}

#[allow(clippy::too_many_lines)] // One bounded transport scenario owns setup, assertions and cleanup.
async fn exercise(scenario: Scenario) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let provider = Provider {
        scenario,
        requests: Arc::new(Mutex::new(Vec::new())),
        fail_first: Arc::new(tokio::sync::Notify::new()),
    };
    let incoming = stream::unfold(listener, |listener| async {
        Some((listener.accept().await.map(|(socket, _)| socket), listener))
    });
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(provider.clone()))
            .serve_with_incoming(incoming),
    );
    let (cursor_sender, cursor_receiver) = watch::channel(None);
    let (epoch_sender, _) = watch::channel(0);
    let source = YellowstoneSource::new(&format!("http://{address}"), None, Duration::from_secs(2))
        .unwrap()
        .with_runtime_replay(
            cursor_receiver,
            epoch_sender,
            32,
            4096,
            Duration::from_millis(100),
        );
    let (events, mut received) = mpsc::channel(32);
    let (swaps, _swap_receiver) = mpsc::channel(32);
    let (slots, _slot_receiver) = watch::channel(0);
    let (ready, _ready_receiver) = watch::channel(false);
    let (_plans, subscriptions) = watch::channel(SubscriptionPlan::targeted(0, Vec::new()));
    let (startup, _startup_receiver) = watch::channel(StartupMode::Pending);
    let task = tokio::spawn(async move {
        source
            .run(events, swaps, slots, ready, subscriptions, startup, None)
            .await
    });
    let result = tokio::time::timeout(Duration::from_secs(8), async {
        assert!(matches!(
            received.recv().await,
            Some(ChainEvent::ConnectionStarted {
                connection_id: 1,
                mode: StartupMode::Snapshot
            })
        ));
        assert!(matches!(
            received.recv().await,
            Some(ChainEvent::Account(_))
        ));
        assert!(matches!(
            received.recv().await,
            Some(ChainEvent::AppliedSlotFence {
                connection_id: 1,
                completed_slot: 1000
            })
        ));
        cursor_sender.send_replace(Some(AppliedReplayCursor {
            connection_id: 1,
            completed_slot: 1000,
        }));
        provider.fail_first.notify_one();
        let expected_gap = if matches!(scenario, Scenario::DeadSlot) {
            ContinuityFailure::DeadSlot
        } else {
            ContinuityFailure::StreamDisconnected
        };
        assert_eq!(
            received.recv().await,
            Some(ChainEvent::GapDetected(expected_gap))
        );
        let mode = match received.recv().await.unwrap() {
            ChainEvent::ConnectionStarted {
                connection_id: 2,
                mode,
            } => mode,
            event => panic!("unexpected control event: {event:?}"),
        };
        if matches!(
            scenario,
            Scenario::Unsupported
                | Scenario::DeadSlot
                | Scenario::RetentionGap
                | Scenario::RejectedSubscription
                | Scenario::EmptyAccountPayload
        ) {
            assert_eq!(mode, StartupMode::Snapshot);
            let expected = if matches!(scenario, Scenario::RejectedSubscription) {
                vec![None, Some(968), None]
            } else {
                vec![None, None]
            };
            assert_eq!(*provider.requests.lock().unwrap(), expected);
        } else {
            assert_eq!(
                mode,
                StartupMode::Replay {
                    checkpoint_slot: 1000,
                    from_slot: 968,
                    target_slot: 1100
                }
            );
            if matches!(scenario, Scenario::Replay) {
                assert!(matches!(
                    received.recv().await,
                    Some(ChainEvent::Account(_))
                ));
                assert!(matches!(
                    received.recv().await,
                    Some(ChainEvent::AppliedSlotFence {
                        connection_id: 2,
                        completed_slot: 1102
                    })
                ));
                assert_eq!(
                    received.recv().await,
                    Some(ChainEvent::ReplayComplete { target_slot: 1100 })
                );
            } else {
                assert_eq!(
                    received.recv().await,
                    Some(ChainEvent::GapDetected(
                        ContinuityFailure::StreamDisconnected
                    ))
                );
                assert!(matches!(
                    received.recv().await,
                    Some(ChainEvent::ConnectionStarted {
                        connection_id: 3,
                        mode: StartupMode::Snapshot
                    })
                ));
                assert_eq!(
                    *provider.requests.lock().unwrap(),
                    vec![None, Some(968), None]
                );
            }
        }
    })
    .await;
    task.abort();
    server.abort();
    result.expect("controlled recovery exceeded its bounded timeout");
}

#[tokio::test]
async fn ordinary_disconnect_replays_consumer_applied_accounts() {
    exercise(Scenario::Replay).await;
}
#[tokio::test]
async fn unsupported_replay_falls_back_to_snapshot() {
    exercise(Scenario::Unsupported).await;
}
#[tokio::test]
async fn replay_timeout_falls_back_without_reusing_old_cursor() {
    exercise(Scenario::Timeout).await;
}
#[tokio::test]
async fn dead_slot_never_uses_ordinary_transport_replay() {
    exercise(Scenario::DeadSlot).await;
}

#[tokio::test]
async fn retention_gap_never_accepts_partial_replay() {
    exercise(Scenario::RetentionGap).await;
}
#[tokio::test]
async fn rejected_replay_subscription_falls_back_in_the_same_connection_attempt() {
    exercise(Scenario::RejectedSubscription).await;
}

#[tokio::test]
async fn empty_known_account_invalidates_continuity_and_never_uses_old_cursor() {
    exercise(Scenario::EmptyAccountPayload).await;
}

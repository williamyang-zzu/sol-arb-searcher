//! Strict executed-event preparation, isolated RPC + Geyser fixtures only.
use super::*;
use sol_arb_searcher::prewarm::{
    config::PrewarmConfig, transport::ConnectionConfig, PrewarmHandle,
};
use std::time::Instant;
use yellowstone_grpc_proto::geyser::geyser_server::GeyserServer;

async fn start(
    f: &Fixture,
) -> (
    PrewarmHandle,
    prewarm_peer::Provider,
    tokio::task::JoinHandle<Result<(), tonic::transport::Error>>,
) {
    let peer = prewarm_peer::Provider::default();
    peer.slot.store(100, Ordering::SeqCst);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let warm = PrewarmHandle::start(
        PrewarmConfig {
            enabled: true,
            rpc_interval: Duration::from_millis(250),
            ..Default::default()
        },
        ConnectionConfig {
            endpoint,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(20),
        },
        f.rpc.clone(),
        CoveragePolicy::default(),
        arb_contracts::SourceFreshnessPolicy::default(),
    )
    .unwrap();
    (warm, peer, server)
}
async fn ready(warm: &PrewarmHandle, f: &Fixture) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !warm.event_allowed(f.request.scope, address(2), 101, Instant::now()) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

async fn prior_view(
    warm: &PrewarmHandle,
    target: u64,
    exclude_epoch: Option<u64>,
) -> sol_arb_searcher::prewarm::prediction::PredictionView {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(view) = warm.prediction_view(
                &std::collections::BTreeSet::new(),
                None,
                target,
                Instant::now(),
                Duration::from_secs(2),
                32,
            ) {
                if view.view.context_slot.checked_add(1) == Some(target)
                    && exclude_epoch.is_none_or(|epoch| view.epoch != epoch)
                {
                    break view;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn predicted_route_uses_prior_history_and_reconnect_requires_new_proof() {
    let f = fixture(true).await;
    let (warm, peer, server) = start(&f).await;
    warm.enable_prediction_history(256).unwrap();
    warm.hint(f.request.clone(), false);
    ready(&warm, &f).await;
    peer.slot.store(101, Ordering::SeqCst);
    let snapshot = prior_view(&warm, 102, None).await;
    let received = Instant::now();
    let before = f.total_reads.load(Ordering::SeqCst);
    let result = warm
        .prepare_prediction(
            &f.request,
            snapshot.version,
            102,
            received,
            CoveragePolicy::default(),
            true,
        )
        .await;
    let outcome = result.result.unwrap();
    assert_eq!(outcome.route.context_slot, 101);
    assert_eq!(outcome.route.meteora_pair.address, address(4));
    let proof = result.proof.unwrap();
    assert!(warm.accepts_local_proof(proof));
    assert_eq!(
        f.total_reads.load(Ordering::SeqCst),
        before,
        "historical materialization must not query RPC"
    );
    let old_epoch = snapshot.epoch;
    f.context_slot.store(101, Ordering::SeqCst);
    peer.disconnect.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while warm.valid_epoch(old_epoch) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(!warm.accepts_local_proof(proof));
    let cold = warm
        .prepare_prediction(
            &f.request,
            snapshot.version,
            102,
            received,
            CoveragePolicy::default(),
            true,
        )
        .await;
    assert!(cold.proof.is_none());
    assert!(cold.result.is_err());
    let restored = prior_view(&warm, 102, Some(old_epoch)).await;
    assert_ne!(restored.version, snapshot.version);
    assert!(!warm.prediction_valid(snapshot.version, 102, received, Duration::from_secs(2), 32));
    // Repair cannot rescue the original receipt, even with a new version.
    assert!(!warm.prediction_valid(restored.version, 102, received, Duration::from_secs(2), 32));
    let later = warm
        .prepare_prediction(
            &f.request,
            restored.version,
            102,
            Instant::now(),
            CoveragePolicy::default(),
            true,
        )
        .await;
    assert!(later.result.is_ok());
    server.abort();
}

#[tokio::test]
async fn cold_event_is_not_rescued_by_later_baseline_but_new_event_uses_it() {
    let f = fixture(true).await;
    let (warm, peer, server) = start(&f).await;
    let cold_receipt = Instant::now();
    let cold = warm
        .prepare_event(
            &f.request,
            cold_receipt,
            100,
            CoveragePolicy::default(),
            true,
            Duration::ZERO,
        )
        .await;
    assert_eq!(
        cold.result.unwrap_err(),
        MaterializationFailureClass::LocalStateUnavailable
    );
    assert!(cold.proof.is_none());
    assert_eq!(f.total_reads.load(Ordering::SeqCst), 0);
    warm.hint(f.request.clone(), false);
    ready(&warm, &f).await;
    let before = f.total_reads.load(Ordering::SeqCst);
    let late = warm
        .prepare_event(
            &f.request,
            cold_receipt,
            100,
            CoveragePolicy::default(),
            true,
            Duration::ZERO,
        )
        .await;
    assert_eq!(
        late.result.unwrap_err(),
        MaterializationFailureClass::LocalStateUnavailable
    );
    assert!(late.proof.is_none());
    assert_eq!(late.miss.unwrap().as_str(), "baseline-after-event");
    let received = Instant::now();
    let mut request = f.request.clone();
    request.min_context_slot = 101;
    peer.slot.store(101, Ordering::SeqCst);
    let hot = warm
        .prepare_event(
            &request,
            received,
            101,
            CoveragePolicy::default(),
            true,
            Duration::from_millis(500),
        )
        .await;
    assert_eq!(hot.result.unwrap().route.context_slot, 101);
    let proof = hot.proof.unwrap();
    assert!(warm.accepts_local_proof(proof));
    assert_eq!(f.context_slot.load(Ordering::SeqCst), 100);
    assert_eq!(f.total_reads.load(Ordering::SeqCst), before);
    peer.disconnect.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while warm.accepts_local_proof(proof) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    server.abort();
}

#[tokio::test]
async fn never_ready_complete_view_checks_current_failure_without_rpc_retry() {
    let f = fixture(false).await;
    let (warm, peer, server) = start(&f).await;
    warm.hint(f.request.clone(), false);
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if warm.scope_snapshot(f.request.scope).last_check_failure
                == Some(MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(warm.view(&f.request).is_none()); // Never a successful READY route.
    let before = f.total_reads.load(Ordering::SeqCst);
    let result = warm
        .prepare_event(
            &f.request,
            Instant::now(),
            100,
            CoveragePolicy::default(),
            true,
            Duration::ZERO,
        )
        .await;
    assert_eq!(
        result.result.unwrap_err(),
        MaterializationFailureClass::AllMeteoraPoolsHaveEmptyQuoteWindow
    );
    let proof = result.proof.unwrap();
    assert!(warm.accepts_local_proof(proof));
    assert_eq!(warm.counters().local_known_failures, 1);
    assert_eq!(f.total_reads.load(Ordering::SeqCst), before);
    // An actual account update changes the answer. The historical negative is
    // diagnostic only and must not become a cached rejection of a new event.
    let pair = address(3);
    let key = meteora::bin_array_address(pair, 0);
    let (_, mut bytes) = fixture_bank(false).remove(&key).unwrap();
    let offset = meteora::BIN_ARRAY_PREFIX_LEN + 30 * 144;
    bytes[offset..offset + 8].copy_from_slice(&1_u64.to_le_bytes());
    peer.writes
        .lock()
        .unwrap()
        .push(yellowstone_grpc_proto::prelude::SubscribeUpdate {
            update_oneof: Some(
                yellowstone_grpc_proto::prelude::subscribe_update::UpdateOneof::Account(
                    yellowstone_grpc_proto::prelude::SubscribeUpdateAccount {
                        slot: 101,
                        account: Some(
                            yellowstone_grpc_proto::prelude::SubscribeUpdateAccountInfo {
                                pubkey: key.to_bytes().to_vec(),
                                owner: meteora::program_id().to_bytes().to_vec(),
                                data: bytes,
                                lamports: 1,
                                write_version: 999,
                                ..Default::default()
                            },
                        ),
                        ..Default::default()
                    },
                ),
            ),
            ..Default::default()
        });
    peer.slot.store(101, Ordering::SeqCst);
    let mut request = f.request.clone();
    request.min_context_slot = 101;
    let current = warm
        .prepare_event(
            &request,
            Instant::now(),
            101,
            CoveragePolicy::default(),
            true,
            Duration::from_millis(500),
        )
        .await;
    assert_eq!(current.result.unwrap().route.meteora_pair.address, pair);
    assert_eq!(f.total_reads.load(Ordering::SeqCst), before);
    assert_eq!(peer.calls.load(Ordering::SeqCst), 1);
    peer.disconnect.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while warm.accepts_local_proof(proof) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    server.abort();
}

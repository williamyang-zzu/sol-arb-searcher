//! Stateful loopback peer counts Subscribe RPCs separately from filter requests.
use super::*;
use futures_util::{Stream, StreamExt};
use std::{
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};
use tonic::{Request, Response, Status, Streaming};
use yellowstone_grpc_proto::{
    geyser::geyser_server::{Geyser, GeyserServer},
    prelude::*,
};
#[derive(Clone, Default)]
struct Provider {
    calls: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<(usize, SubscribeRequest)>>>,
    disconnect: Arc<tokio::sync::Notify>,
    processed_gate: Option<Arc<tokio::sync::Notify>>,
}
#[tonic::async_trait]
impl Geyser for Provider {
    type SubscribeStream = Pin<Box<dyn Stream<Item = Result<SubscribeUpdate, Status>> + Send>>;
    async fn subscribe(
        &self,
        request: Request<Streaming<SubscribeRequest>>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let mut incoming = request.into_inner();
        let peer = self.clone();
        let (tx, rx) = mpsc::channel(16);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                 ()=peer.disconnect.notified()=>{let _=tx.send(Err(Status::unavailable("controlled disconnect"))).await;break;}
                 req=incoming.next()=>{
                  let Some(Ok(req))=req else {break;};if req.ping.is_some(){continue;}
                  assert!(req.accounts_data_slice.is_empty());assert!(req.transactions.is_empty());
                  let label=req.slots.keys().next().unwrap().clone();
                  let generation=label.strip_prefix("prewarm-").unwrap().parse::<u64>().unwrap();
                  peer.requests.lock().unwrap().push((call,req));
                  let notice=SubscribeUpdate{filters:vec![label.clone()],update_oneof:Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot{
                   slot:100+generation,status:SlotStatus::SlotCompleted as i32,..Default::default()})),..Default::default()};
                  if tx.send(Ok(notice)).await.is_err(){break;}
                  if let Some(gate)=&peer.processed_gate {gate.notified().await;}
                  let message=SubscribeUpdate{filters:vec![label],update_oneof:Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot{
                   slot:100+generation,status:SlotStatus::SlotProcessed as i32,..Default::default()})),..Default::default()};
                  if tx.send(Ok(message)).await.is_err(){break;}
                 }
                }
            }
        });
        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }
    async fn subscribe_replay_info(
        &self,
        _: Request<SubscribeReplayInfoRequest>,
    ) -> Result<Response<SubscribeReplayInfoResponse>, Status> {
        Err(Status::unimplemented("unused"))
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
    async fn get_slot(
        &self,
        _: Request<GetSlotRequest>,
    ) -> Result<Response<GetSlotResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
    async fn get_version(
        &self,
        _: Request<GetVersionRequest>,
    ) -> Result<Response<GetVersionResponse>, Status> {
        Err(Status::unimplemented("unused"))
    }
}
async fn fence(rx: &mut mpsc::Receiver<Event>, generation: u64) {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            if let Some(Event::Completed { generation: g, .. }) = rx.recv().await {
                if g == generation {
                    break;
                }
            }
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn receiving_all_shreds_does_not_install_or_advance_the_account_fence() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let peer = Provider {
        processed_gate: Some(gate.clone()),
        ..Default::default()
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let (_plans, rx) = watch::channel(Plan::default());
    let (tx, mut events) = mpsc::channel(256);
    let (healthy, _) = watch::channel(None);
    let client = tokio::spawn(transport::run(
        transport::ConnectionConfig {
            endpoint,
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(20),
        },
        rx,
        tx,
        healthy,
    ));
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap(),
        Some(Event::Connected { .. })
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), events.recv())
            .await
            .is_err()
    );
    gate.notify_one();
    fence(&mut events, 0).await;
    client.abort();
    server.abort();
}
#[tokio::test]
async fn membership_changes_reuse_one_stream_and_real_disconnect_restores_latest_set() {
    let peer = Provider::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(GeyserServer::new(peer.clone()))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let (plans, rx) = watch::channel(Plan::default());
    let (tx, mut events) = mpsc::channel(256);
    let (healthy, health) = watch::channel(None);
    let client = tokio::spawn(transport::run(
        transport::ConnectionConfig {
            endpoint: format!("http://{addr}"),
            token: None,
            timeout: Duration::from_secs(2),
            update_interval: Duration::from_millis(10),
        },
        rx,
        tx,
        healthy,
    ));
    fence(&mut events, 0).await;
    for generation in 1..=30 {
        let accounts = (1..=u8::try_from(generation % 5 + 1).unwrap())
            .map(|b| Address::new([b; 32]))
            .collect();
        plans.send_replace(Plan {
            generation,
            accounts,
        });
        fence(&mut events, generation).await;
    }
    assert_eq!(peer.calls.load(Ordering::SeqCst), 1);
    assert_eq!(peer.requests.lock().unwrap().len(), 31);
    peer.disconnect.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        while health.borrow().is_some() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let latest = Plan {
        generation: 35,
        accounts: BTreeSet::from([Address::new([99; 32])]),
    };
    plans.send_replace(latest.clone());
    fence(&mut events, 35).await;
    assert_eq!(peer.calls.load(Ordering::SeqCst), 2);
    let requests = peer.requests.lock().unwrap();
    let (call, last) = requests.last().unwrap();
    assert_eq!(*call, 2);
    assert_eq!(last, &latest.request());
    drop(requests);
    client.abort();
    server.abort();
}

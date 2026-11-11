use futures_util::{Stream, StreamExt};
use std::{
    pin::Pin,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};
use tonic::{Request, Response, Status, Streaming};
use yellowstone_grpc_proto::{geyser::geyser_server::Geyser, prelude::*};
#[derive(Clone)]
pub struct HistoryPeer {
    pub slot: Arc<AtomicU64>,
    pub calls: Arc<AtomicUsize>,
    pub disconnect: Arc<tokio::sync::Notify>,
}
impl Default for HistoryPeer {
    fn default() -> Self {
        Self {
            slot: Arc::new(AtomicU64::new(95)),
            calls: Arc::default(),
            disconnect: Arc::default(),
        }
    }
}
#[tonic::async_trait]
impl Geyser for HistoryPeer {
    type SubscribeStream = Pin<Box<dyn Stream<Item = Result<SubscribeUpdate, Status>> + Send>>;
    async fn subscribe(
        &self,
        request: Request<Streaming<SubscribeRequest>>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut incoming = request.into_inner();
        let peer = self.clone();
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        tokio::spawn(async move {
            let mut label = None;
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(20));
            loop {
                tokio::select! {
                 ()=peer.disconnect.notified()=>{let _=tx.send(Err(Status::unavailable("controlled gap"))).await;break;}
                 req=incoming.next()=>{let Some(Ok(req))=req else {break;};if req.ping.is_none(){assert!(req.accounts_data_slice.is_empty());label=req.slots.keys().next().cloned();}}
                 _=tick.tick()=>{if let Some(label)=&label {
                   let message=SubscribeUpdate{filters:vec![label.clone()],update_oneof:Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot{slot:peer.slot.load(Ordering::SeqCst),status:SlotStatus::SlotProcessed as i32,..Default::default()})),..Default::default()};
                   if tx.send(Ok(message)).await.is_err(){break;}
                 }}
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

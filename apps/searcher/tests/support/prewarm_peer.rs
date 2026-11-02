use futures_util::{Stream, StreamExt};
use std::{
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::mpsc;
use tonic::{Request, Response, Status, Streaming};
use yellowstone_grpc_proto::{geyser::geyser_server::Geyser, prelude::*};
#[derive(Clone, Default)]
pub struct Provider {
    pub calls: Arc<AtomicUsize>,
    pub writes: Arc<Mutex<Vec<SubscribeUpdate>>>,
    pub requests: Arc<Mutex<Vec<(usize, SubscribeRequest)>>>,
    pub slot: Arc<std::sync::atomic::AtomicU64>,
    pub disconnect: Arc<tokio::sync::Notify>,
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
            let mut tick = tokio::time::interval(Duration::from_millis(50));
            let mut label = String::new();
            loop {
                tokio::select! {
                 _=tick.tick(),if !label.is_empty()=>{
                  let notice=SubscribeUpdate{filters:vec![label.clone()],update_oneof:Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot{
                   slot:peer.slot.load(Ordering::SeqCst),status:SlotStatus::SlotCompleted as i32,..Default::default()})),..Default::default()};
                  if tx.send(Ok(notice)).await.is_err(){break;}
                  let writes=std::mem::take(&mut *peer.writes.lock().unwrap());
                  for mut write in writes {write.filters=vec![label.clone()];if tx.send(Ok(write)).await.is_err(){return;}}
                  let update=SubscribeUpdate{filters:vec![label.clone()],update_oneof:Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot{
                   slot:peer.slot.load(Ordering::SeqCst),status:SlotStatus::SlotProcessed as i32,..Default::default()})),..Default::default()};
                  if tx.send(Ok(update)).await.is_err(){break;}
                 }
                 ()=peer.disconnect.notified()=>{let _=tx.send(Err(Status::unavailable("controlled disconnect"))).await;break;}
                 req=incoming.next()=>{
                  let Some(Ok(req))=req else {break;};if req.ping.is_some(){continue;}
                  assert!(req.accounts_data_slice.is_empty());assert!(req.transactions.is_empty());
                  label.clone_from(req.slots.keys().next().unwrap());
                  let _generation=label.strip_prefix("prewarm-").unwrap().parse::<u64>().unwrap();
                  peer.requests.lock().unwrap().push((call,req));
                  let message=SubscribeUpdate{filters:vec![label.clone()],update_oneof:Some(subscribe_update::UpdateOneof::Slot(SubscribeUpdateSlot{
                   slot:peer.slot.load(Ordering::SeqCst),status:SlotStatus::SlotProcessed as i32,..Default::default()})),..Default::default()};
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

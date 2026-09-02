use std::{pin::Pin, sync::Arc};

use arb_contracts::{ExecutionProfileId, TriggerEnvelope, CURRENT_TRIGGER_SCHEMA_VERSION};
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, Stream, StreamExt};
use tonic::{Request, Response, Status};

use crate::pb::{self, trigger_feed_server::TriggerFeed};

pub type TriggerStream =
    Pin<Box<dyn Stream<Item = Result<pb::TriggerEnvelope, Status>> + Send + 'static>>;

#[derive(Clone)]
pub struct TriggerFeedService {
    sender: broadcast::Sender<TriggerEnvelope>,
    profile_id: ExecutionProfileId,
}

impl TriggerFeedService {
    #[must_use]
    pub fn new(sender: broadcast::Sender<TriggerEnvelope>, profile_id: ExecutionProfileId) -> Self {
        Self { sender, profile_id }
    }
}

#[tonic::async_trait]
impl TriggerFeed for TriggerFeedService {
    type SubscribeStream = TriggerStream;

    #[allow(clippy::result_large_err)] // Tonic fixes the stream error type to Status.
    async fn subscribe(
        &self,
        request: Request<pb::SubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let request = request.into_inner();
        if request.supported_schema_version != u32::from(CURRENT_TRIGGER_SCHEMA_VERSION) {
            return Err(Status::failed_precondition(
                "unsupported trigger schema version",
            ));
        }
        if request.execution_profile_id != self.profile_id.0 {
            return Err(Status::failed_precondition("execution profile mismatch"));
        }
        let stream = BroadcastStream::new(self.sender.subscribe()).map(|item| match item {
            Ok(envelope) => Ok(envelope.into()),
            Err(_) => Err(Status::resource_exhausted("trigger subscriber lagged")),
        });
        Ok(Response::new(Box::pin(stream)))
    }
}

#[must_use]
pub fn shared(service: TriggerFeedService) -> Arc<TriggerFeedService> {
    Arc::new(service)
}

use std::{pin::Pin, sync::Arc};

use arb_contracts::{CandidateEnvelope, ExecutionProfileId, CURRENT_SCHEMA_VERSION};
use tokio::sync::watch;
use tokio_stream::{wrappers::WatchStream, Stream, StreamExt};
use tonic::{Request, Response, Status};

use crate::pb::{self, candidate_feed_server::CandidateFeed};

pub type CandidateStream =
    Pin<Box<dyn Stream<Item = Result<pb::CandidateEnvelope, Status>> + Send + 'static>>;

#[derive(Clone)]
pub struct CandidateFeedService {
    state: watch::Receiver<CandidateEnvelope>,
    profile_id: ExecutionProfileId,
}

impl CandidateFeedService {
    #[must_use]
    pub fn new(state: watch::Receiver<CandidateEnvelope>, profile_id: ExecutionProfileId) -> Self {
        Self { state, profile_id }
    }
}

#[tonic::async_trait]
impl CandidateFeed for CandidateFeedService {
    type SubscribeStream = CandidateStream;

    #[allow(clippy::result_large_err)] // Tonic fixes the stream error type to Status.
    async fn subscribe(
        &self,
        request: Request<pb::SubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let request = request.into_inner();
        if request.supported_schema_version != u32::from(CURRENT_SCHEMA_VERSION) {
            return Err(Status::failed_precondition("unsupported schema version"));
        }
        if request.execution_profile_id != self.profile_id.0 {
            return Err(Status::failed_precondition("execution profile mismatch"));
        }
        let stream = WatchStream::new(self.state.clone())
            .map(|envelope| Ok(pb::CandidateEnvelope::from(envelope)));
        Ok(Response::new(Box::pin(stream)))
    }
}

#[must_use]
pub fn shared(service: CandidateFeedService) -> Arc<CandidateFeedService> {
    Arc::new(service)
}

#[cfg(test)]
mod tests {
    use arb_contracts::{CandidateEnvelope, FeedPayload};
    use tokio::{net::TcpListener, sync::watch};
    use tokio_stream::wrappers::TcpListenerStream;
    use tonic::transport::Server;

    use crate::pb::{
        candidate_envelope::Payload, candidate_feed_client::CandidateFeedClient,
        candidate_feed_server::CandidateFeedServer, SubscribeRequest,
    };

    use super::*;

    #[tokio::test]
    async fn new_subscriber_receives_current_full_state() {
        let envelope = CandidateEnvelope {
            schema_version: CURRENT_SCHEMA_VERSION,
            stream_epoch: 7,
            sequence: 3,
            source_health: arb_contracts::SourceHealth::default(),
            payload: FeedPayload::Clear,
        };
        let (_sender, receiver) = watch::channel(envelope);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = CandidateFeedService::new(receiver, ExecutionProfileId(9));
        let server = tokio::spawn(async move {
            Server::builder()
                .add_service(CandidateFeedServer::new(service))
                .serve_with_incoming(TcpListenerStream::new(listener))
                .await
        });
        let mut client = CandidateFeedClient::connect(format!("http://{address}"))
            .await
            .unwrap();
        let mut stream = client
            .subscribe(SubscribeRequest {
                supported_schema_version: u32::from(CURRENT_SCHEMA_VERSION),
                execution_profile_id: 9,
            })
            .await
            .unwrap()
            .into_inner();
        let message = stream.message().await.unwrap().unwrap();
        assert!(matches!(message.payload, Some(Payload::ClearCandidate(_))));
        assert!(!message.source_ready);
        assert_eq!(
            client
                .subscribe(SubscribeRequest {
                    supported_schema_version: 3,
                    execution_profile_id: 9,
                })
                .await
                .unwrap_err()
                .code(),
            tonic::Code::FailedPrecondition
        );
        server.abort();
    }
}

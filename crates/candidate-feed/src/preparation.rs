//! Independent latest-full-state account preparation transport.

use std::pin::Pin;

use arb_contracts::{
    account_preparation::{
        AccountPreparationDirectory, AccountPreparationHint, PreparationContractError,
        ACCOUNT_PREPARATION_SCHEMA,
    },
    Address, ExecutionProfileId,
};
use tokio::sync::watch;
use tokio_stream::{wrappers::WatchStream, Stream, StreamExt};
use tonic::{Request, Response, Status};

use crate::pb::{self, account_preparation_feed_server::AccountPreparationFeed};

impl TryFrom<pb::PreparationDirectory> for AccountPreparationDirectory {
    type Error = PreparationContractError;

    fn try_from(value: pb::PreparationDirectory) -> Result<Self, Self::Error> {
        fn address(bytes: Vec<u8>) -> Result<Address, PreparationContractError> {
            Ok(Address::new(
                bytes.try_into().map_err(|_| PreparationContractError)?,
            ))
        }
        let d = Self {
            schema_version: value
                .schema_version
                .try_into()
                .map_err(|_| PreparationContractError)?,
            profile_id: ExecutionProfileId(value.execution_profile_id),
            stream_epoch: value.stream_epoch,
            sequence: value.sequence,
            authoritative: value.authoritative,
            retained_scope_ids: value
                .retained_scope_ids
                .into_iter()
                .map(address)
                .collect::<Result<_, _>>()?,
            retained_target_mints: value
                .retained_target_mints
                .into_iter()
                .map(address)
                .collect::<Result<_, _>>()?,
            scopes: value
                .scopes
                .into_iter()
                .map(|h| {
                    Ok(AccountPreparationHint {
                        scope_id: address(h.scope_id)?,
                        target_mint: address(h.target_mint)?,
                        token_program: address(h.token_program)?,
                        needs_cashback: h.needs_cashback,
                    })
                })
                .collect::<Result<_, PreparationContractError>>()?,
        };
        d.validate()?;
        Ok(d)
    }
}

impl From<AccountPreparationDirectory> for pb::PreparationDirectory {
    fn from(d: AccountPreparationDirectory) -> Self {
        Self {
            schema_version: u32::from(d.schema_version),
            execution_profile_id: d.profile_id.0,
            stream_epoch: d.stream_epoch,
            sequence: d.sequence,
            authoritative: d.authoritative,
            retained_scope_ids: d
                .retained_scope_ids
                .into_iter()
                .map(|id| id.to_bytes().to_vec())
                .collect(),
            retained_target_mints: d
                .retained_target_mints
                .into_iter()
                .map(|id| id.to_bytes().to_vec())
                .collect(),
            scopes: d
                .scopes
                .into_iter()
                .map(|h| pb::PreparationHint {
                    scope_id: h.scope_id.to_bytes().to_vec(),
                    target_mint: h.target_mint.to_bytes().to_vec(),
                    token_program: h.token_program.to_bytes().to_vec(),
                    needs_cashback: h.needs_cashback,
                })
                .collect(),
        }
    }
}

#[derive(Clone)]
pub struct PreparationFeedService {
    state: watch::Receiver<AccountPreparationDirectory>,
    profile: ExecutionProfileId,
}

impl PreparationFeedService {
    #[must_use]
    pub fn new(
        state: watch::Receiver<AccountPreparationDirectory>,
        profile: ExecutionProfileId,
    ) -> Self {
        Self { state, profile }
    }
}

#[tonic::async_trait]
impl AccountPreparationFeed for PreparationFeedService {
    type SubscribeStream =
        Pin<Box<dyn Stream<Item = Result<pb::PreparationDirectory, Status>> + Send>>;

    #[allow(clippy::result_large_err)] // Tonic's service trait fixes Status.
    async fn subscribe(
        &self,
        request: Request<pb::PreparationSubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let request = request.into_inner();
        if request.supported_schema_version != u32::from(ACCOUNT_PREPARATION_SCHEMA)
            || request.execution_profile_id != self.profile.0
        {
            return Err(Status::failed_precondition(
                "preparation schema/profile mismatch",
            ));
        }
        Ok(Response::new(Box::pin(
            WatchStream::new(self.state.clone()).map(|d| Ok(d.into())),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn loopback_full_state_reconnect_and_version_profile_rejection() {
        use pb::{
            account_preparation_feed_client::AccountPreparationFeedClient,
            account_preparation_feed_server::AccountPreparationFeedServer,
            PreparationSubscribeRequest,
        };
        let initial = AccountPreparationDirectory {
            schema_version: ACCOUNT_PREPARATION_SCHEMA,
            profile_id: ExecutionProfileId(7),
            stream_epoch: 10,
            sequence: 1,
            authoritative: true,
            retained_scope_ids: vec![Address::new([1; 32])],
            retained_target_mints: vec![Address::new([2; 32])],
            scopes: Vec::new(),
        };
        let (publisher, receiver) = watch::channel(initial.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(
            tonic::transport::Server::builder()
                .add_service(AccountPreparationFeedServer::new(
                    PreparationFeedService::new(receiver, ExecutionProfileId(7)),
                ))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
        );
        let mut client = AccountPreparationFeedClient::connect(format!("http://{address}"))
            .await
            .unwrap();
        let request = || PreparationSubscribeRequest {
            supported_schema_version: u32::from(ACCOUNT_PREPARATION_SCHEMA),
            execution_profile_id: 7,
        };
        let mut stream = client.subscribe(request()).await.unwrap().into_inner();
        let first = AccountPreparationDirectory::try_from(stream.message().await.unwrap().unwrap())
            .unwrap();
        assert_eq!(first, initial);
        // Known membership with unknown metadata is still not a clear operation.
        assert!(first.scopes.is_empty());
        assert_eq!(first.retained_scope_ids.len(), 1);
        let mut clear = initial.clone();
        clear.sequence = 2;
        clear.retained_scope_ids.clear();
        clear.retained_target_mints.clear();
        publisher.send_replace(clear.clone());
        let next = AccountPreparationDirectory::try_from(stream.message().await.unwrap().unwrap())
            .unwrap();
        assert_eq!(next, clear);
        drop(stream);
        let mut reconnected = client.subscribe(request()).await.unwrap().into_inner();
        assert_eq!(
            AccountPreparationDirectory::try_from(reconnected.message().await.unwrap().unwrap())
                .unwrap(),
            clear
        );
        let mut invalid = request();
        invalid.supported_schema_version += 1;
        assert_eq!(
            client.subscribe(invalid).await.unwrap_err().code(),
            tonic::Code::FailedPrecondition
        );
        let mut invalid = request();
        invalid.execution_profile_id = 8;
        assert_eq!(
            client.subscribe(invalid).await.unwrap_err().code(),
            tonic::Code::FailedPrecondition
        );
        server.abort();
        let _ = server.await;
    }

    #[test]
    fn conversion_is_separate_versioned_and_rejects_malformed_addresses() {
        let d = AccountPreparationDirectory {
            schema_version: ACCOUNT_PREPARATION_SCHEMA,
            profile_id: ExecutionProfileId(1),
            stream_epoch: 1,
            sequence: 1,
            authoritative: true,
            retained_scope_ids: vec![Address::new([1; 32])],
            retained_target_mints: vec![Address::new([2; 32])],
            scopes: vec![AccountPreparationHint {
                scope_id: Address::new([1; 32]),
                target_mint: Address::new([2; 32]),
                token_program: Address::new([3; 32]),
                needs_cashback: true,
            }],
        };
        let mut wire = pb::PreparationDirectory::from(d.clone());
        assert_eq!(AccountPreparationDirectory::try_from(wire.clone()), Ok(d));
        wire.scopes[0].target_mint.pop();
        assert!(AccountPreparationDirectory::try_from(wire).is_err());
    }
}

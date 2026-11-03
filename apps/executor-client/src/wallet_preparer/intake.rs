//! Preparation membership leases, separate from activation and source-health feeds.
use super::DirectorySample;
use anyhow::{ensure, Result};
use arb_candidate_feed::pb::{
    account_preparation_feed_client::AccountPreparationFeedClient, PreparationSubscribeRequest,
};
use arb_contracts::{
    account_preparation::{AccountPreparationDirectory, ACCOUNT_PREPARATION_SCHEMA},
    ExecutionProfileId,
};
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub async fn run(
    endpoint: String,
    profile: ExecutionProfileId,
    max_age: Duration,
    sender: watch::Sender<Option<DirectorySample>>,
) {
    let mut previous = (0, 0);
    let mut delay = Duration::from_millis(250);
    loop {
        if sender.is_closed() {
            break;
        }
        if consume(&endpoint, profile, max_age, &sender, &mut previous)
            .await
            .is_err()
        {
            sender.send_replace(None);
            tracing::warn!("wallet preparation directory disconnected; membership unknown, no automatic account deletion");
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(30));
        }
    }
}

async fn consume(
    endpoint: &str,
    profile: ExecutionProfileId,
    max_age: Duration,
    sender: &watch::Sender<Option<DirectorySample>>,
    previous: &mut (u64, u64),
) -> Result<()> {
    let mut client = tokio::time::timeout(
        max_age,
        AccountPreparationFeedClient::connect(endpoint.to_owned()),
    )
    .await??
    .max_decoding_message_size(65_536);
    let mut stream = tokio::time::timeout(
        max_age,
        client.subscribe(PreparationSubscribeRequest {
            supported_schema_version: u32::from(ACCOUNT_PREPARATION_SCHEMA),
            execution_profile_id: profile.0,
        }),
    )
    .await??
    .into_inner();
    let mut end = tokio::time::Instant::now() + max_age;
    let mut continuous_since = Instant::now();
    let mut previous_authority = false;
    while let Some(message) = tokio::time::timeout_at(end, stream.message()).await?? {
        let received = Instant::now();
        let d = AccountPreparationDirectory::try_from(message)?;
        ensure!(d.profile_id == profile, "preparation profile mismatch");
        if (d.stream_epoch, d.sequence) <= *previous {
            continue;
        }
        if !previous_authority || !d.authoritative || d.stream_epoch != previous.0 {
            continuous_since = received;
        }
        previous_authority = d.authoritative;
        *previous = (d.stream_epoch, d.sequence);
        end = tokio::time::Instant::now() + max_age;
        sender.send_replace(Some(DirectorySample {
            directory: d,
            received,
            continuous_since,
        }));
    }
    anyhow::bail!("preparation stream ended")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn replayed_directory_does_not_renew_lease_and_disconnect_revokes_it() {
        use arb_candidate_feed::{
            pb::account_preparation_feed_server::AccountPreparationFeedServer,
            preparation::PreparationFeedService,
        };
        let mut sample = crate::wallet_preparer::tests::directory(&[]).directory;
        let profile = sample.profile_id;
        let (publish, state) = watch::channel(sample.clone());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let server = tokio::spawn(
            tonic::transport::Server::builder()
                .add_service(AccountPreparationFeedServer::new(
                    PreparationFeedService::new(state, profile),
                ))
                .serve(address),
        );
        let (sender, mut receive) = watch::channel(None);
        let intake = tokio::spawn(run(
            format!("http://{address}"),
            profile,
            Duration::from_millis(200),
            sender,
        ));
        tokio::time::timeout(Duration::from_secs(2), receive.wait_for(Option::is_some))
            .await
            .unwrap()
            .unwrap();
        let original = receive.borrow().as_ref().unwrap().received;
        for _ in 0..3 {
            tokio::time::sleep(Duration::from_millis(30)).await;
            publish.send_replace(sample.clone());
        }
        assert_eq!(receive.borrow().as_ref().unwrap().received, original);
        tokio::time::timeout(Duration::from_secs(2), receive.wait_for(Option::is_none))
            .await
            .unwrap()
            .unwrap();
        sample.sequence += 1;
        publish.send_replace(sample);
        tokio::time::timeout(Duration::from_secs(3), receive.wait_for(Option::is_some))
            .await
            .unwrap()
            .unwrap();
        assert!(receive.borrow().as_ref().unwrap().continuous_since > original);
        server.abort();
        tokio::time::timeout(Duration::from_secs(2), receive.wait_for(Option::is_none))
            .await
            .unwrap()
            .unwrap();
        intake.abort();
    }
}

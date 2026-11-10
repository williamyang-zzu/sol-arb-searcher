//! Entry transport: bounded latest-data lane, independent of account ingestion.
use super::{
    diagnostics::Diagnostics,
    pb::{shredstream_proxy_client::ShredstreamProxyClient, SubscribeEntriesRequest},
    wire::MAX_ENTRY_BYTES,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tonic::transport::{ClientTlsConfig, Endpoint};

#[derive(Debug)]
pub struct EntryBatch {
    pub slot: u64,
    pub received_at: Instant,
    pub received_at_unix_ms: u64,
    pub bytes: Vec<u8>,
}

/// Connect to the configured proxy only. Logs never include endpoints/status text.
pub async fn run(url: String, sender: mpsc::Sender<EntryBatch>) {
    run_observed(url, sender, Diagnostics::default()).await;
}

/// Same transport with optional counters, no additional subscription or awaited admission.
pub async fn run_observed(url: String, sender: mpsc::Sender<EntryBatch>, diagnostics: Diagnostics) {
    let mut backoff = Duration::from_millis(250);
    loop {
        if sender.is_closed() {
            return;
        }
        let result = receive(&url, &sender, &diagnostics).await;
        if sender.is_closed() {
            return;
        }
        tracing::warn!(stage=result.0,grpc_code=?result.1,"shred Entry connection interrupted; executed-event path remains available");
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
}

async fn receive(
    url: &str,
    sender: &mpsc::Sender<EntryBatch>,
    diagnostics: &Diagnostics,
) -> (&'static str, Option<tonic::Code>) {
    let Ok(endpoint) = Endpoint::from_shared(url.to_owned()) else {
        return ("configuration", None);
    };
    let endpoint = if url.starts_with("https://") {
        match endpoint.tls_config(ClientTlsConfig::new().with_native_roots()) {
            Ok(v) => v,
            Err(_) => return ("tls-configuration", None),
        }
    } else {
        endpoint
    };
    let Ok(channel) = endpoint
        .connect_timeout(Duration::from_secs(5))
        .http2_keep_alive_interval(Duration::from_secs(10))
        .keep_alive_timeout(Duration::from_secs(5))
        .connect()
        .await
    else {
        return ("connect", None);
    };
    let mut client =
        ShredstreamProxyClient::new(channel).max_decoding_message_size(MAX_ENTRY_BYTES + 64);
    let mut stream = match client.subscribe_entries(SubscribeEntriesRequest {}).await {
        Ok(r) => r.into_inner(),
        Err(s) => return ("subscribe", Some(s.code())),
    };
    loop {
        let message = tokio::select! {
            ()=sender.closed()=>return("shutdown",None),
            result=tokio::time::timeout(Duration::from_secs(15),stream.message())=>result,
        };
        let entry = match message {
            Err(_) => return ("idle-timeout", None),
            Ok(Err(status)) => return ("receive", Some(status.code())),
            Ok(Ok(None)) => return ("remote-eof", None),
            Ok(Ok(Some(entry))) => entry,
        };
        diagnostics.count("raw-batch-received");
        if entry.slot == 0 || entry.entries.len() > MAX_ENTRY_BYTES {
            diagnostics.count("raw-size-slot-rejected");
            tracing::warn!("shred Entry size/slot rejected");
            continue;
        }
        let received_at_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|v| v.as_millis().try_into().ok())
            .unwrap_or(0);
        let batch = EntryBatch {
            slot: entry.slot,
            received_at: Instant::now(),
            received_at_unix_ms,
            bytes: entry.entries,
        };
        // No awaited send and no backpressure into Yellowstone; stale work is discarded.
        match sender.try_send(batch) {
            Ok(()) => {
                diagnostics.count("raw-batch-enqueued");
            }
            Err(mpsc::error::TrySendError::Full(batch)) => {
                diagnostics.raw_drop(batch.slot);
                tracing::warn!("shred Entry queue full; batch dropped");
            }
            Err(mpsc::error::TrySendError::Closed(_)) => return ("shutdown", None),
        }
    }
}

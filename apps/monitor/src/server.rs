use std::{
    fs,
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use arb_contracts::MonitorEvent;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    sync::mpsc,
};

use crate::store::{self, WriteRequest};

const MAX_FRAME_BYTES: usize = 64 * 1_024;

pub async fn serve(path: PathBuf, writer: mpsc::Sender<WriteRequest>) -> Result<()> {
    prepare_socket(&path)?;
    let listener = UnixListener::bind(&path).context("failed to bind Monitor Unix socket")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
        .context("failed to secure Monitor Unix socket")?;
    loop {
        let (stream, _) = listener
            .accept()
            .await
            .context("Monitor Unix socket accept failed")?;
        let writer = writer.clone();
        tokio::spawn(async move {
            if let Err(error) = receive_one(stream, &writer).await {
                tracing::warn!(error = %error, "Monitor event connection rejected");
            }
        });
    }
}

pub fn cleanup(path: &Path) {
    if path
        .symlink_metadata()
        .ok()
        .is_some_and(|metadata| metadata.file_type().is_socket())
    {
        let _ = fs::remove_file(path);
    }
}

fn prepare_socket(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        let created = !parent.exists();
        fs::create_dir_all(parent).context("failed to create Monitor socket directory")?;
        if created {
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .context("failed to secure Monitor socket directory")?;
        }
    }
    if let Ok(metadata) = path.symlink_metadata() {
        if !metadata.file_type().is_socket() {
            bail!("Monitor socket path exists and is not a Unix socket");
        }
        fs::remove_file(path).context("failed to replace stale Monitor Unix socket")?;
    }
    Ok(())
}

async fn receive_one(mut stream: UnixStream, writer: &mpsc::Sender<WriteRequest>) -> Result<()> {
    let length = stream
        .read_u32()
        .await
        .context("Monitor frame length missing")?;
    let length = usize::try_from(length).context("Monitor frame length is invalid")?;
    if length == 0 || length > MAX_FRAME_BYTES {
        bail!("Monitor frame is outside the bounded size");
    }
    let mut body = vec![0_u8; length];
    stream
        .read_exact(&mut body)
        .await
        .context("Monitor frame body is incomplete")?;
    let event: MonitorEvent =
        serde_json::from_slice(&body).context("Monitor frame JSON is malformed")?;
    event
        .validate()
        .context("Monitor event contract rejected")?;
    let sequence = event.sequence;
    store::persist(writer, event)
        .await
        .map_err(anyhow::Error::msg)?;
    stream
        .write_all(&sequence.to_be_bytes())
        .await
        .context("Monitor acknowledgement failed")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use arb_contracts::{
        MonitorEventPayload, MonitorProducer, MonitorStage, CURRENT_MONITOR_SCHEMA_VERSION,
    };

    use super::*;

    #[tokio::test]
    async fn rejects_oversized_frame_before_allocating_body() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-server-{}-{}.sock",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let listener = UnixListener::bind(&path).unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (writer, _receiver) = mpsc::channel(1);
            receive_one(stream, &writer).await
        });
        let mut client = UnixStream::connect(&path).await.unwrap();
        client
            .write_u32(u32::try_from(MAX_FRAME_BYTES + 1).unwrap())
            .await
            .unwrap();
        assert!(server.await.unwrap().is_err());
        cleanup(&path);
    }

    #[test]
    fn event_fixture_remains_contract_valid() {
        let event = MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::Searcher,
            boot_id: [1; 16],
            sequence: 1,
            observed_at_unix_ms: 1,
            payload: MonitorEventPayload::new(MonitorStage::TriggerPublished),
        };
        assert_eq!(event.validate(), Ok(()));
    }

    #[tokio::test]
    async fn valid_frame_is_committed_before_acknowledgement() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let socket_path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-valid-{}-{unique}.sock",
            std::process::id()
        ));
        let database_path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-valid-{}-{unique}.sqlite3",
            std::process::id()
        ));
        crate::store::initialize(&database_path, 14).unwrap();
        let writer = crate::store::spawn_writer(database_path.clone(), 64).unwrap();
        let listener = UnixListener::bind(&socket_path).unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            receive_one(stream, &writer).await.unwrap();
        });
        let event = MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::Searcher,
            boot_id: [9; 16],
            sequence: 7,
            observed_at_unix_ms: 100,
            payload: MonitorEventPayload::new(MonitorStage::TriggerPublished),
        };
        let encoded = serde_json::to_vec(&event).unwrap();
        let mut client = UnixStream::connect(&socket_path).await.unwrap();
        client
            .write_u32(u32::try_from(encoded.len()).unwrap())
            .await
            .unwrap();
        client.write_all(&encoded).await.unwrap();
        let acknowledgement = client.read_u64().await.unwrap();
        assert_eq!(acknowledgement, event.sequence);
        server.await.unwrap();
        let connection = rusqlite::Connection::open(&database_path).unwrap();
        let count: u64 = connection
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        drop(connection);
        cleanup(&socket_path);
        let _ = std::fs::remove_file(database_path);
    }
}

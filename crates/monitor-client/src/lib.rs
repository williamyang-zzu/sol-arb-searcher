//! Non-blocking producer-side delivery for operational monitor events.

use std::{
    env,
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
        Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use arb_contracts::{
    MonitorEvent, MonitorEventPayload, MonitorProducer, CURRENT_MONITOR_SCHEMA_VERSION,
};

const DEFAULT_SOCKET_PATH: &str = "/run/sol-arb-monitor/monitor.sock";
const DEFAULT_QUEUE_CAPACITY: usize = 4_096;
const MAX_FRAME_BYTES: usize = 64 * 1_024;
const RETRY_DELAY: Duration = Duration::from_millis(250);
const IO_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Emission {
    pub sequence: u64,
    pub accepted: bool,
}

#[derive(Clone)]
pub struct MonitorClient {
    inner: Option<Arc<EnabledClient>>,
}

struct EnabledClient {
    producer: MonitorProducer,
    boot_id: [u8; 16],
    sequence: AtomicU64,
    dropped: AtomicU64,
    sender: SyncSender<MonitorEvent>,
}

impl MonitorClient {
    /// Loads the non-secret Monitor client boundary from environment variables.
    ///
    /// `MONITOR_ENABLED=false` returns a zero-cost disabled handle. When enabled,
    /// the socket and bounded queue are initialized without connecting on the
    /// caller's hot path.
    ///
    /// # Errors
    ///
    /// Returns an error for malformed enable/capacity values or an invalid boot
    /// identity. No endpoint or environment value is included in the error.
    pub fn from_env(producer: MonitorProducer) -> Result<Self, String> {
        let enabled = env::var("MONITOR_ENABLED")
            .unwrap_or_else(|_| "false".to_owned())
            .parse::<bool>()
            .map_err(|_| "MONITOR_ENABLED must be true or false".to_owned())?;
        if !enabled {
            return Ok(Self::disabled());
        }
        let capacity = env::var("MONITOR_CLIENT_QUEUE_CAPACITY")
            .unwrap_or_else(|_| DEFAULT_QUEUE_CAPACITY.to_string())
            .parse::<usize>()
            .map_err(|_| "MONITOR_CLIENT_QUEUE_CAPACITY is invalid".to_owned())?;
        if !(64..=65_536).contains(&capacity) {
            return Err("MONITOR_CLIENT_QUEUE_CAPACITY must be between 64 and 65536".to_owned());
        }
        let path = PathBuf::from(
            env::var("MONITOR_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_owned()),
        );
        Self::start(producer, path, capacity)
    }

    #[must_use]
    pub const fn disabled() -> Self {
        Self { inner: None }
    }

    /// Whether full outcome collection is delegated to the independent Monitor.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.inner.is_some()
    }

    fn start(producer: MonitorProducer, path: PathBuf, capacity: usize) -> Result<Self, String> {
        let boot_id = boot_id()?;
        let (sender, receiver) = mpsc::sync_channel(capacity);
        thread::Builder::new()
            .name(format!("monitor-{producer:?}"))
            .spawn(move || delivery_worker(&path, &receiver))
            .map_err(|_| "failed to start Monitor delivery worker".to_owned())?;
        Ok(Self {
            inner: Some(Arc::new(EnabledClient {
                producer,
                boot_id,
                sequence: AtomicU64::new(0),
                dropped: AtomicU64::new(0),
                sender,
            })),
        })
    }

    /// Attempts one bounded in-memory enqueue and never performs I/O or waits.
    #[must_use]
    pub fn try_emit(&self, payload: MonitorEventPayload) -> Emission {
        let Some(inner) = &self.inner else {
            return Emission {
                sequence: 0,
                accepted: false,
            };
        };
        let sequence = inner.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let observed_at_unix_ms = unix_ms().unwrap_or(1);
        let event = MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: inner.producer,
            boot_id: inner.boot_id,
            sequence,
            observed_at_unix_ms,
            payload,
        };
        if event.validate().is_err() {
            inner.dropped.fetch_add(1, Ordering::Relaxed);
            return Emission {
                sequence,
                accepted: false,
            };
        }
        let accepted = match inner.sender.try_send(event) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                inner.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        };
        Emission { sequence, accepted }
    }

    #[must_use]
    pub fn dropped_events(&self) -> u64 {
        self.inner
            .as_ref()
            .map_or(0, |inner| inner.dropped.load(Ordering::Relaxed))
    }
}

fn boot_id() -> Result<[u8; 16], String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before Unix epoch".to_owned())?
        .as_nanos();
    let mixed = nanos ^ (u128::from(std::process::id()) << 64);
    if mixed == 0 {
        return Err("generated Monitor boot identity is zero".to_owned());
    }
    Ok(mixed.to_le_bytes())
}

fn unix_ms() -> Result<u64, ()> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ())?
        .as_millis()
        .try_into()
        .map_err(|_| ())
}

fn delivery_worker(path: &Path, receiver: &mpsc::Receiver<MonitorEvent>) {
    while let Ok(event) = receiver.recv() {
        while deliver(path, &event).is_err() {
            thread::sleep(RETRY_DELAY);
        }
    }
}

fn deliver(path: &Path, event: &MonitorEvent) -> Result<(), ()> {
    let encoded = serde_json::to_vec(event).map_err(|_| ())?;
    if encoded.len() > MAX_FRAME_BYTES {
        return Err(());
    }
    let frame_len = u32::try_from(encoded.len()).map_err(|_| ())?.to_be_bytes();
    let mut stream = UnixStream::connect(path).map_err(|_| ())?;
    stream.set_read_timeout(Some(IO_TIMEOUT)).map_err(|_| ())?;
    stream.set_write_timeout(Some(IO_TIMEOUT)).map_err(|_| ())?;
    stream.write_all(&frame_len).map_err(|_| ())?;
    stream.write_all(&encoded).map_err(|_| ())?;
    stream.flush().map_err(|_| ())?;
    let mut acknowledgement = [0_u8; 8];
    stream.read_exact(&mut acknowledgement).map_err(|_| ())?;
    if u64::from_be_bytes(acknowledgement) != event.sequence {
        return Err(());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::net::UnixListener, sync::mpsc as std_mpsc, time::Instant};

    use arb_contracts::{MonitorEventPayload, MonitorStage};

    use super::*;

    #[test]
    fn burst_enqueues_without_waiting_for_socket_io() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-client-{}-{}.sock",
            std::process::id(),
            unix_ms().unwrap()
        ));
        let listener = UnixListener::bind(&path).unwrap();
        let (done_sender, done_receiver) = std_mpsc::channel();
        let server = thread::spawn(move || {
            for _ in 0..20 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut length = [0_u8; 4];
                stream.read_exact(&mut length).unwrap();
                let mut body = vec![0_u8; u32::from_be_bytes(length) as usize];
                stream.read_exact(&mut body).unwrap();
                let event: MonitorEvent = serde_json::from_slice(&body).unwrap();
                stream.write_all(&event.sequence.to_be_bytes()).unwrap();
            }
            done_sender.send(()).unwrap();
        });
        let client =
            MonitorClient::start(MonitorProducer::ExecutorClient, path.clone(), 64).unwrap();
        let started = Instant::now();
        for _ in 0..20 {
            assert!(
                client
                    .try_emit(MonitorEventPayload::new(MonitorStage::TriggerReceived))
                    .accepted
            );
        }
        assert!(started.elapsed() < Duration::from_millis(50));
        done_receiver.recv_timeout(Duration::from_secs(3)).unwrap();
        drop(client);
        server.join().unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn disabled_client_is_non_blocking_and_reports_no_delivery() {
        let client = MonitorClient::disabled();
        let result = client.try_emit(MonitorEventPayload::new(MonitorStage::TriggerReceived));
        assert_eq!(result.sequence, 0);
        assert!(!result.accepted);
    }
}

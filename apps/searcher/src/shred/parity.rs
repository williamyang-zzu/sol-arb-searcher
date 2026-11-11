//! Bounded observational comparison of supported estimates, including non-material swaps.
//! Never admits a signal, waits for a counterpart or issues a query.
use arb_contracts::Address;
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

const CAPACITY: usize = 8192;
const TTL: Duration = Duration::from_secs(5);
type Key = ([u8; 64], u64, Address);
#[derive(Clone, Copy)]
pub(crate) struct Estimate {
    pub state_slot: u64,
    pub state_version: u64,
    pub received: Instant,
    pub ready: Instant,
    pub movement_bps: u32,
    pub material: bool,
}
struct Record {
    created: Instant,
    estimate: Option<Estimate>,
    executed: Option<(Instant, Option<u32>)>,
    compared: bool,
}
impl Default for Record {
    fn default() -> Self {
        Self {
            created: Instant::now(),
            estimate: None,
            executed: None,
            compared: false,
        }
    }
}
#[derive(Default)]
struct State {
    records: BTreeMap<Key, Record>,
    order: VecDeque<(Key, Instant)>,
}
#[derive(Serialize)]
struct Comparison {
    signature: String,
    slot: u64,
    pool: Address,
    state_slot: u64,
    state_version: u64,
    predicted_move_bps: u32,
    executed_move_bps: Option<u32>,
    material_estimate: bool,
    receipt_lead_us: i64,
    estimate_ready_lead_us: i64,
}
#[derive(Default)]
struct Counters {
    estimates: AtomicU64,
    executions: AtomicU64,
    matched: AtomicU64,
    expired: AtomicU64,
    evicted: AtomicU64,
    busy: AtomicU64,
    export_dropped: AtomicU64,
}
struct Inner {
    state: Mutex<State>,
    counts: Counters,
    output: mpsc::Sender<Comparison>,
}
#[derive(Clone, Default)]
pub struct ParityDiagnostics(Option<Arc<Inner>>);
impl ParityDiagnostics {
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        if !enabled {
            return Self::default();
        }
        let (output, mut rx) = mpsc::channel::<Comparison>(128);
        tokio::spawn(async move {
            while let Some(value) = rx.recv().await {
                if let Ok(json) = serde_json::to_string(&value) {
                    tracing::info!(diagnostic_json=%json,"shred supported estimate comparison");
                }
            }
        });
        Self(Some(Arc::new(Inner {
            state: Mutex::default(),
            counts: Counters::default(),
            output,
        })))
    }
    pub(crate) fn estimate(&self, signature: &str, slot: u64, pool: Address, estimate: Estimate) {
        self.update(signature, slot, pool, Some(estimate), None);
    }
    pub fn execution(
        &self,
        signature: &str,
        slot: u64,
        pool: Address,
        movement: Option<u32>,
        received: Instant,
    ) {
        self.update(signature, slot, pool, None, Some((received, movement)));
    }
    fn update(
        &self,
        signature: &str,
        slot: u64,
        pool: Address,
        estimate: Option<Estimate>,
        executed: Option<(Instant, Option<u32>)>,
    ) {
        let Some(inner) = &self.0 else {
            return;
        };
        let mut bytes = [0; 64];
        if signature.len() > 88 || bs58::decode(signature).onto(&mut bytes[..]).ok() != Some(64) {
            return;
        }
        let count = if estimate.is_some() {
            &inner.counts.estimates
        } else {
            &inner.counts.executions
        };
        count.fetch_add(1, Ordering::Relaxed);
        let Ok(mut state) = inner.state.try_lock() else {
            inner.counts.busy.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let now = Instant::now();
        // Bounded maintenance. Expired records are never reused even if cleanup lags.
        for _ in 0..64 {
            if state
                .order
                .front()
                .is_none_or(|(_, at)| now.saturating_duration_since(*at) < TTL)
            {
                break;
            }
            let (key, _) = state.order.pop_front().expect("front exists");
            state.records.remove(&key);
            inner.counts.expired.fetch_add(1, Ordering::Relaxed);
        }
        let key = (bytes, slot, pool);
        if !state.records.contains_key(&key) {
            if state.records.len() >= CAPACITY {
                if let Some((old, _)) = state.order.pop_front() {
                    state.records.remove(&old);
                    inner.counts.evicted.fetch_add(1, Ordering::Relaxed);
                }
            }
            state.records.insert(key, Record::default());
            state.order.push_back((key, now));
        }
        let record = state.records.get_mut(&key).expect("inserted");
        if record.compared || now.saturating_duration_since(record.created) >= TTL {
            return;
        }
        if record.estimate.is_none() {
            record.estimate = estimate;
        }
        if record.executed.is_none() {
            record.executed = executed;
        }
        let (Some(estimate), Some((received, movement))) = (record.estimate, record.executed)
        else {
            return;
        };
        record.compared = true;
        let comparison = Comparison {
            signature: signature.to_owned(),
            slot,
            pool,
            state_slot: estimate.state_slot,
            state_version: estimate.state_version,
            predicted_move_bps: estimate.movement_bps,
            executed_move_bps: movement,
            material_estimate: estimate.material,
            receipt_lead_us: signed_us(estimate.received, received),
            estimate_ready_lead_us: signed_us(estimate.ready, received),
        };
        drop(state);
        inner.counts.matched.fetch_add(1, Ordering::Relaxed);
        if inner.output.try_send(comparison).is_err() {
            inner.counts.export_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[must_use]
    pub fn snapshot(&self) -> Option<serde_json::Value> {
        let c = &self.0.as_ref()?.counts;
        Some(
            serde_json::json!({"estimates":c.estimates.load(Ordering::Relaxed),"executions":c.executions.load(Ordering::Relaxed),"matched":c.matched.load(Ordering::Relaxed),"expired":c.expired.load(Ordering::Relaxed),"evicted":c.evicted.load(Ordering::Relaxed),"busy":c.busy.load(Ordering::Relaxed),"export_dropped":c.export_dropped.load(Ordering::Relaxed),"capacity":CAPACITY,"ttl_ms":TTL.as_millis()}),
        )
    }
}
fn signed_us(origin: Instant, at: Instant) -> i64 {
    if at >= origin {
        i64::try_from(at.duration_since(origin).as_micros()).unwrap_or(i64::MAX)
    } else {
        -i64::try_from(origin.duration_since(at).as_micros()).unwrap_or(i64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn diagnostics() -> (ParityDiagnostics, mpsc::Receiver<Comparison>) {
        let (output, rx) = mpsc::channel(1);
        (
            ParityDiagnostics(Some(Arc::new(Inner {
                state: Mutex::default(),
                counts: Counters::default(),
                output,
            }))),
            rx,
        )
    }
    #[test]
    fn either_arrival_order_preserves_first_receipt_and_negative_ready_lead() {
        for executed_first in [false, true] {
            let (d, mut rx) = diagnostics();
            let signature = bs58::encode([1; 64]).into_string();
            let pool = Address::new([2; 32]);
            let now = Instant::now();
            let estimate = Estimate {
                state_slot: 99,
                state_version: 3,
                received: now,
                ready: now + Duration::from_millis(13),
                movement_bps: 1819,
                material: false,
            };
            if executed_first {
                d.execution(
                    &signature,
                    100,
                    pool,
                    Some(2000),
                    now + Duration::from_millis(10),
                );
            }
            d.estimate(&signature, 100, pool, estimate);
            if !executed_first {
                d.execution(
                    &signature,
                    100,
                    pool,
                    Some(2000),
                    now + Duration::from_millis(10),
                );
            }
            let sample = rx.try_recv().unwrap();
            assert_eq!(sample.receipt_lead_us, 10000);
            assert_eq!(sample.estimate_ready_lead_us, -3000);
            assert_eq!(sample.predicted_move_bps, 1819);
            assert_eq!(sample.executed_move_bps, Some(2000));
            assert!(!sample.material_estimate);
            d.execution(&signature, 100, pool, Some(1), now);
            assert!(rx.try_recv().is_err());
        }
    }
    #[test]
    fn pool_slot_unknown_movement_contention_and_export_loss_remain_explicit() {
        let (d, mut rx) = diagnostics();
        let sig = bs58::encode([1; 64]).into_string();
        let pool = Address::new([2; 32]);
        let now = Instant::now();
        let estimate = Estimate {
            state_slot: 99,
            state_version: 1,
            received: now,
            ready: now,
            movement_bps: 1,
            material: false,
        };
        d.estimate(&sig, 100, pool, estimate);
        d.execution(&sig, 100, Address::new([3; 32]), Some(0), now);
        d.execution(&sig, 101, pool, Some(0), now);
        assert!(rx.try_recv().is_err());
        d.execution(&sig, 100, pool, None, now);
        assert_eq!(rx.try_recv().unwrap().executed_move_bps, None);
        let inner = d.0.as_ref().unwrap();
        let lock = inner.state.lock().unwrap();
        d.execution(&sig, 100, pool, None, now);
        drop(lock);
        assert_eq!(inner.counts.busy.load(Ordering::Relaxed), 1);
        for slot in [102, 103] {
            d.estimate(&sig, slot, pool, estimate);
            d.execution(&sig, slot, pool, Some(1), now);
        }
        assert_eq!(inner.counts.export_dropped.load(Ordering::Relaxed), 1);
        let disabled = ParityDiagnostics::default();
        disabled.execution(&sig, 100, pool, None, now);
        assert!(disabled.snapshot().is_none());
    }
    #[test]
    fn retention_is_bounded_and_expired_pairs_cannot_match_during_partial_cleanup() {
        let (d, mut rx) = diagnostics();
        let sig = bs58::encode([1; 64]).into_string();
        let pool = Address::new([2; 32]);
        let now = Instant::now();
        for slot in 0..(CAPACITY as u64 + 100) {
            d.execution(&sig, slot, pool, Some(0), now);
        }
        let inner = d.0.as_ref().unwrap();
        assert_eq!(inner.state.lock().unwrap().records.len(), CAPACITY);
        assert_eq!(inner.counts.evicted.load(Ordering::Relaxed), 100);
        let key = ([1; 64], CAPACITY as u64 + 99, pool);
        inner
            .state
            .lock()
            .unwrap()
            .records
            .get_mut(&key)
            .unwrap()
            .created = now.checked_sub(TTL).unwrap();
        d.estimate(
            &sig,
            key.1,
            pool,
            Estimate {
                state_slot: 99,
                state_version: 1,
                received: now,
                ready: now,
                movement_bps: 0,
                material: false,
            },
        );
        assert!(rx.try_recv().is_err());
    }
}

//! Opt-in bounded evidence only. Never authorizes a signal or waits on the main lane.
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

const TRACE_CAPACITY: usize = 65_536;
const TRACE_TTL: Duration = Duration::from_secs(30);
const MAX_STEPS: usize = 20;
const EXPORT_CAPACITY: usize = 256;
const BUCKETS_US: [u64; 16] = [
    1,
    10,
    50,
    100,
    500,
    1_000,
    5_000,
    10_000,
    50_000,
    100_000,
    500_000,
    1_000_000,
    2_000_000,
    5_000_000,
    10_000_000,
    u64::MAX,
];
type Key = ([u8; 64], u64);

#[derive(Clone, Debug, Default, Serialize)]
pub struct Histogram {
    count: u64,
    total_us: u64,
    max_us: u64,
    buckets: [u64; 16],
}
impl Histogram {
    fn observe(&mut self, value: Duration) {
        let us = micros(value);
        self.count = self.count.saturating_add(1);
        self.total_us = self.total_us.saturating_add(us);
        self.max_us = self.max_us.max(us);
        let i = BUCKETS_US.iter().position(|b| us <= *b).unwrap_or(15);
        self.buckets[i] = self.buckets[i].saturating_add(1);
    }
}
fn micros(value: Duration) -> u64 {
    u64::try_from(value.as_micros()).unwrap_or(u64::MAX)
}
fn offset(origin: Instant, at: Instant) -> i64 {
    if at >= origin {
        i64::try_from(micros(at.duration_since(origin))).unwrap_or(i64::MAX)
    } else {
        -i64::try_from(micros(origin.duration_since(at))).unwrap_or(i64::MAX)
    }
}

fn signature_bytes(value: &str) -> Option<[u8; 64]> {
    if value.len() > 88 {
        return None;
    }
    let mut bytes = [0; 64];
    (bs58::decode(value).onto(&mut bytes[..]).ok()? == 64).then_some(bytes)
}

#[derive(Clone, Serialize)]
struct Step {
    stage: &'static str,
    offset_us: i64,
}
struct Record {
    origin: Instant,
    entry_at: Option<Instant>,
    version: Option<&'static str>,
    steps: Vec<(&'static str, Instant)>,
    material: bool,
    cohort_slots: Vec<u64>, // Actual RPC context slots only; no amounts or policy values
    prediction_failure: Option<Box<crate::prewarm::prediction::PredictionFailure>>,
}
#[derive(Clone, Serialize)]
struct Trace {
    signature: String,
    slot: u64,
    entry_seen: bool,
    version: Option<&'static str>,
    raw_drop_batches_same_slot: Option<u64>,
    steps: Vec<Step>,
    cohort_slots: Vec<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prediction_failure: Option<Box<crate::prewarm::prediction::PredictionFailure>>,
}
struct State {
    records: BTreeMap<Key, Record>,
    order: VecDeque<Key>,
    counters: BTreeMap<&'static str, u64>,
    histograms: BTreeMap<&'static str, Histogram>,
    raw_drops: BTreeMap<u64, u64>,
    capacity: usize,
    ttl: Duration,
}
impl State {
    fn count(&mut self, name: &'static str) {
        if self.counters.len() < 128 || self.counters.contains_key(name) {
            let n = self.counters.entry(name).or_default();
            *n = n.saturating_add(1);
        }
    }
    fn record(&mut self, key: Key, now: Instant) -> &mut Record {
        // Bounded cleanup per call; a long idle period cannot monopolize ingestion.
        for _ in 0..64 {
            let Some(first) = self.order.front() else {
                break;
            };
            if self
                .records
                .get(first)
                .is_some_and(|r| now.saturating_duration_since(r.origin) < self.ttl)
            {
                break;
            }
            let old = self.order.pop_front().expect("front exists");
            self.records.remove(&old);
            self.count("trace-expired");
        }
        if !self.records.contains_key(&key) {
            if self.records.len() >= self.capacity {
                if let Some(old) = self.order.pop_front() {
                    self.records.remove(&old);
                    self.count("trace-evicted");
                }
            }
            self.order.push_back(key);
            self.records.insert(
                key,
                Record {
                    origin: now,
                    entry_at: None,
                    version: None,
                    steps: Vec::new(),
                    material: false,
                    cohort_slots: Vec::new(),
                    prediction_failure: None,
                },
            );
        }
        let r = self.records.get_mut(&key).expect("record inserted");
        if now.saturating_duration_since(r.origin) >= self.ttl {
            *r = Record {
                origin: now,
                entry_at: None,
                version: None,
                steps: Vec::new(),
                material: false,
                cohort_slots: Vec::new(),
                prediction_failure: None,
            };
        }
        r
    }
    fn trace(&self, key: Key) -> Option<Trace> {
        let r = self.records.get(&key)?;
        if !r.material {
            return None;
        }
        let origin = r.entry_at.unwrap_or(r.origin);
        Some(Trace {
            signature: bs58::encode(key.0).into_string(),
            slot: key.1,
            entry_seen: r.entry_at.is_some(),
            version: r.version,
            cohort_slots: r.cohort_slots.clone(),
            prediction_failure: r.prediction_failure.clone(),
            raw_drop_batches_same_slot: self.raw_drops.get(&key.1).copied(),
            steps: r
                .steps
                .iter()
                .map(|(stage, at)| Step {
                    stage,
                    offset_us: offset(origin, *at),
                })
                .collect(),
        })
    }
}
struct Inner {
    state: Mutex<State>,
    busy: AtomicU64,
    export_dropped: AtomicU64,
    exporter: mpsc::Sender<Trace>,
}
#[derive(Clone, Default)]
pub struct Diagnostics(Option<Arc<Inner>>);
impl Diagnostics {
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        if !enabled {
            return Self::default();
        }
        let (sender, mut receiver) = mpsc::channel::<Trace>(EXPORT_CAPACITY);
        tokio::spawn(async move {
            while let Some(trace) = receiver.recv().await {
                if let Ok(json) = serde_json::to_string(&trace) {
                    tracing::info!(diagnostic_json=%json, "shred signature trace");
                }
            }
        });
        Self(Some(Arc::new(Inner {
            state: Mutex::new(State {
                records: BTreeMap::new(),
                order: VecDeque::new(),
                counters: BTreeMap::new(),
                histograms: BTreeMap::new(),
                raw_drops: BTreeMap::new(),
                capacity: TRACE_CAPACITY,
                ttl: TRACE_TTL,
            }),
            busy: AtomicU64::new(0),
            export_dropped: AtomicU64::new(0),
            exporter: sender,
        })))
    }
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }
    fn access<T>(&self, f: impl FnOnce(&mut State) -> T) -> Option<T> {
        let inner = self.0.as_ref()?;
        let Ok(mut state) = inner.state.try_lock() else {
            inner.busy.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        Some(f(&mut state))
    }
    fn export(&self, trace: Option<Trace>) {
        if let (Some(inner), Some(trace)) = (&self.0, trace) {
            if inner.exporter.try_send(trace).is_err() {
                inner.export_dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    pub fn count_n(&self, name: &'static str, count: usize) {
        if count == 0 {
            return;
        }
        self.access(|s| {
            if s.counters.len() < 128 || s.counters.contains_key(name) {
                let n = s.counters.entry(name).or_default();
                *n = n.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
            }
        });
    }
    pub fn count(&self, name: &'static str) {
        self.access(|s| s.count(name));
    }
    pub fn duration(&self, name: &'static str, duration: Duration) {
        self.access(|s| {
            if s.histograms.len() < 32 || s.histograms.contains_key(name) {
                s.histograms.entry(name).or_default().observe(duration);
            }
        });
    }
    #[must_use]
    pub fn timer(&self, name: &'static str) -> Timer {
        Timer {
            diagnostics: self.clone(),
            name,
            start: Instant::now(),
        }
    }
    pub fn raw_drop(&self, slot: u64) {
        self.access(|s| {
            s.count("raw-queue-full");
            if s.raw_drops.len() >= 128 && !s.raw_drops.contains_key(&slot) {
                s.raw_drops.pop_first();
            }
            let n = s.raw_drops.entry(slot).or_default();
            *n = n.saturating_add(1);
        });
    }
    pub fn wire(&self, signature: [u8; 64], slot: u64, received: Instant, version: &'static str) {
        let trace = self
            .access(|s| {
                let key = (signature, slot);
                let r = s.record(key, Instant::now());
                if r.entry_at.is_some() {
                    s.count("entry-duplicate-seen");
                    return None;
                }
                r.entry_at = Some(received);
                r.version = Some(version);
                let steps = [
                    ("entry-received", received),
                    (
                        if version == "v1" {
                            "v1-skipped"
                        } else {
                            "wire-decoded"
                        },
                        Instant::now(),
                    ),
                ];
                let available = MAX_STEPS.saturating_sub(r.steps.len());
                r.steps.extend(steps.into_iter().take(available));
                if available < 2 {
                    s.count("trace-step-full");
                }
                s.trace(key)
            })
            .flatten();
        self.export(trace);
    }
    pub fn point(&self, signature: &str, slot: u64, stage: &'static str) {
        if !self.enabled() {
            return;
        }
        let Some(signature) = signature_bytes(signature) else {
            self.count("invalid-diagnostic-signature");
            return;
        };
        let trace = self
            .access(|s| {
                s.count(stage);
                let key = (signature, slot);
                let r = s.record(key, Instant::now());
                if r.steps.iter().any(|(old, _)| *old == stage) {
                    return None;
                }
                if r.steps.len() < MAX_STEPS {
                    r.steps.push((stage, Instant::now()));
                } else {
                    s.count("trace-step-full");
                }
                s.trace(key)
            })
            .flatten();
        self.export(trace);
    }
    /// Retain original-guard evidence, exported only for a joined Material Event.
    pub fn prediction_failure(
        &self,
        signature: &str,
        slot: u64,
        failure: crate::prewarm::prediction::PredictionFailure,
    ) {
        if !self.enabled() {
            return;
        }
        let Some(signature) = signature_bytes(signature) else {
            return;
        };
        let stage = failure.reason.label();
        let trace = self
            .access(|s| {
                s.count(stage);
                let key = (signature, slot);
                let r = s.record(key, Instant::now());
                r.prediction_failure
                    .get_or_insert_with(|| Box::new(failure));
                if !r.steps.iter().any(|(old, _)| *old == stage) && r.steps.len() < MAX_STEPS {
                    r.steps.push((stage, Instant::now()));
                }
                s.trace(key)
            })
            .flatten();
        self.export(trace);
    }
    pub fn since(&self, signature: &str, slot: u64, stage: &'static str, metric: &'static str) {
        if !self.enabled() {
            return;
        }
        let Some(signature) = signature_bytes(signature) else {
            return;
        };
        self.access(|s| {
            if let Some(at) = s.records.get(&(signature, slot)).and_then(|r| {
                r.steps
                    .iter()
                    .find(|(old, _)| *old == stage)
                    .map(|(_, at)| *at)
            }) {
                if s.histograms.len() >= 32 && !s.histograms.contains_key(metric) {
                    s.count("histogram-budget");
                    return;
                }
                s.histograms
                    .entry(metric)
                    .or_default()
                    .observe(at.elapsed());
            } else {
                s.count("timing-witness-missing");
            }
        });
    }
    /// Watch only already-public executed Material Events; absence never implies a drop.
    pub fn material(&self, signature: &str, slot: u64, received: Instant) {
        if !self.enabled() {
            return;
        }
        let Some(signature) = signature_bytes(signature) else {
            return;
        };
        let trace = self
            .access(|s| {
                s.count("executed-material-observed");
                let key = (signature, slot);
                let r = s.record(key, Instant::now());
                r.material = true;
                if !r
                    .steps
                    .iter()
                    .any(|(stage, _)| *stage == "executed-material")
                    && r.steps.len() < MAX_STEPS
                {
                    r.steps.push(("executed-material", received));
                }
                s.trace(key)
            })
            .flatten();
        self.export(trace);
    }
    pub fn cohorts(&self, signature: &str, slot: u64, slots: impl Iterator<Item = u64>) {
        if !self.enabled() {
            return;
        }
        let Some(signature) = signature_bytes(signature) else {
            return;
        };
        self.access(|s| {
            s.record((signature, slot), Instant::now()).cohort_slots = slots.take(2).collect();
        });
    }
    #[must_use]
    pub fn snapshot(&self) -> Option<serde_json::Value> {
        let inner = self.0.as_ref()?;
        self.access(|s| serde_json::json!({"counters":s.counters,"latencies":s.histograms,"bucket_upper_bounds_us":BUCKETS_US,"trace_records":s.records.len(),"trace_capacity":s.capacity,"trace_ttl_ms":s.ttl.as_millis(),"diagnostic_busy":inner.busy.load(Ordering::Relaxed),"diagnostic_export_dropped":inner.export_dropped.load(Ordering::Relaxed)}))
    }
    pub fn report(&self) {
        if let Some(data) = self.snapshot() {
            tracing::info!(diagnostic_json=%data,"shred pipeline diagnostics");
        }
    }
}
pub struct Timer {
    diagnostics: Diagnostics,
    name: &'static str,
    start: Instant,
}
impl Drop for Timer {
    fn drop(&mut self) {
        self.diagnostics.duration(self.name, self.start.elapsed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(capacity: usize) -> State {
        State {
            records: BTreeMap::new(),
            order: VecDeque::new(),
            counters: BTreeMap::new(),
            histograms: BTreeMap::new(),
            raw_drops: BTreeMap::new(),
            capacity,
            ttl: TRACE_TTL,
        }
    }
    fn diagnostic(capacity: usize) -> (Diagnostics, mpsc::Receiver<Trace>) {
        let (exporter, receiver) = mpsc::channel(capacity);
        (
            Diagnostics(Some(Arc::new(Inner {
                state: Mutex::new(state(4)),
                busy: AtomicU64::new(0),
                export_dropped: AtomicU64::new(0),
                exporter,
            }))),
            receiver,
        )
    }
    #[test]
    fn missing_entry_remains_unknown_and_late_v1_observation_keeps_signed_time() {
        let (d, mut rx) = diagnostic(8);
        let signature = bs58::encode([9; 64]).into_string();
        let earlier = Instant::now();
        d.raw_drop(101);
        d.material(&signature, 100, earlier);
        let unknown = rx.try_recv().unwrap();
        assert!(!unknown.entry_seen);
        assert_eq!(unknown.version, None);
        assert_eq!(unknown.raw_drop_batches_same_slot, None);
        d.wire([9; 64], 100, earlier + Duration::from_millis(10), "v1");
        let late = rx.try_recv().unwrap();
        assert!(late.entry_seen);
        assert_eq!(late.version, Some("v1"));
        assert_eq!(
            late.steps
                .iter()
                .find(|s| s.stage == "executed-material")
                .unwrap()
                .offset_us,
            -10_000
        );
        assert!(late.steps.iter().any(|s| s.stage == "v1-skipped"));
        d.wire([9; 64], 100, earlier, "v1"); // duplicate must not rewrite first ingress
        assert!(rx.try_recv().is_err());
        let inner = d.0.as_ref().unwrap();
        let s = inner.state.lock().unwrap();
        assert_eq!(
            s.records[&([9; 64], 100)].entry_at,
            Some(earlier + Duration::from_millis(10))
        );
    }
    #[test]
    fn bounded_cache_expiry_and_slot_forks_never_invent_matching_evidence() {
        let mut s = state(2);
        let at = Instant::now();
        for key in [([1; 64], 100), ([1; 64], 101), ([2; 64], 100)] {
            s.record(key, at);
        }
        assert_eq!(s.records.len(), 2);
        assert!(!s.records.contains_key(&([1; 64], 100)));
        assert_eq!(s.counters["trace-evicted"], 1);
        s.record(([3; 64], 105), at + TRACE_TTL);
        assert_eq!(s.records.len(), 1);
        assert_eq!(s.order.len(), 1);
        assert_eq!(s.counters["trace-expired"], 2);
    }
    #[test]
    fn full_export_lane_and_busy_lock_do_not_wait_or_modify_processing() {
        let (d, mut rx) = diagnostic(1);
        let sig = bs58::encode([1; 64]).into_string();
        d.material(&sig, 10, Instant::now());
        d.point(&sig, 10, "lookup-timeout");
        let inner = d.0.as_ref().unwrap();
        assert_eq!(inner.export_dropped.load(Ordering::Relaxed), 1);
        let guard = inner.state.lock().unwrap();
        d.point(&sig, 10, "must-not-wait");
        assert_eq!(inner.busy.load(Ordering::Relaxed), 1);
        drop(guard);
        assert!(rx.try_recv().is_ok());
        assert!(!inner
            .state
            .lock()
            .unwrap()
            .counters
            .contains_key("must-not-wait"));
    }
    #[test]
    fn histogram_buckets_and_step_limit_are_bounded_and_disabled_mode_has_no_state() {
        let mut h = Histogram::default();
        h.observe(Duration::from_micros(101));
        h.observe(Duration::from_millis(2));
        assert_eq!(h.count, 2);
        assert_eq!(h.total_us, 2101);
        assert_eq!(h.max_us, 2000);
        assert_eq!(h.buckets[4], 1);
        assert_eq!(h.buckets[6], 1);
        let (d, mut rx) = diagnostic(32);
        let sig = bs58::encode([2; 64]).into_string();
        let stages = [
            "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q",
            "r", "s", "t", "u",
        ];
        for stage in stages {
            d.point(&sig, 5, stage);
        }
        d.material(&sig, 5, Instant::now());
        d.wire([2; 64], 5, Instant::now(), "legacy");
        while let Ok(trace) = rx.try_recv() {
            assert!(trace.steps.len() <= MAX_STEPS);
        }
        let disabled = Diagnostics::new(false);
        disabled.material(&sig, 5, Instant::now());
        assert!(disabled.0.is_none());
    }
    #[test]
    fn original_prediction_failure_is_bounded_and_exported_only_after_material_join() {
        use crate::prewarm::prediction::HistoryMiss;
        use crate::prewarm::prediction::{DependencyMiss, PredictionFailure};
        let (d, mut rx) = diagnostic(8);
        let signature = bs58::encode([8; 64]).into_string();
        d.wire([8; 64], 12, Instant::now(), "v0");
        let first = PredictionFailure {
            reason: HistoryMiss::Dependencies,
            dependency: Some(DependencyMiss::PredictionAccountBudget),
            evidence: None,
        };
        d.prediction_failure(&signature, 12, first);
        assert!(rx.try_recv().is_err());
        d.material(&signature, 12, Instant::now());
        let trace = rx.try_recv().unwrap();
        assert_eq!(
            trace.prediction_failure.as_ref().unwrap().dependency,
            Some(DependencyMiss::PredictionAccountBudget)
        );
        d.prediction_failure(
            &signature,
            12,
            PredictionFailure {
                reason: HistoryMiss::Dependencies,
                dependency: Some(DependencyMiss::PlanPending),
                evidence: None,
            },
        );
        let later = rx.try_recv().unwrap();
        assert_eq!(
            later.prediction_failure.as_ref().unwrap().dependency,
            Some(DependencyMiss::PredictionAccountBudget)
        );
    }
}

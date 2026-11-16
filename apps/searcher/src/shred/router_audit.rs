//! Opt-in, finite router evidence. No RPC, awaited export, policy values or trader accounts.
use super::runtime::{IntentEvent, StateVersion};
use crate::material_event::MaterialSignal;
use arb_protocol_adapters::{large_trade::RouterProfile, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use tokio::sync::mpsc;

const QUEUE: usize = 16;
const MAX_RECORDS_PER_PROFILE: u64 = 2048;
const MAX_COHORTS_PER_PROFILE: u64 = 512;
const MAX_ACCOUNTS: usize = 32;
const MAX_BYTES: usize = 65_536;

struct Evidence {
    profile: &'static str,
    signature: String,
    slot: u64,
    instruction_index: u32,
    epoch: u64,
    received_at_unix_ms: u64,
    elapsed_us: u64,
    stage: &'static str,
    failure: Option<crate::prewarm::prediction::PredictionFailure>,
    cohort: Option<Cohort>,
}
struct Cohort {
    state_slot: u64,
    state_version: u64,
    seal_before_receipt_us: u64,
    quote_lamports: u64,
    movement_bps: Option<u32>,
    accounts: Vec<AccountSnapshot>,
}
#[derive(Default)]
struct Counters {
    records: [AtomicU64; 14],
    cohorts: [AtomicU64; 14],
    dropped: AtomicU64,
    budget_rejected: AtomicU64,
    oversized: AtomicU64,
}
struct Inner {
    output: mpsc::Sender<Evidence>,
    counts: Counters,
}
#[derive(Clone, Default)]
pub(crate) struct RouterAudit(Option<Arc<Inner>>);
fn index(profile: RouterProfile) -> usize {
    match profile {
        RouterProfile::PumpAppSell => 0,
        RouterProfile::AxiomPumpSell => 1,
        RouterProfile::JupiterPumpV2 => 2,
        RouterProfile::AxiomPumpBuy => 3,
        RouterProfile::JupiterPumpSplitBuy => 4,
        RouterProfile::StbotPumpSell => 5,
        RouterProfile::PumpSellV2 => 6,
        RouterProfile::JupiterPumpFeeSell => 7,
        RouterProfile::PumpIsolatedBuy => 8,
        RouterProfile::OkxPumpSplitSell => 9,
        RouterProfile::JupiterPumpParallelBuy => 10,
        RouterProfile::PumpAppLimitSell => 11,
        RouterProfile::AxiomPumpExtendedBuy => 12,
        RouterProfile::PumpBuyExactQuoteV2 => 13,
    }
}
fn reserve(counter: &AtomicU64, limit: u64) -> bool {
    counter
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            (n < limit).then(|| n + 1)
        })
        .is_ok()
}
impl RouterAudit {
    pub(crate) fn new(enabled: bool) -> Self {
        if !enabled {
            return Self::default();
        }
        let (output, mut rx) = mpsc::channel::<Evidence>(QUEUE);
        tokio::spawn(async move {
            while let Some(record) = rx.recv().await {
                let cohort = record.cohort.map(|c| {
                    let accounts: Vec<_> = c.accounts.into_iter().map(|a| {
                        serde_json::json!({"address":a.address,"owner":a.owner,"slot":a.slot,"local_sequence":a.local_sequence,"data_base64":STANDARD.encode(a.data)})
                    }).collect();
                    serde_json::json!({"state_slot":c.state_slot,"state_version":c.state_version,"seal_before_receipt_us":c.seal_before_receipt_us,"quote_lamports":c.quote_lamports,"movement_bps":c.movement_bps,"accounts":accounts})
                });
                let value = serde_json::json!({"profile":record.profile,"signature":record.signature,"slot":record.slot,"instruction_index":record.instruction_index,"epoch":record.epoch,"received_at_unix_ms":record.received_at_unix_ms,"elapsed_us":record.elapsed_us,"stage":record.stage,"failure":record.failure,"cohort":cohort});
                tracing::info!(diagnostic_json=%value,"shred router evidence");
            }
        });
        Self(Some(Arc::new(Inner {
            output,
            counts: Counters::default(),
        })))
    }
    pub(crate) fn stage(
        &self,
        event: &IntentEvent,
        stage: &'static str,
        failure: Option<crate::prewarm::prediction::PredictionFailure>,
    ) {
        self.record(event, stage, failure, None);
    }
    pub(crate) fn estimate(
        &self,
        event: &IntentEvent,
        state: &StateVersion,
        signal: &MaterialSignal,
        max_bins: usize,
    ) {
        self.record(event, "estimated", None, Some((state, signal, max_bins)));
    }
    fn record(
        &self,
        event: &IntentEvent,
        stage: &'static str,
        failure: Option<crate::prewarm::prediction::PredictionFailure>,
        estimate: Option<(&StateVersion, &MaterialSignal, usize)>,
    ) {
        let (Some(inner), Some(profile)) = (&self.0, event.intent.router_profile()) else {
            return;
        };
        let i = index(profile);
        let Ok(permit) = inner.output.try_reserve() else {
            inner.counts.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if !reserve(&inner.counts.records[i], MAX_RECORDS_PER_PROFILE) {
            inner.counts.budget_rejected.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let cohort = estimate.and_then(|(state, signal, max_bins)| {
            if !reserve(&inner.counts.cohorts[i], MAX_COHORTS_PER_PROFILE) {
                inner.counts.budget_rejected.fetch_add(1, Ordering::Relaxed);
                return None;
            }
            // Retain only protocol pricing dependencies, never unrelated route/trader accounts.
            let Ok(keys) = event.intent.impact_dependencies(&state.accounts, max_bins) else {
                inner.counts.oversized.fetch_add(1, Ordering::Relaxed);
                return None;
            };
            if keys.len() > MAX_ACCOUNTS {
                inner.counts.oversized.fetch_add(1, Ordering::Relaxed);
                return None;
            }
            let selected: Vec<_> = state
                .accounts
                .iter()
                .filter(|a| keys.contains(&a.address))
                .collect();
            let bytes = selected
                .iter()
                .try_fold(0_usize, |n, a| n.checked_add(a.data.len()));
            if selected.len() != keys.len() || bytes.is_none_or(|n| n > MAX_BYTES) {
                inner.counts.oversized.fetch_add(1, Ordering::Relaxed);
                return None;
            }
            Some(Cohort {
                state_slot: state.slot,
                state_version: state.version,
                seal_before_receipt_us: u64::try_from(
                    event
                        .received_at
                        .saturating_duration_since(state.fetched_at)
                        .as_micros(),
                )
                .unwrap_or(u64::MAX),
                quote_lamports: signal.trigger_trade_quote_lamports,
                movement_bps: signal.price_move_bps,
                accounts: selected.into_iter().cloned().collect(),
            })
        });
        permit.send(Evidence {
            profile: profile.as_str(),
            signature: event.signature.clone(),
            slot: event.slot,
            instruction_index: event.instruction_index,
            epoch: event.source_epoch,
            received_at_unix_ms: event.received_at_unix_ms,
            elapsed_us: u64::try_from(event.received_at.elapsed().as_micros()).unwrap_or(u64::MAX),
            stage,
            failure,
            cohort,
        });
    }
    pub(crate) fn snapshot(&self) -> Option<serde_json::Value> {
        let c = &self.0.as_ref()?.counts;
        Some(
            serde_json::json!({"records":c.records.each_ref().map(|v|v.load(Ordering::Relaxed)),"cohorts":c.cohorts.each_ref().map(|v|v.load(Ordering::Relaxed)),"queue_dropped":c.dropped.load(Ordering::Relaxed),"budget_rejected":c.budget_rejected.load(Ordering::Relaxed),"oversized_or_missing":c.oversized.load(Ordering::Relaxed),"records_per_profile_limit":MAX_RECORDS_PER_PROFILE,"cohorts_per_profile_limit":MAX_COHORTS_PER_PROFILE,"queue_capacity":QUEUE,"max_cohort_bytes":MAX_BYTES}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shred::{transaction, wire};
    use serde_json::Value;
    use std::time::{Duration, Instant};

    fn event() -> IntentEvent {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../crates/protocol-adapters/fixtures/router-original-targets.json"
        ))
        .unwrap();
        let row = &fixture["rows"][0];
        let mut batch = wire::fixture_batch(&[]);
        batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
        batch.extend(
            STANDARD
                .decode(row["transaction_base64"].as_str().unwrap())
                .unwrap(),
        );
        let tx = wire::decode_batch(&batch).unwrap().transactions.remove(0);
        let keys = transaction::resolve_keys(&tx, 1, &[]).unwrap();
        let (instruction_index, intent) = transaction::extract(&tx, &keys).unwrap();
        IntentEvent {
            source_epoch: 7,
            slot: 101,
            signature: row["signature"].as_str().unwrap().into(),
            instruction_index,
            received_at: Instant::now(),
            received_at_unix_ms: 1000,
            intent,
        }
    }
    fn audit() -> (RouterAudit, mpsc::Receiver<Evidence>) {
        let (output, rx) = mpsc::channel(1);
        (
            RouterAudit(Some(Arc::new(Inner {
                output,
                counts: Counters::default(),
            }))),
            rx,
        )
    }
    #[test]
    fn finite_export_disabled_mode_and_per_profile_budget_never_wait() {
        let event = event();
        let (audit, mut rx) = audit();
        audit.stage(&event, "recognized", None);
        audit.stage(&event, "gate-outside-intersection", None);
        assert_eq!(
            audit
                .0
                .as_ref()
                .unwrap()
                .counts
                .dropped
                .load(Ordering::Relaxed),
            1
        );
        let captured = rx.try_recv().unwrap();
        assert_eq!(captured.signature, event.signature);
        assert_eq!(captured.epoch, 7);
        assert_eq!(captured.stage, "recognized");
        assert!(captured.cohort.is_none());
        for _ in 1..MAX_RECORDS_PER_PROFILE {
            audit.stage(&event, "recognized", None);
            rx.try_recv().unwrap();
        }
        audit.stage(&event, "recognized", None);
        assert!(rx.try_recv().is_err());
        assert_eq!(
            audit
                .0
                .as_ref()
                .unwrap()
                .counts
                .budget_rejected
                .load(Ordering::Relaxed),
            1
        );
        let disabled = RouterAudit::default();
        disabled.stage(&event, "recognized", None);
        assert!(disabled.snapshot().is_none());
    }
    #[test]
    fn exact_immutable_pricing_dependencies_exclude_unrelated_accounts_and_bound_bytes() {
        let event = event();
        let banks: Value = serde_json::from_str(include_str!(
            "../../../../crates/protocol-adapters/fixtures/router-controlled-pricing.json"
        ))
        .unwrap();
        let accounts: Vec<_> = banks["rows"][0]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: a["address"].as_str().unwrap().parse().unwrap(),
                owner: a["owner"].as_str().unwrap().parse().unwrap(),
                slot: 100,
                local_sequence: 9,
                data: a["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                    .collect(),
            })
            .collect();
        let mut state = StateVersion {
            slot: 100,
            version: 13,
            fetched_at: event
                .received_at
                .checked_sub(Duration::from_millis(1))
                .unwrap(),
            accounts,
        };
        let signal = MaterialSignal {
            ready_at: Instant::now(),
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Predicted {
                state_slot: 100,
                state_version: 13,
                instruction_index: event.instruction_index,
            },
            trigger_id: arb_contracts::TriggerId([1; 32]),
            trigger_venue: arb_contracts::TriggerVenue::Pump,
            target_mint: arb_contracts::Address::new([2; 32]),
            trigger_pool: event.intent.pool(),
            trigger_slot: event.slot,
            observed_at: event.received_at,
            observed_at_unix_ms: event.received_at_unix_ms,
            trigger_signature: event.signature.clone(),
            trigger_trade_quote_lamports: 123,
            trigger_trade_side: crate::material_event::MaterialTradeSide::Sell,
            price_move_bps: Some(1),
        };
        let original = state.accounts.clone();
        state.accounts.push(AccountSnapshot {
            address: arb_contracts::Address::new([99; 32]),
            owner: arb_contracts::Address::default(),
            slot: 100,
            local_sequence: 0,
            data: vec![99; MAX_BYTES + 1],
        });
        let (audit, mut rx) = audit();
        audit.estimate(&event, &state, &signal, 256);
        let capture = rx.try_recv().unwrap().cohort.unwrap();
        assert_eq!(capture.accounts, original);
        assert_eq!(capture.state_slot, 100);
        assert_eq!(capture.state_version, 13);
        assert_eq!(capture.seal_before_receipt_us, 1000);
        state.accounts[0].data.resize(MAX_BYTES + 1, 0);
        audit.estimate(&event, &state, &signal, 256);
        assert!(rx.try_recv().unwrap().cohort.is_none());
        assert_eq!(
            audit
                .0
                .as_ref()
                .unwrap()
                .counts
                .oversized
                .load(Ordering::Relaxed),
            1
        );
        assert_eq!(original, capture.accounts);
    }
}

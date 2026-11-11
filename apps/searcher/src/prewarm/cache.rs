//! Complete baseline plus bounded ordered writes; last-write slot is not coverage.
use super::{
    history::{HistoricalView, History, HistoryMiss, Member},
    transport::Plan,
};
use anyhow::{bail, Result};
use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_WRITES_PER_ACCOUNT: usize = 128;
const MAX_WRITE_FINGERPRINTS: usize = 4096;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WriteFailure {
    ConflictingVersion,
    BehindFence { baseline_loaded: bool },
    VersionCapacity,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ReadinessGap {
    Unsubscribed,
    Installation,
    Baseline,
    BaselineAhead,
}
impl std::fmt::Display for WriteFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "prewarm write rejected: {self:?}")
    }
}
impl std::error::Error for WriteFailure {}
#[derive(Clone, Debug)]
struct Entry {
    active_since: Option<u64>,
    first_baseline_at: Option<Instant>,
    confirmed_floor: u64,
    discarded_through: u64,
    baseline: Option<(u64, Option<AccountSnapshot>)>,
    writes: BTreeMap<(u64, u64), Option<AccountSnapshot>>,
    fingerprints: BTreeMap<(u64, u64), [u8; 32]>,
}
impl Entry {
    fn discard_unknown_writes(&mut self, incoming_slot: u64) {
        debug_assert!(self.baseline.is_none());
        self.discarded_through = self
            .discarded_through
            .max(incoming_slot)
            .max(self.writes.last_key_value().map_or(0, |(key, _)| key.0));
        self.writes.clear();
        self.fingerprints.clear();
    }
    fn write_bytes(&self) -> usize {
        self.writes
            .values()
            .filter_map(Option::as_ref)
            .map(|a| a.data.len())
            .sum::<usize>()
            .saturating_add(self.fingerprints.len().saturating_mul(48))
    }
}

fn write_fingerprint(account: &AccountSnapshot, deleted: bool) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update([u8::from(deleted)]);
    if !deleted {
        hash.update(account.owner.to_bytes());
        hash.update(&account.data);
    }
    hash.finalize().into()
}
#[derive(Default)]
pub struct Cache {
    pub plan: Plan,
    pub applied_generation: Option<u64>,
    pub completed: u64,
    pub progress_at: Option<Instant>,
    entries: BTreeMap<Address, Entry>,
    pub(super) history: History,
    pub(super) cold_write_repairs: u64,
    pub(super) same_slot_coalesced: u64,
}
#[derive(Debug)]
pub struct MissingDependencies(pub BTreeSet<Address>);
impl std::fmt::Display for MissingDependencies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("local dependency unknown")
    }
}
impl std::error::Error for MissingDependencies {}

/// An immutable coherent view. Absent PDAs are distinguished from unknown keys.
#[derive(Clone, Debug)]
pub struct LocalView {
    pub context_slot: u64,
    pub accounts: BTreeMap<Address, Option<AccountSnapshot>>,
}
impl LocalView {
    /// # Errors
    /// Unknown keys and below-fence views fail closed, rather than looking absent.
    pub fn accounts(
        &self,
        keys: &[Address],
        minimum: Option<u64>,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        if minimum.is_some_and(|s| self.context_slot < s) {
            bail!("local view before event fence");
        }
        let missing: BTreeSet<_> = keys
            .iter()
            .filter(|a| !self.accounts.contains_key(a))
            .copied()
            .collect();
        if !missing.is_empty() {
            return Err(MissingDependencies(missing).into());
        }
        let mut out = Vec::new();
        for key in keys {
            let value = self
                .accounts
                .get(key)
                .ok_or_else(|| anyhow::anyhow!("local dependency unknown"))?;
            if let Some(account) = value {
                out.push(account.clone());
            }
        }
        Ok((self.context_slot, out))
    }
}
impl Cache {
    pub(super) fn readiness_gap(&self, keys: &BTreeSet<Address>) -> Option<ReadinessGap> {
        if keys.iter().any(|key| !self.entries.contains_key(key)) {
            return Some(ReadinessGap::Unsubscribed);
        }
        if keys
            .iter()
            .any(|key| self.entries[key].active_since.is_none())
        {
            return Some(ReadinessGap::Installation);
        }
        if keys.iter().any(|key| self.entries[key].baseline.is_none()) {
            return Some(ReadinessGap::Baseline);
        }
        if keys.iter().any(|key| {
            self.entries[key]
                .baseline
                .as_ref()
                .is_some_and(|(slot, _)| *slot > self.completed)
        }) {
            return Some(ReadinessGap::BaselineAhead);
        }
        None
    }
    pub fn reset(&mut self) {
        self.history.clear();
        self.applied_generation = None;
        self.completed = 0;
        self.progress_at = None;
        for entry in self.entries.values_mut() {
            entry.active_since = None;
            entry.first_baseline_at = None;
            entry.confirmed_floor = 0;
            entry.discarded_through = 0;
            entry.baseline = None;
            entry.writes.clear();
            entry.fingerprints.clear();
        }
    }
    pub fn replace_plan(&mut self, plan: Plan) {
        self.entries.retain(|a, _| plan.accounts.contains(a));
        for address in &plan.accounts {
            self.entries.entry(*address).or_insert(Entry {
                active_since: None,
                first_baseline_at: None,
                confirmed_floor: 0,
                discarded_through: 0,
                baseline: None,
                writes: BTreeMap::new(),
                fingerprints: BTreeMap::new(),
            });
        }
        self.plan = plan;
    }
    /// Must be called by the same FIFO consumer as account application.
    pub fn completed(&mut self, generation: u64, slot: u64, now: Instant) {
        if generation == self.plan.generation && slot >= self.completed {
            self.applied_generation = Some(generation);
            for e in self.entries.values_mut() {
                e.active_since.get_or_insert(slot);
            }
        }
        if self.applied_generation.is_some() && slot > self.completed {
            self.completed = slot;
            self.progress_at = Some(now);
        }
    }
    /// # Errors
    /// Late unaccounted writes or pressure require state repair, never silent loss.
    pub fn write(&mut self, account: AccountSnapshot, deleted: bool) -> Result<(), WriteFailure> {
        let Some(entry) = self.entries.get_mut(&account.address) else {
            return Ok(());
        };
        let key = (account.slot, account.local_sequence);
        if account.slot <= entry.confirmed_floor
            || (entry.baseline.is_none() && account.slot <= entry.discarded_through)
        {
            return Ok(());
        }
        if entry
            .baseline
            .as_ref()
            .and_then(|(_, a)| a.as_ref())
            .is_some_and(|a| a == &account)
        {
            return Ok(());
        }
        let fingerprint = write_fingerprint(&account, deleted);
        if let Some(prior) = entry.fingerprints.get(&key) {
            if *prior == fingerprint {
                return Ok(());
            }
            return Err(WriteFailure::ConflictingVersion);
        }
        if entry.active_since.is_some() && account.slot <= self.completed {
            return Err(WriteFailure::BehindFence {
                baseline_loaded: entry.baseline.is_some(),
            });
        }
        let prior_slot = entry
            .writes
            .range((account.slot, 0)..=(account.slot, u64::MAX))
            .next_back()
            .map(|(key, _)| *key);
        if (prior_slot.is_none() && entry.writes.len() >= MAX_WRITES_PER_ACCOUNT)
            || entry.fingerprints.len() >= MAX_WRITE_FINGERPRINTS
        {
            if entry.baseline.is_none() {
                // No view can use this key yet. Discard only its uncertified
                // writes and force a baseline covering EVERYTHING discarded,
                // including later slots than this out-of-order incoming write.
                entry.discard_unknown_writes(account.slot);
                self.cold_write_repairs = self.cold_write_repairs.saturating_add(1);
                return Ok(());
            }
            return Err(WriteFailure::VersionCapacity);
        }
        entry.fingerprints.insert(key, fingerprint);
        if let Some(prior) = prior_slot {
            self.same_slot_coalesced = self.same_slot_coalesced.saturating_add(1);
            if prior.1 > key.1 {
                return Ok(());
            }
            entry.writes.remove(&prior);
        }
        entry.writes.insert(key, (!deleted).then_some(account));
        Ok(())
    }
    #[must_use]
    pub fn installation_floor(&self, keys: &BTreeSet<Address>) -> Option<u64> {
        // Retained keys keep their own installation witness while unrelated
        // membership changes await acknowledgement. Added/re-added keys still
        // have no active_since until their generation's FIFO witness arrives.
        keys.iter()
            .map(|a| {
                let entry = self.entries.get(a)?;
                Some(entry.active_since?.max(entry.discarded_through))
            })
            .try_fold(0, |m, s| Some(m.max(s?)))
    }
    /// A loaded future baseline waits for execution progress, not another RPC snapshot.
    #[must_use]
    pub fn needs_baseline(&self, keys: &BTreeSet<Address>) -> bool {
        keys.iter()
            .any(|key| self.entries.get(key).is_none_or(|e| e.baseline.is_none()))
    }
    /// Full baseline must be an immutable confirmed bank, obtained after installation.
    /// # Errors
    /// Rejects incomplete sets, stale installation or version-history gaps.
    /// # Panics
    /// Only an internal membership invariant violation can panic.
    pub fn baseline(
        &mut self,
        keys: &BTreeSet<Address>,
        slot: u64,
        accounts: Vec<AccountSnapshot>,
    ) -> Result<()> {
        if self
            .installation_floor(keys)
            .is_none_or(|floor| slot < floor)
        {
            bail!("prewarm baseline precedes installation");
        }
        let mut values: BTreeMap<_, _> = accounts.into_iter().map(|a| (a.address, a)).collect();
        if values.keys().any(|a| !keys.contains(a))
            || values
                .values()
                .any(|a| a.slot != slot || a.data.len() > 16 * 1024)
        {
            bail!("invalid prewarm baseline");
        }
        for address in keys {
            let e = self.entries.get_mut(address).expect("installation checked");
            e.first_baseline_at.get_or_insert_with(Instant::now);
            // Never regress a baseline already installed by another shared route.
            if e.baseline.as_ref().is_some_and(|(s, _)| *s > slot) {
                continue;
            }
            e.baseline = Some((slot, values.remove(address)));
            e.confirmed_floor = slot;
            e.discarded_through = 0;
            e.writes.retain(|(s, _), _| *s > slot);
            e.fingerprints.retain(|(s, _), _| *s > slot);
        }
        Ok(())
    }
    /// Baselines loaded after an event cannot retroactively prewarm that event.
    /// Retained continuous accounts keep their first witness across compaction.
    #[must_use]
    pub fn baselines_precede(&self, keys: &BTreeSet<Address>, event_received: Instant) -> bool {
        keys.iter().all(|key| {
            self.entries
                .get(key)
                .and_then(|e| e.first_baseline_at)
                .is_some_and(|at| at <= event_received)
        })
    }
    #[must_use]
    pub fn view(
        &self,
        keys: &BTreeSet<Address>,
        minimum: u64,
        max_lag: u64,
        max_age: Duration,
        now: Instant,
    ) -> Option<LocalView> {
        if self.completed < minimum
            || self.completed.saturating_sub(minimum) > max_lag
            || self
                .progress_at
                .is_none_or(|at| now.saturating_duration_since(at) > max_age)
        {
            return None;
        }
        let mut accounts = BTreeMap::new();
        for key in keys {
            let e = self.entries.get(key)?;
            e.active_since?;
            let (baseline_slot, baseline) = e.baseline.as_ref()?;
            if *baseline_slot > self.completed {
                return None;
            }
            let value = e
                .writes
                .range(..=(self.completed, u64::MAX))
                .next_back()
                .map_or_else(|| baseline.clone(), |(_, v)| v.clone());
            accounts.insert(*key, value);
        }
        Some(LocalView {
            context_slot: self.completed,
            accounts,
        })
    }
    /// Seal only FIFO-certified keys, before compaction destroys older bytes.
    pub(super) fn seal_history(&mut self) {
        if self.history.capacity == 0 {
            return;
        }
        let members = self
            .entries
            .iter()
            .filter_map(|(key, e)| {
                let active_since = e.active_since?;
                let acquired_at = e.first_baseline_at?;
                let (baseline_slot, baseline) = e.baseline.as_ref()?;
                if *baseline_slot > self.completed {
                    return None;
                }
                let account = e
                    .writes
                    .range(..=(self.completed, u64::MAX))
                    .next_back()
                    .map_or(baseline, |(_, a)| a);
                Some((
                    *key,
                    Member {
                        active_since,
                        acquired_at,
                        account: account.clone().map(Arc::new),
                    },
                ))
            })
            .collect();
        self.history.seal(self.completed, members);
    }
    pub(super) fn historical(
        &self,
        version: Option<u64>,
        target: u64,
        received: Instant,
        max_age: Duration,
        max_lag: u64,
        keys: &BTreeSet<Address>,
    ) -> Option<&HistoricalView> {
        self.history.views.iter().rev().find(|view| {
            version.is_none_or(|v| view.version == v)
                && view.eligible(target, received, max_age, max_lag)
                && keys.iter().all(|key| {
                    self.entries
                        .get(key)
                        .zip(view.members.get(key))
                        .is_some_and(|(current, old)| {
                            current.active_since == Some(old.active_since)
                                && current.first_baseline_at == Some(old.acquired_at)
                        })
                })
        })
    }
    pub(super) fn historical_miss(
        &self,
        version: Option<u64>,
        target: u64,
        received: Instant,
        max_age: Duration,
        max_lag: u64,
        keys: &BTreeSet<Address>,
    ) -> HistoryMiss {
        if self.history.capacity == 0 {
            return HistoryMiss::Disabled;
        }
        let mut views = self
            .history
            .views
            .iter()
            .filter(|v| version.is_none_or(|id| v.version == id))
            .collect::<Vec<_>>();
        if version.is_some() && views.is_empty() {
            return HistoryMiss::VersionGone;
        }
        views.retain(|v| v.slot > 0 && v.slot < target);
        if views.is_empty() {
            return HistoryMiss::NoPrior;
        }
        views.retain(|v| v.sealed_at <= received);
        if views.is_empty() {
            return HistoryMiss::AfterIngress;
        }
        views.retain(|v| v.sealed_at.elapsed() <= max_age);
        if views.is_empty() {
            return HistoryMiss::Stale;
        }
        views.retain(|v| target.saturating_sub(v.slot) <= max_lag);
        if views.is_empty() {
            return HistoryMiss::Lag;
        }
        if views
            .iter()
            .all(|v| keys.iter().any(|k| !v.members.contains_key(k)))
        {
            HistoryMiss::Dependencies
        } else {
            HistoryMiss::Membership
        }
    }
    /// Prediction history gives way before the executed account plane needs repair.
    pub(super) fn trim_history(&mut self, max_bytes: usize) {
        while !self.history.views.is_empty() && self.bytes() > max_bytes {
            self.history.views.pop_front();
            self.history.evictions = self.history.evictions.saturating_add(1);
        }
        // Cold keys have never qualified a view. Repair only their baseline
        // floor before considering an epoch reset of established cohorts.
        let mut bytes = self.bytes();
        for entry in self.entries.values_mut() {
            if bytes <= max_bytes {
                break;
            }
            if entry.baseline.is_none() && !entry.writes.is_empty() {
                let freed = entry.write_bytes();
                entry.discard_unknown_writes(0);
                bytes = bytes.saturating_sub(freed);
                self.cold_write_repairs = self.cold_write_repairs.saturating_add(1);
            }
        }
    }
    /// Retain the latest consumed write as a new certified baseline. Future writes stay separate.
    pub fn compact(&mut self) {
        for e in self.entries.values_mut() {
            if let Some((slot, base)) = &mut e.baseline {
                if *slot <= self.completed {
                    if let Some((_, v)) = e.writes.range(..=(self.completed, u64::MAX)).next_back()
                    {
                        base.clone_from(v);
                    }
                    *slot = self.completed;
                    e.writes.retain(|(s, _), _| *s > self.completed);
                    e.fingerprints.retain(|(s, _), _| *s > self.completed);
                }
            }
        }
    }
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.history.bytes().saturating_add(
            self.entries
                .values()
                .map(|e| {
                    e.baseline
                        .as_ref()
                        .and_then(|(_, a)| a.as_ref())
                        .map_or(0, |a| a.data.len())
                        + e.write_bytes()
                })
                .sum::<usize>(),
        )
    }
}

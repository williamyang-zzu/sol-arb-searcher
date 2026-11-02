//! Complete baseline plus bounded ordered writes; last-write slot is not coverage.
use super::transport::Plan;
use anyhow::{bail, Result};
use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

const MAX_WRITES_PER_ACCOUNT: usize = 128;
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
    baseline: Option<(u64, Option<AccountSnapshot>)>,
    writes: BTreeMap<(u64, u64), Option<AccountSnapshot>>,
}
#[derive(Default)]
pub struct Cache {
    pub plan: Plan,
    pub applied_generation: Option<u64>,
    pub completed: u64,
    pub progress_at: Option<Instant>,
    entries: BTreeMap<Address, Entry>,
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
        self.applied_generation = None;
        self.completed = 0;
        self.progress_at = None;
        for entry in self.entries.values_mut() {
            entry.active_since = None;
            entry.first_baseline_at = None;
            entry.confirmed_floor = 0;
            entry.baseline = None;
            entry.writes.clear();
        }
    }
    pub fn replace_plan(&mut self, plan: Plan) {
        self.entries.retain(|a, _| plan.accounts.contains(a));
        for address in &plan.accounts {
            self.entries.entry(*address).or_insert(Entry {
                active_since: None,
                first_baseline_at: None,
                confirmed_floor: 0,
                baseline: None,
                writes: BTreeMap::new(),
            });
        }
        self.plan = plan;
    }
    /// Must be called by the same FIFO consumer as account application.
    pub fn completed(&mut self, generation: u64, slot: u64, now: Instant) {
        if generation == self.plan.generation {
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
        if account.slot <= entry.confirmed_floor {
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
        if let Some(prior) = entry.writes.get(&key) {
            if prior.as_ref() == (!deleted).then_some(&account) {
                return Ok(());
            }
            return Err(WriteFailure::ConflictingVersion);
        }
        if entry.active_since.is_some() && account.slot <= self.completed {
            return Err(WriteFailure::BehindFence {
                baseline_loaded: entry.baseline.is_some(),
            });
        }
        if entry.writes.len() >= MAX_WRITES_PER_ACCOUNT {
            return Err(WriteFailure::VersionCapacity);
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
            .map(|a| self.entries.get(a)?.active_since)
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
            e.writes.retain(|(s, _), _| *s > slot);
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
                }
            }
        }
    }
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.entries
            .values()
            .map(|e| {
                e.baseline
                    .as_ref()
                    .and_then(|(_, a)| a.as_ref())
                    .map_or(0, |a| a.data.len())
                    + e.writes
                        .values()
                        .filter_map(Option::as_ref)
                        .map(|a| a.data.len())
                        .sum::<usize>()
            })
            .sum()
    }
}

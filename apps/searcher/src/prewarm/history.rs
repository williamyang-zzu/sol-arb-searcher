//! Bounded immutable pre-target views. The receiver never waits for a repair.
use super::cache::LocalView;
use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_SLOTS: usize = 4;
#[derive(Clone)]
pub(super) struct Member {
    pub active_since: u64,
    pub acquired_at: Instant,
    pub account: Option<Arc<AccountSnapshot>>,
}
#[derive(Clone)]
pub(super) struct HistoricalView {
    pub slot: u64,
    pub version: u64,
    pub sealed_at: Instant,
    pub members: BTreeMap<Address, Member>,
}
#[derive(Default)]
pub(super) struct History {
    pub capacity: usize,
    pub next_version: u64,
    pub evictions: u64,
    pub views: VecDeque<HistoricalView>,
}
impl History {
    pub fn clear(&mut self) {
        self.views.clear();
    }
    pub fn bytes(&self) -> usize {
        self.views
            .iter()
            .flat_map(|v| v.members.values())
            .filter_map(|m| m.account.as_ref())
            .map(|a| a.data.len())
            .sum()
    }
    pub fn seal(&mut self, slot: u64, mut members: BTreeMap<Address, Member>) {
        if self.capacity == 0
            || members.is_empty()
            || members.len() > self.capacity
            || self.views.back().is_some_and(|v| v.slot >= slot)
        {
            return;
        }
        // Share unchanged immutable payloads. Never rewrite a stored last-write slot.
        if let Some(old) = self.views.back() {
            for (key, member) in &mut members {
                if let Some(previous) = old.members.get(key) {
                    if member.active_since == previous.active_since
                        && member.acquired_at == previous.acquired_at
                        && member.account == previous.account
                    {
                        member.account.clone_from(&previous.account);
                    }
                }
            }
        }
        while self.views.len() >= MAX_SLOTS
            || self
                .views
                .iter()
                .map(|v| v.members.len())
                .sum::<usize>()
                .saturating_add(members.len())
                > self.capacity
        {
            if self.views.pop_front().is_none() {
                break;
            }
            self.evictions = self.evictions.saturating_add(1);
        }
        self.next_version = self
            .next_version
            .checked_add(1)
            .expect("history version exhausted");
        self.views.push_back(HistoricalView {
            slot,
            version: self.next_version,
            sealed_at: Instant::now(),
            members,
        });
    }
}
impl HistoricalView {
    pub fn eligible(
        &self,
        target: u64,
        received: Instant,
        max_age: Duration,
        max_lag: u64,
    ) -> bool {
        self.slot > 0
            && self.slot < target
            && self.sealed_at <= received
            && self.sealed_at.elapsed() <= max_age
            && target.saturating_sub(self.slot) <= max_lag
    }
    pub fn project(&self, keys: &BTreeSet<Address>) -> Option<LocalView> {
        let mut accounts = BTreeMap::new();
        for key in keys {
            accounts.insert(
                *key,
                self.members
                    .get(key)?
                    .account
                    .as_ref()
                    .map(|a| a.as_ref().clone()),
            );
        }
        Some(LocalView {
            context_slot: self.slot,
            accounts,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[repr(usize)]
pub enum HistoryMiss {
    Disabled,
    Busy,
    Transport,
    Stale,
    NoPrior,
    AfterIngress,
    Lag,
    Dependencies,
    Membership,
    VersionGone,
}
impl HistoryMiss {
    pub const ALL: [Self; 10] = [
        Self::Disabled,
        Self::Busy,
        Self::Transport,
        Self::Stale,
        Self::NoPrior,
        Self::AfterIngress,
        Self::Lag,
        Self::Dependencies,
        Self::Membership,
        Self::VersionGone,
    ];
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "history-disabled",
            Self::Busy => "history-busy",
            Self::Transport => "history-transport",
            Self::Stale => "history-stale",
            Self::NoPrior => "history-no-prior",
            Self::AfterIngress => "history-after-ingress",
            Self::Lag => "history-lag",
            Self::Dependencies => "history-dependencies",
            Self::Membership => "history-membership",
            Self::VersionGone => "history-version-gone",
        }
    }
}

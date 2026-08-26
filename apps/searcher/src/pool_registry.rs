//! Maintains supported pool relationships, snapshots, and freshness metadata.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    str::FromStr,
    time::Duration,
};

use arb_contracts::{Address, CandidateKey, MarketExecutionContext};
use arb_protocol_adapters::{
    meteora::{self, BinArraySnapshot, BitmapExtensionSnapshot, MeteoraPairSnapshot},
    pump::{PumpGlobalSnapshot, PumpPoolSnapshot},
    token,
};

use crate::coverage::{self, CoverageError, CoveragePolicy, SUPPORT_ACCOUNT_ARRAY_RADIUS};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryHealth {
    Bootstrapping,
    Synced,
    Degraded,
    Recovering,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandidateContext {
    pub key: CandidateKey,
    pub source_slot: u64,
    pub pump_fee_bps: u32,
    pub meteora_fee_bps: u32,
    pub activity_count: u64,
    pub active_bin_delta: u64,
    pub market: MarketExecutionContext,
}

/// Aggregate, address-free explanation of the registry's candidate pipeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateDiagnostics {
    pub health: RegistryHealth,
    pub latest_slot: u64,
    pub pump_global_present: bool,
    pub pump_pools: usize,
    pub pump_wsol_pools: usize,
    pub meteora_pairs: usize,
    pub meteora_wsol_pairs: usize,
    pub bin_array_pairs: usize,
    pub bin_arrays: usize,
    pub token_programs: usize,
    pub missing_token_program: usize,
    pub missing_meteora_pair: usize,
    pub joined_routes: usize,
    pub missing_bin_arrays: usize,
    pub missing_bitmap_extension: usize,
    pub coverage_required_1: usize,
    pub coverage_required_2: usize,
    pub coverage_required_3: usize,
    pub coverage_required_4: usize,
    pub coverage_required_over_4: usize,
    pub coverage_over_policy: usize,
    pub coverage_over_capability: usize,
    pub invalid_meteora_fee: usize,
    pub executable_candidates: usize,
}

pub struct CandidateEvaluation {
    pub candidates: Vec<CandidateContext>,
    pub diagnostics: CandidateDiagnostics,
}

#[derive(Default)]
struct ActivityWindow {
    events: VecDeque<(u64, i32)>,
}

impl ActivityWindow {
    fn record(&mut self, unix_ms: u64, active_id: i32) {
        self.events.push_back((unix_ms, active_id));
    }

    fn summarize(&mut self, now_ms: u64, window: Duration) -> (u64, u64) {
        let cutoff = now_ms.saturating_sub(window.as_millis().try_into().unwrap_or(u64::MAX));
        while self
            .events
            .front()
            .is_some_and(|(timestamp, _)| *timestamp < cutoff)
        {
            self.events.pop_front();
        }
        let activity = self.events.len().try_into().unwrap_or(u64::MAX);
        let delta = self
            .events
            .iter()
            .map(|(_, active_id)| *active_id)
            .min()
            .zip(self.events.iter().map(|(_, active_id)| *active_id).max())
            .map_or(0, |(minimum, maximum)| u64::from(maximum.abs_diff(minimum)));
        (activity, delta)
    }
}

pub struct PoolRegistry {
    coverage_policy: CoveragePolicy,
    health: RegistryHealth,
    latest_slot: u64,
    pump_global: Option<PumpGlobalSnapshot>,
    pump_pools: HashMap<Address, PumpPoolSnapshot>,
    meteora_pairs: HashMap<Address, MeteoraPairSnapshot>,
    bin_arrays: HashMap<Address, BTreeMap<i64, BinArraySnapshot>>,
    bitmap_extensions: HashMap<Address, BitmapExtensionSnapshot>,
    token_programs: HashMap<Address, Address>,
    activity: HashMap<Address, ActivityWindow>,
}

impl Default for PoolRegistry {
    fn default() -> Self {
        Self::new(CoveragePolicy::default())
    }
}

impl PoolRegistry {
    #[must_use]
    pub fn new(coverage_policy: CoveragePolicy) -> Self {
        Self {
            coverage_policy,
            health: RegistryHealth::Bootstrapping,
            latest_slot: 0,
            pump_global: None,
            pump_pools: HashMap::new(),
            meteora_pairs: HashMap::new(),
            bin_arrays: HashMap::new(),
            bitmap_extensions: HashMap::new(),
            token_programs: HashMap::new(),
            activity: HashMap::new(),
        }
    }

    #[must_use]
    pub fn coverage_policy(&self) -> CoveragePolicy {
        self.coverage_policy
    }

    #[must_use]
    pub fn latest_slot(&self) -> u64 {
        self.latest_slot
    }

    pub fn set_health(&mut self, health: RegistryHealth) {
        self.health = health;
    }

    pub fn observe_slot(&mut self, slot: u64) {
        self.latest_slot = self.latest_slot.max(slot);
    }

    pub fn set_pump_global(&mut self, snapshot: PumpGlobalSnapshot) {
        if self
            .pump_global
            .as_ref()
            .is_none_or(|current| current.slot <= snapshot.slot)
        {
            self.pump_global = Some(snapshot);
        }
    }

    pub fn set_token_program(&mut self, mint: Address, program: Address) {
        if token::classify_owner(program).is_ok() {
            self.token_programs.insert(mint, program);
        }
    }

    #[must_use]
    pub fn has_token_program(&self, mint: Address) -> bool {
        self.token_programs.contains_key(&mint)
    }

    pub fn upsert_pump(&mut self, snapshot: PumpPoolSnapshot, now_ms: u64) {
        self.observe_slot(snapshot.slot);
        let replace = self
            .pump_pools
            .get(&snapshot.address)
            .is_none_or(|current| {
                (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
            });
        if replace {
            self.activity
                .entry(snapshot.address)
                .or_default()
                .record(now_ms, 0);
            self.pump_pools.insert(snapshot.address, snapshot);
        }
    }

    pub fn upsert_meteora(&mut self, snapshot: MeteoraPairSnapshot, now_ms: u64) {
        self.observe_slot(snapshot.slot);
        let replace = self
            .meteora_pairs
            .get(&snapshot.address)
            .is_none_or(|current| {
                (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
            });
        if replace {
            self.activity
                .entry(snapshot.address)
                .or_default()
                .record(now_ms, snapshot.active_id);
            self.meteora_pairs.insert(snapshot.address, snapshot);
        }
    }

    pub fn upsert_bin_array(&mut self, snapshot: BinArraySnapshot) {
        self.observe_slot(snapshot.slot);
        let arrays = self.bin_arrays.entry(snapshot.lb_pair).or_default();
        let replace = arrays.get(&snapshot.index).is_none_or(|current| {
            (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
        });
        if replace {
            arrays.insert(snapshot.index, snapshot);
        }
    }

    pub fn upsert_bitmap_extension(&mut self, snapshot: BitmapExtensionSnapshot) {
        self.observe_slot(snapshot.slot);
        let replace = self
            .bitmap_extensions
            .get(&snapshot.lb_pair)
            .is_none_or(|current| {
                (snapshot.slot, snapshot.local_sequence) >= (current.slot, current.local_sequence)
            });
        if replace {
            self.bitmap_extensions.insert(snapshot.lb_pair, snapshot);
        }
    }

    /// Retains only support state covered by the current exact subscription.
    pub fn retain_support_accounts(&mut self, addresses: &[Address]) {
        let addresses: BTreeSet<_> = addresses.iter().copied().collect();
        self.bin_arrays.retain(|_, arrays| {
            arrays.retain(|_, array| addresses.contains(&array.address));
            !arrays.is_empty()
        });
        self.bitmap_extensions
            .retain(|_, bitmap| addresses.contains(&bitmap.address));
    }

    /// Builds executable candidates from synchronized supported pool state.
    ///
    /// # Panics
    ///
    /// Panics only if the compile-time pinned WSOL address is malformed.
    pub fn candidates(&mut self, now_ms: u64, activity_window: Duration) -> Vec<CandidateContext> {
        self.evaluate_candidates(now_ms, activity_window).candidates
    }

    /// Builds candidates together with an address-free diagnostic snapshot.
    ///
    /// # Panics
    ///
    /// Panics only if the compile-time pinned WSOL address is malformed.
    pub fn evaluate_candidates(
        &mut self,
        now_ms: u64,
        activity_window: Duration,
    ) -> CandidateEvaluation {
        self.evaluate_candidates_filtered(now_ms, activity_window, None)
    }

    /// Rebuilds only routes whose target mint is dirty.
    pub fn candidates_for_targets(
        &mut self,
        targets: &BTreeSet<Address>,
        now_ms: u64,
        activity_window: Duration,
    ) -> Vec<CandidateContext> {
        self.evaluate_candidates_filtered(now_ms, activity_window, Some(targets))
            .candidates
    }

    /// Resolves the target mint for a tracked WSOL Meteora pair.
    #[must_use]
    pub fn target_mint_for_meteora_pair(&self, pair: Address) -> Option<Address> {
        let pair = self.meteora_pairs.get(&pair)?;
        target_mint_for_pair(pair)
    }

    /// Derives the exact Meteora support-account set for currently joined
    /// Pump/WSOL and Meteora/WSOL markets.
    #[must_use]
    pub fn support_account_addresses(&self) -> Vec<Address> {
        let wsol = wsol_address();
        let pump_targets: BTreeSet<_> = self
            .pump_pools
            .values()
            .filter(|pool| pool.quote_mint == wsol)
            .map(|pool| pool.base_mint)
            .collect();
        let mut addresses = BTreeSet::new();
        for pair in self.meteora_pairs.values() {
            let Some(target) = target_mint_for_pair(pair) else {
                continue;
            };
            if !pump_targets.contains(&target) {
                continue;
            }
            addresses.insert(meteora::bitmap_extension_address(pair.address));
            let active_index = meteora::bin_array_index(pair.active_id);
            // This is an ingestion overfetch set, not transaction-account
            // selection. The configured maximum drift plus both 16-bin quote
            // windows are proven to fit within this radius; Coverage Planner
            // later selects or rejects the complete transaction superset.
            for delta in 0..=SUPPORT_ACCOUNT_ARRAY_RADIUS {
                addresses.insert(meteora::bin_array_address(
                    pair.address,
                    active_index.saturating_sub(delta),
                ));
                addresses.insert(meteora::bin_array_address(
                    pair.address,
                    active_index.saturating_add(delta),
                ));
            }
        }
        addresses.into_iter().collect()
    }

    #[allow(clippy::too_many_lines)] // Keep the fail-closed join pipeline visible in one path.
    fn evaluate_candidates_filtered(
        &mut self,
        now_ms: u64,
        activity_window: Duration,
        targets: Option<&BTreeSet<Address>>,
    ) -> CandidateEvaluation {
        let mut diagnostics = self.candidate_diagnostics();
        if self.health != RegistryHealth::Synced {
            return CandidateEvaluation {
                candidates: Vec::new(),
                diagnostics,
            };
        }
        let Some(global) = self.pump_global.clone() else {
            return CandidateEvaluation {
                candidates: Vec::new(),
                diagnostics,
            };
        };
        let wsol = wsol_address();
        let pump_pools: Vec<_> = self.pump_pools.values().cloned().collect();
        let mut pairs_by_target: HashMap<Address, Vec<MeteoraPairSnapshot>> = HashMap::new();
        for pair in self.meteora_pairs.values() {
            let Some(target) = target_mint_for_pair(pair) else {
                continue;
            };
            if targets.is_some_and(|targets| !targets.contains(&target)) {
                continue;
            }
            diagnostics.meteora_wsol_pairs = diagnostics.meteora_wsol_pairs.saturating_add(1);
            pairs_by_target
                .entry(target)
                .or_default()
                .push(pair.clone());
        }
        let mut output = Vec::new();
        for pump in pump_pools {
            if pump.quote_mint != wsol {
                continue;
            }
            if targets.is_some_and(|targets| !targets.contains(&pump.base_mint)) {
                continue;
            }
            diagnostics.pump_wsol_pools = diagnostics.pump_wsol_pools.saturating_add(1);
            let Some(token_program) = self.token_programs.get(&pump.base_mint).copied() else {
                diagnostics.missing_token_program =
                    diagnostics.missing_token_program.saturating_add(1);
                continue;
            };
            let Some(meteora_pairs) = pairs_by_target.get(&pump.base_mint) else {
                diagnostics.missing_meteora_pair =
                    diagnostics.missing_meteora_pair.saturating_add(1);
                continue;
            };
            for pair in meteora_pairs {
                diagnostics.joined_routes = diagnostics.joined_routes.saturating_add(1);
                let Some(known_arrays) = self.bin_arrays.get(&pair.address) else {
                    diagnostics.missing_bin_arrays =
                        diagnostics.missing_bin_arrays.saturating_add(1);
                    continue;
                };
                let coverage = match coverage::plan(
                    pair,
                    self.bitmap_extensions.get(&pair.address),
                    known_arrays,
                    self.coverage_policy,
                ) {
                    Ok(plan) => plan,
                    Err(CoverageError::BitmapExtensionUnavailable) => {
                        diagnostics.missing_bitmap_extension =
                            diagnostics.missing_bitmap_extension.saturating_add(1);
                        continue;
                    }
                    Err(
                        CoverageError::MissingRequiredBinArray | CoverageError::NoKnownBinArray,
                    ) => {
                        diagnostics.missing_bin_arrays =
                            diagnostics.missing_bin_arrays.saturating_add(1);
                        continue;
                    }
                    Err(CoverageError::ExceedsPolicyBudget { required, .. }) => {
                        record_coverage_count(&mut diagnostics, required);
                        diagnostics.coverage_over_policy =
                            diagnostics.coverage_over_policy.saturating_add(1);
                        continue;
                    }
                    Err(CoverageError::ExceedsExecutorCapability { required, .. }) => {
                        record_coverage_count(&mut diagnostics, required);
                        diagnostics.coverage_over_capability =
                            diagnostics.coverage_over_capability.saturating_add(1);
                        continue;
                    }
                };
                record_coverage_count(&mut diagnostics, coverage.required_count);
                let pump_activity = self
                    .activity
                    .entry(pump.address)
                    .or_default()
                    .summarize(now_ms, activity_window);
                let meteora_activity = self
                    .activity
                    .entry(pair.address)
                    .or_default()
                    .summarize(now_ms, activity_window);
                let Ok(meteora_fee_bps) = pair.fee_parameters.total_bps_ceil() else {
                    diagnostics.invalid_meteora_fee =
                        diagnostics.invalid_meteora_fee.saturating_add(1);
                    continue;
                };
                output.push(CandidateContext {
                    key: CandidateKey {
                        target_mint: pump.base_mint,
                        pump_pool: pump.address,
                        meteora_pool: pair.address,
                    },
                    // Account write slots describe when a pool last changed, not how fresh our
                    // continuously observed chain view is. Candidate validity is anchored to the
                    // latest slot observed by the registry; stream-gap handling separately marks
                    // the registry unhealthy and suppresses candidates.
                    source_slot: self.latest_slot,
                    pump_fee_bps: global.fees.total_bps(),
                    meteora_fee_bps,
                    activity_count: pump_activity.0.saturating_add(meteora_activity.0),
                    active_bin_delta: meteora_activity.1,
                    market: self.market_context(
                        token_program,
                        &pump,
                        &global,
                        pair,
                        coverage.provided_bin_arrays,
                    ),
                });
            }
        }
        diagnostics.executable_candidates = output.len();
        CandidateEvaluation {
            candidates: output,
            diagnostics,
        }
    }

    fn candidate_diagnostics(&self) -> CandidateDiagnostics {
        CandidateDiagnostics {
            health: self.health,
            latest_slot: self.latest_slot,
            pump_global_present: self.pump_global.is_some(),
            pump_pools: self.pump_pools.len(),
            pump_wsol_pools: 0,
            meteora_pairs: self.meteora_pairs.len(),
            meteora_wsol_pairs: 0,
            bin_array_pairs: self.bin_arrays.len(),
            bin_arrays: self.bin_arrays.values().map(BTreeMap::len).sum(),
            token_programs: self.token_programs.len(),
            missing_token_program: 0,
            missing_meteora_pair: 0,
            joined_routes: 0,
            missing_bin_arrays: 0,
            missing_bitmap_extension: 0,
            coverage_required_1: 0,
            coverage_required_2: 0,
            coverage_required_3: 0,
            coverage_required_4: 0,
            coverage_required_over_4: 0,
            coverage_over_policy: 0,
            coverage_over_capability: 0,
            invalid_meteora_fee: 0,
            executable_candidates: 0,
        }
    }

    fn market_context(
        &self,
        token_program: Address,
        pump: &PumpPoolSnapshot,
        global: &PumpGlobalSnapshot,
        pair: &MeteoraPairSnapshot,
        arrays: Vec<Address>,
    ) -> MarketExecutionContext {
        MarketExecutionContext {
            target_token_program: token_program,
            pump_is_cashback_coin: pump.is_cashback_coin,
            pump_global_config: global.address,
            pump_base_vault: pump.base_vault,
            pump_quote_vault: pump.quote_vault,
            pump_protocol_fee_recipient: global.protocol_fee_recipient,
            pump_buyback_fee_recipient: global.buyback_fee_recipient,
            pump_coin_creator: pump.coin_creator,
            meteora_bitmap_extension: self
                .bitmap_extensions
                .get(&pair.address)
                .map(|snapshot| snapshot.address),
            meteora_reserve_x: pair.reserve_x,
            meteora_reserve_y: pair.reserve_y,
            meteora_oracle: pair.oracle,
            meteora_bin_arrays: arrays,
        }
    }
}

fn record_coverage_count(diagnostics: &mut CandidateDiagnostics, required: usize) {
    match required {
        1 => diagnostics.coverage_required_1 = diagnostics.coverage_required_1.saturating_add(1),
        2 => diagnostics.coverage_required_2 = diagnostics.coverage_required_2.saturating_add(1),
        3 => diagnostics.coverage_required_3 = diagnostics.coverage_required_3.saturating_add(1),
        4 => diagnostics.coverage_required_4 = diagnostics.coverage_required_4.saturating_add(1),
        _ => {
            diagnostics.coverage_required_over_4 =
                diagnostics.coverage_required_over_4.saturating_add(1);
        }
    }
}

fn wsol_address() -> Address {
    Address::from_str("So11111111111111111111111111111111111111112")
        .expect("hard-coded WSOL mint must be valid")
}

fn target_mint_for_pair(pair: &MeteoraPairSnapshot) -> Option<Address> {
    let wsol = wsol_address();
    if pair.token_x_mint == wsol {
        Some(pair.token_y_mint)
    } else if pair.token_y_mint == wsol {
        Some(pair.token_x_mint)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use arb_protocol_adapters::meteora::FeeParameters;

    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn normalized_replay_fixture(reverse: bool) -> PoolRegistry {
        let mut registry = PoolRegistry::default();
        let target = address(1);
        let wsol = wsol_address();
        let global = PumpGlobalSnapshot {
            address: address(2),
            slot: 10,
            fees: arb_protocol_adapters::pump::PumpFees {
                lp_fee_bps: 10,
                protocol_fee_bps: 5,
                creator_fee_bps: 5,
            },
            protocol_fee_recipient: address(3),
            buyback_fee_recipient: address(4),
        };
        let pump = PumpPoolSnapshot {
            address: address(5),
            slot: 10,
            local_sequence: 1,
            base_mint: target,
            quote_mint: wsol,
            base_vault: address(6),
            quote_vault: address(7),
            coin_creator: address(8),
            is_cashback_coin: false,
            virtual_quote_reserves: 0,
        };
        let pair = MeteoraPairSnapshot {
            address: address(9),
            slot: 11,
            local_sequence: 2,
            token_x_mint: target,
            token_y_mint: wsol,
            reserve_x: address(10),
            reserve_y: address(11),
            oracle: address(12),
            active_id: 7,
            bitmap: [0; 16],
            fee_parameters: FeeParameters {
                bin_step: 10,
                base_factor: 200,
                base_fee_power_factor: 0,
                variable_fee_control: 0,
                volatility_accumulator: 0,
            },
        };
        let array = BinArraySnapshot {
            address: address(13),
            slot: 11,
            local_sequence: 3,
            index: 0,
            lb_pair: address(9),
        };
        registry.set_health(RegistryHealth::Synced);
        registry.set_token_program(target, token::legacy_program_id());
        if reverse {
            registry.upsert_bin_array(array);
            registry.upsert_meteora(pair, 1_000);
            registry.upsert_pump(pump, 1_000);
            registry.set_pump_global(global);
        } else {
            registry.set_pump_global(global);
            registry.upsert_pump(pump, 1_000);
            registry.upsert_meteora(pair, 1_000);
            registry.upsert_bin_array(array);
        }
        registry.observe_slot(100);
        registry
    }

    #[test]
    fn unhealthy_registry_does_not_publish_candidates() {
        let mut registry = PoolRegistry::default();
        let evaluation = registry.evaluate_candidates(0, Duration::from_secs(60));
        assert!(evaluation.candidates.is_empty());
        assert_eq!(evaluation.diagnostics.health, RegistryHealth::Bootstrapping);
        assert!(!evaluation.diagnostics.pump_global_present);
    }

    #[test]
    fn joins_matching_pump_and_meteora_pools() {
        let mut registry = PoolRegistry::default();
        let target = address(1);
        let wsol = Address::from_str("So11111111111111111111111111111111111111112").unwrap();
        registry.set_health(RegistryHealth::Synced);
        registry.set_token_program(target, token::legacy_program_id());
        registry.set_pump_global(PumpGlobalSnapshot {
            address: address(2),
            slot: 10,
            fees: arb_protocol_adapters::pump::PumpFees {
                lp_fee_bps: 10,
                protocol_fee_bps: 5,
                creator_fee_bps: 5,
            },
            protocol_fee_recipient: address(3),
            buyback_fee_recipient: address(4),
        });
        registry.upsert_pump(
            PumpPoolSnapshot {
                address: address(5),
                slot: 10,
                local_sequence: 1,
                base_mint: target,
                quote_mint: wsol,
                base_vault: address(6),
                quote_vault: address(7),
                coin_creator: address(8),
                is_cashback_coin: false,
                virtual_quote_reserves: 0,
            },
            1_000,
        );
        registry.upsert_meteora(
            MeteoraPairSnapshot {
                address: address(9),
                slot: 11,
                local_sequence: 2,
                token_x_mint: target,
                token_y_mint: wsol,
                reserve_x: address(10),
                reserve_y: address(11),
                oracle: address(12),
                active_id: 7,
                bitmap: [0; 16],
                fee_parameters: FeeParameters {
                    bin_step: 10,
                    base_factor: 200,
                    base_fee_power_factor: 0,
                    variable_fee_control: 0,
                    volatility_accumulator: 0,
                },
            },
            1_000,
        );
        registry.upsert_bin_array(BinArraySnapshot {
            address: address(13),
            slot: 11,
            local_sequence: 3,
            index: 0,
            lb_pair: address(9),
        });
        assert_eq!(registry.support_account_addresses().len(), 6);
        registry.observe_slot(100);
        let candidates = registry.candidates(1_000, Duration::from_secs(60));
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].key.target_mint, target);
        assert_eq!(candidates[0].source_slot, 100);
    }

    #[test]
    fn diagnostics_explain_incomplete_join_without_addresses() {
        let mut registry = PoolRegistry::default();
        let target = address(1);
        let wsol = Address::from_str("So11111111111111111111111111111111111111112").unwrap();
        registry.set_health(RegistryHealth::Synced);
        registry.set_pump_global(PumpGlobalSnapshot {
            address: address(2),
            slot: 10,
            fees: arb_protocol_adapters::pump::PumpFees {
                lp_fee_bps: 10,
                protocol_fee_bps: 5,
                creator_fee_bps: 5,
            },
            protocol_fee_recipient: address(3),
            buyback_fee_recipient: address(4),
        });
        registry.upsert_pump(
            PumpPoolSnapshot {
                address: address(5),
                slot: 10,
                local_sequence: 1,
                base_mint: target,
                quote_mint: wsol,
                base_vault: address(6),
                quote_vault: address(7),
                coin_creator: address(8),
                is_cashback_coin: false,
                virtual_quote_reserves: 0,
            },
            1_000,
        );

        let evaluation = registry.evaluate_candidates(1_000, Duration::from_secs(60));
        assert!(evaluation.candidates.is_empty());
        assert_eq!(evaluation.diagnostics.pump_pools, 1);
        assert_eq!(evaluation.diagnostics.pump_wsol_pools, 1);
        assert_eq!(evaluation.diagnostics.missing_token_program, 1);
        assert_eq!(evaluation.diagnostics.missing_meteora_pair, 0);
    }

    #[test]
    fn over_budget_coverage_is_rejected_before_candidate_publication() {
        let mut registry = normalized_replay_fixture(false);
        registry.coverage_policy = CoveragePolicy::new(32, 2).unwrap();
        registry
            .meteora_pairs
            .get_mut(&address(9))
            .unwrap()
            .active_id = 35;
        for (index, byte) in [(-1, 14), (1, 15)] {
            registry.upsert_bin_array(BinArraySnapshot {
                address: address(byte),
                slot: 11,
                local_sequence: 4,
                index,
                lb_pair: address(9),
            });
        }

        let evaluation = registry.evaluate_candidates(1_000, Duration::from_secs(60));
        assert!(evaluation.candidates.is_empty());
        assert_eq!(evaluation.diagnostics.coverage_required_3, 1);
        assert_eq!(evaluation.diagnostics.coverage_over_policy, 1);
    }

    #[test]
    fn unsupported_token_program_is_not_registered() {
        let mut registry = PoolRegistry::default();
        let mint = address(1);
        registry.set_token_program(mint, address(2));
        assert!(!registry.has_token_program(mint));
    }

    #[test]
    fn support_retention_prunes_old_arrays_and_bitmaps() {
        let pair = address(1);
        let retained = address(2);

        let mut registry = PoolRegistry::default();
        registry.upsert_bin_array(BinArraySnapshot {
            address: retained,
            slot: 1,
            local_sequence: 1,
            index: 0,
            lb_pair: pair,
        });
        registry.upsert_bin_array(BinArraySnapshot {
            address: address(3),
            slot: 1,
            local_sequence: 1,
            index: 1,
            lb_pair: pair,
        });
        registry.upsert_bitmap_extension(BitmapExtensionSnapshot {
            address: address(4),
            slot: 1,
            local_sequence: 1,
            lb_pair: pair,
            positive_bitmap: [[0; 8]; 12],
            negative_bitmap: [[0; 8]; 12],
        });

        registry.retain_support_accounts(&[retained]);
        assert_eq!(registry.bin_arrays[&pair].len(), 1);
        assert_eq!(registry.bin_arrays[&pair][&0].address, retained);
        assert!(registry.bitmap_extensions.is_empty());
    }

    #[test]
    fn target_evaluation_excludes_unrelated_mints() {
        let mut registry = PoolRegistry::default();
        let targets = BTreeSet::from([address(99)]);
        assert!(registry
            .candidates_for_targets(&targets, 0, Duration::from_secs(60))
            .is_empty());
    }

    #[test]
    fn normalized_source_replay_orders_converge_to_the_same_registry_output() {
        let mut wss_order = normalized_replay_fixture(false);
        let mut yellowstone_order = normalized_replay_fixture(true);
        assert_eq!(
            wss_order.candidates(1_000, Duration::from_secs(60)),
            yellowstone_order.candidates(1_000, Duration::from_secs(60))
        );
        assert_eq!(
            wss_order.support_account_addresses(),
            yellowstone_order.support_account_addresses()
        );
    }
}

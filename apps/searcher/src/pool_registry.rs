//! Maintains supported pool relationships, snapshots, and freshness metadata.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    str::FromStr,
    time::Duration,
};

use arb_contracts::{Address, CandidateKey, MarketExecutionContext};
use arb_protocol_adapters::{
    meteora::{BinArraySnapshot, BitmapExtensionSnapshot, MeteoraPairSnapshot},
    pump::{PumpGlobalSnapshot, PumpPoolSnapshot},
    token,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryHealth {
    Bootstrapping,
    Synced,
    Degraded,
    Recovering,
}

#[derive(Clone, Debug)]
pub struct CandidateContext {
    pub key: CandidateKey,
    pub source_slot: u64,
    pub pump_fee_bps: u32,
    pub meteora_fee_bps: u32,
    pub activity_count: u64,
    pub active_bin_delta: u64,
    pub market: MarketExecutionContext,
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
        Self {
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
}

impl PoolRegistry {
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

    /// Builds executable candidates from synchronized supported pool state.
    ///
    /// # Panics
    ///
    /// Panics only if the compile-time pinned WSOL address is malformed.
    pub fn candidates(&mut self, now_ms: u64, activity_window: Duration) -> Vec<CandidateContext> {
        if self.health != RegistryHealth::Synced {
            return Vec::new();
        }
        let Some(global) = self.pump_global.clone() else {
            return Vec::new();
        };
        let wsol = Address::from_str("So11111111111111111111111111111111111111112")
            .expect("hard-coded WSOL mint must be valid");
        let pump_pools: Vec<_> = self.pump_pools.values().cloned().collect();
        let mut pairs_by_target: HashMap<Address, Vec<MeteoraPairSnapshot>> = HashMap::new();
        for pair in self.meteora_pairs.values() {
            let target = if pair.token_x_mint == wsol {
                pair.token_y_mint
            } else if pair.token_y_mint == wsol {
                pair.token_x_mint
            } else {
                continue;
            };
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
            let Some(token_program) = self.token_programs.get(&pump.base_mint).copied() else {
                continue;
            };
            let Some(meteora_pairs) = pairs_by_target.get(&pump.base_mint) else {
                continue;
            };
            for pair in meteora_pairs {
                let Some(arrays) = self.select_bin_arrays(pair.address, pair.active_id) else {
                    continue;
                };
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
                    market: MarketExecutionContext {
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
                    },
                });
            }
        }
        output
    }

    fn select_bin_arrays(&self, pair: Address, active_id: i32) -> Option<Vec<Address>> {
        let arrays = self.bin_arrays.get(&pair)?;
        let active_index = i64::from(active_id).div_euclid(70);
        let mut selected = Vec::with_capacity(4);
        for delta in [0_i64, -1, 1, -2, 2] {
            if let Some(array) = arrays.get(&active_index.saturating_add(delta)) {
                selected.push(array.address);
                if selected.len() == 4 {
                    break;
                }
            }
        }
        (!selected.is_empty()).then_some(selected)
    }
}

#[cfg(test)]
mod tests {
    use arb_protocol_adapters::meteora::FeeParameters;

    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    #[test]
    fn unhealthy_registry_does_not_publish_candidates() {
        let mut registry = PoolRegistry::default();
        assert!(registry.candidates(0, Duration::from_secs(60)).is_empty());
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
        registry.observe_slot(100);
        let candidates = registry.candidates(1_000, Duration::from_secs(60));
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].key.target_mint, target);
        assert_eq!(candidates[0].source_slot, 100);
    }

    #[test]
    fn unsupported_token_program_is_not_registered() {
        let mut registry = PoolRegistry::default();
        let mint = address(1);
        registry.set_token_program(mint, address(2));
        assert!(!registry.has_token_program(mint));
    }
}

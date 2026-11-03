//! Compact cross-DEX market directory.
//!
//! The universe answers only relationship questions. It intentionally does
//! not retain execution accounts such as vault state, `BinArrays`, bitmap
//! extensions, or token-program ownership.

use std::collections::{BTreeSet, HashMap};

use arb_contracts::Address;
use arb_protocol_adapters::{
    meteora::MeteoraPairDirectorySnapshot, pump::PumpPoolDirectorySnapshot,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TokenUniverseEntry {
    pub mint: Address,
    pub pump_pools: Vec<Address>,
    pub meteora_pairs: Vec<Address>,
}

#[derive(Clone, Debug, Default)]
pub struct MarketUniverse {
    tokens: HashMap<Address, TokenUniverseEntry>,
    pump_targets: HashMap<Address, Address>,
    meteora_targets: HashMap<Address, Address>,
    meteora_target_is_x: HashMap<Address, bool>,
    meteora_bin_steps: HashMap<Address, u16>,
}

impl MarketUniverse {
    #[must_use]
    pub fn from_directories(
        pump_pools: &[PumpPoolDirectorySnapshot],
        meteora_pairs: &[MeteoraPairDirectorySnapshot],
        wsol: Address,
    ) -> Self {
        let pump_targets: BTreeSet<_> = pump_pools
            .iter()
            .filter(|pool| pool.quote_mint == wsol)
            .map(|pool| pool.base_mint)
            .collect();
        let meteora_targets: BTreeSet<_> = meteora_pairs
            .iter()
            .filter_map(|pair| target_mint_for_pair(pair, wsol))
            .collect();
        let joined: BTreeSet<_> = pump_targets
            .intersection(&meteora_targets)
            .copied()
            .collect();

        let mut universe = Self::default();
        for pool in pump_pools {
            if pool.quote_mint == wsol && joined.contains(&pool.base_mint) {
                universe.insert_pump(pool.address, pool.base_mint);
            }
        }
        for pair in meteora_pairs {
            if let Some(target) = target_mint_for_pair(pair, wsol) {
                if joined.contains(&target) {
                    universe.insert_meteora_with_side(
                        pair.address,
                        target,
                        pair.token_x_mint == target,
                        pair.bin_step,
                    );
                }
            }
        }
        universe.canonicalize();
        universe
    }

    pub fn insert_pump(&mut self, pool: Address, target: Address) {
        if let Some(previous) = self.pump_targets.insert(pool, target) {
            if previous != target {
                self.remove_pump_from_target(pool, previous);
            }
        }
        let entry = self
            .tokens
            .entry(target)
            .or_insert_with(|| TokenUniverseEntry {
                mint: target,
                ..TokenUniverseEntry::default()
            });
        if !entry.pump_pools.contains(&pool) {
            entry.pump_pools.push(pool);
        }
    }

    pub fn insert_meteora(&mut self, pair: Address, target: Address, bin_step: u16) {
        self.insert_meteora_with_side(pair, target, true, bin_step);
    }

    pub fn insert_meteora_with_side(
        &mut self,
        pair: Address,
        target: Address,
        target_is_x: bool,
        bin_step: u16,
    ) {
        if let Some(previous) = self.meteora_targets.insert(pair, target) {
            if previous != target {
                self.remove_meteora_from_target(pair, previous);
            }
        }
        self.meteora_target_is_x.insert(pair, target_is_x);
        self.meteora_bin_steps.insert(pair, bin_step);
        let entry = self
            .tokens
            .entry(target)
            .or_insert_with(|| TokenUniverseEntry {
                mint: target,
                ..TokenUniverseEntry::default()
            });
        if !entry.meteora_pairs.contains(&pair) {
            entry.meteora_pairs.push(pair);
        }
    }

    #[must_use]
    pub fn target_for_pool(&self, pool: Address) -> Option<Address> {
        self.pump_targets
            .get(&pool)
            .or_else(|| self.meteora_targets.get(&pool))
            .copied()
    }

    #[must_use]
    pub fn meteora_target_is_x(&self, pair: Address) -> Option<bool> {
        self.meteora_target_is_x.get(&pair).copied()
    }

    #[must_use]
    pub fn meteora_bin_step(&self, pair: Address) -> Option<u16> {
        self.meteora_bin_steps
            .get(&pair)
            .copied()
            .filter(|step| *step > 0)
    }

    #[must_use]
    pub fn entry(&self, mint: Address) -> Option<&TokenUniverseEntry> {
        self.tokens.get(&mint).filter(|entry| entry.is_complete())
    }

    pub fn entries(&self) -> impl Iterator<Item = &TokenUniverseEntry> {
        self.tokens.values().filter(|entry| entry.is_complete())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries().count()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn pump_pool_count(&self) -> usize {
        self.pump_targets.len()
    }

    #[must_use]
    pub fn meteora_pair_count(&self) -> usize {
        self.meteora_targets.len()
    }

    #[must_use]
    pub fn pump_directory(&self) -> Vec<PumpPoolDirectorySnapshot> {
        let mut values: Vec<_> = self
            .pump_targets
            .iter()
            .map(|(address, target)| PumpPoolDirectorySnapshot {
                address: *address,
                base_mint: *target,
                quote_mint: wsol_address(),
            })
            .collect();
        values.sort_unstable_by_key(|pool| pool.address);
        values
    }

    #[must_use]
    /// Rebuilds the compact Meteora directory.
    ///
    /// # Panics
    ///
    /// Panics only if the private relationship maps are internally inconsistent.
    pub fn meteora_directory(&self) -> Vec<MeteoraPairDirectorySnapshot> {
        let wsol = wsol_address();
        let mut values: Vec<_> = self
            .meteora_targets
            .iter()
            .map(|(address, target)| {
                let target_is_x = self
                    .meteora_target_is_x
                    .get(address)
                    .copied()
                    .unwrap_or(true);
                MeteoraPairDirectorySnapshot {
                    address: *address,
                    token_x_mint: if target_is_x { *target } else { wsol },
                    token_y_mint: if target_is_x { wsol } else { *target },
                    bin_step: *self
                        .meteora_bin_steps
                        .get(address)
                        .expect("Meteora directory entry must retain its bin step"),
                }
            })
            .collect();
        values.sort_unstable_by_key(|pair| pair.address);
        values
    }

    fn canonicalize(&mut self) {
        for entry in self.tokens.values_mut() {
            entry.pump_pools.sort_unstable();
            entry.pump_pools.dedup();
            entry.meteora_pairs.sort_unstable();
            entry.meteora_pairs.dedup();
        }
        self.tokens.retain(|_, entry| entry.is_complete());
    }

    fn remove_pump_from_target(&mut self, pool: Address, target: Address) {
        if let Some(entry) = self.tokens.get_mut(&target) {
            entry.pump_pools.retain(|address| *address != pool);
        }
    }

    fn remove_meteora_from_target(&mut self, pair: Address, target: Address) {
        if let Some(entry) = self.tokens.get_mut(&target) {
            entry.meteora_pairs.retain(|address| *address != pair);
        }
        self.meteora_target_is_x.remove(&pair);
        self.meteora_bin_steps.remove(&pair);
    }
}

impl TokenUniverseEntry {
    fn is_complete(&self) -> bool {
        !self.pump_pools.is_empty() && !self.meteora_pairs.is_empty()
    }
}

fn target_mint_for_pair(pair: &MeteoraPairDirectorySnapshot, wsol: Address) -> Option<Address> {
    if pair.token_x_mint == wsol {
        Some(pair.token_y_mint)
    } else if pair.token_y_mint == wsol {
        Some(pair.token_x_mint)
    } else {
        None
    }
}

pub(crate) fn wsol_address() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .expect("hard-coded WSOL mint must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    #[test]
    fn keeps_only_cross_dex_tokens_without_execution_state() {
        let wsol = wsol_address();
        let pumps = vec![
            PumpPoolDirectorySnapshot {
                address: address(1),
                base_mint: address(10),
                quote_mint: wsol,
            },
            PumpPoolDirectorySnapshot {
                address: address(2),
                base_mint: address(11),
                quote_mint: wsol,
            },
        ];
        let pairs = vec![MeteoraPairDirectorySnapshot {
            address: address(3),
            token_x_mint: wsol,
            token_y_mint: address(10),
            bin_step: 100,
        }];
        let universe = MarketUniverse::from_directories(&pumps, &pairs, wsol);
        assert_eq!(universe.len(), 1);
        assert_eq!(
            universe.entry(address(10)).unwrap().pump_pools,
            vec![address(1)]
        );
        assert!(universe.entry(address(11)).is_none());
    }

    #[test]
    fn one_token_retains_multiple_pool_references() {
        let mut universe = MarketUniverse::default();
        universe.insert_pump(address(1), address(9));
        universe.insert_meteora(address(2), address(9), 100);
        universe.insert_meteora(address(3), address(9), 100);
        let entry = universe.entry(address(9)).unwrap();
        assert_eq!(entry.meteora_pairs.len(), 2);
        assert_eq!(universe.target_for_pool(address(3)), Some(address(9)));
    }

    #[test]
    fn directory_round_trip_preserves_target_token_side() {
        let wsol = wsol_address();
        let target = address(9);
        let pair = address(3);
        let universe = MarketUniverse::from_directories(
            &[PumpPoolDirectorySnapshot {
                address: address(1),
                base_mint: target,
                quote_mint: wsol,
            }],
            &[MeteoraPairDirectorySnapshot {
                address: pair,
                token_x_mint: wsol,
                token_y_mint: target,
                bin_step: 100,
            }],
            wsol,
        );
        assert_eq!(universe.meteora_target_is_x(pair), Some(false));
        assert_eq!(universe.meteora_bin_step(pair), Some(100));
        let persisted = universe.meteora_directory();
        assert_eq!(persisted[0].token_x_mint, wsol);
        assert_eq!(persisted[0].token_y_mint, target);
        assert_eq!(persisted[0].bin_step, 100);
    }
}

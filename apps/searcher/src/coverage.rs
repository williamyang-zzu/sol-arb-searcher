//! Computes bounded Meteora `BinArray` account coverage without quoting price or profit.

use std::collections::BTreeMap;

use arb_contracts::Address;
use arb_protocol_adapters::meteora::{
    self, BinArraySnapshot, BitmapExtensionSnapshot, MeteoraPairSnapshot,
};

pub const EXECUTOR_MAX_PROVIDED_BIN_ARRAYS: usize = 4;
pub const EXECUTOR_QUOTE_VISITED_BINS_PER_DIRECTION: i64 = 16;
pub const MAX_ACTIVE_ID_DRIFT_BINS: u32 = 125;
pub const SUPPORT_ACCOUNT_ARRAY_RADIUS: i64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CoveragePolicy {
    pub active_id_drift_bins: u32,
    pub bin_array_budget: usize,
}

impl CoveragePolicy {
    /// Constructs and validates the Searcher's coverage policy.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError`] when drift exceeds the supported ingestion
    /// radius or the account budget exceeds the deployed Executor capability.
    pub fn new(active_id_drift_bins: u32, bin_array_budget: usize) -> Result<Self, PolicyError> {
        if active_id_drift_bins > MAX_ACTIVE_ID_DRIFT_BINS {
            return Err(PolicyError::DriftBudgetTooLarge);
        }
        if bin_array_budget == 0 || bin_array_budget > EXECUTOR_MAX_PROVIDED_BIN_ARRAYS {
            return Err(PolicyError::InvalidBinArrayBudget);
        }
        Ok(Self {
            active_id_drift_bins,
            bin_array_budget,
        })
    }
}

impl Default for CoveragePolicy {
    fn default() -> Self {
        Self {
            active_id_drift_bins: 32,
            bin_array_budget: EXECUTOR_MAX_PROVIDED_BIN_ARRAYS,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyError {
    DriftBudgetTooLarge,
    InvalidBinArrayBudget,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoveragePlan {
    pub provided_bin_arrays: Vec<Address>,
    pub required_count: usize,
    pub observed_active_id: i32,
    pub covered_active_id_min: i32,
    pub covered_active_id_max: i32,
    pub source_slot: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoverageError {
    BitmapExtensionUnavailable,
    MissingRequiredBinArray,
    NoInitializedBinArrayInQuoteWindow,
    NoKnownBinArray,
    ExceedsPolicyBudget { required: usize, budget: usize },
    ExceedsExecutorCapability { required: usize, capability: usize },
}

/// Returns `true` only when the current Program quote window is entirely
/// represented by the default bitmap and none of those arrays is initialized.
///
/// A window that reaches the extension bitmap is not rejected here because the
/// extension is fetched later in materialization. This is a cheap, conservative
/// preflight for Pair snapshots that prevents non-zero vault residue from making
/// an execution-dead pool look usable.
#[must_use]
pub fn current_quote_window_definitely_empty(pair: &MeteoraPairSnapshot) -> bool {
    let indices = coverage_array_indices(
        pair.active_id,
        CoveragePolicy {
            active_id_drift_bins: 0,
            bin_array_budget: EXECUTOR_MAX_PROVIDED_BIN_ARRAYS,
        },
    );
    indices.iter().all(|index| (-512..=511).contains(index))
        && indices
            .iter()
            .all(|index| !meteora::default_bitmap_contains(&pair.bitmap, *index))
}

#[must_use]
pub fn coverage_array_indices(active_id: i32, policy: CoveragePolicy) -> Vec<i64> {
    let quote_reach = EXECUTOR_QUOTE_VISITED_BINS_PER_DIRECTION - 1;
    let drift = i64::from(policy.active_id_drift_bins);
    let active = i64::from(active_id);
    let lower = active.saturating_sub(drift).saturating_sub(quote_reach);
    let upper = active.saturating_add(drift).saturating_add(quote_reach);
    let first = lower.div_euclid(i64::from(meteora::BINS_PER_ARRAY));
    let last = upper.div_euclid(i64::from(meteora::BINS_PER_ARRAY));
    (first..=last).collect()
}

/// Plans a complete, bounded account superset for both quote directions.
///
/// # Errors
///
/// Returns [`CoverageError`] when required bitmap/account state is absent or
/// complete coverage would exceed policy/deployed Executor limits.
pub fn plan(
    pair: &MeteoraPairSnapshot,
    bitmap_extension: Option<&BitmapExtensionSnapshot>,
    known_arrays: &BTreeMap<i64, BinArraySnapshot>,
    policy: CoveragePolicy,
) -> Result<CoveragePlan, CoverageError> {
    let indices = coverage_array_indices(pair.active_id, policy);
    let needs_extension = indices.iter().any(|index| !(-512..=511).contains(index));
    if needs_extension && bitmap_extension.is_none() {
        return Err(CoverageError::BitmapExtensionUnavailable);
    }

    let quote_indices = coverage_array_indices(
        pair.active_id,
        CoveragePolicy {
            active_id_drift_bins: 0,
            bin_array_budget: policy.bin_array_budget,
        },
    );
    let quote_window_has_initialized_array = quote_indices.iter().any(|index| {
        if (-512..=511).contains(index) {
            meteora::default_bitmap_contains(&pair.bitmap, *index)
        } else {
            bitmap_extension
                .is_some_and(|bitmap| meteora::extension_bitmap_contains(bitmap, *index))
        }
    });
    if !quote_window_has_initialized_array {
        return Err(CoverageError::NoInitializedBinArrayInQuoteWindow);
    }

    let active_array = meteora::bin_array_index(pair.active_id);
    let mut selected = Vec::new();
    for index in indices {
        let initialized = if (-512..=511).contains(&index) {
            meteora::default_bitmap_contains(&pair.bitmap, index)
        } else {
            bitmap_extension.is_some_and(|bitmap| meteora::extension_bitmap_contains(bitmap, index))
        };
        let known = known_arrays.get(&index);
        if initialized && known.is_none() {
            return Err(CoverageError::MissingRequiredBinArray);
        }
        // Existing accounts are deliberately over-provisioned even when their
        // current bitmap bit is clear, so a short-lived bitmap transition can
        // still be handled by the Program at execution time.
        if let Some(array) = known {
            selected.push((index, array.address));
        }
    }
    if selected.is_empty() {
        return Err(CoverageError::NoKnownBinArray);
    }
    selected.sort_unstable_by_key(|(index, _)| {
        (
            index.abs_diff(active_array),
            u8::from(*index > active_array),
            *index,
        )
    });
    let required = selected.len();
    if required > EXECUTOR_MAX_PROVIDED_BIN_ARRAYS {
        return Err(CoverageError::ExceedsExecutorCapability {
            required,
            capability: EXECUTOR_MAX_PROVIDED_BIN_ARRAYS,
        });
    }
    if required > policy.bin_array_budget {
        return Err(CoverageError::ExceedsPolicyBudget {
            required,
            budget: policy.bin_array_budget,
        });
    }
    let drift = i32::try_from(policy.active_id_drift_bins).unwrap_or(i32::MAX);
    Ok(CoveragePlan {
        provided_bin_arrays: selected.into_iter().map(|(_, address)| address).collect(),
        required_count: required,
        observed_active_id: pair.active_id,
        covered_active_id_min: pair.active_id.saturating_sub(drift),
        covered_active_id_max: pair.active_id.saturating_add(drift),
        source_slot: pair.slot,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arb_protocol_adapters::meteora::FeeParameters;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn pair(active_id: i32, initialized_indices: &[i64]) -> MeteoraPairSnapshot {
        let mut bitmap = [0_u64; 16];
        for index in initialized_indices {
            let bit = usize::try_from(*index + 512).unwrap();
            bitmap[bit / 64] |= 1_u64 << (bit % 64);
        }
        MeteoraPairSnapshot {
            address: address(1),
            slot: 42,
            local_sequence: 1,
            token_x_mint: address(2),
            token_y_mint: address(3),
            reserve_x: address(4),
            reserve_y: address(5),
            oracle: address(6),
            active_id,
            bitmap,
            fee_parameters: FeeParameters {
                bin_step: 10,
                base_factor: 200,
                base_fee_power_factor: 0,
                variable_fee_control: 0,
                volatility_accumulator: 0,
            },
        }
    }

    fn arrays(pair: Address, indices: &[i64]) -> BTreeMap<i64, BinArraySnapshot> {
        indices
            .iter()
            .enumerate()
            .map(|(offset, index)| {
                (
                    *index,
                    BinArraySnapshot {
                        address: address(20 + u8::try_from(offset).unwrap()),
                        slot: 42,
                        local_sequence: 1,
                        index: *index,
                        lb_pair: pair,
                    },
                )
            })
            .collect()
    }

    fn extension(pair: Address, indices: &[i64]) -> BitmapExtensionSnapshot {
        let mut bitmap = BitmapExtensionSnapshot {
            address: address(40),
            slot: 42,
            local_sequence: 1,
            lb_pair: pair,
            positive_bitmap: [[0; 8]; 12],
            negative_bitmap: [[0; 8]; 12],
        };
        for index in indices {
            let (side, relative) = if *index >= 512 {
                (&mut bitmap.positive_bitmap, *index)
            } else {
                (&mut bitmap.negative_bitmap, -(*index + 1))
            };
            let chunk = relative / 512 - 1;
            let bit = relative % 512;
            side[usize::try_from(chunk).unwrap()][usize::try_from(bit / 64).unwrap()] |=
                1_u64 << u32::try_from(bit % 64).unwrap();
        }
        bitmap
    }

    #[test]
    fn covers_both_directions_and_drift_without_quoting() {
        let pair = pair(35, &[-1, 0, 1]);
        let arrays = arrays(pair.address, &[-1, 0, 1]);
        let plan = plan(&pair, None, &arrays, CoveragePolicy::default()).unwrap();
        assert_eq!(plan.required_count, 3);
        assert_eq!(plan.covered_active_id_min, 3);
        assert_eq!(plan.covered_active_id_max, 67);
        assert_eq!(plan.provided_bin_arrays[0], arrays[&0].address);
        assert_eq!(plan.provided_bin_arrays[1], arrays[&-1].address);
        assert_eq!(plan.provided_bin_arrays[2], arrays[&1].address);
    }

    #[test]
    fn negative_bin_indices_use_euclidean_array_boundaries() {
        let policy = CoveragePolicy::new(0, 4).unwrap();
        assert_eq!(coverage_array_indices(-1, policy), vec![-1, 0]);
        assert_eq!(coverage_array_indices(-70, policy), vec![-2, -1]);
    }

    #[test]
    fn initialized_array_must_be_present() {
        let pair = pair(35, &[0, 1]);
        let arrays = arrays(pair.address, &[0]);
        assert_eq!(
            plan(&pair, None, &arrays, CoveragePolicy::default()),
            Err(CoverageError::MissingRequiredBinArray)
        );
    }

    #[test]
    fn bitmap_clear_accounts_do_not_make_a_dead_quote_window_executable() {
        for active_id in [-394, -677] {
            let pair = pair(active_id, &[]);
            let active_array = meteora::bin_array_index(active_id);
            let arrays = arrays(
                pair.address,
                &[active_array - 1, active_array, active_array + 1],
            );
            assert!(current_quote_window_definitely_empty(&pair));
            assert_eq!(
                plan(&pair, None, &arrays, CoveragePolicy::default()),
                Err(CoverageError::NoInitializedBinArrayInQuoteWindow)
            );
        }
    }

    #[test]
    fn over_budget_is_rejected_instead_of_truncated() {
        let policy = CoveragePolicy::new(125, 4).unwrap();
        let pair = pair(35, &[-2, -1, 0, 1, 2]);
        let arrays = arrays(pair.address, &[-2, -1, 0, 1, 2]);
        assert_eq!(
            plan(&pair, None, &arrays, policy),
            Err(CoverageError::ExceedsExecutorCapability {
                required: 5,
                capability: 4,
            })
        );
    }

    #[test]
    fn policy_budget_is_distinct_from_executor_capability() {
        let policy = CoveragePolicy::new(32, 2).unwrap();
        let pair = pair(35, &[-1, 0, 1]);
        let arrays = arrays(pair.address, &[-1, 0, 1]);
        assert_eq!(
            plan(&pair, None, &arrays, policy),
            Err(CoverageError::ExceedsPolicyBudget {
                required: 3,
                budget: 2,
            })
        );
    }

    #[test]
    fn four_array_plan_is_accepted_without_silent_reordering_loss() {
        let policy = CoveragePolicy::new(90, 4).unwrap();
        let pair = pair(35, &[-1, 0, 1, 2]);
        let arrays = arrays(pair.address, &[-1, 0, 1, 2]);
        let plan = plan(&pair, None, &arrays, policy).unwrap();
        assert_eq!(plan.required_count, 4);
        assert_eq!(plan.provided_bin_arrays.len(), 4);
    }

    #[test]
    fn extension_range_fails_closed_until_bitmap_is_available() {
        let policy = CoveragePolicy::new(0, 4).unwrap();
        let mut pair = pair(512 * meteora::BINS_PER_ARRAY, &[]);
        let arrays = arrays(pair.address, &[511, 512]);
        assert_eq!(
            plan(&pair, None, &arrays, policy),
            Err(CoverageError::BitmapExtensionUnavailable)
        );

        let extension = extension(pair.address, &[512]);
        let plan = plan(&pair, Some(&extension), &arrays, policy).unwrap();
        assert_eq!(plan.required_count, 2);
        pair.active_id = pair.active_id.saturating_add(1);
        assert!(plan.covered_active_id_min <= pair.active_id);
    }

    #[test]
    fn negative_extension_range_uses_the_protocol_index_mapping() {
        let policy = CoveragePolicy::new(0, 4).unwrap();
        let pair = pair(-513 * meteora::BINS_PER_ARRAY, &[]);
        let arrays = arrays(pair.address, &[-514, -513]);
        let extension = extension(pair.address, &[-514, -513]);
        let plan = plan(&pair, Some(&extension), &arrays, policy).unwrap();
        assert_eq!(plan.required_count, 2);
        assert_eq!(plan.provided_bin_arrays[0], arrays[&-513].address);
    }

    #[test]
    fn bounded_runtime_drift_keeps_both_quote_windows_inside_the_superset() {
        let policy = CoveragePolicy::default();
        let observed_pair = pair(35, &[-1, 0, 1]);
        let arrays = arrays(observed_pair.address, &[-1, 0, 1]);
        let plan = plan(&observed_pair, None, &arrays, policy).unwrap();
        let planned: std::collections::BTreeSet<_> = plan
            .provided_bin_arrays
            .iter()
            .map(|address| {
                arrays
                    .iter()
                    .find_map(|(index, array)| (array.address == *address).then_some(*index))
                    .unwrap()
            })
            .collect();

        let drift = i32::try_from(policy.active_id_drift_bins).unwrap();
        for runtime_active_id in [
            observed_pair.active_id - drift,
            observed_pair.active_id,
            observed_pair.active_id + drift,
        ] {
            let runtime = pair(runtime_active_id, &[-1, 0, 1]);
            let required: std::collections::BTreeSet<_> =
                coverage_array_indices(runtime.active_id, CoveragePolicy::new(0, 4).unwrap())
                    .into_iter()
                    .collect();
            assert!(required.is_subset(&planned));
        }
    }

    #[test]
    fn support_subscription_radius_covers_the_max_configurable_drift() {
        let policy = CoveragePolicy::new(MAX_ACTIVE_ID_DRIFT_BINS, 4).unwrap();
        for active_id in [-141, -70, -69, -1, 0, 1, 69, 70, 141] {
            let active_array = meteora::bin_array_index(active_id);
            assert!(coverage_array_indices(active_id, policy)
                .into_iter()
                .all(|index| index.abs_diff(active_array) <= SUPPORT_ACCOUNT_ARRAY_RADIUS as u64));
        }
    }
}

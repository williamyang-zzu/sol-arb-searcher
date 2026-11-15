//! Isolated Pump component of a completely bound parallel `RouteV2`.
//! Input-fee identity and last-branch remainder have fixed-SBF controls.
use super::{address, fee_program, pump_projection, Reject};
use crate::{
    large_trade::{wsol, RouterProfile, TargetIntent},
    router::route_v2::{binding::BoundPlan, Plan},
};
use arb_contracts::Address;

pub(super) fn decode(
    a: &[Address],
    plan: &Plan,
    bound: &BoundPlan,
) -> Result<TargetIntent, Reject> {
    let selected = bound.parallel_pump_buy(plan).ok_or(Reject::Dependency)?;
    if plan.steps.len() > 3 {
        return Err(Reject::Dependency);
    }
    if plan.in_amount == 0
        || plan.slippage_bps > 10_000
        || plan.positive_slippage_bps != 0
        || !(1..10_000).contains(&plan.platform_fee_bps)
        || a[3] != wsol()
        || ![
            address("EUvpCGh4qiMtq9wKgp28f9Bjv5Xz2WJqrM83XmYAqkEq"),
            address("6Wzuv7vLc6Vq8HJcHwwSCE9SKcdJiuoJmJm3EMFkWERN"),
        ]
        .contains(&a[10])
    {
        return Err(Reject::Fee);
    }
    // Fee-account mint/authority/ATA provenance is pinned separately. Unknown
    // account denominations cannot reuse this allocation even with the same bps.
    let fee =
        u64::try_from(u128::from(plan.in_amount) * u128::from(plan.platform_fee_bps) / 10_000)
            .map_err(|_| Reject::Fee)?;
    let net = plan.in_amount.checked_sub(fee).ok_or(Reject::Fee)?;
    let mut allocated = 0u64;
    let mut amount = 0u64;
    for (i, s) in plan.steps.iter().enumerate() {
        let part = if i + 1 == plan.steps.len() {
            net.checked_sub(allocated).ok_or(Reject::Fee)?
        } else {
            u64::try_from(u128::from(net) * u128::from(s.bps) / 10_000).map_err(|_| Reject::Fee)?
        };
        if part == 0 {
            return Err(Reject::Instruction);
        }
        allocated = allocated.checked_add(part).ok_or(Reject::Fee)?;
        if i == selected {
            amount = part;
        }
    }
    let target = &bound.steps[selected];
    let b = &a[target.accounts.clone()];
    let mut projection = vec![Address::default(); 23];
    projection[..9].copy_from_slice(&b[1..10]);
    projection[11] = b[10];
    projection[12] = b[11];
    projection[21] = b[14];
    projection[22] = fee_program();
    let intent = pump_projection(
        projection,
        amount,
        1,
        true,
        RouterProfile::JupiterPumpParallelBuy,
    )?;
    let deps = intent.prediction_dependencies();
    for (index, key) in a.iter().enumerate() {
        // Only the target block's actual pricing roles and read-only shared
        // mint may alias the pricing cohort. The Searcher additionally checks
        // signer and transaction-wide mint writability, including auxiliary IXs.
        if index == 4 {
            continue;
        }
        if target.accounts.contains(&index)
            && [1, 3, 4, 8, 9, 14].contains(&(index - target.accounts.start))
        {
            continue;
        }
        if bound.steps.iter().enumerate().any(|(i, s)| {
            i != selected
                && s.accounts.contains(&index)
                && [s.accounts.start + 7, s.accounts.start + 8].contains(&index)
        }) {
            continue;
        }
        if deps.contains(key) {
            return Err(Reject::Accounts);
        }
    }
    for (i, step) in bound.steps.iter().enumerate() {
        if bound.steps[..i].iter().any(|prior| prior.pool == step.pool) {
            return Err(Reject::Accounts);
        }
    }
    Ok(intent)
}

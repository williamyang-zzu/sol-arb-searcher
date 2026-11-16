//! Fixed Pump App `ExecuteLimitOrder` -> `RouteV2` input attribution, not order execution.
//! Only the evidenced 73/27 sell split + terminal `ZeroFi` forwarding envelope.
use super::{address, sell_v2, system, wsol, Reject, PUMP_APP};
use crate::{
    large_trade::{RouterProfile, TargetIntent},
    router::{
        self,
        route_v2::{binding::BoundPlan, schema::Swap, Plan},
    },
    token,
};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

pub(super) const EXECUTE: [u8; 8] = [52, 33, 60, 30, 47, 100, 40, 22];

fn pda(seeds: &[&[u8]], program: Address) -> Address {
    Address::new(
        Pubkey::find_program_address(seeds, &Pubkey::new_from_array(program.to_bytes()))
            .0
            .to_bytes(),
    )
}
fn ata(owner: Address, mint: Address, program: Address) -> Address {
    pda(
        &[&owner.to_bytes(), &program.to_bytes(), &mint.to_bytes()],
        address("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"),
    )
}

#[allow(clippy::too_many_lines)] // Entire finite wrapper and complete pricing-isolation proof stay adjacent.
pub(super) fn decode(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if d.len() != 74 || d[..8] != EXECUTE || d[16..20] != 54u32.to_le_bytes() {
        return Err(Reject::Instruction);
    }
    if a.len() != 86 {
        return Err(Reject::Accounts);
    }
    let plan = Plan::decode(&d[20..]).map_err(Reject::Plan)?;
    let steps = &plan.steps;
    if steps.len() != 3
        || !matches!(
            steps[0].swap,
            Swap::PumpSwapSellV4 {
                close_user_volume_accumulator: false
            }
        )
        || !matches!(&steps[1].swap, Swap::MeteoraDlmmSwapV2 { remaining_accounts_info } if remaining_accounts_info.slices.is_empty())
        || !matches!(steps[2].swap, Swap::ZeroFiSwapV3)
        || (steps[0].bps, steps[0].input, steps[0].output) != (7300, 0, 2)
        || (steps[1].bps, steps[1].input, steps[1].output) != (2700, 0, 2)
        || (steps[2].bps, steps[2].input, steps[2].output) != (10_000, 2, 3)
    {
        return Err(Reject::Dependency);
    }
    if plan.in_amount == 0
        || plan.quoted_out_amount == 0
        || plan.slippage_bps > 10_000
        || plan.platform_fee_bps != 49
        || plan.positive_slippage_bps != 0
    {
        return Err(Reject::Fee);
    }
    let usdc = address("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
    let inner = &a[18..];
    if a[2] == wsol()
        || a[2] == usdc
        || a[3] != usdc
        || a[7] != a[2]
        || a[9] != usdc
        || a[4] != pda(&[b"limit_order_config"], address(PUMP_APP))
        || a[6] != pda(&[b"order_authority", &a[5].to_bytes()], address(PUMP_APP))
        || a[13] != router::program_id()
        || a[14] != token::token_2022_program_id()
        || a[15] != token::legacy_program_id()
        || a[16] != address("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
        || a[17] != system()
        || a[8] != ata(a[6], a[2], a[14])
        || a[10] != ata(a[6], usdc, a[15])
        || a[11] != ata(a[1], usdc, a[15])
        || a[12] != ata(a[1], a[2], a[14])
        || inner[..7] != [a[6], a[8], a[10], a[2], usdc, a[14], a[15]]
        || inner[10] != address("4AixkmhyChKEcu7H469FDDCGRhGyAAxjYXx1PZ6f5qfh")
    {
        return Err(Reject::Accounts);
    }
    let bound = BoundPlan::bind_limit_sell(&plan, inner, a[0]).map_err(|_| Reject::Accounts)?;
    // Fixed role cursor, never search for an account that looks like a pool.
    if bound.steps[0].accounts != (11..31)
        || bound.steps[1].accounts != (31..52)
        || bound.steps[2].accounts != (52..68)
        || bound.steps[0].mints != [a[2], wsol()]
        || bound.steps[0].user_tokens != [a[8], ata(a[6], wsol(), a[15])]
        || bound
            .steps
            .iter()
            .enumerate()
            .any(|(i, b)| bound.steps[..i].iter().any(|old| old.pool == b.pool))
    {
        return Err(Reject::Accounts);
    }
    // Output-USDC fee is downstream. No fee deduction from the Token input;
    // the selected first branch receives floor(input * 7300 / 10000).
    let amount =
        u64::try_from(u128::from(plan.in_amount) * 7300 / 10_000).map_err(|_| Reject::Fee)?;
    let b = &inner[bound.steps[0].accounts.clone()];
    let mut compact = b[1..10].to_vec();
    compact.extend_from_slice(&b[10..18]);
    let mut data = sell_v2::SELL_V2.to_vec();
    data.extend_from_slice(&amount.to_le_bytes());
    data.extend_from_slice(&1u64.to_le_bytes());
    let TargetIntent::Routed(mut routed) = sell_v2::direct(&compact, &data)? else {
        return Err(Reject::Instruction);
    };
    routed.2 = Some(RouterProfile::PumpAppLimitSell);
    let intent = TargetIntent::Routed(routed);
    let deps = intent.prediction_dependencies();
    for (index, key) in a.iter().enumerate() {
        // Only selected pool/global/base mint/vaults/fee config plus shared,
        // transaction-wide read-only input mint may alias pricing dependencies.
        if ![2, 7, 21, 30, 32, 33, 37, 38, 43, 56].contains(&index) && deps.contains(key) {
            return Err(Reject::Accounts);
        }
    }
    Ok(intent)
}

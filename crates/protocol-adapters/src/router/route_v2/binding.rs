//! Cursor-based Jupiter forwarding roles. No searching for a plausible pool.
//! Ordinary binding accepts Pump V4/DLMM V2; the private limit-order entry point
//! additionally binds its evidenced terminal `ZeroFi` block. No unknown cursor skips.
use super::{schema::Swap, Error, Plan};
use crate::{large_trade::wsol, meteora, pump, router, token};
use arb_contracts::Address;
use solana_pubkey::Pubkey;
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct BoundStep {
    pub accounts: Range<usize>,
    pub pool: Address,
    pub mints: [Address; 2],
    pub vaults: [Address; 2],
    pub programs: [Address; 2],
    pub user_tokens: [Address; 2],
    pub input_side: usize,
}
#[derive(Clone, Debug)]
pub struct BoundPlan {
    pub steps: Vec<BoundStep>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindError {
    Plan(Error),
    Accounts,
    UnsupportedDex,
}
impl BindError {
    #[must_use]
    pub const fn stage(self) -> &'static str {
        match self {
            Self::Plan(e) => e.stage(),
            Self::Accounts => "route-account-layout",
            Self::UnsupportedDex => "route-account-binding-unsupported",
        }
    }
}
fn address(s: &str) -> Address {
    s.parse().expect("pinned public protocol address")
}
fn event(program: Address) -> Address {
    Address::new(
        Pubkey::find_program_address(
            &[b"__event_authority"],
            &Pubkey::new_from_array(program.to_bytes()),
        )
        .0
        .to_bytes(),
    )
}
fn supported_token(program: Address) -> bool {
    program == token::legacy_program_id() || program == token::token_2022_program_id()
}
#[must_use]
pub fn known_marker(a: Address) -> bool {
    a == address("jitodontfront11111111111JustUseJupiterU1tra")
        || a == address("jitodontfront1111111111111111JustUseJupiter")
}
impl BoundPlan {
    /// Bind every known leg, conserving logical token identity across the graph.
    /// The DLMM `BinArray` tail is delimited by Jupiter's forwarding sentinel,
    /// with1..16 entries. Its state/PDA validity remains an estimator requirement.
    /// # Errors
    /// Unknown DEX/remaining-account extensions, mismatched roles, truncated
    /// blocks, unexpected tails and contradictory logical token identities reject.
    pub fn bind(plan: &Plan, a: &[Address]) -> Result<Self, BindError> {
        Self::bind_inner(plan, a, None)
    }
    // Only the independently evidenced Pump App limit-order envelope may use
    // its keeper role and terminal ZeroFi forwarding block. Ordinary RouteV2
    // admission still rejects these differences.
    pub(crate) fn bind_limit_sell(
        plan: &Plan,
        a: &[Address],
        keeper: Address,
    ) -> Result<Self, BindError> {
        Self::bind_inner(plan, a, Some(keeper))
    }
    #[allow(clippy::too_many_lines)] // Keep cursor movement adjacent to each verified role layout.
    fn bind_inner(plan: &Plan, a: &[Address], keeper: Option<Address>) -> Result<Self, BindError> {
        let graph = plan.graph().map_err(BindError::Plan)?;
        if !(10..=256).contains(&a.len())
            || a[3] == a[4]
            || !supported_token(a[5])
            || !supported_token(a[6])
            || a[7] != keeper.map_or(router::program_id(), |_| a[2])
            || a[8] != event(router::program_id())
            || a[9] != router::program_id()
        {
            return Err(BindError::Accounts);
        }
        // Optional fee account is a fixed root role, not found by scanning.
        let mut cursor = 10 + usize::from(plan.platform_fee_bps != 0);
        let mut registers = [None; super::MAX_TOKEN_SLOTS];
        registers[0] = Some((a[3], a[5], a[1]));
        registers[graph.terminal] = Some((a[4], a[6], a[2]));
        let mut bound = Vec::with_capacity(plan.steps.len());
        for step in &plan.steps {
            let start = cursor;
            let block = match &step.swap {
                Swap::PumpSwapBuyV4 { .. } | Swap::PumpSwapSellV4 { .. } => {
                    let b = a.get(cursor..cursor + 20).ok_or(BindError::Accounts)?;
                    let buy = matches!(step.swap, Swap::PumpSwapBuyV4 { .. });
                    if b[0] != pump::program_id()
                        || b[2] != a[0]
                        || !supported_token(b[10])
                        || !supported_token(b[11])
                        || b[12] != address("11111111111111111111111111111111")
                        || b[16] != event(pump::program_id())
                        || b[17] != pump::program_id()
                        || b[18] != keeper.unwrap_or(a[0])
                        || b[19] != router::program_id()
                    {
                        return Err(BindError::Accounts);
                    }
                    cursor += 20;
                    BoundStep {
                        accounts: start..cursor,
                        pool: b[1],
                        mints: [b[4], b[5]],
                        vaults: [b[8], b[9]],
                        programs: [b[10], b[11]],
                        user_tokens: [b[6], b[7]],
                        input_side: usize::from(buy),
                    }
                }
                Swap::MeteoraDlmmSwapV2 {
                    remaining_accounts_info,
                } if remaining_accounts_info.slices.is_empty() => {
                    let b = a.get(cursor..cursor + 17).ok_or(BindError::Accounts)?;
                    if b[0] != meteora::program_id()
                        || b[11] != a[0]
                        || !supported_token(b[12])
                        || !supported_token(b[13])
                        || b[14] != address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr")
                        || b[15] != event(meteora::program_id())
                        || b[16] != meteora::program_id()
                        || b[10] != meteora::program_id()
                    {
                        return Err(BindError::Accounts);
                    }
                    cursor += 17;
                    let mut bins = 0;
                    while a
                        .get(cursor)
                        .is_some_and(|key| *key != router::program_id())
                        && bins < 16
                    {
                        cursor += 1;
                        bins += 1;
                    }
                    if bins == 0 || a.get(cursor) != Some(&router::program_id()) {
                        return Err(BindError::Accounts);
                    }
                    cursor += 1;
                    // The input mint/register must already be bound. No event RPC.
                    let input = registers[usize::from(step.input)].ok_or(BindError::Accounts)?;
                    let side = [b[7], b[8]]
                        .iter()
                        .position(|mint| *mint == input.0)
                        .ok_or(BindError::Accounts)?;
                    let mut users = [Address::default(); 2];
                    users[side] = b[5];
                    users[1 - side] = b[6];
                    BoundStep {
                        accounts: start..cursor,
                        pool: b[1],
                        mints: [b[7], b[8]],
                        vaults: [b[3], b[4]],
                        programs: [b[12], b[13]],
                        user_tokens: users,
                        input_side: side,
                    }
                }
                Swap::ZeroFiSwapV3 if keeper.is_some() => {
                    let b = a.get(cursor..cursor + 16).ok_or(BindError::Accounts)?;
                    if b[0] != address("ZERor4xhbUycZ6gb9ntrhqscUcZmAbQDjEAtCf4hbZY")
                        || b[9] != a[0]
                        || b[10] != token::legacy_program_id()
                        || b[12] != token::legacy_program_id()
                        || b[11] != wsol()
                        || b[13] != a[4]
                        || b[14] != address("Sysvar1nstructions1111111111111111111111111")
                        || b[15] != address("4cG31VNF9TzFinNc7BmnjhFvGjxkY3sCETVMtMgbrhPs")
                    {
                        return Err(BindError::Accounts);
                    }
                    cursor += 16;
                    BoundStep {
                        accounts: start..cursor,
                        pool: b[1],
                        mints: [b[11], b[13]],
                        vaults: [b[4], b[5]],
                        programs: [b[10], b[12]],
                        user_tokens: [b[7], b[8]],
                        input_side: 0,
                    }
                }
                _ => return Err(BindError::UnsupportedDex),
            };
            if block.mints[0] == block.mints[1] || block.vaults[0] == block.vaults[1] {
                return Err(BindError::Accounts);
            }
            for (slot, side) in [
                (step.input, block.input_side),
                (step.output, 1 - block.input_side),
            ] {
                let identity = (
                    block.mints[side],
                    block.programs[side],
                    block.user_tokens[side],
                );
                let current = &mut registers[usize::from(slot)];
                if current.is_some_and(|old| old != identity) {
                    return Err(BindError::Accounts);
                }
                *current = Some(identity);
            }
            bound.push(block);
        }
        if cursor != a.len() && !(cursor + 1 == a.len() && known_marker(a[cursor])) {
            return Err(BindError::Accounts);
        }
        Ok(Self { steps: bound })
    }
    /// Exactly one Pump buy funded from the root, alongside isolated parallel
    /// WSOL DLMM buys. Serial predecessors and repeated target pools are excluded.
    #[must_use]
    pub fn parallel_pump_buy(&self, plan: &Plan) -> Option<usize> {
        if !(2..=4).contains(&plan.steps.len())
            || self.steps.len() != plan.steps.len()
            || plan
                .steps
                .iter()
                .any(|s| s.input != 0 || s.output != plan.steps[0].output)
        {
            return None;
        }
        let mut selected = None;
        for (index, (s, b)) in plan.steps.iter().zip(&self.steps).enumerate() {
            if b.mints[b.input_side] != wsol() {
                return None;
            }
            match &s.swap {
                Swap::PumpSwapBuyV4 { .. } => {
                    if selected.replace(index).is_some() {
                        return None;
                    }
                }
                Swap::MeteoraDlmmSwapV2 { .. } => {}
                _ => return None,
            }
        }
        let selected = selected?;
        if self
            .steps
            .iter()
            .enumerate()
            .any(|(i, b)| i != selected && b.pool == self.steps[selected].pool)
        {
            return None;
        }
        Some(selected)
    }
}

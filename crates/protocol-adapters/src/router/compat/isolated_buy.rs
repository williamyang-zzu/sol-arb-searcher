//! One explicit Pump input inside one evidenced outer program sequence.
//! This is not Raydium/DLMM quoting or whole-transaction simulation.
use super::{address, pump_projection, read, Attributed, Instruction, Reject};
use crate::{impact::PUMP_BUY_EXACT_QUOTE, large_trade::RouterProfile, meteora, pump};

pub(super) const RAYDIUM: &str = "675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8";

pub(super) fn decode(instructions: &[Instruction<'_>]) -> Result<Attributed, Reject> {
    // Only these four adjacent outer swaps are consumed. All other instructions
    // still face the original auxiliary-program and dependency-write guards.
    let calls: Vec<_> = instructions
        .iter()
        .enumerate()
        .filter(|(_, ix)| {
            ix.program == address(RAYDIUM)
                || ix.program == pump::program_id()
                || ix.program == meteora::program_id()
                || ix.program == super::super::program_id()
                || super::is_wrapper(ix.program)
        })
        .collect();
    let [(r_index, r), (d_index, d), (index, p), (last_index, last)] = calls.as_slice() else {
        return Err(Reject::Envelope);
    };
    if *r_index + 1 != *d_index
        || *d_index + 1 != *index
        || *index + 1 != *last_index
        || r.program != address(RAYDIUM)
        || r.accounts.len() != 18
        || r.data.len() != 17
        || r.data[0] != 9
        || d.program != meteora::program_id()
        || last.program != meteora::program_id()
        || d.accounts.len() != 20
        || last.accounts.len() != 19
        || [d.data, last.data].iter().any(|bytes| {
            bytes.len() != 28
                || bytes[..8] != [65, 75, 63, 76, 235, 91, 91, 136]
                || bytes[24..] != [0, 0, 0, 0]
        })
        || p.program != pump::program_id()
        || p.accounts.len() != 26
        || p.data.len() != 25
        || p.data[..8] != PUMP_BUY_EXACT_QUOTE
        || p.data[24] != 1
    {
        return Err(Reject::Envelope);
    }
    let intent = pump_projection(
        p.accounts.clone(),
        read(p.data, 8)?,
        read(p.data, 16)?,
        true,
        RouterProfile::PumpIsolatedBuy,
    )?;
    let dependencies = intent.prediction_dependencies();
    // Additional selected-instruction accounts must not alias the pricing
    // cohort either. Read-only sibling access is checked at message level.
    if p.accounts[23..]
        .iter()
        .any(|key| dependencies.contains(key))
    {
        return Err(Reject::Accounts);
    }
    Ok(Attributed {
        instruction_index: *index,
        consumed: vec![*r_index, *d_index, *index, *last_index],
        intent,
    })
}

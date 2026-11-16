//! Official compact exact-quote buy only; no exact-base or arbitrary direct v2 support.
use super::{fee_program, pump_projection, read, supported_token, system, wsol, Reject};
use crate::{
    large_trade::{RouterProfile, TargetIntent},
    pump, token,
};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

pub const BUY_EXACT_QUOTE_V2: [u8; 8] = [194, 171, 28, 70, 104, 77, 91, 47];

#[must_use]
pub fn is_buy_exact_quote_v2(data: &[u8]) -> bool {
    data.len() == 24 && data[..8] == BUY_EXACT_QUOTE_V2
}

pub(super) fn direct_envelope(
    instructions: &[super::Instruction<'_>],
) -> Result<super::Attributed, Reject> {
    let calls: Vec<_> = instructions
        .iter()
        .enumerate()
        .filter(|(_, ix)| ix.program == pump::program_id())
        .collect();
    let [(index, ix)] = calls.as_slice() else {
        return Err(Reject::Envelope);
    };
    Ok(super::Attributed {
        instruction_index: *index,
        consumed: vec![*index],
        intent: direct(&ix.accounts, ix.data)?,
    })
}

pub(super) fn direct(a: &[Address], data: &[u8]) -> Result<TargetIntent, Reject> {
    if !is_buy_exact_quote_v2(data) || a.len() != 17 {
        return Err(Reject::Instruction);
    }
    if a[3] == wsol()
        || a[4] != wsol()
        || !supported_token(a[9])
        || a[10] != token::legacy_program_id()
        || a[11] != system()
        || a[16] != pump::program_id()
        || a[7] == a[8]
    {
        return Err(Reject::Accounts);
    }
    let program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let volume =
        Pubkey::find_program_address(&[b"user_volume_accumulator", &a[1].to_bytes()], &program).0;
    let event = Pubkey::find_program_address(&[b"__event_authority"], &program).0;
    if a[12].to_bytes() != volume.to_bytes() || a[15].to_bytes() != event.to_bytes() {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    projection[..9].copy_from_slice(&a[..9]);
    projection[11] = a[9];
    projection[12] = a[10];
    projection[21] = a[13];
    projection[22] = fee_program();
    let intent = pump_projection(
        projection,
        read(data, 8)?,
        read(data, 16)?,
        true,
        RouterProfile::PumpBuyExactQuoteV2,
    )?;
    let dependencies = intent.prediction_dependencies();
    if a.iter()
        .enumerate()
        .any(|(i, key)| ![0, 2, 3, 7, 8, 13].contains(&i) && dependencies.contains(key))
    {
        return Err(Reject::Accounts);
    }
    Ok(intent)
}

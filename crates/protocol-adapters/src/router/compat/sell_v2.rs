//! Isolated input adapters; existing direct/Jupiter decoding and math stay intact.
//! Official compact Pump schema and fixed Jupiter output-fee evidence are pinned.
use super::{address, fee_program, pump_projection, read, supported_token, system, wsol, Reject};
use crate::{
    large_trade::{RouterProfile, TargetIntent},
    pump, token,
};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

pub const SELL_V2: [u8; 8] = [93, 246, 130, 60, 231, 233, 64, 178];

#[must_use]
pub fn is_sell_v2(d: &[u8]) -> bool {
    d.len() == 24 && d[..8] == SELL_V2
}

/// Only a single full-weight `PumpSellV4`; fee destination is checked separately.
#[must_use]
pub fn is_fee_sell_plan(d: &[u8]) -> bool {
    d.len() == 40
        && d[..8] == super::super::ROUTE_V2
        && read(d, 8).is_ok_and(|n| n > 0)
        && u16::from_le_bytes([d[24], d[25]]) <= 10_000
        && (1..=9_999).contains(&u16::from_le_bytes([d[26], d[27]]))
        && d[28..] == [0, 0, 1, 0, 0, 0, 194, 0, 16, 39, 0, 1]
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

pub(super) fn direct(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if !is_sell_v2(d) || a.len() != 17 {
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
    let user = Pubkey::new_from_array(a[1].to_bytes());
    let volume =
        Pubkey::find_program_address(&[b"user_volume_accumulator", user.as_ref()], &program).0;
    let event = Pubkey::find_program_address(&[b"__event_authority"], &program).0;
    if a[12].to_bytes() != volume.to_bytes()
        || a[15].to_bytes() != event.to_bytes()
        || a.iter()
            .enumerate()
            .any(|(i, key)| i != 14 && *key == a[14])
    {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    projection[..9].copy_from_slice(&a[..9]);
    projection[11] = a[9];
    projection[12] = a[10];
    projection[19] = a[13];
    projection[20] = fee_program();
    pump_projection(
        projection,
        read(d, 8)?,
        read(d, 16)?,
        false,
        RouterProfile::PumpSellV2,
    )
}

pub(super) fn jupiter(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if !is_fee_sell_plan(d) || a.len() != 31 {
        return Err(Reject::Instruction);
    }
    let jup = super::super::program_id();
    // Successful fixed-SBF evidence proves this exact destination receives WSOL
    // AFTER Pump. Unknown fee accounts/denominations require another profile.
    let fee_destination = address("6Wzuv7vLc6Vq8HJcHwwSCE9SKcdJiuoJmJm3EMFkWERN");
    if a[3] == wsol()
        || a[4] != wsol()
        || !supported_token(a[5])
        || a[6] != token::legacy_program_id()
        || a[10] != fee_destination
        || [a[7], a[9], a[30]] != [jup; 3]
        || a[8] != address("D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf")
        || [a[11], a[28]] != [pump::program_id(); 2]
        || [a[13], a[29]] != [a[0]; 2]
        || a[15] != a[3]
        || a[16] != a[4]
        || a[17] != a[1]
        || a[18] != a[2]
        || a[21] != a[5]
        || a[22] != a[6]
        || a[23] != system()
        || a.iter()
            .enumerate()
            .any(|(i, key)| i != 10 && *key == fee_destination)
    {
        return Err(Reject::Accounts);
    }
    // Actual V4 sell CPI is the official17-account sell_v2 layout. Its input
    // is the unchanged declared Token input. Never subtract an output fee from it.
    let mut compact = a[12..21].to_vec();
    compact.extend_from_slice(&[a[21], a[22], a[23], a[24], a[25], a[26], a[27], a[28]]);
    let mut sell = SELL_V2.to_vec();
    sell.extend(read(d, 8)?.to_le_bytes());
    // Evidenced CPI minimum is0. Keep a conservative positive-quote floor in
    // this projection; zero output cannot authorize material admission. This
    // does not model the independent outer minimum or whole-route success.
    sell.extend(1_u64.to_le_bytes());
    let TargetIntent::Routed(mut intent) = direct(&compact, &sell)? else {
        return Err(Reject::Instruction);
    };
    intent.2 = Some(RouterProfile::JupiterPumpFeeSell);
    Ok(TargetIntent::Routed(intent))
}

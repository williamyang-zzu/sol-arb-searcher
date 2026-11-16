//! Evidenced Axiom buy with extended SOL-distribution accounts; no generic flag support.
use super::{address, fee_program, pump_projection, read, system, wsol, Reject, AXIOM};
use crate::{
    large_trade::{RouterProfile, TargetIntent},
    pump, token,
};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

pub(super) fn is_branch(d: &[u8]) -> bool {
    d.len() == 23 && d[0] == 0 && d[17..] == [0, 2, 53, 0, 50, 60]
}

pub(super) fn decode(
    a: &[Address],
    d: &[u8],
    setup: &[Address],
    s: &[u8],
) -> Result<TargetIntent, Reject> {
    if !is_branch(d) || read(d, 1)? == 0 || read(d, 9)? == 0 {
        return Err(Reject::Instruction);
    }
    if a.len() != 32 || setup.len() != 5 || s.len() != 10 {
        return Err(Reject::Accounts);
    }
    if s[0] != 1
        || s[9] != 255
        || s[1..9] != d[1..9]
        || setup != [a[0], a[1], wsol(), token::legacy_program_id(), system()]
    {
        return Err(Reject::Envelope);
    }
    if [a[4], a[23], a[26], a[31]] != [address(AXIOM); 4]
        || [a[5], a[22]] != [pump::program_id(); 2]
        || [a[3], a[17]] != [system(); 2]
        || [a[16], a[24]] != [token::legacy_program_id(); 2]
        || a[15] != token::token_2022_program_id()
        || a[0] == a[1] || [a[12], a[25]] != [a[0]; 2] || a[7] != a[1]
        || a[10] != wsol() || a[9] == wsol()
        || a[21].to_bytes() != Pubkey::find_program_address(&[b"__event_authority"], &Pubkey::new_from_array(pump::program_id().to_bytes())).0.to_bytes()
        || a[18].to_bytes() != Pubkey::find_program_address(&[b"user_volume_accumulator", &a[1].to_bytes()], &Pubkey::new_from_array(pump::program_id().to_bytes())).0.to_bytes()
        // Fixed SOL distribution roles are evidenced separately. Unknown
        // destinations/flags need another comparison, not an account scan.
        || a[2] != address("846ah7iBSu9ApuCyEhA5xpnjHHX7d4QJKetWLbwzmJZ8")
        || a[27] != address("3PvqoztjnRxaAiFmLuEfqZkU4GSbjUareks8S2xCZaTa")
        || a[28] != address("JBRzn5wp3dc5VgmXAwGHocX7Bk3FREsnWb8H47TgYYdY")
        || a[29] != address("2m2VmBUJ6obTNF1tmwY4XNc3H3q8wN92PHvqRScXmw3a")
        || a[30] != address("Ea4yBsE2WMb5FrADUvBQm8WBLGsmkbCvhLAxQA3Vor5b")
    {
        return Err(Reject::Accounts);
    }
    let mut projection = vec![Address::default(); 23];
    // Exact compact Pump CPI roles, including actual wallet signer a[7].
    projection[..9].copy_from_slice(&a[6..15]);
    projection[11] = a[15];
    projection[12] = a[16];
    projection[21] = a[19];
    projection[22] = fee_program();
    let intent = pump_projection(
        projection,
        read(d, 1)?,
        1,
        true,
        RouterProfile::AxiomPumpExtendedBuy,
    )?;
    let deps = intent.prediction_dependencies();
    if a.iter()
        .enumerate()
        .any(|(i, key)| ![6, 8, 9, 13, 14, 19].contains(&i) && deps.contains(key))
    {
        return Err(Reject::Accounts);
    }
    Ok(intent)
}

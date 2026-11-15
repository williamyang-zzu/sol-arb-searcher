//! Narrow parallel Pump-leg attribution and non-pricing WSOL preparation.
//! Not a cross-pool quote or generic split/CPI interpreter.
use super::{
    address, fee_program, is_wrapper, pump_projection, read, supported_token, system, wsol,
    Attributed, Instruction, Reject, STBOT,
};
use crate::{
    impact::{SwapIntent, PUMP_SELL},
    large_trade::{RoutedIntent, RouterProfile, TargetIntent},
    pump, token,
};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

/// Exact evidenced route shape; input/weight are parameters, not scanned bytes.
#[must_use]
pub fn is_supported_split_plan(d: &[u8]) -> bool {
    d.len() == 49
        && d[..8] == super::super::ROUTE_V2
        && read(d, 8).is_ok_and(|n| n > 0)
        && u16::from_le_bytes([d[24], d[25]]) <= 10_000
        && d[26..36] == [10, 0, 0, 0, 2, 0, 0, 0, 193, 1]
        && d[38..45] == [0, 2, 75, 0, 0, 0, 0]
        && d[47..49] == [0, 2]
        && {
            let first = u16::from_le_bytes([d[36], d[37]]);
            let second = u16::from_le_bytes([d[45], d[46]]);
            first > 0 && second > 0 && u32::from(first) + u32::from(second) == 10_000
        }
}

pub(super) fn jupiter_pump_leg(a: &[Address], d: &[u8]) -> Result<TargetIntent, Reject> {
    if !is_supported_split_plan(d) {
        return Err(Reject::Instruction);
    }
    let jup = super::super::program_id();
    let dlmm = crate::meteora::program_id();
    if a.len() != 53
        || a[3] != wsol()
        || a[4] == wsol()
        || a[5] != token::legacy_program_id()
        || !supported_token(a[6])
        // This exact canonical legacy-WSOL ATA proves the evidenced input-fee
        // denomination without an event-time account read. Other fee accounts
        // (including output-token fees) require independent evidence/support.
        || a[10] != address("EUvpCGh4qiMtq9wKgp28f9Bjv5Xz2WJqrM83XmYAqkEq")
        || a[8] != address("D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf")
        || [a[7], a[9], a[30], a[51]] != [jup; 4]
        || ![
            address("jitodontfront11111111111JustUseJupiterU1tra"),
            address("jitodontfront1111111111111111JustUseJupiter"),
        ].contains(&a[52])
        || [a[11], a[28]] != [pump::program_id(); 2]
        || [a[13], a[29], a[42]] != [a[0]; 3]
        || [a[15], a[38]] != [a[4]; 2]
        || [a[16], a[39]] != [a[3]; 2]
        || [a[17], a[37]] != [a[2]; 2]
        || [a[18], a[36]] != [a[1]; 2]
        || [a[21], a[43]] != [a[6]; 2]
        || [a[22], a[44]] != [a[5]; 2]
        || a[23] != system()
        || [
            jup,
            system(),
            pump::program_id(),
            dlmm,
            a[3],
            a[4],
            a[5],
            a[6],
            a[0],
        ]
        .contains(&a[10])
        || [a[31], a[33], a[41], a[47]] != [dlmm; 4]
        || a[45] != address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr")
        || a[46]
            != Address::new(
                Pubkey::find_program_address(
                    &[b"__event_authority"],
                    &Pubkey::new_from_array(dlmm.to_bytes()),
                )
                .0
                .to_bytes(),
            )
        || [a[10], a[24], a[25], a[26]].contains(&a[1])
        || [a[10], a[24], a[25], a[26]].contains(&a[2])
    {
        return Err(Reject::Accounts);
    }
    let gross = read(d, 8)?;
    // Fixed input-side platform fee, then the first parallel leg's floor share.
    // Never assign gross input or infer the sibling's output from this amount.
    let platform = u64::try_from(u128::from(gross) * 10 / 10_000).map_err(|_| Reject::Fee)?;
    let net = gross.checked_sub(platform).ok_or(Reject::Fee)?;
    let amount =
        u64::try_from(u128::from(net) * u128::from(u16::from_le_bytes([d[36], d[37]])) / 10_000)
            .map_err(|_| Reject::Fee)?;
    if amount == 0 || amount >= net {
        return Err(Reject::Instruction);
    }
    let mut projection = vec![Address::default(); 23];
    projection[..9].copy_from_slice(&a[12..21]);
    projection[11] = a[21];
    projection[12] = a[22];
    // Exact V4 prefix supplies the canonical fee config at this position.
    // pump_projection verifies the PDA; its complete immutable bytes are required.
    projection[21] = a[25];
    projection[22] = fee_program();
    // Jupiter checks the combined minimum, not a per-leg minimum. The old
    // estimator's positive-output check is retained; whole-plan success is Unknown.
    let intent = pump_projection(
        projection,
        amount,
        1,
        true,
        RouterProfile::JupiterPumpSplitBuy,
    )?;
    let deps = intent.prediction_dependencies();
    if [10, 24, 26, 27, 29, 30, 51, 52]
        .iter()
        .any(|i| deps.contains(&a[*i]))
    {
        return Err(Reject::Accounts);
    }
    for (i, key) in a.iter().enumerate() {
        // Sibling protocol cannot modify the selected pricing cohort. Its shared
        // mint is read-only in the known interface; no second prediction is emitted.
        if (31..=50).contains(&i) && i != 38 && deps.contains(key) {
            return Err(Reject::Accounts);
        }
    }
    Ok(intent)
}

pub(super) fn stbot(instructions: &[Instruction<'_>]) -> Result<Attributed, Reject> {
    let calls: Vec<_> = instructions
        .iter()
        .enumerate()
        .filter(|(_, ix)| {
            ix.program == address(STBOT)
                || ix.program == pump::program_id()
                || ix.program == super::super::program_id()
                || ix.program == crate::meteora::program_id()
                || is_wrapper(ix.program)
        })
        .collect();
    let [(setup_index, setup), (index, main)] = calls.as_slice() else {
        return Err(Reject::Envelope);
    };
    if setup.program != address(STBOT)
        || main.program != pump::program_id()
        || *setup_index + 1 != *index
        || setup.accounts.len() != 5
        || setup.data != [8, 2, 0, 0, 0, b'u', b'K']
        || main.data.len() != 24
        || main.data[..8] != PUMP_SELL
        || main.accounts.len() != 24
    {
        return Err(Reject::Instruction);
    }
    let a = &main.accounts;
    let temp = Pubkey::create_with_seed(
        &Pubkey::new_from_array(a[1].to_bytes()),
        "uK",
        &Pubkey::new_from_array(token::legacy_program_id().to_bytes()),
    )
    .map_err(|_| Reject::Accounts)?;
    if setup.accounts != [a[6], a[1], wsol(), token::legacy_program_id(), system()]
        || a[6].to_bytes() != temp.to_bytes()
        || a[4] != wsol()
        || a[12] != token::legacy_program_id()
    {
        return Err(Reject::Accounts);
    }
    let close = instructions.get(*index + 1).ok_or(Reject::Envelope)?;
    if close.program != token::legacy_program_id()
        || close.data != [9]
        || close.accounts != [a[6], a[1], a[1]]
    {
        return Err(Reject::Envelope);
    }
    let impact = SwapIntent::decode(pump::program_id(), a.clone(), main.data)
        .map_err(|_| Reject::Instruction)?;
    let descriptor = impact.pool_intent().map_err(|_| Reject::Accounts)?;
    let intent = TargetIntent::Routed(Box::new(RoutedIntent(
        descriptor,
        Some(impact),
        Some(RouterProfile::StbotPumpSell),
    )));
    if setup
        .accounts
        .iter()
        .any(|key| intent.prediction_dependencies().contains(key))
    {
        return Err(Reject::Accounts);
    }
    Ok(Attributed {
        instruction_index: *index,
        consumed: vec![*setup_index, *index],
        intent,
    })
}

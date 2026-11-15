//! Current-IDL `DFlow` envelope recognition with an explicit fail-closed amount gate.
//! No predecessor quote, whole-route success inference or execution metadata input.
use super::{address, fee_program, read, system, wsol, Attributed, Instruction, Reject};
use crate::{meteora, pump, token};
use solana_pubkey::Pubkey;
pub const PROGRAM: &str = "DF1ow4tspfHX9JwWJsAb9epbkA8hmpSEAtxXy1V27QBH";
const SWAP: [u8; 8] = [248, 198, 158, 145, 225, 117, 135, 200];
const USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
const BISON: &str = "BiSoNHVpsVZW2F7rx2eQ59yQwKxzU5NvBcmKshCSUypi";
const ORCA: &str = "whirLbMiicVdio4qvUfM5KAg6Ct8VwpYzGff3uctyCc";

fn budget(d: &[u8]) -> Result<u64, Reject> {
    if d.len() != 182 || d[..8] != SWAP || d[8..12] != 8_u32.to_le_bytes()
        || d[12] != 37 // RecordId:76 opaque bytes, not amount or authorization.
        || d[89..91] != [50, 63] // SetSponsor, TransferFeeV2.
        || read(d, 91)? == 0
        || d[99..104] != [49, 2, 0, 0, 0] // Two minimum leg prices.
        || read(d, 104)? == 0 || d[112] != 6 || read(d, 113)? == 0 || d[121] != 6
        || d[122..129] != [31, 2, 0, 0, 0, 8, 16] // Bison/Pump sell candidate set.
        || read(d, 129)? == 0 || d[137..139] != [1, 0]
        || read(d, 139)? == 0 || d[147..150] != [0, 0, 82]
        || read(d, 150)? == 0 || d[158..160] != [1, 25]
        || read(d, 160)? == 0 || d[168..170] != [3, 0]
        || read(d, 170)? == 0
        || u16::from_le_bytes([d[178], d[179]]) > 10_000
    {
        return Err(Reject::Instruction);
    }
    if d[180..] != [0, 0] {
        return Err(Reject::Fee);
    }
    // Only the explicit Pump action budget. Outer quoted output, upstream
    // dynamic outputs and the downstream drain amount cannot replace it.
    read(d, 150)
}

pub(super) fn decode(instructions: &[Instruction<'_>]) -> Result<Attributed, Reject> {
    let calls: Vec<_> = instructions
        .iter()
        .enumerate()
        .filter(|(_, i)| i.program == address(PROGRAM))
        .collect();
    let [(_index, ix)] = calls.as_slice() else {
        return Err(Reject::Envelope);
    };
    let _declared_budget = budget(ix.data)?;
    let a = &ix.accounts;
    if a.len() != 82 {
        return Err(Reject::Accounts);
    }
    let event = Pubkey::find_program_address(
        &[b"__event_authority"],
        &PROGRAM.parse().map_err(|_| Reject::Accounts)?,
    )
    .0;
    if a[0] != token::legacy_program_id()
        || a[1] != address("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
        || a[2] != system()
        || a[4].to_bytes() != event.to_bytes()
        || [a[5], a[9]] != [address(PROGRAM); 2]
        || a[7] != address("Sysvar1nstructions1111111111111111111111111")
        || !super::supported_token(a[8])
        || a[10] == wsol()
        || a[10] == address(USDC)
        || [a[14], a[16], a[39], a[52], a[75]] != [a[3]; 5]
        || [a[12], a[17], a[43]] != [a[12]; 3]
        || [a[18], a[41], a[57], a[69]] != [a[18]; 4]
        || a[19] != address(USDC)
        || [a[20], a[55], a[72]] != [wsol(); 3]
        || a[21] != a[7]
        || a[22] != address(BISON)
        || [a[27], a[50]] != [pump::program_id(); 2]
        || a[28] == a[51]
        || a[29] != a[53]
        || a[33] != a[61]
        || a[32] != a[60]
        || a[36] != a[64]
        || a[37] != address(ORCA)
        || a[38] != a[0]
        || a[54] != a[10]
        || a[71] != a[10]
        || a[56] != a[70]
        || [a[66], a[74], a[78]] != [meteora::program_id(); 3]
        || a[76] != address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr")
        || a[77] != address("D1ZN9Wj1fRSUQfCjhvnu1hqDMT7hzjzBBpi12nVniYD6")
        || a[51] == a[65]
        || a[58] == a[59]
        || a[67] == a[68]
    {
        return Err(Reject::Accounts);
    }
    let program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let user = Pubkey::new_from_array(a[3].to_bytes());
    if a[60].to_bytes()
        != Pubkey::find_program_address(&[b"user_volume_accumulator", user.as_ref()], &program)
            .0
            .to_bytes()
        || a[64].to_bytes()
            != Pubkey::find_program_address(&[b"__event_authority"], &program)
                .0
                .to_bytes()
    {
        return Err(Reject::Accounts);
    }
    let pump_program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let fee = Pubkey::find_program_address(
        &[b"fee_config", pump_program.as_ref()],
        &Pubkey::new_from_array(fee_program().to_bytes()),
    )
    .0;
    let global = Pubkey::find_program_address(&[b"global_config"], &pump_program).0;
    if a[53].to_bytes() != global.to_bytes() || a[61].to_bytes() != fee.to_bytes() {
        return Err(Reject::Accounts);
    }
    let deps = [a[51], a[54], a[58], a[59], a[53], a[61]];
    for (i, k) in a.iter().enumerate() {
        if (51..60).contains(&i) || i == 61 {
            continue;
        }
        // Exact sibling readonly schema roles only; whole-message writability
        // is separately enforced by Searcher, including shared global/fee state.
        if deps.contains(k)
            && !([10, 20, 29, 33, 71, 72].contains(&i) && [a[54], a[55], a[53], a[61]].contains(k))
        {
            return Err(Reject::Accounts);
        }
    }
    // Controlled fixed-SBF execution proves that this action clamps its stated
    // budget to available WSOL. The original WSOL balance is produced by an
    // upstream dynamic route and is outside our complete pricing cohort.
    // A declared cap, successful historical CPI or pool price is NOT proof of
    // the future consumed amount. Never manufacture an exact-in intent here.
    Err(Reject::BalanceDependentInput)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arb_contracts::Address;
    use serde_json::Value;
    fn original() -> (Vec<Address>, Vec<u8>) {
        let f: Value =
            serde_json::from_str(include_str!("../../../fixtures/dflow-original.json")).unwrap();
        let ix = &f["rows"][0]["instructions"][0];
        (
            ix["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().parse().unwrap())
                .collect(),
            ix["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| u8::try_from(x.as_u64().unwrap()).unwrap())
                .collect(),
        )
    }
    fn extract(a: Vec<Address>, d: &[u8]) -> Result<Attributed, Reject> {
        decode(&[Instruction {
            program: address(PROGRAM),
            accounts: a,
            data: d,
        }])
    }
    #[test]
    fn original_budget_is_recognized_but_cannot_authorize_prediction() {
        let (a, d) = original();
        assert_eq!(budget(&d).unwrap(), 83_879_562_211);
        assert!(matches!(
            extract(a.clone(), &d),
            Err(Reject::BalanceDependentInput)
        ));
        for at in [91, 104, 113, 129, 139, 160, 170] {
            let mut changed = d.clone();
            changed[at..at + 8].copy_from_slice(&1_u64.to_le_bytes());
            assert!(matches!(
                extract(a.clone(), &changed),
                Err(Reject::BalanceDependentInput)
            ));
        }
    }
    #[test]
    fn all_prefixes_unknown_actions_flags_fees_and_overlong_data_fail_closed() {
        let (a, d) = original();
        for end in 0..d.len() {
            assert!(extract(a.clone(), &d[..end]).is_err(), "prefix {end}");
        }
        let mut long = d.clone();
        long.push(0);
        assert!(extract(a.clone(), &long).is_err());
        for i in [
            0, 8, 12, 89, 90, 99, 100, 112, 121, 122, 123, 127, 128, 137, 138, 147, 148, 149, 158,
            159, 168, 169, 180, 181,
        ] {
            let mut changed = d.clone();
            changed[i] ^= 128;
            assert!(extract(a.clone(), &changed).is_err(), "offset {i}");
        }
        for at in [91, 104, 113, 129, 139, 150, 160, 170] {
            let mut changed = d.clone();
            changed[at..at + 8].fill(0);
            assert!(extract(a.clone(), &changed).is_err(), "zero {at}");
        }
        let mut bad = d;
        bad[178..180].copy_from_slice(&10_001_u16.to_le_bytes());
        assert!(extract(a, &bad).is_err());
    }
    #[test]
    fn sibling_dependency_aliases_pdas_and_duplicate_wrappers_are_rejected() {
        let (a, d) = original();
        let deps = [a[51], a[54], a[58], a[59], a[53], a[61]];
        for role in [
            6, 11, 12, 13, 15, 23, 24, 25, 26, 28, 30, 31, 34, 35, 40, 42, 44, 45, 46, 47, 48, 49,
            60, 62, 63, 64, 65, 67, 68, 73, 79, 80, 81,
        ] {
            for dep in &deps {
                let mut b = a.clone();
                b[role] = *dep;
                assert!(extract(b, &d).is_err(), "role {role} dep {dep}");
            }
        }
        let mut b = a.clone();
        b[4] = Address::default();
        assert!(extract(b, &d).is_err());
        assert!(decode(&[
            Instruction {
                program: address(PROGRAM),
                accounts: a.clone(),
                data: &d
            },
            Instruction {
                program: address(PROGRAM),
                accounts: a,
                data: &d
            }
        ])
        .is_err());
    }
}

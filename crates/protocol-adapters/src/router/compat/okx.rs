//! One fixed-deployment OKX split-sell envelope, not a generic CPI interpreter.
//! Only its first-stage Pump input is attributed. No downstream JIT quote.
use super::{address, read, sell_v2, system, wsol, Attributed, Instruction, Reject};
use crate::{
    large_trade::{RouterProfile, TargetIntent},
    meteora, pump, token,
};
use arb_contracts::Address;
use solana_pubkey::Pubkey;

pub const PROGRAM: &str = "proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u";
const SWAP_TOB: [u8; 8] = [170, 41, 85, 177, 132, 80, 31, 53];
const USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
const KIPSELI: &str = "3TK9D8aoBFYjYZtKCjciPrVrRStsnvo7KmpcJqDavpaU";
const BISON: &str = "BiSoNHVpsVZW2F7rx2eQ59yQwKxzU5NvBcmKshCSUypi";

fn word(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

/// Complete pinned Borsh envelope, including bounded downstream candidate data.
/// The latter cannot supply a predecessor amount or select the Pump pool.
pub(super) fn split_amount(d: &[u8]) -> Result<u64, Reject> {
    if d.len() != 171
        || d[..8] != SWAP_TOB
        || read(d, 16)? == 0
        || read(d, 24)? == 0
        || word(d, 32) > 10_000
        || d[34..38] != [5, 0, 0, 0]
        || [d[38], d[42], d[46], d[50], d[54]] != [46, 146, 46, 46, 126]
        || [d[41], d[45], d[49], d[53], d[163]] != [1, 1, 1, 2, 0x12]
        || d[55..61] != [2, 0, 0, 0, 19, 10]
        || read(d, 61)? == 0
        || read(d, 69)? == 0
        || read(d, 77)? == 0
        || word(d, 85) > 10_000
        || read(d, 87)? == 0
        || d[95..159].iter().all(|b| *b == 0)
        || d[159] > 1
        || d[160] != 0
        || word(d, 161) != 10_000
    {
        return Err(Reject::Instruction);
    }
    // No commission, platform fee, trim or account closing flags in this profile.
    if d[164..] != [0; 7] {
        return Err(Reject::Fee);
    }
    let weights = [word(d, 39), word(d, 43), word(d, 47), word(d, 51)];
    if weights.contains(&0) || weights.iter().map(|w| u32::from(*w)).sum::<u32>() != 10_000 {
        return Err(Reject::Envelope);
    }
    let amount = u64::try_from(u128::from(read(d, 16)?) * u128::from(weights[1]) / 10_000)
        .map_err(|_| Reject::Instruction)?;
    if amount == 0 {
        return Err(Reject::Instruction);
    }
    Ok(amount)
}

pub(super) fn decode(instructions: &[Instruction<'_>]) -> Result<Attributed, Reject> {
    let calls: Vec<_> = instructions
        .iter()
        .enumerate()
        .filter(|(_, ix)| ix.program == address(PROGRAM))
        .collect();
    let [(index, ix)] = calls.as_slice() else {
        return Err(Reject::Envelope);
    };
    // Preserve the old exact-input profile first. A parsed predecessor plan
    // cannot emit an intent while its upstream quote remains unavailable.
    if ix.data.len() != 171 {
        let plan = crate::router::okx_plan::Plan::decode(ix.data).map_err(Reject::OkxPlan)?;
        crate::router::okx_plan::binding::predecessor(&plan, &ix.accounts)
            .map_err(Reject::OkxPlan)?;
        return Err(Reject::OkxPlan(
            crate::router::okx_plan::Error::MissingOutput,
        ));
    }
    let amount = split_amount(ix.data)?;
    let a = &ix.accounts;
    if a.len() != 116 {
        return Err(Reject::Accounts);
    }
    let program: Pubkey = PROGRAM.parse().map_err(|_| Reject::Accounts)?;
    let sa = Pubkey::find_program_address(&[b"okx_sa"], &program).0;
    let event = Pubkey::find_program_address(&[b"__event_authority"], &program).0;
    if a[3] == wsol()
        || a[3] == address(USDC)
        || a[4] != address(USDC)
        || [a[5], a[6], a[15]] != [address(PROGRAM); 3]
        || a[7].to_bytes() != sa.to_bytes()
        || a[14].to_bytes() != event.to_bytes()
        || !super::supported_token(a[10])
        || a[11] != token::legacy_program_id()
        || a[12] != address("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
        || a[13] != system()
        || a[35] != pump::program_id()
        || [a[36], a[37], a[38], a[41], a[42], a[45], a[46], a[47]]
            != [a[7], a[8], a[19], a[3], wsol(), a[10], a[11], system()]
    {
        return Err(Reject::Accounts);
    }
    validate_dlmm(a, 16, 19, wsol())?;
    validate_dlmm(a, 52, 19, wsol())?;
    validate_dlmm(a, 71, 9, a[4])?;
    if a[20] == a[56]
        || a[20] == a[75]
        || a[56] == a[75]
        || a[90] != address(KIPSELI)
        || a[106] != address(BISON)
        || [
            a[91], a[92], a[93], a[97], a[98], a[99], a[100], a[101], a[105],
        ] != [
            a[7],
            a[19],
            a[9],
            wsol(),
            a[4],
            a[11],
            system(),
            a[0],
            address("Sysvar1nstructions1111111111111111111111111"),
        ]
        || [a[107], a[108], a[109], a[113], a[114], a[115]]
            != [a[7], a[19], a[9], a[11], a[11], a[105]]
    {
        return Err(Reject::Accounts);
    }
    let compact: Vec<_> = [
        39, 36, 40, 41, 42, 37, 38, 43, 44, 45, 46, 47, 48, 49, 50, 51, 35,
    ]
    .map(|i| a[i])
    .to_vec();
    let mut sell = sell_v2::SELL_V2.to_vec();
    sell.extend(amount.to_le_bytes());
    sell.extend(1_u64.to_le_bytes());
    let TargetIntent::Routed(mut intent) = sell_v2::direct(&compact, &sell)? else {
        return Err(Reject::Instruction);
    };
    intent.2 = Some(RouterProfile::OkxPumpSplitSell);
    let intent = TargetIntent::Routed(intent);
    let deps = intent.prediction_dependencies();
    // Sibling pools, bins, dynamic candidate accounts and destination fees must
    // never alias ANY complete selected pricing dependency. Shared base mint is
    // allowed only at these verified roles and must be read-only at message level.
    for (i, key) in a.iter().enumerate() {
        if (35..52).contains(&i) {
            continue;
        }
        if deps.contains(key) && !([3, 24, 60, 79].contains(&i) && *key == a[3]) {
            return Err(Reject::Accounts);
        }
    }
    Ok(Attributed {
        instruction_index: *index,
        consumed: vec![*index],
        intent,
    })
}

fn validate_dlmm(a: &[Address], start: usize, output: usize, quote: Address) -> Result<(), Reject> {
    let s = &a[start..];
    if s[0] != meteora::program_id()
        || s[1] != a[7]
        || s[2] != a[8]
        || s[3] != a[output]
        || [s[5], s[11]] != [meteora::program_id(); 2]
        || s[8] != a[3]
        || s[9] != quote
        || s[12] != a[10]
        || s[13] != a[11]
        || s[14] != address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr")
        || s[15] != address("D1ZN9Wj1fRSUQfCjhvnu1hqDMT7hzjzBBpi12nVniYD6")
    {
        return Err(Reject::Accounts);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    fn original() -> (Vec<Address>, Vec<u8>) {
        let f: Value =
            serde_json::from_str(include_str!("../../../fixtures/okx-split-original.json"))
                .unwrap();
        let i = &f["rows"][0]["instructions"][1];
        (
            i["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k.as_str().unwrap().parse().unwrap())
                .collect(),
            i["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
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
    fn original_outer_data_alone_attributes_exact_pump_share() {
        let (a, d) = original();
        let out = extract(a.clone(), &d).unwrap();
        assert_eq!(split_amount(&d).unwrap(), 4_465_032_306_048);
        assert_eq!(out.intent.pool(), a[39]);
        assert_eq!(
            out.intent.router_profile(),
            Some(RouterProfile::OkxPumpSplitSell)
        );
        assert_eq!(out.consumed, vec![0]);
    }
    #[test]
    fn malformed_fees_dynamic_and_route_shapes_fail_closed() {
        let (a, d) = original();
        for len in 0..d.len() {
            assert!(extract(a.clone(), &d[..len]).is_err(), "prefix {len}");
        }
        let mut longer = d.clone();
        longer.push(0);
        assert!(extract(a.clone(), &longer).is_err());
        for offset in [
            0, 34, 38, 41, 42, 45, 46, 49, 50, 53, 54, 55, 59, 60, 159, 160, 163, 164, 168, 170,
        ] {
            let mut changed = d.clone();
            changed[offset] = 255;
            assert!(extract(a.clone(), &changed).is_err(), "field {offset}");
        }
        let mut changed = d.clone();
        changed[39..41].copy_from_slice(&0_u16.to_le_bytes());
        assert!(extract(a.clone(), &changed).is_err());
        let mut changed = d.clone();
        changed[43..45].copy_from_slice(&3334_u16.to_le_bytes());
        assert!(extract(a.clone(), &changed).is_err());
        let mut changed = d.clone();
        changed[16..24].fill(0);
        assert!(extract(a, &changed).is_err());
    }
    #[test]
    fn checked_floor_share_does_not_use_gross_or_downstream_quote() {
        let (_, mut d) = original();
        for total in [1_000_000_001, u64::MAX] {
            d[16..24].copy_from_slice(&total.to_le_bytes());
            assert_eq!(
                split_amount(&d).unwrap(),
                u64::try_from(u128::from(total) * 3333 / 10000).unwrap()
            );
        }
        d[16..24].copy_from_slice(&1_u64.to_le_bytes());
        assert!(split_amount(&d).is_err());
    }
    #[test]
    fn account_roles_and_all_sibling_dependency_aliases_are_rejected() {
        let (a, d) = original();
        for i in [
            0, 3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 24, 25, 27, 28, 29, 30,
            31, 35, 36, 37, 38, 40, 41, 42, 45, 46, 47, 48, 49, 51, 52, 53, 54, 55, 57, 60, 61, 63,
            64, 65, 66, 67, 71, 72, 73, 74, 76, 79, 80, 82, 83, 84, 85, 86, 90, 91, 92, 93, 97, 98,
            99, 100, 101, 105, 106, 107, 108, 109, 113, 114, 115,
        ] {
            let mut changed = a.clone();
            changed[i] = Address::new([211; 32]);
            assert!(extract(changed, &d).is_err(), "account {i}");
        }
        let out = extract(a.clone(), &d).unwrap();
        for dep in out.intent.prediction_dependencies() {
            for i in (0..35).chain(52..116) {
                if [3, 24, 60, 79].contains(&i) && dep == a[3] {
                    continue;
                }
                let mut changed = a.clone();
                changed[i] = dep;
                assert!(extract(changed, &d).is_err(), "dependency alias at {i}");
            }
        }
        let mut longer = a.clone();
        longer.push(system());
        assert!(extract(longer, &d).is_err());
        let ix = || Instruction {
            program: address(PROGRAM),
            accounts: a.clone(),
            data: &d,
        };
        assert!(decode(&[ix(), ix()]).is_err());
    }
}

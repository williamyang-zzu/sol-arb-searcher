//! Bounded Jupiter one-hop exact-input attribution. No arbitrary CPI emulation.
//! Schemas: protocol-versions.lock. Pump V4 forwarding: captured original targets 1/3/4.
use crate::{
    impact::{
        ImpactError, SwapIntent, METEORA_SWAP, METEORA_SWAP2, PUMP_BUY_EXACT_QUOTE, PUMP_SELL,
    },
    large_trade::{wsol, PoolIntent, RoutedIntent},
    meteora, pump, token,
};
pub mod compat;
pub mod okx_plan;
pub mod route_v2;
use arb_contracts::{Address, TriggerVenue};

pub const ROUTE_V2: [u8; 8] = [187, 100, 250, 204, 49, 196, 175, 20];
/// # Panics
/// Only an invalid compile-time Program address can panic.
#[must_use]
pub fn program_id() -> Address {
    "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4"
        .parse()
        .expect("pinned Jupiter")
}

/// # Errors
/// Only a complete, fee-free, unsplit, single-hop exact-input plan is accepted.
/// Ledger/exact-out, attestation, unknown enums and custom programs remain unsupported.
/// # Panics
/// Only an invalid compile-time event-authority address can panic.
#[allow(clippy::too_many_lines)] // Keep plan checks and fixed account attribution together.
pub fn decode(
    program: Address,
    accounts: &[Address],
    data: &[u8],
) -> Result<RoutedIntent, ImpactError> {
    if program != program_id()
        || data.get(..8) != Some(&ROUTE_V2)
        || accounts.len() > 64
        || accounts.len() < 10
    {
        return Err(ImpactError::Unsupported);
    }
    let (amount, swap, kind) = plan(data)?;
    let source = accounts[3];
    let destination = accounts[4];
    if source == destination || (source != wsol() && destination != wsol()) {
        return Err(ImpactError::Unsupported);
    }
    for program in [accounts[5], accounts[6]] {
        if program != token::legacy_program_id() && program != token::token_2022_program_id() {
            return Err(ImpactError::Unsupported);
        }
    }
    let event_authority: Address = "D8cy77BBepLMngZx6ZukaTff5hCt1HrWyKk3Hnd9oitf"
        .parse()
        .expect("pinned Jupiter authority");
    if accounts[8] != event_authority || accounts[9] != program_id() {
        return Err(ImpactError::Unsupported);
    }
    let descriptor = if kind == 2 {
        // V4 remaining-account forwarding is NOT the old direct Pump instruction ABI.
        // Proven core positions are independently checked against immutable pool/mint/vault state.
        if !(31..=34).contains(&accounts.len())
            || accounts[11] != pump::program_id()
            || accounts[28] != pump::program_id()
            || accounts[13] != accounts[0]
            || accounts[16] != wsol()
        {
            return Err(ImpactError::Unsupported);
        }
        let is_buy = swap == 193;
        let input = usize::from(is_buy);
        let mints = [accounts[15], accounts[16]];
        let programs = [accounts[21], accounts[22]];
        if mints[input] != source
            || mints[1 - input] != destination
            || programs[input] != accounts[5]
            || programs[1 - input] != accounts[6]
            || accounts[17 + input] != accounts[1]
            || accounts[17 + 1 - input] != accounts[2]
        {
            return Err(ImpactError::Unsupported);
        }
        PoolIntent {
            pool: accounts[12],
            venue: TriggerVenue::Pump,
            mints,
            vaults: [accounts[19], accounts[20]],
            programs,
            input_index: input,
            amount,
            amount_is_output: false,
        }
    } else {
        // Official dex-interface fixed prefix; no scanning for a pool/program in arbitrary bytes.
        let prefix = 11;
        let minimum = prefix + if kind == 0 { 15 } else { 16 };
        if accounts.len() < minimum || accounts[10] != meteora::program_id() {
            return Err(ImpactError::Unsupported);
        }
        let a = &accounts[prefix..];
        let mints = [a[6], a[7]];
        let programs = [a[11], a[12]];
        let input = mints
            .iter()
            .position(|m| *m == source)
            .ok_or(ImpactError::Unsupported)?;
        if mints[1 - input] != destination
            || programs[input] != accounts[5]
            || programs[1 - input] != accounts[6]
            || a[4] != accounts[1]
            || a[5] != accounts[2]
            || a[10] != accounts[0]
            || a[if kind == 0 { 14 } else { 15 }] != meteora::program_id()
        {
            return Err(ImpactError::Unsupported);
        }
        PoolIntent {
            pool: a[0],
            venue: TriggerVenue::Meteora,
            mints,
            vaults: [a[2], a[3]],
            programs,
            input_index: input,
            amount,
            amount_is_output: false,
        }
    };
    // Only fee-free output attribution is promoted to an impact estimate.
    // Nonzero positive-slippage fees retain nominal recognition, but remain Unknown here.
    let impact = if u16::from_le_bytes(read(data, 28)?) == 0 {
        let quoted = u64::from_le_bytes(read(data, 16)?);
        let slippage = u16::from_le_bytes(read(data, 24)?);
        let minimum = u64::try_from(u128::from(quoted) * u128::from(10_000 - slippage) / 10_000)
            .map_err(|_| ImpactError::Arithmetic)?;
        if kind == 2 {
            // V4 forwarding omits the old direct fee-recipient positions.
            // Build only a typed estimator projection from the checked identities;
            // never interpret the V4 account slice as the old direct instruction.
            let mut keys = vec![Address::default(); 23];
            for (to, from) in [
                (0, 12),
                (1, 13),
                (2, 14),
                (3, 15),
                (4, 16),
                (5, 17),
                (6, 18),
                (7, 19),
                (8, 20),
                (11, 21),
                (12, 22),
            ] {
                keys[to] = accounts[from];
            }
            let program = solana_pubkey::Pubkey::new_from_array(pump::program_id().to_bytes());
            let fee_program: Address = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ"
                .parse()
                .expect("pinned fee Program");
            let fee_key = solana_pubkey::Pubkey::find_program_address(
                &[b"fee_config", &program.to_bytes()],
                &solana_pubkey::Pubkey::new_from_array(fee_program.to_bytes()),
            )
            .0;
            let global =
                solana_pubkey::Pubkey::find_program_address(&[b"global_config"], &program).0;
            if keys[2].to_bytes() != global.to_bytes() {
                return Err(ImpactError::State);
            }
            let fee_index = if swap == 193 { 21 } else { 19 };
            keys[fee_index] = Address::new(fee_key.to_bytes());
            keys[fee_index + 1] = fee_program;
            Some(SwapIntent::attributed_exact_in(
                pump::program_id(),
                keys,
                if swap == 193 {
                    PUMP_BUY_EXACT_QUOTE
                } else {
                    PUMP_SELL
                },
                amount,
                minimum,
                None,
            ))
        } else {
            Some(SwapIntent::attributed_exact_in(
                meteora::program_id(),
                accounts[11..].to_vec(),
                if kind == 0 {
                    METEORA_SWAP
                } else {
                    METEORA_SWAP2
                },
                amount,
                minimum,
                Some(descriptor.input_index == 0),
            ))
        }
    } else {
        None
    };
    Ok(RoutedIntent(descriptor, impact, None))
}
/// Cheap instruction-only prefilter before admitting any background ALT work.
#[must_use]
pub fn is_supported_plan(data: &[u8]) -> bool {
    plan(data).is_ok() || compat::is_supported_split_plan(data) || compat::is_fee_sell_plan(data)
}
fn plan(data: &[u8]) -> Result<(u64, u8, u8), ImpactError> {
    if data.get(..8) != Some(&ROUTE_V2) {
        return Err(ImpactError::Unsupported);
    }
    let amount = read::<8>(data, 8).map(u64::from_le_bytes)?;
    let slippage = u16::from_le_bytes(read(data, 24)?);
    let platform_fee = u16::from_le_bytes(read(data, 26)?);
    let positive_slippage = u16::from_le_bytes(read(data, 28)?);
    let count = u32::from_le_bytes(read(data, 30)?);
    if amount == 0
        || platform_fee != 0
        || slippage > 10_000
        || positive_slippage > 10_000
        || count != 1
    {
        return Err(ImpactError::Unsupported);
    }
    let swap = *data.get(34).ok_or(ImpactError::Unsupported)?;
    let (tail, kind) = match swap {
        38 => (35, 0),
        75 if data.get(35..39) == Some(&[0, 0, 0, 0]) => (39, 1),
        193 | 194 if data.get(35).is_some_and(|b| *b <= 1) => (36, 2),
        _ => return Err(ImpactError::Unsupported),
    };
    if data.len() != tail + 4
        || u16::from_le_bytes(read(data, tail)?) != 10_000
        || data[tail + 2..] != [0, 1]
    {
        return Err(ImpactError::Unsupported);
    }
    Ok((amount, swap, kind))
}
fn read<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N], ImpactError> {
    data.get(offset..offset + N)
        .and_then(|b| b.try_into().ok())
        .ok_or(ImpactError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vectors() -> serde_json::Value {
        serde_json::from_str(include_str!("../fixtures/jupiter-route-v2.json")).unwrap()
    }
    fn fixture(row: &serde_json::Value) -> (Vec<Address>, Vec<u8>) {
        (
            row["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().parse().unwrap())
                .collect(),
            row["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
                .collect(),
        )
    }
    #[test]
    fn recorded_jupiter_routes_retain_pool_amount_and_reject_unattributed_fees() {
        for row in vectors()["rows"].as_array().unwrap() {
            let (a, d) = fixture(row);
            let r = decode(program_id(), &a, &d);
            assert_eq!(r.is_ok(), row["expected_supported"].as_bool().unwrap());
            if let Ok(v) = r {
                assert_eq!(v.0.pool, a[12]);
                assert_eq!(v.0.mints, [a[3], a[4]]);
                assert_eq!(v.0.amount, u64::from_le_bytes(d[8..16].try_into().unwrap()));
                assert!(!v.0.amount_is_output);
                assert_eq!(v.0.input_index, 0);
            }
        }
    }
    #[test]
    fn route_budget_split_multihop_ledger_unknown_and_malformed_stay_closed() {
        let (a, d) = fixture(&vectors()["rows"][1]);
        assert!(decode(program_id(), &a, &d).is_ok());
        for (offset, value) in [
            (26, 1),
            (30, 2),
            (34, 255),
            (35, 2),
            (36, 99),
            (38, 1),
            (39, 2),
        ] {
            let mut bad = d.clone();
            bad[offset] = value;
            assert!(decode(program_id(), &a, &bad).is_err(), "offset {offset}");
        }
        for length in 0..d.len() {
            assert!(decode(program_id(), &a, &d[..length]).is_err());
        }
        let mut bad = d.clone();
        bad.push(0);
        assert!(decode(program_id(), &a, &bad).is_err());
        for index in [3, 4, 5, 6, 8, 9, 11, 13, 15, 16, 17, 18, 21, 22, 28] {
            let mut bad = a.clone();
            bad[index] = Address::new([255; 32]);
            assert!(decode(program_id(), &bad, &d).is_err(), "account {index}");
        }
        assert!(decode(Address::new([1; 32]), &a, &d).is_err());
    }
    #[test]
    fn pinned_idl_defines_the_supported_plan_and_variant_payload() {
        let idl: serde_json::Value =
            serde_json::from_str(include_str!("../../../idl/jupiter_aggregator.json")).unwrap();
        let route = idl["instructions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "route_v2")
            .unwrap();
        assert_eq!(route["discriminator"], serde_json::json!(ROUTE_V2));
        let swap = idl["types"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "Swap")
            .unwrap();
        for (index, name) in [
            (193, "PumpSwapBuyV4"),
            (194, "PumpSwapSellV4"),
            (38, "MeteoraDlmm"),
            (75, "MeteoraDlmmSwapV2"),
        ] {
            assert_eq!(swap["type"]["variants"][index]["name"], name);
        }
    }
}

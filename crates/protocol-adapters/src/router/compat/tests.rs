use super::*;
use crate::impact::ImpactMovement;
use serde_json::Value;

fn compact_buy_original() -> Value {
    serde_json::from_str::<Value>(include_str!(
        "../../../fixtures/pump-direct-buy-original.json"
    ))
    .unwrap()["original"]
        .clone()
}

#[test]
fn direct_compact_exact_quote_buy_matches_official_schema_and_keeps_exact_input() {
    let row = compact_buy_original();
    let d = data(&row);
    let result = decode(&instructions(&row, &d)).unwrap();
    assert_eq!(result.instruction_index, 6);
    assert_eq!(result.consumed, vec![6]);
    assert_eq!(
        result.intent.router_profile(),
        Some(RouterProfile::PumpBuyExactQuoteV2)
    );
    assert_eq!(result.intent.pool().to_string(), row["expected"]["pool"]);
    let TargetIntent::Routed(intent) = result.intent else {
        panic!("typed projection")
    };
    assert_eq!(intent.0.amount, 19_166_000_000);
    assert!(!intent.0.amount_is_output);
    assert_eq!(intent.0.input_index, 1);
    let idl: Value =
        serde_json::from_str(include_str!("../../../../../idl/pump_amm_entry_v2.json")).unwrap();
    let ix = idl["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "buy_exact_quote_in_v2")
        .unwrap();
    assert_eq!(
        ix["discriminator"],
        serde_json::json!(compact_buy::BUY_EXACT_QUOTE_V2)
    );
    assert_eq!(ix["accounts"].as_array().unwrap().len(), 17);
}

#[test]
fn direct_compact_buy_rejects_truncated_extra_unknown_zero_and_noncanonical_roles() {
    let row = compact_buy_original();
    let d = data(&row);
    for length in 0..24 {
        let mut bad = d.clone();
        bad[6].truncate(length);
        assert!(decode(&instructions(&row, &bad)).is_err());
    }
    let mut bad = d.clone();
    bad[6].push(0);
    assert!(decode(&instructions(&row, &bad)).is_err());
    let mut bad = d.clone();
    bad[6][..8].copy_from_slice(&[184, 23, 238, 97, 103, 197, 211, 61]);
    assert!(
        decode(&instructions(&row, &bad)).is_err(),
        "exact-base buy_v2 is not exact quote input"
    );
    let mut bad = d.clone();
    bad[6][8..16].fill(0);
    assert!(decode(&instructions(&row, &bad)).is_err());
    for pos in [2, 4, 9, 10, 11, 12, 13, 15, 16] {
        let mut calls = instructions(&row, &d);
        calls[6].accounts[pos] = Address::new([199; 32]);
        assert!(decode(&calls).is_err(), "role {pos}");
    }
    for count in [16, 18] {
        let mut calls = instructions(&row, &d);
        calls[6].accounts.resize(count, Address::new([199; 32]));
        assert!(decode(&calls).is_err());
    }
    let mut calls = instructions(&row, &d);
    let extra = Instruction {
        program: calls[6].program,
        accounts: calls[6].accounts.clone(),
        data: calls[6].data,
    };
    calls.push(extra);
    assert!(
        decode(&calls).is_err(),
        "multiple Pump swaps must stay closed"
    );
}

#[test]
fn direct_compact_buy_excludes_every_auxiliary_alias_of_complete_pricing_state() {
    let row = compact_buy_original();
    let d = data(&row);
    let calls = instructions(&row, &d);
    let deps = decode(&calls).unwrap().intent.prediction_dependencies();
    assert_eq!(deps.len(), 6);
    for pos in [1, 4, 5, 6, 9, 10, 11, 12, 14, 15, 16] {
        for dep in &deps {
            let mut bad = instructions(&row, &d);
            bad[6].accounts[pos] = *dep;
            assert!(decode(&bad).is_err(), "auxiliary role {pos}");
        }
    }
}

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/router-original-targets.json"
    ))
    .unwrap()
}

fn split_prep_fixture() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/split-prep-originals.json")).unwrap()
}

#[test]
fn two_original_inputs_attribute_only_the_exact_selected_pump_amount() {
    for row in split_prep_fixture()["rows"].as_array().unwrap() {
        let data = data(row);
        let result = decode(&instructions(row, &data)).unwrap();
        let TargetIntent::Routed(intent) = result.intent else {
            panic!("profile")
        };
        assert_eq!(intent.2.unwrap().as_str(), row["expected"]["profile"]);
        assert_eq!(intent.0.pool.to_string(), row["expected"]["pool"]);
        assert_eq!(
            intent.0.amount,
            row["expected"]["pump_input"].as_u64().unwrap()
        );
        assert_eq!(
            result.instruction_index,
            if row["sample"] == 1 { 4 } else { 3 }
        );
        if row["sample"] == 1 {
            let swap = &row["executed_pump_instructions"][0];
            let d = bytes(&swap["data"]);
            assert_eq!(
                u64::from_le_bytes(d[8..16].try_into().unwrap()),
                intent.0.amount
            );
            assert_eq!(intent.0.amount, 4_704_790_500);
            assert!(intent.0.amount < 5_000_000_000);
        }
    }
}

#[test]
fn split_plan_rejects_serial_unknown_fee_flag_weight_and_trailing_data() {
    let row = &split_prep_fixture()["rows"][0];
    let original = data(row);
    assert!(is_supported_split_plan(&original[4]));
    for (index, value) in [
        (26, 11),
        (28, 1),
        (30, 3),
        (35, 0),
        (36, 0),
        (38, 1),
        (39, 1),
        (40, 76),
        (41, 1),
        (47, 1),
        (48, 1),
    ] {
        let mut bad = original.clone();
        bad[4][index] = value;
        let result = decode(&instructions(row, &bad));
        if matches!(index, 26 | 35) {
            // A new default-off profile can explain these now-evidenced changes;
            // the old split profile and its independent permission do not expand.
            assert_eq!(
                result.unwrap().intent.router_profile(),
                Some(RouterProfile::JupiterPumpParallelBuy)
            );
        } else {
            assert!(result.is_err(), "{index}");
        }
    }
    for length in 0..49 {
        assert!(!is_supported_split_plan(&original[4][..length]));
    }
    let mut bad = original.clone();
    bad[4].push(0);
    assert!(decode(&instructions(row, &bad)).is_err());
    let mut bad = original;
    bad[4][8..16].copy_from_slice(&1u64.to_le_bytes());
    assert!(decode(&instructions(row, &bad)).is_err());
}

#[test]
fn stbot_is_not_a_blanket_benign_program_permission() {
    let row = &split_prep_fixture()["rows"][1];
    let original = data(row);
    for index in 0..7 {
        let mut bad = original.clone();
        bad[2][index] ^= 1;
        assert!(decode(&instructions(row, &bad)).is_err());
    }
    let mut ixs = instructions(row, &original);
    ixs[2].accounts[0] = ixs[3].accounts[7];
    assert!(decode(&ixs).is_err());
    let mut ixs = instructions(row, &original);
    ixs[4].accounts[1] = ixs[3].accounts[7];
    assert!(decode(&ixs).is_err());
    let mut ixs = instructions(row, &original);
    ixs.push(Instruction {
        program: address(STBOT),
        accounts: ixs[2].accounts.clone(),
        data: &original[2],
    });
    assert!(decode(&ixs).is_err());
}

#[test]
fn split_sibling_and_platform_accounts_cannot_alias_selected_pricing_state() {
    let row = &split_prep_fixture()["rows"][0];
    let data = data(row);
    for bad_index in [10, 24, 25, 26, 32, 34, 35, 40, 48, 49, 50] {
        let mut ixs = instructions(row, &data);
        ixs[4].accounts[bad_index] = ixs[4].accounts[19];
        assert!(decode(&ixs).is_err(), "{bad_index}");
    }
    for bad_index in [
        3, 4, 5, 6, 8, 15, 16, 17, 18, 21, 22, 23, 31, 33, 36, 37, 38, 39, 41, 42, 43, 44, 45, 46,
        47, 51, 52,
    ] {
        let mut ixs = instructions(row, &data);
        ixs[4].accounts[bad_index] = Address::new([221; 32]);
        assert!(decode(&ixs).is_err(), "{bad_index}");
    }
}

#[test]
fn parallel_shape_tags_and_fields_match_the_pinned_official_jupiter_idl() {
    let idl: Value =
        serde_json::from_str(include_str!("../../../../../idl/jupiter_aggregator.json")).unwrap();
    let types = idl["types"].as_array().unwrap();
    let swap = types.iter().find(|t| t["name"] == "Swap").unwrap();
    assert_eq!(swap["type"]["variants"][193]["name"], "PumpSwapBuyV4");
    assert_eq!(
        swap["type"]["variants"][193]["fields"][0]["name"],
        "close_user_volume_accumulator"
    );
    assert_eq!(swap["type"]["variants"][193]["fields"][0]["type"], "bool");
    assert_eq!(swap["type"]["variants"][75]["name"], "MeteoraDlmmSwapV2");
    let step = types
        .iter()
        .find(|t| t["name"] == "RoutePlanStepV2")
        .unwrap();
    let fields: Vec<_> = step["type"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["swap", "bps", "input_index", "output_index"]);
}

#[test]
fn split_fee_denomination_is_proven_by_the_pinned_canonical_wsol_ata() {
    let spec: Value =
        serde_json::from_str(include_str!("../../../../../idl/split_prep_supported.json")).unwrap();
    let proof = &spec["schema"]["jupiter"]["input_fee_account_proof"];
    let account_data = bytes(&proof["data"]);
    assert_eq!(account_data.len(), 165);
    assert_eq!(proof["owner"], token::legacy_program_id().to_string());
    assert_eq!(&account_data[..32], &wsol().to_bytes());
    let authority = address(proof["token_authority"].as_str().unwrap());
    assert_eq!(&account_data[32..64], &authority.to_bytes());
    assert_eq!(account_data[108], 1);
    let ata = Pubkey::find_program_address(
        &[
            &authority.to_bytes(),
            &token::legacy_program_id().to_bytes(),
            &wsol().to_bytes(),
        ],
        &"ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
            .parse()
            .unwrap(),
    )
    .0;
    assert_eq!(ata.to_string(), proof["address"]);
    let row = &split_prep_fixture()["rows"][0];
    let data = data(row);
    for fee in [
        system(),
        super::super::program_id(),
        Address::new([211; 32]),
    ] {
        let mut ixs = instructions(row, &data);
        ixs[4].accounts[10] = fee;
        assert!(decode(&ixs).is_err());
    }
}

#[test]
fn retained_real_shadow_inputs_match_actual_pump_cpi_attribution() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/router-live-inputs.json")).unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 59);
    for row in fixture["rows"].as_array().unwrap() {
        let data = data(row);
        let result = decode(&instructions(row, &data)).unwrap();
        assert_eq!(
            result.intent.router_profile().unwrap().as_str(),
            row["profile"]
        );
        let TargetIntent::Routed(routed) = result.intent else {
            panic!("routed")
        };
        let calls = row["executed_pump_instructions"].as_array().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(
            &bytes(&calls[1]["data"])[..8],
            &[228, 69, 165, 46, 81, 203, 154, 29]
        );
        let swaps: Vec<_> = row["executed_pump_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|ix| bytes(&ix["data"]).starts_with(&PUMP_SELL))
            .collect();
        // Anchor's emit-event self-CPI is present and must not count as a Swap.
        assert_eq!(swaps.len(), 1);
        let keys = swaps[0]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().parse().unwrap())
            .collect();
        let actual = SwapIntent::decode(pump::program_id(), keys, &bytes(&swaps[0]["data"]))
            .unwrap()
            .pool_intent()
            .unwrap();
        assert_eq!(routed.0.amount, actual.amount);
        assert_eq!(routed.0.pool, actual.pool);
        assert_eq!(routed.0.mints, actual.mints);
        assert_eq!(routed.0.vaults, actual.vaults);
        assert_eq!(routed.0.programs, actual.programs);
        assert_eq!(routed.0.input_index, actual.input_index);
    }
}
fn bytes(v: &Value) -> Vec<u8> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
        .collect()
}
fn instructions<'a>(row: &'a Value, data: &'a [Vec<u8>]) -> Vec<Instruction<'a>> {
    row["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .zip(data)
        .map(|(ix, d)| Instruction {
            program: ix["program"].as_str().unwrap().parse().unwrap(),
            accounts: ix["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().parse().unwrap())
                .collect(),
            data: d,
        })
        .collect()
}
fn data(row: &Value) -> Vec<Vec<u8>> {
    row["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ix| bytes(&ix["data"]))
        .collect()
}

fn limit_original() -> Value {
    serde_json::from_str::<Value>(include_str!("../../../fixtures/pump-limit-original.json"))
        .unwrap()["original"]
        .clone()
}

fn extended_original() -> Value {
    serde_json::from_str::<Value>(include_str!(
        "../../../fixtures/axiom-extended-original.json"
    ))
    .unwrap()["original"]
        .clone()
}

#[test]
fn extended_axiom_has_independent_exact_input_and_keeps_old_buy_shape_closed() {
    let row = extended_original();
    let d = data(&row);
    let calls = instructions(&row, &d);
    let result = decode(&calls).unwrap();
    assert_eq!(result.instruction_index, 1);
    assert_eq!(result.consumed, vec![0, 1]);
    assert_eq!(
        result.intent.router_profile(),
        Some(RouterProfile::AxiomPumpExtendedBuy)
    );
    let TargetIntent::Routed(intent) = result.intent else {
        panic!("routed")
    };
    assert_eq!(intent.0.amount, 12_870_000_000);
    assert_eq!(intent.0.pool.to_string(), row["expected"]["pool"]);
    assert!(axiom_buy(&calls[1].accounts, &d[1]).is_err());
    for len in 0..23 {
        let mut bad = d.clone();
        bad[1].truncate(len);
        assert!(decode(&instructions(&row, &bad)).is_err());
    }
    let mut bad = d.clone();
    bad[1].push(0);
    assert!(decode(&instructions(&row, &bad)).is_err());
    for len in 0..10 {
        let mut bad = d.clone();
        bad[0].truncate(len);
        assert!(decode(&instructions(&row, &bad)).is_err());
    }
    for pos in [0, 17, 18, 19, 20, 21, 22] {
        let mut bad = d.clone();
        bad[1][pos] ^= 1;
        assert!(decode(&instructions(&row, &bad)).is_err(), "byte {pos}");
    }
    for pos in [0, 1, 9] {
        let mut bad = d.clone();
        bad[0][pos] ^= 1;
        assert!(decode(&instructions(&row, &bad)).is_err());
    }
    for pos in [1, 9] {
        let mut bad = d.clone();
        bad[1][pos..pos + 8].fill(0);
        assert!(decode(&instructions(&row, &bad)).is_err());
    }
    let mut bad = instructions(&row, &d);
    bad.swap(0, 1);
    assert!(decode(&bad).is_err());
    let mut bad = instructions(&row, &d);
    bad[1].accounts.push(Address::new([199; 32]));
    assert!(decode(&bad).is_err());
}

#[test]
fn extended_axiom_rejects_all_auxiliary_pricing_aliases_and_unknown_distribution_roles() {
    let row = extended_original();
    let d = data(&row);
    let calls = instructions(&row, &d);
    let deps = decode(&calls).unwrap().intent.prediction_dependencies();
    for pos in 0..32 {
        if [6, 8, 9, 13, 14, 19].contains(&pos) {
            continue;
        }
        for dep in &deps {
            let mut bad = instructions(&row, &d);
            bad[1].accounts[pos] = *dep;
            assert!(decode(&bad).is_err(), "alias {pos}");
        }
    }
    for pos in [
        2, 3, 4, 5, 7, 10, 12, 15, 16, 17, 18, 19, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
    ] {
        let mut bad = instructions(&row, &d);
        bad[1].accounts[pos] = Address::new([199; 32]);
        assert!(decode(&bad).is_err(), "role {pos}");
    }
    for pos in 0..5 {
        let mut bad = instructions(&row, &d);
        bad[0].accounts[pos] = Address::new([199; 32]);
        assert!(decode(&bad).is_err());
    }
}

#[test]
fn limit_order_embedded_plan_is_scoped_and_has_exact_first_leg_input() {
    let row = limit_original();
    let data = data(&row);
    let calls = instructions(&row, &data);
    let result = decode(&calls).unwrap();
    let TargetIntent::Routed(intent) = result.intent else {
        panic!("routed")
    };
    assert_eq!(result.instruction_index, 1);
    assert_eq!(result.consumed, vec![1]);
    assert_eq!(intent.2, Some(RouterProfile::PumpAppLimitSell));
    assert_eq!(intent.0.amount, 6_570_076_048_241);
    assert_eq!(intent.0.pool.to_string(), row["expected"]["pool"]);
    let plan = super::super::route_v2::Plan::decode(&data[1][20..]).unwrap();
    assert!(
        super::super::route_v2::binding::BoundPlan::bind(&plan, &calls[1].accounts[18..]).is_err(),
        "new wrapper cannot widen ordinary Jupiter binding"
    );
    let mut ordinary = calls[1].accounts[18..].to_vec();
    ordinary[7] = super::super::program_id();
    ordinary[29] = ordinary[0];
    assert_eq!(
        super::super::route_v2::binding::BoundPlan::bind(&plan, &ordinary).unwrap_err(),
        super::super::route_v2::binding::BindError::UnsupportedDex,
        "even a normal Jupiter header/keeper cannot enable terminal ZeroFi"
    );
}

#[test]
fn limit_order_rejects_truncation_tail_flags_fee_and_unknown_routing() {
    let row = limit_original();
    let data = data(&row);
    for len in 0..74 {
        let mut bad = data.clone();
        bad[1].truncate(len);
        assert!(decode(&instructions(&row, &bad)).is_err(), "length {len}");
    }
    let mut bad = data.clone();
    bad[1].push(0);
    assert!(decode(&instructions(&row, &bad)).is_err());
    for index in [
        0, 16, 17, 18, 19, 20, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73,
    ] {
        let mut bad = data.clone();
        bad[1][index] ^= 1;
        assert!(decode(&instructions(&row, &bad)).is_err(), "byte {index}");
    }
    for offset in [28, 36] {
        let mut bad = data.clone();
        bad[1][offset..offset + 8].fill(0);
        assert!(decode(&instructions(&row, &bad)).is_err());
    }
    for len in 0..86 {
        let mut bad = instructions(&row, &data);
        bad[1].accounts.truncate(len);
        assert!(decode(&bad).is_err());
    }
    let mut bad = instructions(&row, &data);
    bad[1].accounts.push(Address::new([99; 32]));
    assert!(decode(&bad).is_err());
    let mut bad = instructions(&row, &data);
    bad.push(Instruction {
        program: address(PUMP_APP),
        accounts: bad[1].accounts.clone(),
        data: &data[1],
    });
    assert!(decode(&bad).is_err());
}

#[test]
fn limit_order_all_unselected_roles_exclude_every_complete_pricing_dependency() {
    let row = limit_original();
    let data = data(&row);
    let calls = instructions(&row, &data);
    let deps = decode(&calls).unwrap().intent.prediction_dependencies();
    for index in 0..86 {
        if [2, 7, 21, 30, 32, 33, 37, 38, 43, 56].contains(&index) {
            continue;
        }
        for dep in &deps {
            let mut bad = instructions(&row, &data);
            bad[1].accounts[index] = *dep;
            assert!(decode(&bad).is_err(), "alias at {index} for {dep}");
        }
    }
    for index in [
        4, 6, 8, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29,
        31, 39, 40, 41, 42, 43, 45, 46, 47, 48, 49, 54, 55, 56, 57, 59, 60, 61, 62, 63, 64, 65, 69,
        70, 77, 78, 79, 80, 81, 82, 83, 84, 85,
    ] {
        let mut bad = instructions(&row, &data);
        bad[1].accounts[index] = Address::new([199; 32]);
        assert!(decode(&bad).is_err(), "role {index}");
    }
}

#[test]
fn original_sell_v2_and_output_fee_inputs_keep_pool_and_full_token_input() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/sell-v2-originals.json")).unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let d = data(row);
        let result = decode(&instructions(row, &d)).unwrap();
        assert_eq!(
            result.intent.router_profile().unwrap().as_str(),
            row["expected"]["profile"]
        );
        assert_eq!(result.intent.pool().to_string(), row["expected"]["pool"]);
        let TargetIntent::Routed(v) = result.intent else {
            panic!("profile")
        };
        assert_eq!(v.0.amount, row["expected"]["token_input"].as_u64().unwrap());
        assert!(v.1.is_some());
    }
}

#[test]
fn sell_v2_and_fee_shape_do_not_relax_old_instruction_or_account_guards() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/sell-v2-originals.json")).unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let original = data(row);
        let index = if row["sample"] == 2 { 1 } else { 3 };
        for position in [0, 7] {
            let mut bad = original.clone();
            bad[index][position] ^= 1;
            assert!(decode(&instructions(row, &bad)).is_err());
        }
        for size in 0..original[index].len() {
            let mut bad = original.clone();
            bad[index].truncate(size);
            assert!(decode(&instructions(row, &bad)).is_err());
        }
        let mut bad = original.clone();
        bad[index].push(0);
        assert!(decode(&instructions(row, &bad)).is_err());
        let mut bad = instructions(row, &original);
        bad[index].accounts[4] = address("11111111111111111111111111111111");
        assert!(decode(&bad).is_err());
        if row["sample"] == 2 {
            for fee in [0_u16, 10_000, u16::MAX] {
                let mut bad = original.clone();
                bad[index][26..28].copy_from_slice(&fee.to_le_bytes());
                assert!(decode(&instructions(row, &bad)).is_err());
            }
            for at in [10, 11, 13, 16, 17, 18, 21, 22, 23, 24, 25, 27, 28, 29, 30] {
                let mut bad = instructions(row, &original);
                bad[index].accounts[at] = Address::new([99; 32]);
                assert!(decode(&bad).is_err(), "{at}");
            }
            for (at, b) in [(28, 1), (30, 2), (34, 193), (35, 1), (38, 1), (39, 2)] {
                let mut bad = original.clone();
                bad[index][at] = b;
                assert!(decode(&instructions(row, &bad)).is_err(), "{at}");
            }
        } else {
            for at in [2, 9, 10, 11, 12, 13, 15, 16] {
                let mut bad = instructions(row, &original);
                bad[index].accounts[at] = Address::new([99; 32]);
                assert!(decode(&bad).is_err(), "{at}");
            }
            let mut bad = instructions(row, &original);
            bad[index].accounts[14] = bad[index].accounts[8];
            assert!(decode(&bad).is_err());
        }
        let mut zero = original.clone();
        zero[index][8..16].fill(0);
        assert!(decode(&instructions(row, &zero)).is_err());
    }
}

fn branch_fixture() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/router-branch-inputs.json")).unwrap()
}

#[test]
fn axiom_exact_buy_input_matches_real_cpi_and_pump_app_multihop_stays_unknown() {
    for row in branch_fixture()["rows"].as_array().unwrap() {
        let data = data(row);
        let decoded = decode(&instructions(row, &data));
        if row["expected"]["supported"] == false {
            assert!(decoded.is_err());
            continue;
        }
        let attributed = decoded.unwrap();
        assert_eq!(attributed.instruction_index, 1);
        assert_eq!(attributed.consumed, vec![0, 1]);
        assert_eq!(
            attributed.intent.router_profile(),
            Some(RouterProfile::AxiomPumpBuy)
        );
        let TargetIntent::Routed(routed) = attributed.intent else {
            panic!("routed")
        };
        let calls: Vec<_> = row["executed_pump_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|ix| ix["accounts"].as_array().unwrap().len() == 17)
            .collect();
        assert_eq!(calls.len(), 1);
        let actual = calls[0];
        let raw = bytes(&actual["data"]);
        assert_eq!(raw[..8], [194, 171, 28, 70, 104, 77, 91, 47]);
        assert_eq!(
            routed.0.amount,
            u64::from_le_bytes(raw[8..16].try_into().unwrap())
        );
        assert_eq!(
            routed.0.amount,
            row["expected"]["raw_input_amount"].as_u64().unwrap()
        );
        assert_eq!(routed.0.pool.to_string(), actual["accounts"][0]);
        for (actual_index, expected) in [
            (3, routed.0.mints[0]),
            (4, routed.0.mints[1]),
            (7, routed.0.vaults[0]),
            (8, routed.0.vaults[1]),
            (9, routed.0.programs[0]),
            (10, routed.0.programs[1]),
        ] {
            assert_eq!(expected.to_string(), actual["accounts"][actual_index]);
        }
        assert_eq!(routed.0.input_index, 1);
        assert!(!routed.0.amount_is_output);
    }
}

#[test]
fn axiom_buy_unknown_setup_parameters_aliases_and_extra_calls_reject() {
    let fixture = branch_fixture();
    let row = &fixture["rows"][2];
    let data = data(row);
    assert!(decode(&instructions(row, &data)).is_ok());
    for length in 0..23 {
        let mut bad = data.clone();
        bad[1].truncate(length);
        assert!(decode(&instructions(row, &bad)).is_err());
    }
    for offset in [0, 17, 18, 19, 20, 21, 22] {
        let mut bad = data.clone();
        bad[1][offset] ^= 1;
        assert!(decode(&instructions(row, &bad)).is_err());
    }
    for offset in [0, 1, 9] {
        let mut bad = data.clone();
        bad[0][offset] ^= 1;
        assert!(decode(&instructions(row, &bad)).is_err());
    }
    for offset in [1, 9] {
        let mut bad = data.clone();
        bad[1][offset..offset + 8].fill(0);
        assert!(decode(&instructions(row, &bad)).is_err());
    }
    for index in [
        0, 1, 3, 4, 5, 8, 10, 12, 15, 16, 17, 22, 23, 24, 25, 26, 28, 29, 30, 31,
    ] {
        let mut bad = instructions(row, &data);
        bad[1].accounts[index] = Address::new([255; 32]);
        assert!(decode(&bad).is_err(), "account{index}");
    }
    let mut bad = instructions(row, &data);
    bad.swap(0, 1);
    assert!(decode(&bad).is_err());
    let mut bad = instructions(row, &data);
    bad.push(Instruction {
        program: bad[1].program,
        accounts: bad[1].accounts.clone(),
        data: &data[1],
    });
    assert!(decode(&bad).is_err());
    let mut bad = data;
    bad[1].push(0);
    assert!(decode(&instructions(row, &bad)).is_err());
}

#[test]
fn axiom_buy_same_bank_outputs_match_deployed_sbf_for_four_original_v1_cases() {
    let input = branch_fixture();
    let row = &input["rows"][2];
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/axiom-buy-controlled.json")).unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 4);
    for case in fixture["rows"].as_array().unwrap() {
        let snapshots: Vec<_> = case["cohort"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: a["address"].as_str().unwrap().parse().unwrap(),
                owner: a["owner"].as_str().unwrap().parse().unwrap(),
                slot: case["context_slot"].as_u64().unwrap(),
                local_sequence: 0,
                data: bytes(&a["data"]),
            })
            .collect();
        let before = snapshots.clone();
        let mut data = data(row);
        let amount = case["amount"].as_u64().unwrap();
        data[0][1..9].copy_from_slice(&amount.to_le_bytes());
        data[1][1..9].copy_from_slice(&amount.to_le_bytes());
        if case["scenario"] != "original-input-and-reference" {
            data[1][9..17].copy_from_slice(&1_u64.to_le_bytes());
        }
        let intent = decode(&instructions(row, &data)).unwrap().intent;
        let predicted = intent
            .predict_detailed(&snapshots, case["timestamp"].as_i64().unwrap(), 256)
            .unwrap();
        let actual = &case["expected"];
        assert!(predicted.is_buy);
        assert_eq!(
            predicted.quote_lamports,
            actual["quote_amount"].as_u64().unwrap()
        );
        let ImpactMovement::Pump {
            kind,
            base_amount,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } = predicted.movement
        else {
            panic!("Pump")
        };
        assert_eq!(format!("{kind:?}"), actual["kind"]);
        for (value, name) in [
            (base_amount, "base_amount"),
            (quote_vault_delta, "quote_vault_delta"),
            (pre_base, "pre_base"),
            (pre_quote, "pre_quote"),
        ] {
            assert_eq!(value, actual[name].as_u64().unwrap());
        }
        assert_eq!(virtual_quote.to_string(), actual["virtual_quote"]);
        for index in 0..snapshots.len() {
            let mut incomplete = snapshots.clone();
            incomplete.remove(index);
            assert!(intent.predict_detailed(&incomplete, 0, 256).is_err());
        }
        assert_eq!(snapshots, before);
    }
}

#[test]
fn original_six_input_only_targets_have_unambiguous_identity_and_exact_input() {
    for row in fixture()["rows"].as_array().unwrap() {
        let data = data(row);
        let attributed = decode(&instructions(row, &data)).unwrap();
        let expected = &row["expected"];
        let TargetIntent::Routed(routed) = &attributed.intent else {
            panic!("routed profile")
        };
        let descriptor = &routed.0;
        assert_eq!(attributed.intent.pool().to_string(), expected["pool"]);
        assert_eq!(descriptor.mints[0].to_string(), expected["mint"]);
        assert_eq!(
            descriptor.amount,
            expected["raw_input_amount"].as_u64().unwrap()
        );
        assert_eq!(
            descriptor.input_index == 1,
            expected["is_buy"].as_bool().unwrap()
        );
        assert_eq!(
            attributed.intent.router_profile().unwrap().as_str(),
            expected["profile"]
        );
        assert_eq!(attributed.intent.prediction_dependencies().len(), 6);
        let main = if row["sample"].as_u64().unwrap() <= 3 {
            3
        } else {
            1
        };
        assert_eq!(attributed.instruction_index, main);
        assert_eq!(
            attributed.consumed,
            if main == 1 { vec![0, 1] } else { vec![3] }
        );
    }
}

#[test]
fn reject_truncation_unknown_flags_fees_zero_input_and_multiple_calls() {
    for row in fixture()["rows"].as_array().unwrap() {
        let data = data(row);
        let baseline = instructions(row, &data);
        let index = decode(&baseline).unwrap().instruction_index;
        for length in 0..data[index].len() {
            let mut bad = data.clone();
            bad[index].truncate(length);
            assert!(
                decode(&instructions(row, &bad)).is_err(),
                "sample {} len {length}",
                row["sample"]
            );
        }
        let mut bad = data.clone();
        bad[index].push(0);
        assert!(decode(&instructions(row, &bad)).is_err());
        let offsets: &[usize] = match row["sample"].as_u64().unwrap() {
            1 | 3 => &[0, 24, 25],
            2 => &[0, 26, 27, 28, 29, 30, 34, 35, 36, 38, 39],
            _ => &[0, 17, 18, 19, 20, 21, 22],
        };
        for &offset in offsets {
            let mut bad = data.clone();
            bad[index][offset] ^= 1;
            assert!(
                decode(&instructions(row, &bad)).is_err(),
                "sample {} offset {offset}",
                row["sample"]
            );
        }
        let amount_at = if index == 1 { 1 } else { 8 };
        let mut bad = data.clone();
        bad[index][amount_at..amount_at + 8].fill(0);
        assert!(decode(&instructions(row, &bad)).is_err());
        let mut duplicate = instructions(row, &data);
        duplicate.push(Instruction {
            program: baseline[index].program,
            accounts: baseline[index].accounts.clone(),
            data: &data[index],
        });
        assert!(decode(&duplicate).is_err());
    }
}

#[test]
fn wrong_account_anchors_and_axiom_setup_fail_closed() {
    for row in fixture()["rows"].as_array().unwrap() {
        let data = data(row);
        let baseline = instructions(row, &data);
        let index = decode(&baseline).unwrap().instruction_index;
        let anchors: &[usize] = match row["sample"].as_u64().unwrap() {
            1 | 3 => &[2, 4, 11, 12, 13, 14, 16, 22, 23, 24, 28],
            2 => &[
                3, 5, 6, 7, 8, 9, 10, 12, 14, 15, 16, 17, 20, 21, 22, 24, 27, 28, 29,
            ],
            _ => &[0, 1, 4, 5, 8, 10, 15, 16, 17, 19, 22, 23, 26, 31],
        };
        for &at in anchors {
            let mut bad = instructions(row, &data);
            bad[index].accounts[at] = Address::new([255; 32]);
            assert!(
                decode(&bad).is_err(),
                "sample {} account {at}",
                row["sample"]
            );
        }
        if index == 1 {
            let mut reversed = instructions(row, &data);
            reversed.swap(0, 1);
            assert!(decode(&reversed).is_err());
            let mut bad = instructions(row, &data);
            bad[0].accounts[0] = Address::new([254; 32]);
            assert!(decode(&bad).is_err());
            let mut bad = data.clone();
            bad[0][9] = 252;
            assert!(decode(&instructions(row, &bad)).is_err());
        }
    }
}

#[test]
fn fixed_deployed_sbf_execution_matches_existing_estimator_and_executed_decoder() {
    let fixtures = fixture();
    let banks: Value = serde_json::from_str(include_str!(
        "../../../fixtures/router-controlled-pricing.json"
    ))
    .unwrap();
    for bank in banks["rows"].as_array().unwrap() {
        let row = fixtures["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["sample"] == bank["sample"])
            .unwrap();
        let snapshots: Vec<_> = bank["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: a["address"].as_str().unwrap().parse().unwrap(),
                owner: a["owner"].as_str().unwrap().parse().unwrap(),
                slot: bank["context_slot"].as_u64().unwrap(),
                local_sequence: 0,
                data: bytes(&a["data"]),
            })
            .collect();
        for expected in bank["expected"].as_array().unwrap() {
            let mut data = data(row);
            let index = if row["sample"].as_u64().unwrap() <= 3 {
                3
            } else {
                1
            };
            let amount_at = if index == 1 { 1 } else { 8 };
            let limit_at = if index == 1 { 9 } else { 16 };
            data[index][limit_at..limit_at + 8].copy_from_slice(&1_u64.to_le_bytes());
            if expected["scenario"] == "controlled-small-input" {
                data[index][amount_at..amount_at + 8]
                    .copy_from_slice(&1_000_000_000_u64.to_le_bytes());
            }
            let intent = decode(&instructions(row, &data)).unwrap().intent;
            let prediction = intent
                .predict_detailed(&snapshots, bank["timestamp"].as_i64().unwrap(), 256)
                .unwrap();
            assert_eq!(
                prediction.quote_lamports,
                expected["quote_amount"].as_u64().unwrap(),
                "sample {}",
                row["sample"]
            );
            let ImpactMovement::Pump {
                base_amount,
                quote_vault_delta,
                pre_base,
                pre_quote,
                virtual_quote,
                kind,
            } = prediction.movement
            else {
                panic!("wrong venue")
            };
            assert_eq!(base_amount, expected["base_amount"].as_u64().unwrap());
            assert_eq!(
                quote_vault_delta,
                expected["quote_vault_delta"].as_u64().unwrap()
            );
            assert_eq!(pre_base, expected["pre_base"].as_u64().unwrap());
            assert_eq!(pre_quote, expected["pre_quote"].as_u64().unwrap());
            assert_eq!(
                virtual_quote,
                expected["virtual_quote"]
                    .as_str()
                    .unwrap()
                    .parse::<u64>()
                    .unwrap()
            );
            assert_eq!(format!("{kind:?}"), expected["kind"]);
            for remove in 0..snapshots.len() {
                let mut incomplete = snapshots.clone();
                incomplete.remove(remove);
                assert!(intent.predict_detailed(&incomplete, 0, 256).is_err());
            }
            // Prediction must not rewrite the authoritative immutable cohort.
            assert_eq!(
                snapshots,
                bank["accounts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| AccountSnapshot {
                        address: a["address"].as_str().unwrap().parse().unwrap(),
                        owner: a["owner"].as_str().unwrap().parse().unwrap(),
                        slot: bank["context_slot"].as_u64().unwrap(),
                        local_sequence: 0,
                        data: bytes(&a["data"])
                    })
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn twenty_seven_live_buys_match_actual_cpi_and_explain_changed_prestate() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/axiom-buy-live-inputs.json")).unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 27);
    let mut unchanged = 0;
    for row in fixture["rows"].as_array().unwrap() {
        let data = data(row);
        let attributed = decode(&instructions(row, &data)).unwrap();
        assert_eq!(
            attributed.intent.router_profile(),
            Some(RouterProfile::AxiomPumpBuy)
        );
        let TargetIntent::Routed(routed) = attributed.intent else {
            panic!("routed")
        };
        let calls: Vec<_> = row["executed_pump_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|ix| bytes(&ix["data"]).starts_with(&[194, 171, 28, 70, 104, 77, 91, 47]))
            .collect();
        assert_eq!(calls.len(), 1);
        let actual = calls[0];
        let raw = bytes(&actual["data"]);
        assert_eq!(raw.len(), 24);
        assert_eq!(actual["accounts"].as_array().unwrap().len(), 17);
        assert_eq!(
            routed.0.amount,
            u64::from_le_bytes(raw[8..16].try_into().unwrap())
        );
        assert_eq!(routed.0.pool.to_string(), row["pool"]);
        assert_eq!(routed.0.pool.to_string(), actual["accounts"][0]);
        for (index, key) in [
            (3, routed.0.mints[0]),
            (4, routed.0.mints[1]),
            (7, routed.0.vaults[0]),
            (8, routed.0.vaults[1]),
            (9, routed.0.programs[0]),
            (10, routed.0.programs[1]),
        ] {
            assert_eq!(key.to_string(), actual["accounts"][index]);
        }
        assert_eq!(routed.0.input_index, 1);
        assert!(!routed.0.amount_is_output);
        let predicted = &row["predicted_pricing"];
        let executed = &row["executed_pricing"];
        assert_eq!(row["entry_quote_lamports"], executed["quote_lamports"]);
        // Curve-only forensic replay: quote is already fee-deducted. Zero rates
        // do not assert real fees are zero, and executed state never rescues Entry.
        for state in [predicted, executed] {
            let replay = crate::impact_math::pump_buy_exact_quote_in(
                row["entry_quote_lamports"].as_u64().unwrap(),
                state["pre_base"].as_u64().unwrap(),
                state["pre_quote"].as_u64().unwrap(),
                state["virtual_quote"].as_u64().unwrap(),
                0,
                0,
                0,
            )
            .unwrap();
            assert_eq!(replay.amount_out, state["base_amount"].as_u64().unwrap());
        }
        let same_state = ["pre_base", "pre_quote", "virtual_quote"]
            .iter()
            .all(|key| predicted[key] == executed[key]);
        assert_eq!(
            same_state,
            predicted["base_amount"] == executed["base_amount"]
        );
        unchanged += usize::from(same_state);
    }
    assert_eq!(unchanged, 17);
}

#[test]
fn parallel_three_rejects_fee_substitution_trailing_unknown_sibling_and_pricing_aliases() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap();
    let row = &fixture["rows"][4];
    let original = data(row);
    let good = decode(&instructions(row, &original)).unwrap();
    assert_eq!(
        good.intent.router_profile(),
        Some(RouterProfile::JupiterPumpParallelBuy)
    );
    for (index, value) in [(28, 1), (30, 4), (34, 255), (41, 1), (51, 255)] {
        let mut bad = original.clone();
        bad[4][index] = value;
        assert!(
            decode(&instructions(row, &bad)).is_err(),
            "bad byte {index}"
        );
    }
    for (position, source) in [
        (10, 0),
        (12, 53),
        (14, 60),
        (28, 66),
        (60, 61),
        (55, 56),
        (54, 53),
        (64, 0),
        (71, 0),
    ] {
        let mut ixs = instructions(row, &original);
        ixs[4].accounts[position] = ixs[4].accounts[source];
        assert!(decode(&ixs).is_err(), "alias {position}->{source}");
    }
    let mut bad = original;
    bad[4].push(0);
    assert!(decode(&instructions(row, &bad)).is_err());
}

use super::*;
use crate::impact::ImpactMovement;
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/router-original-targets.json"
    ))
    .unwrap()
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

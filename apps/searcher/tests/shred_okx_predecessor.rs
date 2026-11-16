//! Entry wire regression: the original route plan needs no executed metadata.
use arb_contracts::Address;
use arb_protocol_adapters::router::okx_plan::{binding, AmountDependency, Plan};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use sol_arb_searcher::shred::{
    transaction,
    view::{EntryTransaction, TransactionView},
    wire,
};

#[test]
fn original_v1_outer_plan_is_parsed_but_missing_upstream_quote_cannot_activate() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/okx-predecessor-original.json"
    ))
    .unwrap();
    let row = &fixture["rows"][0];
    assert!(row.get("meta").is_none());
    assert_eq!(row["slot"], 470_075_103_u64);
    let mut bytes = wire::fixture_batch(&[]);
    bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
    bytes.extend(
        STANDARD
            .decode(row["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    let tx = wire::decode_batch(&bytes).unwrap().transactions.remove(0);
    assert!(matches!(tx, EntryTransaction::V1(_)));
    assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
    assert!(transaction::is_entry_target(&tx));
    let keys: Vec<Address> = row["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(
        transaction::resolve_keys(&tx, 470_075_103, &[]).unwrap(),
        keys
    );
    let ix = &tx.instructions()[2];
    let accounts: Vec<_> = ix.accounts.iter().map(|i| keys[usize::from(*i)]).collect();
    let plan = Plan::decode(&ix.data).unwrap();
    let bound = binding::predecessor(&plan, &accounts).unwrap();
    assert_eq!(bound.pump_pool, accounts[51]);
    assert_eq!(
        plan.predecessor_buy().unwrap().inputs()[1],
        AmountDependency::UpstreamShare {
            predecessor: 0,
            bps: 9906
        }
    );
    let error = transaction::extract_detailed(&tx, &keys).unwrap_err();
    assert_eq!(error.stage, "route-upstream-quote-unavailable");
    assert!(transaction::extract(&tx, &keys).is_err());
}

#[test]
#[allow(clippy::too_many_lines)] // Keep fixed-bank provenance and independent numeric assertions adjacent.
fn fixed_deployment_outputs_drive_exact_immutable_pump_component_replays() {
    use arb_protocol_adapters::{impact::ImpactMovement, router::compat, AccountSnapshot};
    let original: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/okx-predecessor-original.json"
    ))
    .unwrap();
    let controls: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/okx-predecessor-controlled.json"
    ))
    .unwrap();
    assert_eq!(controls["upstream_runtime_quote_implemented"], false);
    let outer: Vec<Address> = original["rows"][0]["instructions"][2]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().parse().unwrap())
        .collect();
    let slot = 470_096_575;
    let cohort: Vec<_> = controls["cohort"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| AccountSnapshot {
            address: a["address"].as_str().unwrap().parse().unwrap(),
            owner: a["owner"].as_str().unwrap().parse().unwrap(),
            slot,
            local_sequence: 0,
            data: a["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                .collect(),
        })
        .collect();
    let before: Vec<_> = cohort.iter().map(|a| a.data.clone()).collect();
    let mut success = 0;
    let mut mismatch = 0;
    let mut failures = 0;
    for row in controls["rows"].as_array().unwrap() {
        if row["whole_transaction_success"] != true {
            failures += 1;
            continue;
        }
        success += 1;
        let mut bytes = wire::fixture_batch(&[]);
        bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
        bytes.extend(
            STANDARD
                .decode(row["transaction_base64"].as_str().unwrap())
                .unwrap(),
        );
        let tx = wire::decode_batch(&bytes).unwrap().transactions.remove(0);
        let mut plan = Plan::decode(&tx.instructions()[2].data).unwrap();
        // Explicit offline Forced control; does not widen runtime Auto eligibility.
        if let arb_protocol_adapters::router::okx_plan::schema::Dex::DynamicRouteV1(spec) =
            &mut plan.args.routes[0].dex
        {
            spec.mode = arb_protocol_adapters::router::okx_plan::schema::SelectionMode::Auto;
        }
        let output = row["upstream_output_oracle"].as_u64().unwrap();
        let amounts = plan
            .predecessor_buy()
            .unwrap()
            .allocate(Some(output))
            .unwrap();
        assert_eq!(serde_json::json!(amounts), row["amounts"]);
        if let Some(quote) = row["kipseli_selection_quote"].as_u64() {
            if quote != output {
                mismatch += 1;
            }
        }
        let keys = [
            51, 48, 52, 53, 54, 50, 49, 55, 56, 57, 58, 59, 60, 61, 62, 63, 47,
        ]
        .map(|i| outer[i])
        .to_vec();
        let mut data = vec![194, 171, 28, 70, 104, 77, 91, 47];
        data.extend(amounts[1].to_le_bytes());
        data.extend(1_u64.to_le_bytes());
        let intent = compat::decode(&[compat::Instruction {
            program: keys[16],
            accounts: keys,
            data: &data,
        }])
        .unwrap()
        .intent;
        let predicted = intent
            .predict_detailed(&cohort, row["timestamp"].as_i64().unwrap(), 256)
            .unwrap();
        let expected = &row["pump_expected"];
        let ImpactMovement::Pump {
            kind,
            base_amount,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } = predicted.movement
        else {
            panic!("Pump movement");
        };
        assert_eq!(predicted.pool.to_string(), expected["pool"]);
        assert_eq!(format!("{kind:?}"), expected["kind"]);
        assert_eq!(base_amount, expected["base_amount"].as_u64().unwrap());
        assert_eq!(
            predicted.quote_lamports,
            expected["quote_amount"].as_u64().unwrap()
        );
        assert_eq!(
            quote_vault_delta,
            expected["quote_vault_delta"].as_u64().unwrap()
        );
        assert_eq!(pre_base, expected["pre_base"].as_u64().unwrap());
        assert_eq!(pre_quote, expected["pre_quote"].as_u64().unwrap());
        assert_eq!(virtual_quote, expected["virtual_quote"].as_u64().unwrap());
        assert_eq!(
            before,
            cohort.iter().map(|a| a.data.clone()).collect::<Vec<_>>()
        );
    }
    assert_eq!((success, failures, mismatch), (7, 3, 4));
}

#[test]
fn syntax_and_unenabled_evidence_have_distinct_hash_pins() {
    use sha2::{Digest, Sha256};
    let spec: Value =
        serde_json::from_str(include_str!("../../../idl/okx_predecessor_evidence.json")).unwrap();
    assert_eq!(spec["official_idl"], false);
    assert_eq!(spec["runtime_quote_implemented"], false);
    let lock = include_str!("../../../protocol-versions.lock");
    assert!(lock.contains(&format!(
        "idl_sha256 = \"{:x}\"",
        Sha256::digest(include_bytes!("../../../idl/okx_predecessor_evidence.json"))
    )));
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(include_bytes!("../../../idl/okx_router.json"))
        ),
        arb_protocol_adapters::router::okx_plan::schema::IDL_SHA256
    );
    for (i, bytes) in [
        include_bytes!("../../../crates/protocol-adapters/fixtures/okx-predecessor-original.json")
            .as_slice(),
        include_bytes!(
            "../../../crates/protocol-adapters/fixtures/okx-predecessor-controlled.json"
        )
        .as_slice(),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            spec["fixtures"][i]["sha256"],
            format!("{:x}", Sha256::digest(bytes))
        );
    }
}

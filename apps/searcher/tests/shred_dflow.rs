//! Actual public v1 message and independent fixed-SBF balance evidence.
//! Missing pre-execution input proof can never be replaced by executed CPI data.
use arb_contracts::Address;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use sol_arb_searcher::{
    shred::{transaction, view::EntryTransaction, wire},
    swap_observation::{decode_successful_swap_logs, SwapObservation},
};
fn original() -> (EntryTransaction, Vec<Address>) {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/dflow-original.json"
    ))
    .unwrap();
    let r = &f["rows"][0];
    assert!(r.get("meta").is_none());
    let mut bytes = wire::fixture_batch(&[]);
    bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
    bytes.extend(
        STANDARD
            .decode(r["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    (
        wire::decode_batch(&bytes).unwrap().transactions.remove(0),
        r["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().parse().unwrap())
            .collect(),
    )
}
#[test]
fn actual_v1_is_recognized_but_budget_does_not_become_an_exact_input() {
    let (tx, keys) = original();
    assert!(matches!(tx, EntryTransaction::V1(_)));
    assert!(transaction::is_entry_target(&tx));
    let error = transaction::extract_detailed(&tx, &keys).unwrap_err();
    assert_eq!(error.stage, "route-balance-dependent-input");
    assert_eq!(
        error.error,
        arb_protocol_adapters::impact::ImpactError::Unsupported
    );
    // No new early permission can silently turn Unknown into an intent.
    assert!(arb_protocol_adapters::large_trade::RouterProfile::parse("dflow-pump-buy").is_none());
}
#[test]
fn fixed_sbf_controls_prove_different_actual_inputs_for_the_same_declared_budget() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/dflow-balance-controlled.json"
    ))
    .unwrap();
    assert_eq!(f["whole_original_success"], false);
    assert_eq!(f["historical_prestate"], false);
    assert_eq!(f["controls"].as_array().unwrap().len(), 8);
    for row in f["controls"].as_array().unwrap() {
        let logs: Vec<_> = row["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect();
        let actual = decode_successful_swap_logs(
            f["snapshot_context"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            "offline-dflow-clamping",
            &logs,
        )
        .unwrap();
        let pump: Vec<_> = actual
            .iter()
            .filter(|o| matches!(o, SwapObservation::Pump { .. }))
            .collect();
        let [SwapObservation::Pump {
            pool,
            kind,
            quote_amount,
            base_amount,
            pool_quote_reserve_delta,
            ..
        }] = pump.as_slice()
        else {
            panic!("one selected CPI")
        };
        assert_eq!(pool.to_string(), row["actual"]["pool"]);
        assert_eq!(format!("{kind:?}"), "Buy");
        let cap = row["declared_budget"].as_u64().unwrap();
        let balance = row["local_quote_balance"].as_u64().unwrap();
        assert_eq!(*quote_amount, cap.min(balance));
        assert_eq!(*base_amount, row["actual"]["base_amount"]);
        assert_eq!(
            *pool_quote_reserve_delta,
            row["actual"]["quote_vault_delta"]
        );
    }
    assert_eq!(f["ample_balance_components"].as_array().unwrap().len(), 5);
    for r in f["ample_balance_components"].as_array().unwrap() {
        assert_eq!(r["component_only"], true);
        assert_eq!(r["state_unchanged"], true);
    }
}
#[test]
fn current_schema_and_unsupported_boundary_evidence_are_independently_pinned() {
    use sha2::{Digest, Sha256};
    let lock = include_str!("../../../protocol-versions.lock");
    for b in [
        include_bytes!("../../../idl/dflow_router.json").as_slice(),
        include_bytes!("../../../idl/dflow_entry_evidence.json").as_slice(),
    ] {
        assert!(lock.contains(&format!("idl_sha256 = \"{:x}\"", Sha256::digest(b))));
    }
    let schema: Value =
        serde_json::from_slice(include_bytes!("../../../idl/dflow_router.json")).unwrap();
    assert_eq!(
        schema["address"],
        "DF1ow4tspfHX9JwWJsAb9epbkA8hmpSEAtxXy1V27QBH"
    );
    let types = schema["types"].as_array().unwrap();
    let action = types.iter().find(|x| x["name"] == "Action").unwrap();
    for (index, name) in [
        (25, "MeteoraDlmmSwapV2"),
        (31, "DFlowDynamicRouteV1"),
        (50, "SetSponsor"),
        (63, "TransferFeeV2"),
        (82, "PumpFunAmmBuyV2"),
    ] {
        assert_eq!(action["type"]["variants"][index]["name"], name);
    }
    let evidence: Value =
        serde_json::from_slice(include_bytes!("../../../idl/dflow_entry_evidence.json")).unwrap();
    assert_eq!(evidence["official_idl"], false);
    for (file, bytes) in [
        (
            "crates/protocol-adapters/fixtures/dflow-original.json",
            include_bytes!("../../../crates/protocol-adapters/fixtures/dflow-original.json")
                .as_slice(),
        ),
        (
            "crates/protocol-adapters/fixtures/dflow-balance-controlled.json",
            include_bytes!(
                "../../../crates/protocol-adapters/fixtures/dflow-balance-controlled.json"
            )
            .as_slice(),
        ),
    ] {
        let pin = evidence["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["path"] == file)
            .unwrap();
        assert_eq!(pin["sha256"], format!("{:x}", Sha256::digest(bytes)));
    }
}

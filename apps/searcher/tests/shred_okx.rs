//! Original v1 evidence across the wire/input boundary, never an executed feed.
use arb_contracts::Address;
use arb_protocol_adapters::large_trade::RouterProfile;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use sol_arb_searcher::shred::{
    transaction,
    view::{EntryTransaction, TransactionView},
    wire,
};
use solana_message::{compiled_instruction::CompiledInstruction, v0::MessageAddressTableLookup};
use solana_pubkey::Pubkey;
use solana_signature::Signature;
fn original() -> (EntryTransaction, Vec<Address>) {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/okx-split-original.json"
    ))
    .unwrap();
    let r = &f["rows"][0];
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
            .map(|k| k.as_str().unwrap().parse().unwrap())
            .collect(),
    )
}
#[test]
fn actual_okx_v1_is_recognized_and_extracts_selected_pool_without_metadata() {
    let (tx, keys) = original();
    assert!(matches!(tx, EntryTransaction::V1(_)));
    assert!(transaction::is_entry_target(&tx));
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(index, 1);
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::OkxPumpSplitSell)
    );
    assert_eq!(
        intent.pool().to_string(),
        "2XhQqp1vDVxtaa21bPsekQF5gjts9euqRPSZ6Urs41qk"
    );
}

struct ChangedView {
    tx: EntryTransaction,
    instructions: Vec<CompiledInstruction>,
    write: Option<usize>,
    signatures: Vec<Signature>,
}
impl TransactionView for ChangedView {
    fn validate(&self) -> Result<(), arb_protocol_adapters::impact::ImpactError> {
        self.tx.validate()
    }
    fn signatures(&self) -> &[Signature] {
        &self.signatures
    }
    fn keys(&self) -> &[Pubkey] {
        self.tx.keys()
    }
    fn instructions(&self) -> &[CompiledInstruction] {
        &self.instructions
    }
    fn lookups(&self) -> &[MessageAddressTableLookup] {
        self.tx.lookups()
    }
    fn writable(&self, index: usize) -> bool {
        self.write == Some(index) || self.tx.writable(index)
    }
}
#[test]
fn message_signer_shared_mint_and_auxiliary_write_guards_are_preserved() {
    let (tx, keys) = original();
    let instructions = tx.instructions().to_vec();
    let signatures = tx.signatures().to_vec();
    let mut view = ChangedView {
        tx,
        instructions,
        write: None,
        signatures,
    };
    assert!(transaction::extract_detailed(&view, &keys).is_ok());
    let payer = view.instructions[1].accounts[0];
    assert_eq!(payer, 1); // Fee payer and real router user are separate signers.
    view.signatures.truncate(1);
    assert!(transaction::extract_detailed(&view, &keys).is_err());
    view.signatures = view.tx.signatures().to_vec();
    for i in [3, 4, 24, 25, 41, 42, 60, 61, 79, 80, 97, 98] {
        view.write = Some(usize::from(view.instructions[1].accounts[i]));
        assert!(
            transaction::extract_detailed(&view, &keys).is_err(),
            "mint role {i}"
        );
    }
    let (_, intent) = transaction::extract_detailed(&view.tx, &keys).unwrap();
    for dep in intent.prediction_dependencies() {
        view.write = None;
        view.instructions = view.tx.instructions().to_vec();
        let key = keys.iter().position(|k| *k == dep);
        // Fee PDA is an implicit complete-cohort dependency absent from the wire.
        if let Some(key) = key {
            view.write = Some(key);
            view.instructions[4].accounts[0] = u8::try_from(key).unwrap();
            assert!(transaction::extract_detailed(&view, &keys).is_err());
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Keep independent SBF event and full prediction comparison adjacent.
fn fixed_bank_pump_components_match_without_claiming_whole_route_success() {
    assert_fixed_bank_components(include_bytes!(
        "../../../crates/protocol-adapters/fixtures/okx-split-controlled.json"
    ));
}

#[test]
fn renewed_sibling_deployment_preserves_selected_pump_components() {
    let bytes = include_bytes!(
        "../../../crates/protocol-adapters/fixtures/okx-split-renewed-controlled.json"
    );
    let fixture: Value = serde_json::from_slice(bytes).unwrap();
    let spec: Value =
        serde_json::from_str(include_str!("../../../idl/okx_pump_split_supported.json")).unwrap();
    // Preserve every historical pin rather than relabeling its old bank.
    let mut historical = spec["controlled_programs"].clone();
    let sibling = historical
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["program"] == "3TK9D8aoBFYjYZtKCjciPrVrRStsnvo7KmpcJqDavpaU")
        .unwrap();
    sibling["deployment_slot"] = serde_json::json!(469_615_968);
    sibling["code_sha256"] =
        serde_json::json!("ec6853d8e7b9661e913c677c738d02d1ca377191a3093b3f450554b3cbf90c6c");
    assert_eq!(fixture["programs"], historical);
    for row in fixture["rows"].as_array().unwrap() {
        assert_eq!(row["kipseli_invoked"], false);
        assert_eq!(row["state_unchanged"], true);
    }
    assert_fixed_bank_components(bytes);
}

#[test]
fn revalidated_469687506_sibling_preserves_selected_pump_components() {
    let bytes = include_bytes!(
        "../../../crates/protocol-adapters/fixtures/okx-split-revalidated-469687506.json"
    );
    let fixture: Value = serde_json::from_slice(bytes).unwrap();
    let spec: Value =
        serde_json::from_str(include_str!("../../../idl/okx_pump_split_supported.json")).unwrap();
    assert_eq!(fixture["programs"], spec["controlled_programs"]);
    for row in fixture["rows"].as_array().unwrap() {
        assert_eq!(row["kipseli_invoked"], false);
        assert_eq!(row["state_unchanged"], true);
    }
    assert_fixed_bank_components(bytes);
}

#[allow(clippy::too_many_lines)] // Keep independent SBF event and full prediction comparison adjacent.
fn assert_fixed_bank_components(bytes: &[u8]) {
    use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let f: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(f["rows"].as_array().unwrap().len(), 5);
    for r in f["rows"].as_array().unwrap() {
        assert_eq!(r["whole_transaction_success"], false);
        assert_eq!(r["component_only"], true);
        let mut bytes = wire::fixture_batch(&[]);
        bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
        bytes.extend(
            STANDARD
                .decode(r["transaction_base64"].as_str().unwrap())
                .unwrap(),
        );
        let tx = wire::decode_batch(&bytes).unwrap().transactions.remove(0);
        let keys: Vec<Address> = r["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap().parse().unwrap())
            .collect();
        let (_, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
        let snapshots: Vec<_> = r["cohort"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: a["address"].as_str().unwrap().parse().unwrap(),
                owner: a["owner"].as_str().unwrap().parse().unwrap(),
                slot: r["context_slot"].as_u64().unwrap(),
                local_sequence: 0,
                data: a["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                    .collect(),
            })
            .collect();
        let before: Vec<_> = snapshots.iter().map(|a| a.data.clone()).collect();
        let predicted = intent
            .predict_detailed(&snapshots, r["timestamp"].as_i64().unwrap(), 256)
            .unwrap();
        let logs: Vec<_> = r["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect();
        let actual = decode_successful_swap_logs(
            r["context_slot"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            "offline-okx-component",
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
            base_amount,
            quote_amount,
            pool_quote_reserve_delta,
            pool_base_token_reserves,
            pool_quote_token_reserves,
            virtual_quote_reserves,
            ..
        }] = pump.as_slice()
        else {
            panic!("one successful Pump component")
        };
        let ImpactMovement::Pump {
            kind: p_kind,
            base_amount: p_base,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } = predicted.movement
        else {
            panic!("Pump prediction")
        };
        assert_eq!(predicted.pool, *pool);
        assert_eq!(p_kind, *kind);
        assert_eq!(p_base, *base_amount);
        assert_eq!(predicted.quote_lamports, *quote_amount);
        assert_eq!(quote_vault_delta, *pool_quote_reserve_delta);
        assert_eq!(pre_base, *pool_base_token_reserves);
        assert_eq!(pre_quote, *pool_quote_token_reserves);
        assert_eq!(Some(i128::from(virtual_quote)), *virtual_quote_reserves);
        assert_eq!(
            snapshots.iter().map(|a| a.data.clone()).collect::<Vec<_>>(),
            before
        );
        let mut incomplete = snapshots.clone();
        incomplete.pop();
        assert!(intent
            .predict_detailed(&incomplete, r["timestamp"].as_i64().unwrap(), 256)
            .is_err());
    }
}

#[test]
fn onchain_schema_and_local_scope_evidence_have_separate_hash_pins() {
    use sha2::{Digest, Sha256};
    let lock = include_str!("../../../protocol-versions.lock");
    for bytes in [
        include_bytes!("../../../idl/okx_router.json").as_slice(),
        include_bytes!("../../../idl/okx_pump_split_supported.json").as_slice(),
    ] {
        assert!(lock.contains(&format!("idl_sha256 = \"{:x}\"", Sha256::digest(bytes))));
    }
    let schema: Value =
        serde_json::from_slice(include_bytes!("../../../idl/okx_router.json")).unwrap();
    assert_eq!(
        schema["address"],
        "proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u"
    );
    let ix = schema["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "swap_tob")
        .unwrap();
    assert_eq!(
        ix["discriminator"],
        serde_json::json!([170, 41, 85, 177, 132, 80, 31, 53])
    );
    assert_eq!(ix["accounts"].as_array().unwrap().len(), 16);
    let ty = |name: &str| {
        schema["types"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()["type"]
            .clone()
    };
    let dex = ty("Dex");
    for (tag, name) in [
        (46, "MeteoraDlmmSwap2"),
        (146, "PumpswapSellV2"),
        (126, "DynamicRouteV1"),
    ] {
        assert_eq!(dex["variants"][tag]["name"], name);
    }
    let candidate = ty("DynamicCandidate");
    assert_eq!(candidate["variants"][19]["name"], "Kipseli");
    assert_eq!(candidate["variants"][10]["name"], "BisonFiWithSig");
    assert_eq!(
        ty("Route")["fields"],
        serde_json::json!([{"name":"dex","type":{"defined":{"name":"Dex"}}},{"name":"weight","type":"u16"},{"name":"index","type":"u8"}])
    );
    assert_eq!(
        ty("SwapArgs")["fields"],
        serde_json::json!([{"name":"order_id","type":"u64"},{"name":"amount_in","type":"u64"},{"name":"expect_amount_out","type":"u64"},{"name":"slippage","type":"u16"},{"name":"routes","type":{"vec":{"defined":{"name":"Route"}}}}])
    );
    let spec: Value =
        serde_json::from_slice(include_bytes!("../../../idl/okx_pump_split_supported.json"))
            .unwrap();
    assert_eq!(spec["official_idl"], false);
    for (i, bytes) in [
        include_bytes!("../../../crates/protocol-adapters/fixtures/okx-split-original.json")
            .as_slice(),
        include_bytes!("../../../crates/protocol-adapters/fixtures/okx-split-controlled.json")
            .as_slice(),
        include_bytes!(
            "../../../crates/protocol-adapters/fixtures/okx-split-renewed-controlled.json"
        )
        .as_slice(),
        include_bytes!(
            "../../../crates/protocol-adapters/fixtures/okx-split-revalidated-469687506.json"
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

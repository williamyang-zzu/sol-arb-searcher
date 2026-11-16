//! Pump App limit-order input and fixed-SBF component evidence. No network/wallet.
use arb_protocol_adapters::{impact::ImpactMovement, large_trade::RouterProfile, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sol_arb_searcher::{
    shred::{
        transaction,
        view::{EntryTransaction, TransactionView},
        wire,
    },
    swap_observation::{decode_successful_swap_logs, SwapObservation},
};

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/pump-limit-original.json"
    ))
    .unwrap()
}
fn decode(row: &Value) -> EntryTransaction {
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1u64.to_le_bytes());
    batch.extend(
        STANDARD
            .decode(row["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    wire::decode_batch(&batch).unwrap().transactions.remove(0)
}

#[test]
fn burst_nine_native_v1_now_reaches_the_independent_limit_profile() {
    let f = fixture();
    let row = &f["original"];
    let tx = decode(row);
    assert!(matches!(tx, EntryTransaction::V1(_)));
    assert!(transaction::is_entry_target(&tx));
    assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
    assert_eq!(row["slot"], 469_745_863u64);
    let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(index, 1);
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::PumpAppLimitSell)
    );
    assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
    let actual = &f["executed_pump_evidence"][0];
    let data = bs58::decode(actual["data_base58"].as_str().unwrap())
        .into_vec()
        .unwrap();
    assert_eq!(data.len(), 24);
    assert_eq!(
        u64::from_le_bytes(data[8..16].try_into().unwrap()),
        row["expected"]["pump_input"].as_u64().unwrap()
    );
    assert_eq!(actual["accounts"][0], row["expected"]["pool"]);
    assert_eq!(actual["stack_height"], 3);
    let dependencies = intent.prediction_dependencies();
    assert_eq!(dependencies.len(), 6);
    // No trader order, authority, keeper, source balance or unrelated DEX state
    // may be pulled into an event-time cohort.
    for i in [0, 1, 4, 5, 6, 8, 10, 11, 12, 50, 71] {
        let unrelated = row["instructions"][1]["accounts"][i]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!(!dependencies.contains(&unrelated));
    }
}

#[test]
fn local_order_creation_is_the_exact_public_instruction_not_guessed_state() {
    let f = fixture();
    let normalized = &f["local_creation_instruction"];
    let creation = &f["order_creation"];
    assert!(creation["meta"]["err"].is_null());
    assert_eq!(creation["slot"], f["original"]["slot"]);
    let ix = creation["transaction"]["message"]["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|ix| ix["programId"] == normalized["program"])
        .unwrap();
    let data = bs58::decode(ix["data"].as_str().unwrap())
        .into_vec()
        .unwrap();
    assert_eq!(serde_json::json!(data), normalized["data"]);
    assert_eq!(ix["accounts"], normalized["accounts"]);
    let keys = creation["transaction"]["message"]["accountKeys"]
        .as_array()
        .unwrap();
    for (i, key) in normalized["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let original = keys.iter().find(|k| k["pubkey"] == *key).unwrap();
        assert_eq!(original["signer"], normalized["signer"][i]);
        assert_eq!(original["writable"], normalized["writable"][i]);
    }
}

struct Changed<'a> {
    tx: &'a EntryTransaction,
    instructions: Vec<solana_message::compiled_instruction::CompiledInstruction>,
    flags: Vec<bool>,
}
impl TransactionView for Changed<'_> {
    fn validate(&self) -> Result<(), arb_protocol_adapters::impact::ImpactError> {
        self.tx.validate()
    }
    fn signatures(&self) -> &[solana_signature::Signature] {
        self.tx.signatures()
    }
    fn keys(&self) -> &[solana_pubkey::Pubkey] {
        self.tx.keys()
    }
    fn instructions(&self) -> &[solana_message::compiled_instruction::CompiledInstruction] {
        &self.instructions
    }
    fn lookups(&self) -> &[solana_message::v0::MessageAddressTableLookup] {
        self.tx.lookups()
    }
    fn writable(&self, index: usize) -> bool {
        self.flags[index]
    }
}

#[test]
fn keeper_signature_shared_mints_and_auxiliary_pricing_write_guards_remain_closed() {
    let f = fixture();
    let tx = decode(&f["original"]);
    let keys = transaction::resolve_keys(&tx, 469_745_863, &[]).unwrap();
    let flags: Vec<_> = (0..keys.len()).map(|i| tx.writable(i)).collect();
    for pos in [2, 3, 7, 9, 21, 22, 33, 34, 56, 57, 81, 83] {
        let mut changed = Changed {
            tx: &tx,
            instructions: tx.instructions().to_vec(),
            flags: flags.clone(),
        };
        changed.flags[usize::from(changed.instructions[1].accounts[pos])] = true;
        assert!(
            transaction::extract_detailed(&changed, &keys).is_err(),
            "mint {pos}"
        );
    }
    let mut changed = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags: flags.clone(),
    };
    changed.flags[usize::from(changed.instructions[1].accounts[0])] = false;
    assert!(transaction::extract_detailed(&changed, &keys).is_err());
    let mut changed = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags,
    };
    let pool = changed.instructions[1].accounts[30];
    // Existing System transfer is allowed only while its writable roles are
    // disjoint from the target pricing cohort.
    changed.instructions[2].accounts[1] = pool;
    assert!(transaction::extract_detailed(&changed, &keys).is_err());
}

#[test]
#[allow(clippy::too_many_lines)] // Independent event decoder, unchanged predictor and full outcomes stay adjacent.
fn six_same_bank_pump_components_match_exactly_while_whole_routes_stay_failed() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/pump-limit-controlled.json"
    ))
    .unwrap();
    assert_eq!(f["component_only"], true);
    assert_eq!(f["whole_route_success"], false);
    assert_eq!(f["rows"].as_array().unwrap().len(), 6);
    let original = fixture();
    for row in f["rows"].as_array().unwrap() {
        if row["original_message_unchanged"] == true {
            assert_eq!(
                row["transaction_base64"],
                original["original"]["transaction_base64"]
            );
        }
        let tx = decode(row);
        let slot = row["context_slot"].as_u64().unwrap();
        let keys = transaction::resolve_keys(&tx, slot, &[]).unwrap();
        let (_, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
        assert_eq!(
            intent.router_profile(),
            Some(RouterProfile::PumpAppLimitSell)
        );
        let accounts: Vec<_> = row["cohort"]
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
                    .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
                    .collect(),
            })
            .collect();
        let p = intent
            .predict_detailed(&accounts, row["timestamp"].as_i64().unwrap(), 256)
            .unwrap();
        let logs: Vec<_> = row["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect();
        let events = decode_successful_swap_logs(
            slot,
            0,
            std::time::Instant::now(),
            "local-component-not-complete-success",
            &logs,
        )
        .unwrap();
        let actual: Vec<_> = events.iter().filter(|e| e.pool() == p.pool).collect();
        assert_eq!(actual.len(), 1);
        let SwapObservation::Pump {
            kind,
            base_amount,
            quote_amount,
            pool_quote_reserve_delta,
            pool_base_token_reserves,
            pool_quote_token_reserves,
            virtual_quote_reserves,
            ..
        } = actual[0]
        else {
            panic!("Pump")
        };
        let ImpactMovement::Pump {
            kind: p_kind,
            base_amount: p_base,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } = p.movement
        else {
            panic!("Pump")
        };
        assert_eq!(
            (
                *kind,
                *base_amount,
                *quote_amount,
                *pool_quote_reserve_delta,
                *pool_base_token_reserves,
                *pool_quote_token_reserves,
                *virtual_quote_reserves
            ),
            (
                p_kind,
                p_base,
                p.quote_lamports,
                quote_vault_delta,
                pre_base,
                pre_quote,
                Some(i128::from(virtual_quote))
            )
        );
        assert_eq!(p_base, row["amount"].as_u64().unwrap() * 7300 / 10_000);
        assert_eq!(row["component_only"], true);
        assert_eq!(row["whole_transaction_success"], false);
        assert!(row["whole_transaction_error"]
            .as_str()
            .unwrap()
            .contains("Custom(5)"));
        assert!(logs.iter().any(|l|l == "Program ZERor4xhbUycZ6gb9ntrhqscUcZmAbQDjEAtCf4hbZY failed: custom program error: 0x5"));
    }
    let rejected = f["rejected_before_pump"].as_array().unwrap();
    assert_eq!(rejected.len(), 2);
    for row in rejected {
        assert_eq!(row["success"], false);
        assert_eq!(row["state_unchanged"], true);
        assert!(row["error"].as_str().unwrap().contains("6024"));
        assert!(!row["logs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().is_some_and(
                |s| s.starts_with("Program pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA invoke")
            )));
    }
}

#[test]
fn limit_profile_spec_and_all_original_control_evidence_are_hash_pinned() {
    let bytes = include_bytes!("../../../idl/pump_app_limit_supported.json");
    let spec: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(spec["official_idl"], false);
    assert_eq!(spec["whole_route_success"], false);
    let fee = &spec["fee_account"];
    let data = STANDARD
        .decode(fee["data_base64"].as_str().unwrap())
        .unwrap();
    let mint = solana_pubkey::Pubkey::new_from_array(data[..32].try_into().unwrap());
    let owner = solana_pubkey::Pubkey::new_from_array(data[32..64].try_into().unwrap());
    let token: solana_pubkey::Pubkey = fee["owner"].as_str().unwrap().parse().unwrap();
    let ata = solana_pubkey::Pubkey::find_program_address(
        &[owner.as_ref(), token.as_ref(), mint.as_ref()],
        &"ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
            .parse()
            .unwrap(),
    )
    .0;
    assert_eq!(
        mint.to_string(),
        "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"
    );
    assert_eq!(owner.to_string(), fee["authority"]);
    assert_eq!(fee["canonical_ata"], false);
    assert_eq!(ata.to_string(), fee["canonical_ata_for_captured_authority"]);
    assert_ne!(ata.to_string(), fee["address"]);
    assert_eq!(data[108], 1);
    assert_eq!(spec["controlled_programs"].as_array().unwrap().len(), 9);
    assert!(include_str!("../../../protocol-versions.lock")
        .contains(&format!("{:x}", Sha256::digest(bytes))));
    for (name, bytes) in [
        (
            "crates/protocol-adapters/fixtures/pump-limit-original.json",
            include_bytes!("../../../crates/protocol-adapters/fixtures/pump-limit-original.json")
                .as_slice(),
        ),
        (
            "crates/protocol-adapters/fixtures/pump-limit-controlled.json",
            include_bytes!("../../../crates/protocol-adapters/fixtures/pump-limit-controlled.json")
                .as_slice(),
        ),
    ] {
        let pin = spec["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["path"] == name)
            .unwrap();
        assert_eq!(pin["sha256"], format!("{:x}", Sha256::digest(bytes)));
    }
}

//! Original native Axiom v1 and full same-bank execution parity. No network/wallet.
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
        "../../../crates/protocol-adapters/fixtures/axiom-extended-original.json"
    ))
    .unwrap()
}
fn decode(row: &Value) -> EntryTransaction {
    let mut b = wire::fixture_batch(&[]);
    b[48..56].copy_from_slice(&1u64.to_le_bytes());
    b.extend(
        STANDARD
            .decode(row["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    wire::decode_batch(&b).unwrap().transactions.remove(0)
}
#[test]
fn original_burst_eight_v1_has_exact_pool_input_and_independent_profile() {
    let f = fixture();
    let row = &f["original"];
    let tx = decode(row);
    assert!(matches!(tx, EntryTransaction::V1(_)));
    assert!(transaction::is_entry_target(&tx));
    assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
    let keys = transaction::resolve_keys(&tx, 469_745_005, &[]).unwrap();
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(index, 1);
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::AxiomPumpExtendedBuy)
    );
    assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
    let cpi = &row["executed_pump_instructions"][0];
    let bytes = bs58::decode(cpi["data"].as_str().unwrap())
        .into_vec()
        .unwrap();
    assert_eq!(bytes.len(), 24);
    assert_eq!(
        u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
        12_870_000_000
    );
    let deps = intent.prediction_dependencies();
    assert_eq!(deps.len(), 6);
    for pos in [0, 1, 2, 11, 12, 18, 20, 27, 28, 29, 30] {
        assert!(!deps.contains(
            &row["instructions"][1]["accounts"][pos]
                .as_str()
                .unwrap()
                .parse()
                .unwrap()
        ));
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
fn actual_wallet_signer_readonly_mints_and_all_message_pricing_writes_are_guarded() {
    let f = fixture();
    let tx = decode(&f["original"]);
    let keys = transaction::resolve_keys(&tx, 469_745_005, &[]).unwrap();
    let flags: Vec<_> = (0..keys.len()).map(|i| tx.writable(i)).collect();
    for pos in [9, 10] {
        let mut t = Changed {
            tx: &tx,
            instructions: tx.instructions().to_vec(),
            flags: flags.clone(),
        };
        t.flags[usize::from(t.instructions[1].accounts[pos])] = true;
        assert!(transaction::extract_detailed(&t, &keys).is_err());
    }
    let mut t = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags: flags.clone(),
    };
    t.flags[usize::from(t.instructions[1].accounts[1])] = false;
    assert!(transaction::extract_detailed(&t, &keys).is_err());
    let mut t = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags,
    };
    t.instructions[2].accounts[1] = t.instructions[1].accounts[6];
    assert!(transaction::extract_detailed(&t, &keys).is_err());
}

#[test]
#[allow(clippy::too_many_lines)]
fn six_complete_fixed_sbf_executions_match_unchanged_predictor_and_executed_decoder() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-extended-controlled.json"
    ))
    .unwrap();
    assert_eq!(f["rows"].as_array().unwrap().len(), 6);
    for row in f["rows"].as_array().unwrap() {
        let tx = decode(row);
        let slot = row["context_slot"].as_u64().unwrap();
        let keys = transaction::resolve_keys(&tx, slot, &[]).unwrap();
        let (_, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
        assert_eq!(
            intent.router_profile(),
            Some(RouterProfile::AxiomPumpExtendedBuy)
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

        assert_eq!(row["whole_transaction_success"], true);
        assert_eq!(row["actual_forwarded_input"], row["amount"]);
        let input = row["amount"].as_u64().unwrap();
        assert_eq!(intent.nominal(&accounts).unwrap().quote_lamports, input);
        let emitted: Vec<_> = logs
            .iter()
            .filter_map(|l| l.strip_prefix("Program data: "))
            .filter_map(|b| STANDARD.decode(b).ok())
            .filter(|b| b.get(..8) == Some(&arb_protocol_adapters::pump::BUY_EVENT_DISCRIMINATOR))
            .collect();
        assert_eq!(emitted.len(), 1);
        assert_eq!(
            u64::from_le_bytes(emitted[0][24..32].try_into().unwrap()),
            input
        );
    }
}

#[test]
fn evidence_is_nonofficial_hash_pinned_and_flag_controls_do_not_broaden_admission() {
    let bytes = include_bytes!("../../../idl/axiom_extended_buy_supported.json");
    let spec: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(spec["official_idl"], false);
    assert_eq!(spec["activation_default"], false);
    assert!(include_str!("../../../protocol-versions.lock")
        .contains(&format!("{:x}", Sha256::digest(bytes))));
    for (name, bytes) in [
        (
            "axiom-extended-original.json",
            include_bytes!(
                "../../../crates/protocol-adapters/fixtures/axiom-extended-original.json"
            )
            .as_slice(),
        ),
        (
            "axiom-extended-controlled.json",
            include_bytes!(
                "../../../crates/protocol-adapters/fixtures/axiom-extended-controlled.json"
            )
            .as_slice(),
        ),
        (
            "axiom-extended-flags.json",
            include_bytes!("../../../crates/protocol-adapters/fixtures/axiom-extended-flags.json")
                .as_slice(),
        ),
    ] {
        let path = format!("crates/protocol-adapters/fixtures/{name}");
        let f = spec["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == path)
            .unwrap();
        assert_eq!(f["sha256"], format!("{:x}", Sha256::digest(bytes)));
    }
    let flags: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-extended-flags.json"
    ))
    .unwrap();
    for c in flags["rows"].as_array().unwrap() {
        let row = serde_json::json!({"transaction_base64":c["native_transaction_base64"]});
        let tx = decode(&row);
        let keys = transaction::resolve_keys(&tx, 469_745_005, &[]).unwrap();
        let result = transaction::extract_detailed(&tx, &keys);
        if c["scenario"] == "original-input-and-reference" {
            assert!(result.is_ok());
        } else {
            assert!(result.is_err());
        }
        assert_eq!(c["state_unchanged"], true);
    }
    assert_eq!(flags["rows"][1]["whole_transaction_success"], false);
    assert!(flags["rows"][1]["error"]
        .as_str()
        .unwrap()
        .contains("PrivilegeEscalation"));
    assert_eq!(
        flags["rows"][0]["sol_distribution_deltas"]["28"],
        29_250_000
    );
    assert_eq!(flags["rows"][2]["sol_distribution_deltas"]["28"], 0);
    assert_eq!(
        flags["rows"][3]["sol_distribution_deltas"]["28"],
        29_737_500
    );
}

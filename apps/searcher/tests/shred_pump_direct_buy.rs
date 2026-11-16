//! Burst7 original direct compact buy: production extraction and fixed-SBF parity.
use arb_protocol_adapters::{
    impact::{ImpactError, ImpactMovement},
    large_trade::RouterProfile,
    AccountSnapshot,
};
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
use solana_message::{Message, VersionedMessage};
use solana_transaction::versioned::VersionedTransaction;

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/pump-direct-buy-original.json"
    ))
    .unwrap()
}
fn decode(row: &Value) -> EntryTransaction {
    let mut bytes = wire::fixture_batch(&[]);
    bytes[48..56].copy_from_slice(&1u64.to_le_bytes());
    bytes.extend(
        STANDARD
            .decode(row["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    wire::decode_batch(&bytes).unwrap().transactions.remove(0)
}
#[test]
fn original_burst_seven_legacy_direct_buy_now_extracts_exact_pool_and_budget() {
    let f = fixture();
    let row = &f["original"];
    let tx = decode(row);
    assert!(matches!(tx, EntryTransaction::LegacyOrV0(_)));
    assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
    assert!(transaction::is_entry_target(&tx));
    assert!(tx.lookups().is_empty());
    let keys = transaction::resolve_keys(&tx, 469_744_944, &[]).unwrap();
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(index, 6);
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::PumpBuyExactQuoteV2)
    );
    assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
    assert_eq!(intent.prediction_dependencies().len(), 6);
    for pos in [1, 4, 5, 6, 9, 10, 11, 12, 14, 15, 16] {
        assert!(!intent
            .prediction_dependencies()
            .contains(&keys[usize::from(tx.instructions()[6].accounts[pos])]));
    }
}
struct Changed<'a> {
    tx: &'a EntryTransaction,
    instructions: Vec<solana_message::compiled_instruction::CompiledInstruction>,
    flags: Vec<bool>,
}
impl TransactionView for Changed<'_> {
    fn validate(&self) -> Result<(), ImpactError> {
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
    fn writable(&self, i: usize) -> bool {
        self.flags[i]
    }
}
#[test]
fn complete_message_preserves_readonly_mints_auxiliary_write_and_single_swap_guards() {
    let f = fixture();
    let tx = decode(&f["original"]);
    let keys = transaction::resolve_keys(&tx, 469_744_944, &[]).unwrap();
    let flags: Vec<_> = (0..keys.len()).map(|i| tx.writable(i)).collect();
    for pos in [3, 4] {
        let mut t = Changed {
            tx: &tx,
            instructions: tx.instructions().to_vec(),
            flags: flags.clone(),
        };
        t.flags[usize::from(t.instructions[6].accounts[pos])] = true;
        assert!(transaction::extract_detailed(&t, &keys).is_err());
    }
    let mut t = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags: flags.clone(),
    };
    t.instructions[8].accounts[1] = t.instructions[6].accounts[0];
    assert!(transaction::extract_detailed(&t, &keys).is_err());
    let mut t = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags,
    };
    t.instructions.push(t.instructions[6].clone());
    assert!(transaction::extract_detailed(&t, &keys).is_err());
}
#[test]
fn writable_original_user_without_a_signature_cannot_authorize_prediction() {
    use solana_instruction::{AccountMeta, Instruction};
    use solana_pubkey::Pubkey;
    let f = fixture();
    let tx = decode(&f["original"]);
    let new_payer = Pubkey::new_from_array([199; 32]);
    let ixs: Vec<_> = tx
        .instructions()
        .iter()
        .map(|ix| Instruction {
            program_id: tx.keys()[usize::from(ix.program_id_index)],
            data: ix.data.clone(),
            accounts: ix
                .accounts
                .iter()
                .map(|i| {
                    let key = tx.keys()[usize::from(*i)];
                    if tx.writable(usize::from(*i)) {
                        AccountMeta::new(key, false)
                    } else {
                        AccountMeta::new_readonly(key, false)
                    }
                })
                .collect(),
        })
        .collect();
    let changed = VersionedTransaction {
        signatures: vec![solana_signature::Signature::from([93; 64])],
        message: VersionedMessage::Legacy(Message::new(&ixs, Some(&new_payer))),
    };
    let keys = transaction::resolve_keys(&changed, 469_744_944, &[]).unwrap();
    let e = transaction::extract_detailed(&changed, &keys).unwrap_err();
    assert_eq!(e.stage, "route-envelope-unsupported");
}
fn controlled() -> Value {
    serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/pump-direct-buy-controlled.json"
    ))
    .unwrap()
}
fn cohort(row: &Value) -> Vec<AccountSnapshot> {
    row["cohort"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| AccountSnapshot {
            address: a["address"].as_str().unwrap().parse().unwrap(),
            owner: a["owner"].as_str().unwrap().parse().unwrap(),
            slot: row["context_slot"].as_u64().unwrap(),
            local_sequence: 0,
            data: a["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
                .collect(),
        })
        .collect()
}
#[test]
fn original_minimum_output_and_missing_cohort_remain_fail_closed() {
    let f = controlled();
    let row = &f["rows"][0];
    let tx = decode(row);
    let keys = transaction::resolve_keys(&tx, row["context_slot"].as_u64().unwrap(), &[]).unwrap();
    let state = cohort(row);
    let mut t = Changed {
        tx: &tx,
        instructions: tx.instructions().to_vec(),
        flags: (0..keys.len()).map(|i| tx.writable(i)).collect(),
    };
    t.instructions[6].data[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
    let (_, intent) = transaction::extract_detailed(&t, &keys).unwrap();
    assert!(intent
        .predict_detailed(&state, row["timestamp"].as_i64().unwrap(), 256)
        .is_err());
    let (_, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    let dep = intent.prediction_dependencies()[0];
    let missing: Vec<_> = state.into_iter().filter(|a| a.address != dep).collect();
    assert!(intent
        .predict_detailed(&missing, row["timestamp"].as_i64().unwrap(), 256)
        .is_err());
}
#[test]
fn profile_spec_and_fixtures_are_hash_pinned_without_changing_official_schema() {
    let raw = include_bytes!("../../../idl/pump_buy_exact_quote_v2_supported.json");
    let s: Value = serde_json::from_slice(raw).unwrap();
    assert_eq!(s["activation_default"], false);
    assert_eq!(s["official_idl"], false);
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(include_bytes!("../../../idl/pump_amm_entry_v2.json"))
        ),
        s["official_schema_sha256"]
    );
    for (i, bytes) in [
        include_bytes!("../../../crates/protocol-adapters/fixtures/pump-direct-buy-original.json")
            .as_slice(),
        include_bytes!(
            "../../../crates/protocol-adapters/fixtures/pump-direct-buy-controlled.json"
        )
        .as_slice(),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            format!("{:x}", Sha256::digest(bytes)),
            s["fixtures"][i]["sha256"]
        );
    }
    assert!(include_str!("../../../protocol-versions.lock")
        .contains(&format!("idl_sha256 = \"{:x}\"", Sha256::digest(raw))));
}
#[test]
#[allow(clippy::too_many_lines)]
fn six_complete_fixed_sbf_executions_match_unchanged_predictor_and_executed_decoder() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/pump-direct-buy-controlled.json"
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
            Some(RouterProfile::PumpBuyExactQuoteV2)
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
            "local-complete-compact-buy",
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

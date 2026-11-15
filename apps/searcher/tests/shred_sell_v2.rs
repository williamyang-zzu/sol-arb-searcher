//! Original-wire and fixed-deployment proof, never historical prestate inference.
use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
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

fn original(row: &Value) -> EntryTransaction {
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
    batch.extend(
        STANDARD
            .decode(row["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    wire::decode_batch(&batch).unwrap().transactions.remove(0)
}
fn keys(row: &Value) -> Vec<arb_contracts::Address> {
    row["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn three_original_messages_preserve_signature_pool_and_input() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/sell-v2-originals.json"
    ))
    .unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
        assert!(transaction::is_entry_target(&tx));
        let (index, intent) = transaction::extract_detailed(&tx, &keys(row)).unwrap();
        assert_eq!(index, if row["sample"] == 2 { 1 } else { 3 });
        assert_eq!(
            intent.router_profile().unwrap().as_str(),
            row["expected"]["profile"]
        );
        assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
    }
}

#[test]
fn direct_sell_v2_also_crosses_the_official_v0_wire_boundary() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/sell-v2-originals.json"
    ))
    .unwrap();
    // Unsigned counterfactual: preserve instruction/account roles while changing
    // the envelope version. Retained signatures no longer authenticate it.
    for row in fixture["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["sample"] != 2)
    {
        let EntryTransaction::LegacyOrV0(mut tx) = original(row) else {
            panic!("legacy original")
        };
        let solana_message::VersionedMessage::Legacy(m) = tx.message else {
            panic!("legacy")
        };
        tx.message = solana_message::VersionedMessage::V0(solana_message::v0::Message {
            header: m.header,
            account_keys: m.account_keys,
            recent_blockhash: m.recent_blockhash,
            instructions: m.instructions,
            address_table_lookups: vec![],
        });
        let batch = wire::decode_batch(&wire::fixture_batch(&[tx])).unwrap();
        assert_eq!(batch.counters.v0_transactions, 1);
        let v0 = &batch.transactions[0];
        let resolved = transaction::resolve_keys(v0, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let (_, intent) = transaction::extract_detailed(v0, &resolved).unwrap();
        assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
        assert_eq!(intent.router_profile().unwrap().as_str(), "pump-sell-v2");
    }
}

#[test]
fn nine_same_bank_successes_match_all_amounts_and_output_fee_rounding() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/sell-v2-controlled.json"
    ))
    .unwrap();
    let originals: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/sell-v2-originals.json"
    ))
    .unwrap();
    same_bank_rows(&fixture, &originals, 9, false);
}

#[test]
fn isolated_pump_leg_matches_three_component_executions_without_claiming_whole_success() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/isolated-buy-controlled.json"
    ))
    .unwrap();
    let originals: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/isolated-buy-original.json"
    ))
    .unwrap();
    same_bank_rows(&fixture, &originals, 3, true);
}

#[allow(clippy::too_many_lines)] // One original message/cohort/unchanged execution-oracle identity.
fn same_bank_rows(fixture: &Value, originals: &Value, count: usize, component: bool) {
    let rows = fixture["rows"].as_array().unwrap();
    assert_eq!(rows.len(), count);
    assert_eq!(
        rows.iter()
            .filter(|r| r["original_message_unchanged"] == true)
            .count(),
        1
    );
    for row in rows {
        assert_eq!(
            row["whole_transaction_success"],
            if component {
                Value::Null
            } else {
                Value::Bool(true)
            }
        );
        assert_eq!(row["component_only"], component);
        if row["original_message_unchanged"] == true {
            let source = originals["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["signature"] == row["original_signature"])
                .unwrap();
            assert_eq!(source["transaction_base64"], row["transaction_base64"]);
        }
        let tx = original(row);
        let (selected, intent) = transaction::extract_detailed(&tx, &keys(row)).unwrap();
        if component {
            let mut execution = row.clone();
            execution["transaction_base64"] = row["execution_transaction_base64"].clone();
            let actual = original(&execution);
            let ix = &tx.instructions()[usize::try_from(selected).unwrap()];
            let e = &actual.instructions()[0];
            assert_eq!(ix.data, e.data);
            let source_keys = keys(row);
            assert_eq!(
                ix.accounts
                    .iter()
                    .map(|i| source_keys[usize::from(*i)])
                    .collect::<Vec<_>>(),
                e.accounts
                    .iter()
                    .map(|i| arb_contracts::Address::new(actual.keys()[usize::from(*i)].to_bytes()))
                    .collect::<Vec<_>>()
            );
        }
        let cohort: Vec<_> = row["cohort"]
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
                    .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                    .collect(),
            })
            .collect();
        let p = intent
            .predict_detailed(&cohort, row["timestamp"].as_i64().unwrap(), 256)
            .unwrap();
        let logs: Vec<_> = row["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect();
        let events = decode_successful_swap_logs(
            row["context_slot"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            "sell-v2-fixed-bank",
            &logs,
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        let SwapObservation::Pump {
            pool,
            kind,
            base_amount,
            quote_amount,
            pool_quote_reserve_delta,
            pool_base_token_reserves,
            pool_quote_token_reserves,
            virtual_quote_reserves,
            ..
        } = &events[0]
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
                *pool,
                *kind,
                *base_amount,
                *quote_amount,
                *pool_quote_reserve_delta,
                *pool_base_token_reserves,
                *pool_quote_token_reserves
            ),
            (
                p.pool,
                p_kind,
                p_base,
                p.quote_lamports,
                quote_vault_delta,
                pre_base,
                pre_quote
            )
        );
        assert_eq!(*virtual_quote_reserves, Some(i128::from(virtual_quote)));
        for missing in 0..cohort.len() {
            let mut incomplete = cohort.clone();
            incomplete.remove(missing);
            assert!(intent
                .predict_detailed(&incomplete, row["timestamp"].as_i64().unwrap(), 256)
                .is_err());
        }
        if row["output_fee_proof"].is_object() {
            let proof = &row["output_fee_proof"];
            let before = STANDARD
                .decode(proof["before_data_base64"].as_str().unwrap())
                .unwrap();
            let after = STANDARD
                .decode(proof["after_data_base64"].as_str().unwrap())
                .unwrap();
            let amount = |d: &[u8]| u64::from_le_bytes(d[64..72].try_into().unwrap());
            assert_eq!(
                &before[..32],
                &"So11111111111111111111111111111111111111112"
                    .parse::<solana_pubkey::Pubkey>()
                    .unwrap()
                    .to_bytes()
            );
            assert_eq!(&before[..64], &after[..64]);
            let token: solana_pubkey::Pubkey = proof["owner"].as_str().unwrap().parse().unwrap();
            let associated: solana_pubkey::Pubkey = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap();
            let canonical = solana_pubkey::Pubkey::find_program_address(
                &[&before[32..64], token.as_ref(), &before[..32]],
                &associated,
            )
            .0;
            assert_eq!(canonical.to_string(), proof["account"]);
            assert_eq!(
                u128::from(amount(&after) - amount(&before)),
                u128::from(*quote_amount) * u128::from(proof["bps"].as_u64().unwrap()) / 10_000
            );
        }
    }
}

#[test]
fn schemas_and_same_bank_evidence_are_hash_pinned_separately() {
    let lock = include_str!("../../../protocol-versions.lock");
    for bytes in [
        include_bytes!("../../../idl/pump_amm_entry_v2.json").as_slice(),
        include_bytes!("../../../idl/sell_v2_supported.json").as_slice(),
        include_bytes!("../../../idl/isolated_buy_supported.json").as_slice(),
    ] {
        assert!(lock.contains(&format!("idl_sha256 = \"{:x}\"", Sha256::digest(bytes))));
    }
    let isolated: Value =
        serde_json::from_slice(include_bytes!("../../../idl/isolated_buy_supported.json")).unwrap();
    for (index, bytes) in [
        include_bytes!("../../../crates/protocol-adapters/fixtures/isolated-buy-original.json")
            .as_slice(),
        include_bytes!("../../../crates/protocol-adapters/fixtures/isolated-buy-controlled.json")
            .as_slice(),
        include_bytes!("../../../crates/protocol-adapters/fixtures/dynamic-route-unsupported.json")
            .as_slice(),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            isolated["fixtures"][index]["sha256"],
            format!("{:x}", Sha256::digest(bytes))
        );
    }
    let schema: Value =
        serde_json::from_slice(include_bytes!("../../../idl/pump_amm_entry_v2.json")).unwrap();
    let ix = schema["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "sell_v2")
        .unwrap();
    assert_eq!(
        ix["discriminator"],
        serde_json::json!([93, 246, 130, 60, 231, 233, 64, 178])
    );
    let names: Vec<_> = ix["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "pool",
            "user",
            "global_config",
            "base_mint",
            "quote_mint",
            "user_base_token_account",
            "user_quote_token_account",
            "pool_base_token_account",
            "pool_quote_token_account",
            "base_token_program",
            "quote_token_program",
            "system_program",
            "user_volume_accumulator",
            "fee_config",
            "buyback_fee_recipient",
            "event_authority",
            "program"
        ]
    );
    assert_eq!(ix["args"].as_array().unwrap().len(), 2);
    assert!(ix["args"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a["type"] == "u64"));
    let spec: Value =
        serde_json::from_slice(include_bytes!("../../../idl/sell_v2_supported.json")).unwrap();
    assert_eq!(spec["official_idl"], false);
    for (index, bytes) in [
        include_bytes!("../../../crates/protocol-adapters/fixtures/sell-v2-originals.json")
            .as_slice(),
        include_bytes!("../../../crates/protocol-adapters/fixtures/sell-v2-controlled.json")
            .as_slice(),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            spec["fixtures"][index]["sha256"],
            format!("{:x}", Sha256::digest(bytes))
        );
    }
}

struct Override<'a> {
    tx: &'a EntryTransaction,
    instructions: Vec<solana_message::compiled_instruction::CompiledInstruction>,
    readonly: Option<usize>,
    writable: Option<usize>,
    unsigned: bool,
}
impl TransactionView for Override<'_> {
    fn validate(&self) -> Result<(), arb_protocol_adapters::impact::ImpactError> {
        self.tx.validate()
    }
    fn signatures(&self) -> &[solana_signature::Signature] {
        if self.unsigned {
            &[]
        } else {
            self.tx.signatures()
        }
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
        Some(index) != self.readonly && (Some(index) == self.writable || self.tx.writable(index))
    }
}

#[test]
fn new_profiles_cannot_bypass_signer_or_complete_dependency_interference_guards() {
    for raw in [
        include_str!("../../../crates/protocol-adapters/fixtures/sell-v2-originals.json"),
        include_str!("../../../crates/protocol-adapters/fixtures/isolated-buy-original.json"),
    ] {
        let fixture: Value = serde_json::from_str(raw).unwrap();
        for row in fixture["rows"].as_array().unwrap() {
            let tx = original(row);
            let keys = keys(row);
            let (selected, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
            let main = &tx.instructions()[usize::try_from(selected).unwrap()];
            let user = usize::from(
                main.accounts[usize::from(
                    intent.router_profile()
                        != Some(
                            arb_protocol_adapters::large_trade::RouterProfile::JupiterPumpFeeSell,
                        ),
                )],
            );
            let mut changed = Override {
                tx: &tx,
                instructions: tx.instructions().to_vec(),
                readonly: Some(user),
                writable: None,
                unsigned: false,
            };
            assert!(transaction::extract_detailed(&changed, &keys).is_err());
            changed.readonly = None;
            changed.unsigned = true;
            assert!(transaction::extract_detailed(&changed, &keys).is_err());
            changed.unsigned = false;
            let pool_index =
                u8::try_from(keys.iter().position(|k| *k == intent.pool()).unwrap()).unwrap();
            let token_index = u8::try_from(
                keys.iter()
                    .position(|k| *k == arb_protocol_adapters::token::legacy_program_id())
                    .unwrap(),
            )
            .unwrap();
            changed
                .instructions
                .push(solana_message::compiled_instruction::CompiledInstruction {
                    program_id_index: token_index,
                    accounts: vec![pool_index],
                    data: vec![9],
                });
            assert!(transaction::extract_detailed(&changed, &keys).is_err());
            if intent.router_profile()
                == Some(arb_protocol_adapters::large_trade::RouterProfile::PumpIsolatedBuy)
            {
                changed.instructions = tx.instructions().to_vec();
                changed.instructions[3].accounts[0] = pool_index;
                assert!(transaction::extract_detailed(&changed, &keys).is_err());
                changed.instructions = tx.instructions().to_vec();
                // A mint shared read-only by sibling instructions is safe only
                // while it remains read-only at the entire-message level.
                changed.writable = Some(usize::from(main.accounts[3]));
                assert!(transaction::extract_detailed(&changed, &keys).is_err());
                changed.writable = None;
                changed.instructions[2].data[0] = 10;
                assert!(transaction::extract_detailed(&changed, &keys).is_err());
            }
        }
    }
}

#[test]
fn dynamic_intermediate_output_is_not_misidentified_as_outer_input() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/dynamic-route-unsupported.json"
    ))
    .unwrap();
    let row = &fixture["rows"][0];
    let tx = original(row);
    assert!(!transaction::is_entry_target(&tx));
    assert!(transaction::extract_detailed(&tx, &keys(row)).is_err());
    let data = &tx.instructions()[1].data;
    assert_eq!(u32::from_le_bytes(data[30..34].try_into().unwrap()), 3);
    let idl: Value =
        serde_json::from_str(include_str!("../../../idl/jupiter_aggregator.json")).unwrap();
    let swap = idl["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "Swap")
        .unwrap();
    assert_eq!(swap["type"]["variants"][146]["name"], "DynamicV2");
    assert_eq!(data[34], 146);
    // Full-weight first step input0/output1, then parallel input1/output3.
    assert_eq!(&data[53..57], &[16, 39, 0, 1]);
    assert_eq!(
        &data[57..],
        &[75, 0, 0, 0, 0, 65, 2, 1, 3, 193, 1, 207, 36, 1, 3]
    );
}

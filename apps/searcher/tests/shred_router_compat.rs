//! Input-only production wire tests. Execution metadata never enters extraction.
use arb_protocol_adapters::large_trade::RouterProfile;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sol_arb_searcher::shred::{transaction, view::TransactionView, wire};

fn targets() -> Value {
    serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/router-original-targets.json"
    ))
    .unwrap()
}
fn original(row: &Value) -> sol_arb_searcher::shred::view::EntryTransaction {
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
    batch.extend(
        STANDARD
            .decode(row["transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    wire::decode_batch(&batch).unwrap().transactions.remove(0)
}

#[test]
fn both_smoke_originals_reach_exact_input_profiles_without_execution_metadata() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/split-prep-originals.json"
    ))
    .unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
        assert!(transaction::is_entry_target(&tx));
        // Original executed loaded addresses are fixture evidence for v0 only.
        // This does not assert historical ALT cache readiness.
        let keys: Vec<_> = row["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap().parse().unwrap())
            .collect();
        let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
        assert_eq!(index, if row["sample"] == 1 { 4 } else { 3 });
        assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
        assert_eq!(
            intent.router_profile().unwrap().as_str(),
            row["expected"]["profile"]
        );
        assert_eq!(keys.len(), row["keys"].as_array().unwrap().len());
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Complete original-input, cohort and actual-component comparisons stay adjacent.
fn split_pump_components_and_complete_stbot_sells_match_fixed_deployed_sbf() {
    use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/split-prep-controlled.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 5);
    let originals: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/split-prep-originals.json"
    ))
    .unwrap();
    assert_eq!(
        fixture["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["original_message_unchanged"] == true)
            .count(),
        2
    );
    for row in fixture["rows"].as_array().unwrap() {
        if row["original_message_unchanged"] == true {
            let original = originals["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["signature"] == row["original_signature"])
                .unwrap();
            assert_eq!(row["transaction_base64"], original["transaction_base64"]);
        }
        let tx = original(row);
        let keys: Vec<_> = row["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().parse().unwrap())
            .collect();
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        let accounts: Vec<_> = row["cohort"]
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
            row["context_slot"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            "fixed-split-prep-component",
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
            ..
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
                *pool_quote_token_reserves
            ),
            (
                p_kind,
                p_base,
                p.quote_lamports,
                quote_vault_delta,
                pre_base,
                pre_quote
            )
        );
        if intent.router_profile() == Some(RouterProfile::JupiterPumpSplitBuy) {
            assert_eq!(row["component_only"], true);
            assert_eq!(row["whole_transaction_success"], false);
        } else {
            assert_eq!(row["whole_transaction_success"], true);
            assert_eq!(row["component_only"], false);
        }
    }
}

#[test]
fn split_prep_evidence_is_pinned_and_explicitly_component_scoped() {
    let bytes = include_bytes!("../../../idl/split_prep_supported.json");
    let spec: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(spec["official_idl"], false);
    assert!(include_str!("../../../protocol-versions.lock")
        .contains(&format!("{:x}", Sha256::digest(bytes))));
    for (path, content) in [
        (
            "crates/protocol-adapters/fixtures/split-prep-originals.json",
            include_bytes!("../../../crates/protocol-adapters/fixtures/split-prep-originals.json")
                .as_slice(),
        ),
        (
            "crates/protocol-adapters/fixtures/split-prep-controlled.json",
            include_bytes!("../../../crates/protocol-adapters/fixtures/split-prep-controlled.json")
                .as_slice(),
        ),
    ] {
        let pin = spec["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == path)
            .unwrap();
        assert_eq!(pin["sha256"], format!("{:x}", Sha256::digest(content)));
    }
}

struct ReadonlyOverride<'a> {
    tx: &'a sol_arb_searcher::shred::view::EntryTransaction,
    readonly: usize,
}
impl TransactionView for ReadonlyOverride<'_> {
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
        self.tx.instructions()
    }
    fn lookups(&self) -> &[solana_message::v0::MessageAddressTableLookup] {
        self.tx.lookups()
    }
    fn writable(&self, index: usize) -> bool {
        index != self.readonly && self.tx.writable(index)
    }
}

#[test]
fn stbot_preparation_needs_writable_signer_and_output_account() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/split-prep-originals.json"
    ))
    .unwrap();
    let row = &fixture["rows"][1];
    let tx = original(row);
    let keys: Vec<_> = row["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap().parse().unwrap())
        .collect();
    let prep = &tx.instructions()[2];
    for readonly in [usize::from(prep.accounts[0]), usize::from(prep.accounts[1])] {
        assert!(
            transaction::extract_detailed(&ReadonlyOverride { tx: &tx, readonly }, &keys).is_err()
        );
    }
}

#[test]
fn all_six_original_v1_messages_reach_the_new_parser_with_original_identity() {
    for row in targets()["rows"].as_array().unwrap() {
        let tx = original(row);
        assert!(transaction::is_entry_target(&tx));
        assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
        let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
        assert_eq!(
            index,
            if row["sample"].as_u64().unwrap() <= 3 {
                3
            } else {
                1
            }
        );
        assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
        assert_eq!(
            intent.router_profile(),
            RouterProfile::parse(row["expected"]["profile"].as_str().unwrap())
        );
    }
}

#[test]
fn branch_v1_identity_buy_support_and_multihop_rejection_are_preserved() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/router-branch-inputs.json"
    ))
    .unwrap();
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
        let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let decoded = transaction::extract_detailed(&tx, &keys);
        if row["expected"]["supported"] == false {
            assert!(decoded.is_err());
            continue;
        }
        let (_, intent) = decoded.unwrap();
        assert_eq!(intent.router_profile(), Some(RouterProfile::AxiomPumpBuy));
        assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
    }
}

#[test]
fn axiom_buy_original_counterfactual_v1_messages_match_unchanged_executed_decoder() {
    use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-buy-controlled.json"
    ))
    .unwrap();
    for case in fixture["rows"].as_array().unwrap() {
        let tx = original(case);
        let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        let snapshots: Vec<_> = case["cohort"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: a["address"].as_str().unwrap().parse().unwrap(),
                owner: a["owner"].as_str().unwrap().parse().unwrap(),
                slot: case["context_slot"].as_u64().unwrap(),
                local_sequence: 0,
                data: a["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
                    .collect(),
            })
            .collect();
        let predicted = intent
            .predict_detailed(&snapshots, case["timestamp"].as_i64().unwrap(), 256)
            .unwrap();
        let logs: Vec<_> = case["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect();
        let events = decode_successful_swap_logs(
            case["context_slot"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            "fixed-local-v1-buy",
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
            ..
        } = &events[0]
        else {
            panic!("Pump")
        };
        assert_eq!(*pool, predicted.pool);
        assert_eq!(*quote_amount, predicted.quote_lamports);
        let ImpactMovement::Pump {
            kind: p_kind,
            base_amount: p_base,
            quote_vault_delta,
            ..
        } = predicted.movement
        else {
            panic!("Pump")
        };
        assert_eq!(*kind, p_kind);
        assert_eq!(*base_amount, p_base);
        assert_eq!(*pool_quote_reserve_delta, quote_vault_delta);
    }
}

#[test]
fn axiom_buy_evidence_pins_both_input_and_controlled_provenance() {
    let spec = include_bytes!("../../../idl/axiom_pump_buy_supported.json");
    let value: Value = serde_json::from_slice(spec).unwrap();
    let lock = include_str!("../../../protocol-versions.lock");
    assert_eq!(value["official_idl"], false);
    assert_eq!(value["profile"], "axiom-pump-buy");
    for (field, bytes) in [
        (
            "live_input_fixture_sha256",
            include_bytes!("../../../crates/protocol-adapters/fixtures/axiom-buy-live-inputs.json")
                .as_slice(),
        ),
        (
            "live_cohort_fixture_sha256",
            include_bytes!(
                "../../../crates/protocol-adapters/fixtures/axiom-buy-live-cohorts.json"
            )
            .as_slice(),
        ),
    ] {
        assert_eq!(value[field], format!("{:x}", Sha256::digest(bytes)));
    }

    assert_eq!(
        value["fixture_sha256"],
        format!(
            "{:x}",
            Sha256::digest(include_bytes!(
                "../../../crates/protocol-adapters/fixtures/router-branch-inputs.json"
            ))
        )
    );
    assert_eq!(
        value["controlled_fixture_sha256"],
        format!(
            "{:x}",
            Sha256::digest(include_bytes!(
                "../../../crates/protocol-adapters/fixtures/axiom-buy-controlled.json"
            ))
        )
    );
    assert!(lock.contains("idl_path = \"idl/axiom_pump_buy_supported.json\""));
    assert!(lock.contains(&format!("idl_sha256 = \"{:x}\"", Sha256::digest(spec))));
    let controlled: Value = serde_json::from_slice(include_bytes!(
        "../../../crates/protocol-adapters/fixtures/axiom-buy-controlled.json"
    ))
    .unwrap();
    let image = controlled["programs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["program"] == value["program_id"])
        .unwrap();
    assert_eq!(image["deployment_slot"], value["deployment_slot"]);
    assert_eq!(
        image["code_sha256"],
        value["programdata_code_capacity_sha256"]
    );
}

/// Synthetic older envelopes are built from public instruction inputs, never by
/// serializing the original read-only V1 projection as an older transaction.
fn older(row: &Value) -> solana_transaction::versioned::VersionedTransaction {
    use solana_instruction::{AccountMeta, Instruction};
    use solana_message::{Message, VersionedMessage};
    let instructions: Vec<_> = row["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ix| Instruction {
            program_id: ix["program"].as_str().unwrap().parse().unwrap(),
            accounts: ix["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .zip(ix["writable"].as_array().unwrap())
                .map(|(a, w)| {
                    let a = a.as_str().unwrap().parse().unwrap();
                    if w.as_bool().unwrap() {
                        AccountMeta::new(a, false)
                    } else {
                        AccountMeta::new_readonly(a, false)
                    }
                })
                .collect(),
            data: ix["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                .collect(),
        })
        .collect();
    // Use the original fee payer as the sole synthetic signer.
    let payer = original(row).keys()[0];
    solana_transaction::versioned::VersionedTransaction {
        signatures: vec![solana_signature::Signature::from([23; 64])],
        message: VersionedMessage::Legacy(Message::new(&instructions, Some(&payer))),
    }
}

#[test]
fn generated_legacy_v0_inputs_match_and_reject_auxiliary_pricing_writes() {
    use solana_message::{v0, VersionedMessage};
    for row in targets()["rows"].as_array().unwrap() {
        let legacy = older(row);
        let VersionedMessage::Legacy(message) = &legacy.message else {
            unreachable!()
        };
        let v0 = solana_transaction::versioned::VersionedTransaction {
            signatures: legacy.signatures.clone(),
            message: VersionedMessage::V0(v0::Message {
                header: message.header,
                account_keys: message.account_keys.clone(),
                recent_blockhash: message.recent_blockhash,
                instructions: message.instructions.clone(),
                address_table_lookups: vec![],
            }),
        };
        // Some original V1 messages exceed Legacy/v0's 1232-byte wire budget;
        // exercise extraction directly, not an invalid older-wire acceptance.
        for tx in [&legacy, &v0] {
            let keys = transaction::resolve_keys(tx, 100, &[]).unwrap();
            let (_, intent) = transaction::extract(tx, &keys).unwrap();
            assert_eq!(intent.pool().to_string(), row["expected"]["pool"]);
        }
        let mut mutated = legacy.clone();
        let VersionedMessage::Legacy(message) = &mut mutated.message else {
            unreachable!()
        };
        let keys = transaction::resolve_keys(&legacy, 100, &[]).unwrap();
        let (index, intent) = transaction::extract(&legacy, &keys).unwrap();
        let pool_index = keys.iter().position(|a| *a == intent.pool()).unwrap();
        let token: solana_pubkey::Pubkey = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
            .parse()
            .unwrap();
        let token_index = message
            .account_keys
            .iter()
            .position(|a| *a == token)
            .unwrap();
        message
            .instructions
            .push(solana_message::compiled_instruction::CompiledInstruction {
                program_id_index: u8::try_from(token_index).unwrap(),
                accounts: vec![u8::try_from(pool_index).unwrap()],
                data: vec![9],
            });
        let failure = transaction::extract_detailed(&mutated, &keys).unwrap_err();
        assert_eq!(failure.stage, "route-envelope-unsupported");
        let mut duplicate = legacy;
        let VersionedMessage::Legacy(message) = &mut duplicate.message else {
            unreachable!()
        };
        message
            .instructions
            .push(message.instructions[usize::try_from(index).unwrap()].clone());
        assert!(transaction::extract(&duplicate, &keys).is_err());
    }
}

#[test]
fn evidence_specs_are_hashed_and_explicitly_not_official_idls() {
    let fixture =
        include_bytes!("../../../crates/protocol-adapters/fixtures/router-original-targets.json");
    let fixture_hash = format!("{:x}", Sha256::digest(fixture));
    let lock = include_str!("../../../protocol-versions.lock");
    for (name, spec) in [
        (
            "pump_app_supported.json",
            include_bytes!("../../../idl/pump_app_supported.json").as_slice(),
        ),
        (
            "axiom_trade_supported.json",
            include_bytes!("../../../idl/axiom_trade_supported.json").as_slice(),
        ),
        (
            "jupiter_pump_compact_supported.json",
            include_bytes!("../../../idl/jupiter_pump_compact_supported.json").as_slice(),
        ),
    ] {
        let value: Value = serde_json::from_slice(spec).unwrap();
        assert_eq!(value["official_idl"], false);
        assert_eq!(value["fixture_sha256"], fixture_hash);
        if value["live_input_fixture_path"].is_string() {
            assert_eq!(
                value["live_input_fixture_sha256"],
                format!(
                    "{:x}",
                    Sha256::digest(include_bytes!(
                        "../../../crates/protocol-adapters/fixtures/router-live-inputs.json"
                    ))
                )
            );
        }
        assert_eq!(
            value["controlled_fixture_sha256"],
            format!(
                "{:x}",
                Sha256::digest(include_bytes!(
                    "../../../crates/protocol-adapters/fixtures/router-controlled-pricing.json"
                ))
            )
        );
        assert!(lock.contains(&format!("idl_path = \"idl/{name}\"")));
        assert!(lock.contains(&format!("idl_sha256 = \"{:x}\"", Sha256::digest(spec))));
        assert!(value["deployment_slot"].as_u64().unwrap() > 0);
        assert_eq!(
            value["programdata_code_capacity_sha256"]
                .as_str()
                .unwrap()
                .len(),
            64
        );
    }
}

#[test]
fn same_controlled_transactions_match_unchanged_yellowstone_event_decoder() {
    use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let banks: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/router-controlled-pricing.json"
    ))
    .unwrap();
    let targets = targets();
    for bank in banks["rows"].as_array().unwrap() {
        let target = targets["rows"]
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
                data: a["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                    .collect(),
            })
            .collect();
        for expected in bank["expected"].as_array().unwrap() {
            let mut tx = older(target);
            let keys = transaction::resolve_keys(&tx, 100, &[]).unwrap();
            let (index, _) = transaction::extract(&tx, &keys).unwrap();
            let solana_message::VersionedMessage::Legacy(message) = &mut tx.message else {
                unreachable!()
            };
            let data = &mut message.instructions[usize::try_from(index).unwrap()].data;
            let amount_at = if index == 1 { 1 } else { 8 };
            let limit_at = if index == 1 { 9 } else { 16 };
            data[limit_at..limit_at + 8].copy_from_slice(&1_u64.to_le_bytes());
            if expected["scenario"] == "controlled-small-input" {
                data[amount_at..amount_at + 8].copy_from_slice(&1_000_000_000_u64.to_le_bytes());
            }
            let (_, intent) = transaction::extract(&tx, &keys).unwrap();
            let prediction = intent
                .predict_detailed(&snapshots, bank["timestamp"].as_i64().unwrap(), 256)
                .unwrap();
            let logs: Vec<_> = expected["logs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_str().unwrap().to_owned())
                .collect();
            let events = decode_successful_swap_logs(
                bank["context_slot"].as_u64().unwrap(),
                0,
                std::time::Instant::now(),
                "offline-router-parity",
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
                panic!("Pump expected")
            };
            assert_eq!(prediction.pool, *pool);
            assert_eq!(prediction.quote_lamports, *quote_amount);
            let ImpactMovement::Pump {
                kind: pk,
                base_amount: pb,
                quote_vault_delta,
                pre_base,
                pre_quote,
                virtual_quote,
            } = prediction.movement
            else {
                panic!("Pump expected")
            };
            assert_eq!(pk, *kind);
            assert_eq!(pb, *base_amount);
            assert_eq!(quote_vault_delta, *pool_quote_reserve_delta);
            assert_eq!(pre_base, *pool_base_token_reserves);
            assert_eq!(pre_quote, *pool_quote_token_reserves);
            assert_eq!(Some(i128::from(virtual_quote)), *virtual_quote_reserves);
        }
    }
}

#[test]
fn five_real_quote_differences_replay_exactly_at_executed_prestate_without_claiming_old_cohort() {
    use arb_protocol_adapters::{impact_math, pump};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/router-quote-differences.json"
    ))
    .unwrap();
    assert_eq!(fixture["original_live_cohort_retained"], false);
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 5);
    for row in fixture["rows"].as_array().unwrap() {
        let events: Vec<_> = row["execution_logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| {
                let d = STANDARD
                    .decode(l.as_str()?.strip_prefix("Program data: ")?)
                    .ok()?;
                if d.get(..8) != Some(&pump::SELL_EVENT_DISCRIMINATOR) {
                    return None;
                }
                Some(d)
            })
            .collect();
        assert_eq!(events.len(), 1);
        let data = &events[0];
        let event = pump::parse_swap_event(data).unwrap().unwrap();
        assert_eq!(event.pool.to_string(), row["pool"]);
        let values = sell_event_values(data);
        for (name, n) in &values {
            assert_eq!(*n, row["executed_event"][name].as_u64().unwrap());
        }
        let fee = |name: &str| u16::try_from(values[name]).unwrap();
        let actual_state = impact_math::pump_sell_base_in(
            event.base_amount,
            event.pool_base_token_reserves,
            event.pool_quote_token_reserves,
            u64::try_from(event.virtual_quote_reserves.unwrap()).unwrap(),
            fee("lp_fee_basis_points"),
            fee("protocol_fee_basis_points"),
            fee("coin_creator_fee_basis_points"),
        )
        .unwrap();
        assert_eq!(actual_state.amount_out, event.quote_amount);
        assert_eq!(actual_state.amount_out, row["same_executed_prestate_quote"]);
        assert_ne!(
            actual_state.amount_out,
            row["entry_estimate"]["quote_lamports"]
        );
    }
}

#[test]
fn three_real_axiom_executions_match_original_input_actual_cpi_and_executed_reserve_math() {
    use arb_protocol_adapters::{impact_math, large_trade::RouterProfile, pump};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-real-executions.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 3);
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        assert_eq!(intent.router_profile(), Some(RouterProfile::AxiomPumpSell));
        let inputs = axiom_executed_inputs(row, &keys);
        assert_eq!(inputs.len(), 1);
        let input = Some(inputs[0]);
        // Outer input is independently pinned by the original fixture test and CPI below.
        let target = targets()["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["signature"] == row["signature"])
            .unwrap()
            .clone();
        let bytes: Vec<_> = target["instructions"][1]["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
            .collect();
        assert_eq!(
            input,
            Some(u64::from_le_bytes(bytes[1..9].try_into().unwrap()))
        );
        let logs: Vec<_> = row["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_string())
            .collect();
        let observed = decode_successful_swap_logs(
            row["slot"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            row["signature"].as_str().unwrap(),
            &logs,
        )
        .unwrap();
        assert_eq!(observed.len(), 1);
        let SwapObservation::Pump {
            pool,
            kind,
            base_amount,
            quote_amount,
            ..
        } = &observed[0]
        else {
            panic!("not Pump")
        };
        assert_eq!(*pool, intent.pool());
        assert_eq!(*kind, pump::PumpSwapKind::Sell);
        assert_eq!(Some(*base_amount), input);
        let mut replayed = false;
        for log in &logs {
            let Some(s) = log.strip_prefix("Program data: ") else {
                continue;
            };
            let Ok(d) = STANDARD.decode(s) else { continue };
            if d.get(..8) != Some(&pump::SELL_EVENT_DISCRIMINATOR) {
                continue;
            }
            let event = pump::parse_swap_event(&d).unwrap().unwrap();
            let values = sell_event_values(&d);
            let fee = |s: &str| u16::try_from(values[s]).unwrap();
            let quote = impact_math::pump_sell_base_in(
                event.base_amount,
                event.pool_base_token_reserves,
                event.pool_quote_token_reserves,
                u64::try_from(event.virtual_quote_reserves.unwrap()).unwrap(),
                fee("lp_fee_basis_points"),
                fee("protocol_fee_basis_points"),
                fee("coin_creator_fee_basis_points"),
            )
            .unwrap();
            assert_eq!(quote.amount_out, *quote_amount);
            replayed = true;
        }
        assert!(replayed);
    }
}

// Expected-value fields are laid out by the pinned IDL only; production keeps
// using pump::parse_swap_event. No independent production decoder is introduced.
fn sell_event_values(data: &[u8]) -> std::collections::BTreeMap<String, u64> {
    let idl: Value = serde_json::from_str(include_str!("../../../idl/pump_amm.json")).unwrap();
    let fields = idl["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "SellEvent")
        .unwrap()["type"]["fields"]
        .as_array()
        .unwrap();
    let mut offset = 8;
    let mut values = std::collections::BTreeMap::new();
    for field in fields {
        let t = field["type"].as_str().unwrap();
        let width = match t {
            "u64" | "i64" => 8,
            "pubkey" => 32,
            "i128" => 16,
            "bool" => 1,
            _ => panic!("unreviewed IDL field"),
        };
        if t == "u64" {
            values.insert(
                field["name"].as_str().unwrap().to_string(),
                u64::from_le_bytes(data[offset..offset + 8].try_into().unwrap()),
            );
        }
        offset += width;
    }
    values
}

fn axiom_executed_inputs(row: &Value, keys: &[arb_contracts::Address]) -> Vec<u64> {
    let mut result = Vec::new();
    for group in row["executed_inner_instructions"].as_array().unwrap() {
        for ix in group["instructions"].as_array().unwrap() {
            let program = keys[usize::try_from(ix["programIdIndex"].as_u64().unwrap()).unwrap()];
            if program != arb_protocol_adapters::pump::program_id() {
                continue;
            }
            let data = bs58::decode(ix["data"].as_str().unwrap())
                .into_vec()
                .unwrap();
            if data.get(..8) == Some(&[93, 246, 130, 60, 231, 233, 64, 178]) {
                result.push(u64::from_le_bytes(data[8..16].try_into().unwrap()));
            }
        }
    }
    result
}

#[test]
fn all_five_quote_differences_have_an_exact_ordered_state_and_fee_explanation() {
    use arb_protocol_adapters::impact_math;
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/router-quote-ordering.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 5);
    for row in fixture["rows"].as_array().unwrap() {
        let first = &row["ordered_swaps"][0];
        let rates = &row["baseline_fees_used"];
        let quote = impact_math::pump_sell_base_in(
            row["target_input"].as_u64().unwrap(),
            first["pre_base"].as_u64().unwrap(),
            first["pre_quote"].as_u64().unwrap(),
            first["virtual_quote"].as_u64().unwrap(),
            u16::try_from(rates[0].as_u64().unwrap()).unwrap(),
            u16::try_from(rates[1].as_u64().unwrap()).unwrap(),
            u16::try_from(rates[2].as_u64().unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(quote.amount_out, row["original_estimate"]);
        let sequence = row["ordered_swaps"].as_array().unwrap();
        for pair in sequence.windows(2) {
            let before = &pair[0];
            let after = &pair[1];
            let base = before["pre_base"].as_u64().unwrap();
            let amount = before["base_amount"].as_u64().unwrap();
            let effective = before["pre_quote"]
                .as_u64()
                .unwrap()
                .checked_add(before["virtual_quote"].as_u64().unwrap())
                .unwrap();
            let delta = before["quote_vault_delta"].as_u64().unwrap();
            let sell = before["side"] == "Sell";
            let post_base = if sell {
                base.checked_add(amount)
            } else {
                base.checked_sub(amount)
            }
            .unwrap();
            let post_effective = if sell {
                effective.checked_sub(delta)
            } else {
                effective.checked_add(delta)
            }
            .unwrap();
            assert_eq!(post_base, after["pre_base"].as_u64().unwrap());
            assert_eq!(
                post_effective,
                after["pre_quote"]
                    .as_u64()
                    .unwrap()
                    .checked_add(after["virtual_quote"].as_u64().unwrap())
                    .unwrap()
            );
        }
        assert!(
            row["original_state_slot"].as_u64().unwrap() < row["target_slot"].as_u64().unwrap()
        );
    }
}

#[test]
fn three_fresh_axiom_original_cohorts_and_executed_state_replay_independently() {
    use arb_protocol_adapters::{impact::ImpactMovement, impact_math, pump, AccountSnapshot};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-live-cohorts.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 3);
    let mut exact = 0;
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        let cohort = &row["cohort"];
        assert!(cohort["state_slot"].as_u64().unwrap() < row["slot"].as_u64().unwrap());
        let accounts: Vec<_> = cohort["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: serde_json::from_value(a["address"].clone()).unwrap(),
                owner: serde_json::from_value(a["owner"].clone()).unwrap(),
                slot: a["slot"].as_u64().unwrap(),
                local_sequence: a["local_sequence"].as_u64().unwrap(),
                data: STANDARD.decode(a["data_base64"].as_str().unwrap()).unwrap(),
            })
            .collect();
        assert!(accounts
            .iter()
            .all(|a| Some(a.slot) <= cohort["state_slot"].as_u64()));
        let estimate = intent
            .predict_detailed(
                &accounts,
                i64::try_from(row["received_at_unix_ms"].as_u64().unwrap() / 1000).unwrap(),
                256,
            )
            .unwrap();
        assert_eq!(estimate.quote_lamports, cohort["quote_lamports"]);
        let ImpactMovement::Pump {
            base_amount,
            pre_base,
            pre_quote,
            virtual_quote,
            ..
        } = estimate.movement
        else {
            panic!("not Pump")
        };
        let payloads: Vec<_> = row["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| {
                let d = STANDARD
                    .decode(l.as_str()?.strip_prefix("Program data: ")?)
                    .ok()?;
                let event = pump::parse_swap_event(&d).ok()??;
                (event.pool == intent.pool()).then_some((d, event))
            })
            .collect();
        assert_eq!(payloads.len(), 1);
        let (data, event) = &payloads[0];
        assert_eq!(event.kind, pump::PumpSwapKind::Sell);
        assert_eq!(base_amount, event.base_amount);
        let values = sell_event_values(data);
        let rate = |name: &str| u16::try_from(values[name]).unwrap();
        let at_execution = impact_math::pump_sell_base_in(
            event.base_amount,
            event.pool_base_token_reserves,
            event.pool_quote_token_reserves,
            u64::try_from(event.virtual_quote_reserves.unwrap()).unwrap(),
            rate("lp_fee_basis_points"),
            rate("protocol_fee_basis_points"),
            rate("coin_creator_fee_basis_points"),
        )
        .unwrap();
        assert_eq!(at_execution.amount_out, event.quote_amount);
        if estimate.quote_lamports == event.quote_amount {
            exact += 1;
        } else {
            assert!(
                pre_base != event.pool_base_token_reserves
                    || pre_quote != event.pool_quote_token_reserves
                    || Some(i128::from(virtual_quote)) != event.virtual_quote_reserves
            );
        }
    }
    assert_eq!(exact, 2);
}

#[test]
fn all_twenty_seven_live_buy_wires_match_prepared_fields_and_original_identity() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-buy-live-inputs.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 27);
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
        let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let fields = row["instructions"].as_array().unwrap();
        assert_eq!(tx.instructions().len(), fields.len());
        for (ix, field) in tx.instructions().iter().zip(fields) {
            assert_eq!(
                keys[usize::from(ix.program_id_index)].to_string(),
                field["program"]
            );
            let accounts: Vec<_> = ix
                .accounts
                .iter()
                .map(|i| keys[usize::from(*i)].to_string())
                .collect();
            assert_eq!(serde_json::to_value(accounts).unwrap(), field["accounts"]);
            assert_eq!(serde_json::to_value(&ix.data).unwrap(), field["data"]);
        }
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        assert_eq!(intent.router_profile(), Some(RouterProfile::AxiomPumpBuy));
        assert_eq!(intent.pool().to_string(), row["pool"]);
    }
}

#[test]
fn three_live_buy_original_cohorts_replay_without_replacing_changed_execution_state() {
    use arb_protocol_adapters::{impact::ImpactMovement, pump, AccountSnapshot};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/axiom-buy-live-cohorts.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 3);
    let mut same = 0;
    for row in fixture["rows"].as_array().unwrap() {
        let tx = original(row);
        let keys = transaction::resolve_keys(&tx, row["slot"].as_u64().unwrap(), &[]).unwrap();
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        let cohort = &row["cohort"];
        let state_slot = cohort["state_slot"].as_u64().unwrap();
        assert!(state_slot < row["slot"].as_u64().unwrap());
        let snapshots: Vec<_> = cohort["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| AccountSnapshot {
                address: serde_json::from_value(a["address"].clone()).unwrap(),
                owner: serde_json::from_value(a["owner"].clone()).unwrap(),
                slot: a["slot"].as_u64().unwrap(),
                local_sequence: a["local_sequence"].as_u64().unwrap(),
                data: STANDARD.decode(a["data_base64"].as_str().unwrap()).unwrap(),
            })
            .collect();
        assert!(snapshots.iter().all(|a| a.slot <= state_slot));
        let before = snapshots.clone();
        let estimate = intent
            .predict_detailed(
                &snapshots,
                i64::try_from(row["received_at_unix_ms"].as_u64().unwrap() / 1000).unwrap(),
                256,
            )
            .unwrap();
        assert_eq!(estimate.quote_lamports, row["recorded_quote"]);
        assert_eq!(estimate.quote_lamports, cohort["quote_lamports"]);
        let ImpactMovement::Pump {
            base_amount,
            pre_base,
            pre_quote,
            virtual_quote,
            ..
        } = estimate.movement
        else {
            panic!("Pump")
        };
        let events: Vec<_> = row["executed_logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| {
                let d = STANDARD
                    .decode(l.as_str()?.strip_prefix("Program data: ")?)
                    .ok()?;
                let e = pump::parse_swap_event(&d).ok()??;
                (e.pool == intent.pool()).then_some(e)
            })
            .collect();
        assert_eq!(events.len(), 1);
        let actual = &events[0];
        assert_eq!(actual.kind, pump::PumpSwapKind::Buy);
        assert_eq!(actual.quote_amount, estimate.quote_lamports);
        if base_amount == actual.base_amount {
            same += 1;
        } else {
            assert!(
                pre_base != actual.pool_base_token_reserves
                    || pre_quote != actual.pool_quote_token_reserves
                    || Some(i128::from(virtual_quote)) != actual.virtual_quote_reserves
            );
        }
        assert_eq!(snapshots, before);
    }
    assert_eq!(same, 1);
}

#[test]
fn route_v2_original_marker_variant_preserves_whole_message_guards() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap();
    let row = &fixture["rows"][2];
    let tx = original(row);
    let keys: Vec<_> = row["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap().parse().unwrap())
        .collect();
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(index, 3);
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::JupiterPumpSplitBuy)
    );
    assert_eq!(
        intent.pool().to_string(),
        row["instructions"][3]["accounts"][12]
    );
    let mut changed = keys;
    let marker = "jitodontfront1111111111111111JustUseJupiter"
        .parse()
        .unwrap();
    let i = changed.iter().position(|k| *k == marker).unwrap();
    changed[i] = arb_contracts::Address::default();
    assert_eq!(
        transaction::extract_detailed(&tx, &changed)
            .unwrap_err()
            .stage,
        "route-account-layout"
    );
}

#[test]
fn route_v2_parallel_three_original_reaches_independent_profile_with_exact_budget() {
    use arb_protocol_adapters::{large_trade::RouterProfile, router::route_v2::schema};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap();
    let row = &fixture["rows"][4];
    let tx = original(row);
    assert!(transaction::is_entry_target(&tx));
    let keys: Vec<_> = row["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().parse().unwrap())
        .collect();
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(index, 4);
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::JupiterPumpParallelBuy)
    );
    assert_eq!(
        intent.pool().to_string(),
        row["instructions"][4]["accounts"][53]
    );
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(include_bytes!("../../../idl/jupiter_aggregator.json"))
        ),
        schema::IDL_SHA256
    );
}

#[test]
#[allow(clippy::too_many_lines)] // Complete original-input, cohort and actual-component comparisons stay adjacent.
fn route_v2_complete_parallel_messages_match_eight_fixed_sbf_controls() {
    use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-controlled.json"
    ))
    .unwrap();
    assert_eq!(fixture["rows"].as_array().unwrap().len(), 8);
    let originals: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap();
    assert_eq!(
        fixture["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["original_message_unchanged"] == true)
            .count(),
        2
    );
    for row in fixture["rows"].as_array().unwrap() {
        if row["original_message_unchanged"] == true {
            let original = originals["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["signature"] == row["original_signature"])
                .unwrap();
            assert_eq!(row["transaction_base64"], original["transaction_base64"]);
        }
        let tx = original(row);
        let keys: Vec<_> = row["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().parse().unwrap())
            .collect();
        let (_, intent) = transaction::extract(&tx, &keys).unwrap();
        let accounts: Vec<_> = row["cohort"]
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
            row["context_slot"].as_u64().unwrap(),
            0,
            std::time::Instant::now(),
            "fixed-split-prep-component",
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
            ..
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
                *pool_quote_token_reserves
            ),
            (
                p_kind,
                p_base,
                p.quote_lamports,
                quote_vault_delta,
                pre_base,
                pre_quote
            )
        );
        assert_eq!(row["whole_transaction_success"], true);
        assert_eq!(row["component_only"], false);
        assert_eq!(
            intent.nominal(&accounts).unwrap().quote_lamports,
            row["forwarded_input"].as_u64().unwrap()
        );
    }
}

#[test]
fn five_originals_have_explicit_stages_without_hydrating_unsupported_plans() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json"
    ))
    .unwrap();
    for row in f["rows"].as_array().unwrap() {
        let tx = original(row);
        let burst = row["burst"].as_u64().unwrap();
        assert_eq!(transaction::is_entry_target(&tx), matches!(burst, 3 | 5));
        if !matches!(burst, 3 | 5) {
            assert_eq!(
                transaction::entry_rejection_stage(&tx),
                match burst {
                    1 => "route-dependency-unsupported",
                    2 => "route-account-binding-unsupported",
                    4 => "no-supported-target-program",
                    _ => unreachable!(),
                }
            );
        }
    }
}

#[test]
fn unified_route_evidence_and_canonical_fee_denominations_are_hash_pinned() {
    use solana_pubkey::Pubkey;
    let bytes = include_bytes!("../../../idl/jupiter_route_v2_supported.json");
    let spec: Value = serde_json::from_slice(bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let lock = include_str!("../../../protocol-versions.lock");
    let section = lock.split("[jupiter_route_v2_profiles]").nth(1).unwrap();
    assert!(section.contains(&hash));
    assert_eq!(spec["official_idl"], false);
    assert_eq!(spec["rollout"]["early_default"], false);
    assert_eq!(spec["controlled_evidence"]["complete_messages"], 8);
    for (path, bytes) in [
        (
            "crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json",
            include_bytes!(
                "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-originals.json"
            )
            .as_slice(),
        ),
        (
            "crates/protocol-adapters/fixtures/jupiter-route-v2-controlled.json",
            include_bytes!(
                "../../../crates/protocol-adapters/fixtures/jupiter-route-v2-controlled.json"
            )
            .as_slice(),
        ),
    ] {
        let p = spec["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["path"] == path)
            .unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(bytes)), p["sha256"]);
    }
    for proof in spec["activation_scope"]["fee_accounts"].as_array().unwrap() {
        assert_eq!(proof["mint"], "So11111111111111111111111111111111111111112");
        assert_eq!(
            proof["owner"],
            "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
        );
        assert_eq!(proof["state"], 1);
        let authority: Pubkey = proof["authority"].as_str().unwrap().parse().unwrap();
        let token: Pubkey = proof["owner"].as_str().unwrap().parse().unwrap();
        let mint: Pubkey = proof["mint"].as_str().unwrap().parse().unwrap();
        let ata = Pubkey::find_program_address(
            &[authority.as_ref(), token.as_ref(), mint.as_ref()],
            &"ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
                .parse()
                .unwrap(),
        )
        .0;
        assert_eq!(ata.to_string(), proof["address"]);
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Keep original live input/cohort and explicitly separate numerical forensic control adjacent.
fn real_parallel_input_replays_original_cohort_without_hiding_changed_execution_state() {
    use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
    use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
    let bytes =
        include_bytes!("../../../crates/protocol-adapters/fixtures/jupiter-route-v2-live.json");
    let f: Value = serde_json::from_slice(bytes).unwrap();
    let row = &f["rows"][0];
    let spec: Value =
        serde_json::from_str(include_str!("../../../idl/jupiter_route_v2_supported.json")).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(bytes)),
        spec["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["path"] == "crates/protocol-adapters/fixtures/jupiter-route-v2-live.json")
            .unwrap()["sha256"]
    );
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1u64.to_le_bytes());
    batch.extend(
        STANDARD
            .decode(row["original_transaction_base64"].as_str().unwrap())
            .unwrap(),
    );
    let tx = wire::decode_batch(&batch).unwrap().transactions.remove(0);
    assert_eq!(tx.signatures()[0].to_string(), row["signature"]);
    let slot = row["slot"].as_u64().unwrap();
    // This actual V1 original needs no lookups/executed key substitution.
    let keys = transaction::resolve_keys(&tx, slot, &[]).unwrap();
    let (index, intent) = transaction::extract_detailed(&tx, &keys).unwrap();
    assert_eq!(
        intent.router_profile(),
        Some(RouterProfile::JupiterPumpParallelBuy)
    );
    let ix = &tx.instructions()[usize::try_from(index).unwrap()];
    let plan = arb_protocol_adapters::router::route_v2::Plan::decode(&ix.data).unwrap();
    let a: Vec<_> = ix.accounts.iter().map(|i| keys[usize::from(*i)]).collect();
    let bound =
        arb_protocol_adapters::router::route_v2::binding::BoundPlan::bind(&plan, &a).unwrap();
    let selected = bound.parallel_pump_buy(&plan).unwrap();
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(selected, 1);
    let net = plan.in_amount
        - u64::try_from(u128::from(plan.in_amount) * u128::from(plan.platform_fee_bps) / 10_000)
            .unwrap();
    let expected_input = net
        - plan.steps[..selected]
            .iter()
            .map(|s| u64::try_from(u128::from(net) * u128::from(s.bps) / 10_000).unwrap())
            .sum::<u64>();
    let direct: Vec<_> = row["executed_pump_instructions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|ix| ix["data"].as_array().unwrap().len() == 24)
        .collect();
    assert_eq!(direct.len(), 1);
    let data: Vec<u8> = direct[0]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
        .collect();
    assert_eq!(
        u64::from_le_bytes(data[8..16].try_into().unwrap()),
        expected_input
    );
    let c = &row["entry_estimate"]["cohort"];
    let state_slot = c["state_slot"].as_u64().unwrap();
    assert!(state_slot < slot);
    let cohort: Vec<_> = c["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| AccountSnapshot {
            address: serde_json::from_value(a["address"].clone()).unwrap(),
            owner: serde_json::from_value(a["owner"].clone()).unwrap(),
            slot: a["slot"].as_u64().unwrap(),
            local_sequence: a["local_sequence"].as_u64().unwrap(),
            data: STANDARD.decode(a["data_base64"].as_str().unwrap()).unwrap(),
        })
        .collect();
    assert!(cohort.iter().all(|a| a.slot <= state_slot));
    let timestamp = i64::try_from(
        row["entry_estimate"]["received_at_unix_ms"]
            .as_u64()
            .unwrap()
            / 1000,
    )
    .unwrap();
    let predicted = intent.predict_detailed(&cohort, timestamp, 256).unwrap();
    assert_eq!(
        predicted.quote_lamports,
        c["quote_lamports"].as_u64().unwrap()
    );
    let logs: Vec<_> = row["executed_logs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let observed = decode_successful_swap_logs(
        slot,
        0,
        std::time::Instant::now(),
        row["signature"].as_str().unwrap(),
        &logs,
    )
    .unwrap();
    let SwapObservation::Pump {
        base_amount,
        quote_amount,
        pool_base_token_reserves,
        pool_quote_token_reserves,
        virtual_quote_reserves,
        ..
    } = observed
        .iter()
        .find(|o| matches!(o,SwapObservation::Pump{pool,..}if *pool==intent.pool()))
        .unwrap()
    else {
        panic!("Pump");
    };
    let ImpactMovement::Pump {
        base_amount: original_base,
        pre_base,
        ..
    } = predicted.movement
    else {
        panic!("Pump")
    };
    assert_eq!(predicted.quote_lamports, *quote_amount);
    assert_ne!(original_base, *base_amount);
    assert_ne!(pre_base, *pool_base_token_reserves);
    let pool = arb_protocol_adapters::pump::parse_pool(
        cohort.iter().find(|a| a.address == intent.pool()).unwrap(),
    )
    .unwrap();
    // Pure numerical forensic control at EXECUTED slot/pre-reserves. This is a
    // separate clone, NOT a prior-slot view, readiness proof or cache update.
    let mut forensic = cohort.clone();
    for a in &mut forensic {
        a.slot = slot;
        a.local_sequence = 0;
        if a.address == pool.base_vault {
            a.data[64..72].copy_from_slice(&pool_base_token_reserves.to_le_bytes());
        }
        if a.address == pool.quote_vault {
            a.data[64..72].copy_from_slice(&pool_quote_token_reserves.to_le_bytes());
        }
        if a.address == pool.address {
            a.data[245..261].copy_from_slice(&virtual_quote_reserves.unwrap().to_le_bytes());
        }
    }
    let at_execution = intent.predict_detailed(&forensic, timestamp, 256).unwrap();
    let ImpactMovement::Pump {
        base_amount: forensic_base,
        ..
    } = at_execution.movement
    else {
        panic!("Pump")
    };
    assert_eq!(forensic_base, *base_amount);
    assert_eq!(at_execution.quote_lamports, *quote_amount);
    // The original immutable prior cohort still yields the original prediction.
    let replay = intent.predict_detailed(&cohort, timestamp, 256).unwrap();
    let ImpactMovement::Pump {
        base_amount: replayed_base,
        ..
    } = replay.movement
    else {
        panic!("Pump")
    };
    assert_eq!(replayed_base, original_base);
}

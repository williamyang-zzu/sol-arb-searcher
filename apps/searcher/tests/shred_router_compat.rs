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

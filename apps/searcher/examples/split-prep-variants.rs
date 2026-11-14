//! Offline unsigned counterfactuals retaining the original v0/v1 envelope.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::{view::EntryTransaction, wire};
use std::io::Write;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: split-prep-variants BANK_JSON NEW_OUTPUT"
    );
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank budget"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let raw = STANDARD.decode(
        bank["target"]["transaction_base64"]
            .as_str()
            .context("wire")?,
    )?;
    let split = bank["target"]["sample"] == 1;
    let index = if split { 4 } else { 3 };
    let data: Vec<u8> = bank["target"]["instructions"][index]["data"]
        .as_array()
        .context("instruction")?
        .iter()
        .map(|n| u8::try_from(n.as_u64().context("byte")?).map_err(Into::into))
        .collect::<Result<_>>()?;
    let mut rows = Vec::new();
    for (scenario, amount, weight) in if split {
        vec![
            ("original-input", 5_000_000_000u64, 9419u16),
            ("odd-input", 5_000_000_123, 9419),
            ("odd-input-weight", 1_000_000_555, 5001),
        ]
    } else {
        vec![
            ("original-input-and-minimum", 22_788_614_240_775u64, 0u16),
            ("small-input-low-minimum", 1_000_000_000_001, 0),
        ]
    } {
        let mut changed = data.clone();
        changed[8..16].copy_from_slice(&amount.to_le_bytes());
        if split {
            if scenario != "original-input" {
                changed[16..24].copy_from_slice(&1u64.to_le_bytes());
            }
            changed[36..38].copy_from_slice(&weight.to_le_bytes());
            changed[45..47].copy_from_slice(&(10_000 - weight).to_le_bytes());
        } else if scenario != "original-input-and-minimum" {
            changed[16..24].copy_from_slice(&1u64.to_le_bytes());
        }
        let modified = if split {
            let mut batch = wire::fixture_batch(&[]);
            batch[48..56].copy_from_slice(&1u64.to_le_bytes());
            batch.extend(&raw);
            let EntryTransaction::LegacyOrV0(mut tx) =
                wire::decode_batch(&batch)?.transactions.remove(0)
            else {
                anyhow::bail!("v0 expected")
            };
            let solana_message::VersionedMessage::V0(message) = &mut tx.message else {
                anyhow::bail!("v0 expected")
            };
            message.instructions[index].data = changed;
            // Counterfactual WSOL funding must track the tested gross input.
            message.instructions[2].data[4..12].copy_from_slice(&amount.to_le_bytes());
            bincode::serialize(&tx)?
        } else {
            wire::fixture_v1_instruction_data(&raw, &[(index, changed)])?
        };
        rows.push(json!({"scenario":scenario,"amount":amount,"original_message_unchanged":raw == modified,"transaction_base64":STANDARD.encode(modified)}));
    }
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&args[2])?;
    file.write_all(&serde_json::to_vec_pretty(
        &json!({"offline_unsigned_only":true,"rows":rows}),
    )?)?;
    Ok(())
}

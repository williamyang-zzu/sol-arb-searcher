//! Offline unsigned same-version messages for fixed-bank compatibility checks.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::{view::EntryTransaction, wire};
use std::io::Write;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 3, "BANK_JSON NEW_OUTPUT");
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
    let instructions = bank["target"]["instructions"]
        .as_array()
        .context("instructions")?;
    let index = instructions
        .iter()
        .position(|i| {
            i["program"]
                .as_str()
                .is_some_and(|p| p.starts_with("JUP6") || p.starts_with("pAMM"))
        })
        .context("selected swap")?;
    let jupiter = instructions[index]["program"]
        .as_str()
        .context("program")?
        .starts_with("JUP6");
    let data: Vec<_> = instructions[index]["data"]
        .as_array()
        .context("data")?
        .iter()
        .map(|b| u8::try_from(b.as_u64().context("byte")?).map_err(Into::into))
        .collect::<Result<_>>()?;
    let original_amount = u64::from_le_bytes(data[8..16].try_into()?);
    let mut rows = vec![
        json!({"scenario":"original-unchanged","amount":original_amount,"original_message_unchanged":true,"transaction_base64":STANDARD.encode(&raw)}),
    ];
    for (scenario, amount, fee) in [
        ("original-input-minimum1", original_amount, 85_u16),
        ("small-odd-input-minimum1", 1_000_000_001, 85),
        ("small-input-fee1", 2_000_000_003, 1),
        ("small-input-fee9999", 3_000_000_007, 9999),
    ] {
        if !jupiter && fee != 85 {
            continue;
        }
        let mut changed = data.clone();
        changed[8..16].copy_from_slice(&amount.to_le_bytes());
        changed[16..24].copy_from_slice(&1_u64.to_le_bytes());
        if jupiter {
            changed[26..28].copy_from_slice(&fee.to_le_bytes());
        }
        let mut entry = wire::fixture_batch(&[]);
        entry[48..56].copy_from_slice(&1_u64.to_le_bytes());
        entry.extend(&raw);
        let encoded = match wire::decode_batch(&entry)?.transactions.remove(0) {
            EntryTransaction::LegacyOrV0(mut tx) => {
                match &mut tx.message {
                    solana_message::VersionedMessage::Legacy(m) => {
                        m.instructions[index].data = changed;
                    }
                    solana_message::VersionedMessage::V0(m) => m.instructions[index].data = changed,
                }
                bincode::serialize(&tx)?
            }
            EntryTransaction::V1(_) => {
                wire::fixture_v1_instruction_data(&raw, &[(index, changed)])?
            }
        };
        rows.push(json!({"scenario":scenario,"amount":amount,"platform_fee_bps":if jupiter {Some(fee)}else{None},"original_message_unchanged":false,"transaction_base64":STANDARD.encode(encoded)}));
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[2])?;
    file.write_all(&serde_json::to_vec_pretty(
        &json!({"offline_unsigned_only":true,"rows":rows}),
    )?)?;
    Ok(())
}

//! Offline unsigned original-version OKX counterfactuals; never submits a message.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::wire;
use std::io::Write;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 3, "BANK NEW_VARIANTS");
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank budget"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let row = &bank["target"];
    let original_wire = STANDARD.decode(row["transaction_base64"].as_str().context("wire")?)?;
    let ix = &row["instructions"][1];
    let data: Vec<_> = ix["data"]
        .as_array()
        .context("data")?
        .iter()
        .map(|v| u8::try_from(v.as_u64().context("byte")?).map_err(Into::into))
        .collect::<Result<_>>()?;
    ensure!(
        data.len() == 171 && ix["program"] == "proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u",
        "envelope"
    );
    let mut rows = vec![
        json!({"scenario":"original-unchanged","original_message_unchanged":true,"transaction_base64":STANDARD.encode(&original_wire)}),
    ];
    for (name, total, weights) in [
        (
            "small-odd-input",
            1_000_000_001_u64,
            [4551_u16, 3333, 1304, 812],
        ),
        (
            "medium-odd-input",
            1_000_000_000_003,
            [4551, 3333, 1304, 812],
        ),
        ("larger-pump-weight", 1_000_000_007, [1000, 8000, 500, 500]),
        ("rounding-weight", 2_000_000_003, [3333, 3334, 2222, 1111]),
    ] {
        let mut changed = data.clone();
        changed[16..24].copy_from_slice(&total.to_le_bytes());
        // Current-bank counterfactual minimum only, not a live policy adjustment.
        changed[24..32].copy_from_slice(&1_u64.to_le_bytes());
        changed[32..34].copy_from_slice(&0_u16.to_le_bytes());
        for (offset, weight) in [39, 43, 47, 51].into_iter().zip(weights) {
            changed[offset..offset + 2].copy_from_slice(&weight.to_le_bytes());
        }
        let encoded = wire::fixture_v1_instruction_data(&original_wire, &[(1, changed)])?;
        rows.push(json!({"scenario":name,"original_message_unchanged":false,"amount":total,"pump_weight_bps":weights[1],"transaction_base64":STANDARD.encode(encoded)}));
    }
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&args[2])?
        .write_all(&serde_json::to_vec_pretty(
            &json!({"offline_unsigned_only":true,"rows":rows}),
        )?)?;
    Ok(())
}

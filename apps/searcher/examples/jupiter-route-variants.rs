//! Offline unsigned original-version fee/parallel allocation controls. No network.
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
    let target = &bank["target"];
    let raw = STANDARD.decode(target["transaction_base64"].as_str().context("wire")?)?;
    let (index, ix) = target["instructions"]
        .as_array()
        .context("instructions")?
        .iter()
        .enumerate()
        .find(|(_, ix)| ix["program"] == "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4")
        .context("route")?;
    let data: Vec<_> = ix["data"]
        .as_array()
        .context("data")?
        .iter()
        .map(|v| u8::try_from(v.as_u64().context("byte")?).map_err(Into::into))
        .collect::<Result<_>>()?;
    let mut rows = vec![
        json!({"scenario":"original-unchanged","amount":u64::from_le_bytes(data[8..16].try_into()?),"original_message_unchanged":true,"transaction_base64":STANDARD.encode(&raw)}),
    ];
    for (name, amount) in [
        ("small-odd-input", 1_000_000_007u64),
        ("medium-odd-input", 5_000_000_123),
        ("tiny-rounding", 10_013),
    ] {
        let mut changed = data.clone();
        changed[8..16].copy_from_slice(&amount.to_le_bytes());
        changed[16..24].copy_from_slice(&1u64.to_le_bytes());
        changed[24..26].copy_from_slice(&0u16.to_le_bytes());
        let mut replacements = vec![(index, changed)];
        for (n, setup) in target["instructions"]
            .as_array()
            .context("setup")?
            .iter()
            .enumerate()
        {
            if setup["program"] == "11111111111111111111111111111111"
                && setup["accounts"][1] == ix["accounts"][1]
            {
                let mut d: Vec<u8> = setup["data"]
                    .as_array()
                    .context("transfer")?
                    .iter()
                    .map(|v| u8::try_from(v.as_u64().context("byte")?).map_err(Into::into))
                    .collect::<Result<_>>()?;
                ensure!(
                    d.len() == 12 && d[..4] == [2, 0, 0, 0],
                    "funding System transfer"
                );
                d[4..12].copy_from_slice(&amount.to_le_bytes());
                replacements.push((n, d));
            }
        }
        let encoded = wire::fixture_v1_instruction_data(&raw, &replacements)?;
        rows.push(json!({"scenario":name,"amount":amount,"original_message_unchanged":false,"transaction_base64":STANDARD.encode(encoded)}));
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

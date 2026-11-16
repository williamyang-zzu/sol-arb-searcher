//! Offline original-v1 controls for a predecessor-dependent OKX plan. Never sends.
use anyhow::{ensure, Context, Result};
use arb_protocol_adapters::router::okx_plan::Plan;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::wire;
use std::io::Write;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 3, "BANK_JSON NEW_VARIANTS_JSON");
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank budget"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let target = &bank["target"];
    let raw = STANDARD.decode(target["transaction_base64"].as_str().context("wire")?)?;
    let ix = &target["instructions"][2];
    ensure!(
        ix["program"] == "proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u",
        "outer program"
    );
    let data: Vec<_> = ix["data"]
        .as_array()
        .context("data")?
        .iter()
        .map(|v| u8::try_from(v.as_u64().context("byte")?).map_err(Into::into))
        .collect::<Result<_>>()?;
    let plan = Plan::decode(&data).map_err(|_| anyhow::anyhow!("plan"))?;
    ensure!(
        plan.predecessor_buy().is_ok() && data.len() == 104,
        "original shape"
    );
    let mut rows = vec![
        json!({"scenario":"original-unchanged","transaction_base64":STANDARD.encode(&raw),"amount":plan.args.amount_in}),
    ];
    for (name, amount) in [
        ("small-odd-input", 100_000_003_u64),
        ("half-input", 583_423_287),
        ("odd-input", 1_000_000_001),
        ("larger-input", 2_000_000_003),
    ] {
        let mut changed = data.clone();
        changed[16..24].copy_from_slice(&amount.to_le_bytes());
        // Counterfactual final minimum only. Never a production admission change.
        changed[24..32].copy_from_slice(&1_u64.to_le_bytes());
        changed[32..34].copy_from_slice(&0_u16.to_le_bytes());
        rows.push(json!({"scenario":name,"transaction_base64":STANDARD.encode(wire::fixture_v1_instruction_data(&raw,&[(2,changed)])?),"amount":amount}));
    }
    for (name, candidate) in [("forced-kipseli", 0_u8), ("forced-zerofi", 1)] {
        let mut changed = data.clone();
        changed[24..32].copy_from_slice(&1_u64.to_le_bytes());
        changed[32..34].copy_from_slice(&0_u16.to_le_bytes());
        changed[85] = 1; // Official SelectionMode::Forced(u8), not an Auto permission.
        changed.insert(86, candidate);
        ensure!(Plan::decode(&changed).is_ok(), "forced syntax");
        rows.push(json!({"scenario":name,"transaction_base64":STANDARD.encode(wire::fixture_v1_instruction_data(&raw,&[(2,changed)])?),"amount":plan.args.amount_in}));
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[2])?
        .write_all(&serde_json::to_vec_pretty(
            &json!({"offline_unsigned_only":true,"rows":rows}),
        )?)?;
    Ok(())
}

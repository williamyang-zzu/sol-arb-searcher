//! Offline component execution messages paired with the entire original envelope.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::wire;
use solana_instruction::{AccountMeta, Instruction};
use solana_message::{Message, VersionedMessage};
use solana_transaction::versioned::VersionedTransaction;
use std::io::Write;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 3, "BANK_JSON NEW_OUTPUT");
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank budget"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let main = &bank["target"]["instructions"][4];
    ensure!(
        main["program"] == "pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA",
        "selected Pump"
    );
    let original: Vec<u8> = main["data"]
        .as_array()
        .context("data")?
        .iter()
        .map(|n| u8::try_from(n.as_u64().context("byte")?).map_err(Into::into))
        .collect::<Result<_>>()?;
    ensure!(original.len() == 25, "original data");
    let raw = STANDARD.decode(
        bank["target"]["transaction_base64"]
            .as_str()
            .context("wire")?,
    )?;
    let payer = bank["target"]["keys"][0]
        .as_str()
        .context("payer")?
        .parse()?;
    let original_amount = u64::from_le_bytes(original[8..16].try_into()?);
    let mut rows = Vec::new();
    for (name, amount) in [
        ("original-input-and-minimum", original_amount),
        ("small-odd-input-minimum1", 1_000_000_001),
        ("second-odd-input-minimum1", 2_000_000_003),
    ] {
        let mut data = original.clone();
        data[8..16].copy_from_slice(&amount.to_le_bytes());
        if name != "original-input-and-minimum" {
            data[16..24].copy_from_slice(&1_u64.to_le_bytes());
        }
        let component = Instruction {
            program_id: main["program"].as_str().context("program")?.parse()?,
            accounts: main["accounts"]
                .as_array()
                .context("accounts")?
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    let key = k.as_str().context("key")?.parse()?;
                    Ok(if main["writable"][i] == true {
                        AccountMeta::new(key, key == payer)
                    } else {
                        AccountMeta::new_readonly(key, key == payer)
                    })
                })
                .collect::<Result<_>>()?,
            data: data.clone(),
        };
        let mut tx = VersionedTransaction {
            signatures: vec![solana_signature::Signature::default()],
            message: VersionedMessage::Legacy(Message::new(&[component], Some(&payer))),
        };
        tx.message
            .set_recent_blockhash(solana_hash::Hash::new_from_array([1; 32]));
        let encoded = wire::fixture_v1_instruction_data(&raw, &[(4, data)])?;
        rows.push(json!({"scenario":name,"amount":amount,"original_message_unchanged":encoded==raw,"transaction_base64":STANDARD.encode(encoded),"execution_transaction_base64":STANDARD.encode(bincode::serialize(&tx)?)}));
    }
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&args[2])?
        .write_all(&serde_json::to_vec_pretty(
            &json!({"offline_unsigned_only":true,"component_only":true,"rows":rows}),
        )?)?;
    Ok(())
}

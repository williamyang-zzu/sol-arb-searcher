//! Offline unsigned Legacy controls for one captured direct compact buy; no config or RPC.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use solana_message::VersionedMessage;
use solana_transaction::versioned::VersionedTransaction;
use std::io::Write;

fn main() {
    if run().is_err() {
        eprintln!("offline compact-buy fixture preparation failed [redacted]");
        std::process::exit(2);
    }
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: pump-direct-buy-variants BANK_JSON NEW_OUTPUT_JSON"
    );
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank budget"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let raw = STANDARD.decode(
        bank["target"]["transaction_base64"]
            .as_str()
            .context("original wire")?,
    )?;
    let tx: VersionedTransaction = bincode::deserialize(&raw)?;
    tx.sanitize()?;
    let VersionedMessage::Legacy(message) = &tx.message else {
        anyhow::bail!("fixed Legacy original");
    };
    let ix = message.instructions.get(6).context("direct instruction")?;
    ensure!(
        arb_protocol_adapters::router::compat::is_buy_exact_quote_v2(&ix.data)
            && ix.accounts.len() == 17,
        "fixed compact shape"
    );
    let amount = u64::from_le_bytes(ix.data[8..16].try_into()?);
    let mut rows = vec![
        json!({"scenario":"original-input-and-minimum","amount":amount,"transaction_base64":STANDARD.encode(&raw)}),
    ];
    for (scenario, value) in [
        ("original-input-minimum-one", amount),
        ("one-sol-minimum-one", 1_000_000_000),
        ("point-one-sol-minimum-one", 100_000_000),
        ("odd-input-minimum-one", 1_000_000_007),
        ("tiny-rounding-minimum-one", 10_013),
    ] {
        let mut changed = tx.clone();
        let VersionedMessage::Legacy(message) = &mut changed.message else {
            unreachable!()
        };
        message.instructions[6].data[8..16].copy_from_slice(&value.to_le_bytes());
        message.instructions[6].data[16..24].copy_from_slice(&1_u64.to_le_bytes());
        changed.sanitize()?;
        rows.push(json!({"scenario":scenario,"amount":value,"transaction_base64":STANDARD.encode(bincode::serialize(&changed)?)}));
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&args[2])?.write_all(&serde_json::to_vec_pretty(&json!({"local_only":true,"signature_verification_required_forbidden_on_live_send":true,"original_signatures_do_not_authenticate_counterfactuals":true,"rows":rows}))?)?;
    println!("prepared bounded original-version unsigned compact-buy controls");
    Ok(())
}

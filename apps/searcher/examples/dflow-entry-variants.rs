//! Unsigned, offline controlled `DFlow` action messages. No signing or RPC API.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::{view::TransactionView, wire};
use solana_instruction::{AccountMeta, Instruction};
use solana_message::{Message, VersionedMessage};
use solana_transaction::versioned::VersionedTransaction;
use std::io::Write;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 3, "BANK_JSON NEW_OUTPUT");
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank bound"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let target = &bank["target"];
    let raw = STANDARD.decode(target["transaction_base64"].as_str().context("wire")?)?;
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
    batch.extend(&raw);
    let tx = wire::decode_batch(&batch)?.transactions.remove(0);
    let orig = &tx.instructions()[0];
    ensure!(
        orig.data.len() == 182 && orig.accounts.len() == 82,
        "original envelope"
    );
    let user = tx.keys()[usize::from(orig.accounts[3])];
    let mut rows = vec![
        json!({"scenario":"original-unchanged","transaction_base64":STANDARD.encode(&raw),"execution_transaction_base64":STANDARD.encode(&raw),"original_message_unchanged":true}),
    ];
    for (name, amount) in [
        ("original-pump-budget", 83_879_562_211_u64),
        ("small-odd-budget", 1_000_000_001),
        ("second-odd-budget", 2_000_000_003),
        ("small-rounding-budget", 99_999_999),
        ("larger-odd-budget", 5_000_000_007),
    ] {
        let mut data = orig.data[..8].to_vec();
        data.extend(1_u32.to_le_bytes());
        data.push(82);
        data.extend(amount.to_le_bytes());
        data.push(1);
        data.extend(1_u64.to_le_bytes());
        data.extend(10_000_u16.to_le_bytes());
        data.extend(0_u16.to_le_bytes());
        let ix = Instruction {
            program_id: tx.keys()[usize::from(orig.program_id_index)],
            accounts: (0..11)
                .chain(50..65)
                .map(|i| {
                    let j = usize::from(orig.accounts[i]);
                    if tx.writable(j) {
                        AccountMeta::new(tx.keys()[j], tx.keys()[j] == user)
                    } else {
                        AccountMeta::new_readonly(tx.keys()[j], tx.keys()[j] == user)
                    }
                })
                .collect(),
            data,
        };
        let message = Message::new(&[ix], Some(&user));
        let out = VersionedTransaction {
            signatures: vec![solana_signature::Signature::default()],
            message: VersionedMessage::Legacy(message),
        };
        let mut outer = orig.data.clone();
        outer[150..158].copy_from_slice(&amount.to_le_bytes());
        let encoded = wire::fixture_v1_instruction_data(&raw, &[(0, outer)])?;
        rows.push(json!({"scenario":name,"amount":amount,"component_only":true,"original_message_unchanged":encoded==raw,"transaction_base64":STANDARD.encode(encoded),"execution_transaction_base64":STANDARD.encode(bincode::serialize(&out)?)}));
    }
    // Characterize the other observed flag value; this does NOT authorize it.
    let flag_control = rows
        .iter()
        .find(|r| r["scenario"] == "small-odd-budget")
        .context("control")?
        .clone();
    let bytes = STANDARD.decode(
        flag_control["execution_transaction_base64"]
            .as_str()
            .context("wire")?,
    )?;
    let mut control: VersionedTransaction = bincode::deserialize(&bytes)?;
    let VersionedMessage::Legacy(message) = &mut control.message else {
        anyhow::bail!("local legacy control")
    };
    message.instructions[0].data[21] = 0;
    rows.push(json!({"scenario":"small-odd-budget-flag0-control","amount":1_000_000_001_u64,"component_only":true,"control_only":true,"original_message_unchanged":false,"execution_transaction_base64":STANDARD.encode(bincode::serialize(&control)?)}));
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&args[2])?
        .write_all(&serde_json::to_vec_pretty(
            &json!({"offline_unsigned_only":true,"rows":rows}),
        )?)?;
    Ok(())
}

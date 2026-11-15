//! Offline original-wire account-footprint inspection. No configuration or RPC.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::{view::TransactionView, wire};
fn main() -> Result<()> {
    let path = std::env::args().nth(1).context("public audit JSONL path")?;
    ensure!(
        std::fs::metadata(&path)?.len() < 4 * 1024 * 1024,
        "byte budget"
    );
    for line in std::fs::read_to_string(path)?.lines().take(8) {
        let row: Value = serde_json::from_str(line)?;
        let inspection = &row["inspection"];
        let mut batch = wire::fixture_batch(&[]);
        batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
        batch.extend(STANDARD.decode(inspection["transaction_base64"].as_str().context("wire")?)?);
        let tx = wire::decode_batch(&batch)?.transactions.remove(0);
        let keys = inspection["resolved_execution_keys"]
            .as_array()
            .context("keys")?;
        let instructions: Vec<_> = tx.instructions().iter().enumerate().map(|(index, ix)| {
            json!({"index":index,"program":keys[usize::from(ix.program_id_index)],"data":ix.data,"accounts":ix.accounts.iter().map(|i|json!({"key":keys[usize::from(*i)],"writable":tx.writable(usize::from(*i))})).collect::<Vec<_>>()})
        }).collect();
        println!(
            "{}",
            json!({"signature":row["signature"],"slot":row["slot"],"instructions":instructions})
        );
    }
    Ok(())
}

//! Offline inspection of bounded public Entry captures using production decoding/extraction.
//! No dotenv, RPC, wallet, signing or service startup.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sol_arb_searcher::shred::{
    transaction::{extract, is_entry_target, resolve_keys},
    view::{EntryTransaction, TransactionView},
    wire::{decode_batch, MAX_ENTRY_BYTES},
};
use std::{collections::BTreeMap, io::Read, path::Path};

fn inspect(path: &Path) -> Result<Value> {
    let file = std::fs::File::open(path).context("capture unavailable")?;
    let mut bytes = Vec::new();
    file.take(u64::try_from(MAX_ENTRY_BYTES)?.saturating_add(1))
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_ENTRY_BYTES, "capture byte budget");
    let batch = decode_batch(&bytes).context("capture rejected by production decoder")?;
    let mut outcomes = BTreeMap::<String, u64>::new();
    for tx in &batch.transactions {
        let version = match tx {
            EntryTransaction::LegacyOrV0(tx) if tx.message.address_table_lookups().is_some() => {
                "v0"
            }
            EntryTransaction::LegacyOrV0(_) => "legacy",
            EntryTransaction::V1(_) => "v1",
        };
        let outcome = if tx.validate().is_err() {
            "invalid"
        } else if !is_entry_target(tx) {
            "no-supported-target-program"
        } else {
            match resolve_keys(tx, 0, &[]).and_then(|keys| extract(tx, &keys)) {
                Ok(_) => "supported-intent",
                Err(arb_protocol_adapters::impact::ImpactError::State) => "unknown-state-or-alt",
                Err(_) => "unsupported-intent",
            }
        };
        *outcomes.entry(format!("{version}:{outcome}")).or_default() += 1;
    }
    Ok(
        json!({"file":path.file_name().and_then(|n| n.to_str()),"sha256":format!("{:x}",Sha256::digest(&bytes)),"wire":batch.counters,"outcomes":outcomes,"prediction_performed":false}),
    )
}

fn main() -> Result<()> {
    let paths = std::env::args_os().skip(1).collect::<Vec<_>>();
    ensure!(
        !paths.is_empty() && paths.len() <= 64,
        "require 1..64 public Entry capture paths"
    );
    let rows = paths
        .iter()
        .map(|p| inspect(Path::new(p)))
        .collect::<Result<Vec<_>>>()?;
    serde_json::to_writer_pretty(std::io::stdout(), &json!({"offline_only":true,"rows":rows}))?;
    Ok(())
}

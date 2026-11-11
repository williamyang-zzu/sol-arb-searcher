//! Offline parser-boundary audit of saved public Legacy transactions.
//! Counterfactual byte variants are never signed, serialized or sent. Their
//! local acceptance does not establish deployed optional-field semantics.
//! No dotenv, network, runtime configuration, state cache or wallet is loaded.
use anyhow::{ensure, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{impact::SwapIntent, pump};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use bincode::Options;
use serde_json::{json, Value};
use sol_arb_searcher::shred::transaction::{extract, resolve_keys};
use solana_message::VersionedMessage;
use solana_transaction::versioned::VersionedTransaction;
use std::{io::Read, path::Path};

fn variant(tx: &VersionedTransaction, keys: &[Address], index: usize, data: Vec<u8>) -> Value {
    let mut hypothetical = tx.clone();
    let VersionedMessage::Legacy(message) = &mut hypothetical.message else {
        unreachable!("Legacy input checked before variants");
    };
    let ix = &mut message.instructions[index];
    ix.data = data;
    let accounts = ix.accounts.iter().map(|i| keys[usize::from(*i)]).collect();
    let decoded = SwapIntent::decode(pump::program_id(), accounts, &ix.data);
    let length = ix.data.len();
    let extracted = extract(&hypothetical, keys);
    json!({"data_length":length,"decode":decoded.as_ref().map(|_| "supported").map_err(|e|format!("{e:?}")),"extract":extracted.as_ref().map(|_| "supported").map_err(|e|format!("{e:?}"))})
}

fn inspect(row: &Value) -> Result<Value> {
    ensure!(row["fetch"] == "ok", "saved fetch not successful");
    let inspection = &row["inspection"];
    let encoded = inspection["transaction_base64"]
        .as_str()
        .context("saved transaction absent")?;
    ensure!(encoded.len() <= 1644, "transaction base64 budget");
    let bytes = STANDARD.decode(encoded)?;
    ensure!(bytes.len() <= 1232, "transaction byte budget");
    let tx: VersionedTransaction = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(1232)
        .reject_trailing_bytes()
        .deserialize(&bytes)?;
    ensure!(
        tx.signatures.first().map(ToString::to_string).as_deref() == row["signature"].as_str(),
        "saved signature mismatch"
    );
    ensure!(
        matches!(tx.message, VersionedMessage::Legacy(_)),
        "Legacy audit only"
    );
    let slot = row["slot"].as_u64().context("saved slot absent")?;
    let keys = resolve_keys(&tx, slot, &[])?;
    let pump_indexes: Vec<_> = tx
        .message
        .instructions()
        .iter()
        .enumerate()
        .filter(|(_, ix)| keys[usize::from(ix.program_id_index)] == pump::program_id())
        .map(|(index, _)| index)
        .collect();
    ensure!(
        pump_indexes.len() == 1,
        "one direct Pump instruction required"
    );
    let index = pump_indexes[0];
    let ix = &tx.message.instructions()[index];
    ensure!(ix.data.len() == 24, "exact 24-byte input required");
    ensure!(
        ix.data[..8] == arb_protocol_adapters::impact::PUMP_BUY_EXACT_QUOTE,
        "old exact-quote discriminator required"
    );
    let mut variants = serde_json::Map::new();
    variants.insert(
        "original".into(),
        variant(&tx, &keys, index, ix.data.clone()),
    );
    for (name, tail) in [
        ("explicit-false", vec![0]),
        ("explicit-true", vec![1]),
        ("invalid-bool", vec![2]),
        ("overlong", vec![0, 0]),
    ] {
        let mut data = ix.data.clone();
        data.extend(tail);
        variants.insert(name.into(), variant(&tx, &keys, index, data));
    }
    variants.insert(
        "truncated-u64".into(),
        variant(&tx, &keys, index, ix.data[..23].to_vec()),
    );
    Ok(
        json!({"signature":row["signature"],"slot":slot,"instruction_index":index,
        "original_data_base64":STANDARD.encode(&ix.data),
        "provider_reported_executed_successfully":inspection["executed_successfully"],
        "variants":variants,"rpc_or_simulation_requests":0,
        "proof_limit":"local parser boundaries only; hypothetical variants have invalid original signatures and are never sent; deployed semantics require the separate bytecode comparison"}),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: pump-wire-compat-audit SAVED_PUBLIC_JSONL NEW_OUTPUT_JSON"
    );
    let mut input = String::new();
    std::fs::File::open(&args[1])?
        .take(512 * 1024 + 1)
        .read_to_string(&mut input)?;
    ensure!(input.len() <= 512 * 1024, "input byte budget");
    let lines: Vec<_> = input.lines().collect();
    ensure!(!lines.is_empty() && lines.len() <= 64, "input row budget");
    let rows = lines
        .into_iter()
        .map(|line| inspect(&serde_json::from_str::<Value>(line)?))
        .collect::<Result<Vec<_>>>()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let output = options.open(Path::new(&args[2]))?;
    serde_json::to_writer_pretty(output, &json!({"offline_only":true,"rows":rows}))?;
    println!(
        "{}",
        json!({"completed":rows.len(),"offline_only":true,"production_behavior_changed":false})
    );
    Ok(())
}

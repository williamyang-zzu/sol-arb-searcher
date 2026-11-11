//! Capture one confirmed public bank and identified deployed programs for local
//! Pump wire comparison. Read-only RPC allowlist; no signing or send methods.
//! Endpoint is loaded internally from `SEARCHER_RPC_URL`, never exported.
use anyhow::{bail, ensure, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{impact::PUMP_BUY_EXACT_QUOTE, pump};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use bincode::Options;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sol_arb_searcher::shred::transaction::resolve_keys;
use solana_message::VersionedMessage;
use solana_transaction::versioned::VersionedTransaction;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const LOADER: &str = "BPFLoaderUpgradeab1e11111111111111111111111";
const PROGRAMS: [&str; 5] = [
    "pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA",
    "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ",
    "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
    "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb",
    "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL",
];

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)?;
    Ok(())
}
fn data(value: &Value) -> Result<Vec<u8>> {
    ensure!(
        value.pointer("/data/1").and_then(Value::as_str) == Some("base64"),
        "account encoding"
    );
    let encoded = value
        .pointer("/data/0")
        .and_then(Value::as_str)
        .context("account data absent")?;
    ensure!(encoded.len() <= 14 * 1024 * 1024, "account byte budget");
    let bytes = STANDARD.decode(encoded)?;
    ensure!(bytes.len() <= 10 * 1024 * 1024, "decoded account budget");
    Ok(bytes)
}
fn pointer(value: &Value) -> Result<Option<Address>> {
    ensure!(value["executable"] == true, "program not executable");
    let bytes = data(value)?;
    if value["owner"] == "BPFLoader2111111111111111111111111111111111" {
        ensure!(bytes.starts_with(&[127, 69, 76, 70]), "legacy loader ELF");
        return Ok(None);
    }
    ensure!(value["owner"] == LOADER, "unsupported program loader");
    ensure!(
        bytes.len() == 36 && bytes[..4] == 2_u32.to_le_bytes(),
        "loader Program layout"
    );
    Ok(Some(Address::new(bytes[4..36].try_into()?)))
}
struct Rpc {
    client: reqwest::Client,
    endpoint: String,
    count: usize,
}
impl Rpc {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        ensure!(
            self.count < 4 && matches!(method, "getGenesisHash" | "getMultipleAccounts"),
            "read-only RPC budget"
        );
        if self.count > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        self.count += 1;
        let mut response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0","id":self.count,"method":method,"params":params}))
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("RPC transport-or-timeout; no retry"))?;
        ensure!(
            response.status().is_success(),
            "HTTP {}; no retry",
            response.status().as_u16()
        );
        let mut bytes = vec![];
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| anyhow::anyhow!("RPC response read failed"))?
        {
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= 32 * 1024 * 1024,
                "RPC response budget"
            );
            bytes.extend_from_slice(&chunk);
        }
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("RPC invalid JSON"))?;
        if value.get("error").is_some() {
            bail!(
                "RPC numeric code {:?}; message redacted; no retry",
                value.pointer("/error/code").and_then(Value::as_i64)
            );
        }
        println!(
            "{}",
            json!({"request":self.count,"method":method,"ok":true})
        );
        value.get("result").cloned().context("RPC missing result")
    }
}

fn variants(tx: &VersionedTransaction, index: usize) -> Result<Vec<Value>> {
    let mut results = vec![];
    for controlled in [false, true] {
        for (name, tail) in [
            ("omitted", vec![]),
            ("false", vec![0]),
            ("true", vec![1]),
            ("invalid-bool", vec![2]),
            ("overlong", vec![0, 0]),
            ("truncated", vec![]),
        ] {
            let mut copy = tx.clone();
            let VersionedMessage::Legacy(message) = &mut copy.message else {
                bail!("Legacy only");
            };
            let bytes = &mut message.instructions[index].data;
            if controlled {
                bytes[8..16].copy_from_slice(&1_000_000_u64.to_le_bytes());
                bytes[16..24].copy_from_slice(&1_u64.to_le_bytes());
            }
            if name == "truncated" {
                bytes.truncate(23);
            } else {
                bytes.extend(tail);
            }
            results.push(json!({"scenario":if controlled {"controlled-amounts"} else {"original-amounts"},"variant":name,"transaction_base64":STANDARD.encode(bincode::serialize(&copy)?),"signature_verification_performed":false}));
        }
    }
    Ok(results)
}

#[tokio::main]
#[allow(clippy::too_many_lines)] // One bounded atomic-bank capture, with all provenance checks kept together.
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: pump-svm-fixture SAVED_PUBLIC_JSONL NEW_RUN_DIR"
    );
    let run = Path::new(&args[2]);
    std::fs::create_dir(run)?;
    let mut input = String::new();
    std::fs::File::open(&args[1])?
        .take(512 * 1024 + 1)
        .read_to_string(&mut input)?;
    ensure!(input.len() <= 512 * 1024, "input bytes");
    let rows: Vec<Value> = input
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    ensure!(!rows.is_empty() && rows.len() <= 4, "transaction count1..4");
    let mut keys = BTreeSet::<Address>::new();
    let mut transactions = vec![];
    for row in rows {
        ensure!(row["fetch"] == "ok", "original fetch absent");
        let encoded = row
            .pointer("/inspection/transaction_base64")
            .and_then(Value::as_str)
            .context("original bytes absent")?;
        ensure!(encoded.len() <= 1644, "encoded transaction budget");
        let bytes = STANDARD.decode(encoded)?;
        let tx: VersionedTransaction = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(1232)
            .reject_trailing_bytes()
            .deserialize(&bytes)?;
        ensure!(
            matches!(tx.message, VersionedMessage::Legacy(_)),
            "Legacy only"
        );
        let signature = row["signature"].as_str().context("signature absent")?;
        ensure!(
            tx.signatures.first().map(ToString::to_string).as_deref() == Some(signature),
            "signature mismatch"
        );
        let resolved = resolve_keys(&tx, row["slot"].as_u64().context("slot absent")?, &[])?;
        let indexes: Vec<_> = tx
            .message
            .instructions()
            .iter()
            .enumerate()
            .filter(|(_, ix)| resolved[usize::from(ix.program_id_index)] == pump::program_id())
            .map(|(i, _)| i)
            .collect();
        ensure!(indexes.len() == 1, "single direct Pump required");
        let index = indexes[0];
        let ix = &tx.message.instructions()[index];
        ensure!(
            ix.data.len() == 24 && ix.data[..8] == PUMP_BUY_EXACT_QUOTE,
            "old24-byte exact-quote only"
        );
        keys.extend(resolved);
        transactions.push(json!({"signature":signature,"historical_slot":row["slot"],"payer":tx.message.static_account_keys()[0].to_string(),"pump_instruction_index":index,"variants":variants(&tx,index)?}));
    }
    let programs: Vec<Address> = PROGRAMS
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()?;
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("SEARCHER_RPC_URL")
        .map_err(|_| anyhow::anyhow!("SEARCHER_RPC_URL required"))?;
    ensure!(!endpoint.is_empty(), "SEARCHER_RPC_URL empty");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| anyhow::anyhow!("RPC client unavailable"))?;
    let mut rpc = Rpc {
        client,
        endpoint,
        count: 0,
    };
    let genesis = rpc.call("getGenesisHash", json!([])).await?;
    ensure!(
        genesis == "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
        "mainnet genesis mismatch"
    );
    let probe = rpc
        .call(
            "getMultipleAccounts",
            json!([PROGRAMS,{"encoding":"base64","commitment":"confirmed"}]),
        )
        .await?;
    let program_values = probe["value"].as_array().context("program probe values")?;
    write(
        &run.join("program-probe.json"),
        &serde_json::to_vec_pretty(&probe)?,
    )?;
    ensure!(
        program_values.len() == programs.len(),
        "program count mismatch"
    );
    let pointers = program_values
        .iter()
        .map(pointer)
        .collect::<Result<Vec<_>>>()?;
    keys.extend(&programs);
    keys.extend(pointers.iter().flatten());
    for s in [
        "SysvarC1ock11111111111111111111111111111111",
        "SysvarRent111111111111111111111111111111111",
    ] {
        keys.insert(s.parse()?);
    }
    ensure!(keys.len() <= 96, "atomic account cohort budget");
    let keys: Vec<_> = keys.into_iter().collect();
    let bank=rpc.call("getMultipleAccounts",json!([keys.iter().map(ToString::to_string).collect::<Vec<_>>(),{"encoding":"base64","commitment":"confirmed","minContextSlot":probe["context"]["slot"]}])).await?;
    let slot = bank["context"]["slot"].as_u64().context("context absent")?;
    write(
        &run.join("bank-response.json"),
        &serde_json::to_vec_pretty(&bank)?,
    )?;
    let accounts = bank["value"].as_array().context("bank values absent")?;
    ensure!(keys.len() == accounts.len(), "bank count mismatch");
    let mut artifacts = vec![];
    for (i, (program, expected)) in programs.iter().zip(&pointers).enumerate() {
        let value = &accounts[keys.binary_search(program).expect("required program")];
        ensure!(pointer(value)? == *expected, "program pointer changed");
        let (raw, offset, deployed) = if let Some(expected) = expected {
            let value = &accounts[keys.binary_search(expected).expect("required ProgramData")];
            ensure!(
                value["owner"] == LOADER && value["executable"] == false,
                "ProgramData owner/executable"
            );
            let raw = data(value)?;
            ensure!(
                raw.len() >= 49
                    && raw[..4] == 3_u32.to_le_bytes()
                    && raw[45..49] == [127, 69, 76, 70],
                "ProgramData/ELF layout"
            );
            let slot = u64::from_le_bytes(raw[4..12].try_into()?);
            (raw, 45, Some(slot))
        } else {
            (data(value)?, 0, None)
        };
        let filename = format!("program-{i}.so");
        write(&run.join(&filename), &raw[offset..])?;
        artifacts.push(json!({"program":program.to_string(),"programdata":expected.map(|a|a.to_string()),"last_deployed_slot":deployed,"account_image_sha256":hash(&raw),"code_capacity_sha256":hash(&raw[offset..]),"code_capacity_bytes":raw.len()-offset,"file":filename}));
    }
    let fixture = json!({"context_slot":slot,"genesis_hash":genesis,"rpc_variable":"SEARCHER_RPC_URL","rpc_calls":rpc.count,"atomic_snapshot":true,"historical_prestate":false,
       "accounts":keys.iter().zip(accounts).map(|(k,v)|json!({"address":k.to_string(),"value":v})).collect::<Vec<_>>(),"programs":artifacts,"transactions":transactions,
       "scope":"one current confirmed bank; no claim of historical target pre-state; mutated transactions are for offline SVM only"});
    write(
        &run.join("fixture.json"),
        &serde_json::to_vec_pretty(&fixture)?,
    )?;
    println!(
        "{}",
        json!({"captured":true,"context_slot":slot,"accounts":keys.len(),"programs":programs.len(),"rpc_calls":rpc.count,"no_send":true})
    );
    Ok(())
}

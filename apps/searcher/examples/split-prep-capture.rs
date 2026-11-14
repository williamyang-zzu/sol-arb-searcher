//! Bounded read-only split/preparation evidence capture. New Stbot/DLMM images
//! are recorded for review, not implicitly trusted as an official ABI.
//! No signer, journal, simulation or send method. `MONITOR_RPC_URL` loads internally.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sol_arb_searcher::shred::{view::TransactionView, wire};
use std::{collections::BTreeSet, io::Write, path::Path, time::Duration};

const LOADER: &str = "BPFLoaderUpgradeab1e11111111111111111111111";
#[derive(Deserialize)]
struct Target {
    signature: String,
    slot: u64,
}
fn save(path: &Path, value: &Value) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)?
        .write_all(&serde_json::to_vec_pretty(value)?)?;
    Ok(())
}
struct Rpc {
    client: reqwest::Client,
    endpoint: String,
    calls: usize,
}
impl Rpc {
    async fn call(&mut self, method: &str, params: Value, limit: usize) -> Result<Value> {
        ensure!(
            self.calls < 12
                && matches!(
                    method,
                    "getGenesisHash" | "getTransaction" | "getMultipleAccounts"
                ),
            "read-only request budget"
        );
        if self.calls > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        self.calls += 1;
        let mut response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0","id":self.calls,"method":method,"params":params}))
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("RPC transport-or-timeout"))?;
        ensure!(
            response.status().is_success(),
            "HTTP status {}; no retry",
            response.status().as_u16()
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| anyhow::anyhow!("RPC body read"))?
        {
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= limit,
                "response byte budget"
            );
            bytes.extend(chunk);
        }
        let body: Value = serde_json::from_slice(&bytes)?;
        ensure!(
            body.get("error").is_none(),
            "RPC error; no fallback or retry"
        );
        body.get("result")
            .filter(|v| !v.is_null())
            .cloned()
            .context("RPC result absent")
    }
    async fn accounts(&mut self, keys: &[String]) -> Result<Value> {
        ensure!(
            !keys.is_empty() && keys.len() <= 100,
            "atomic account count budget"
        );
        let result = self
            .call(
                "getMultipleAccounts",
                json!([keys,{"encoding":"base64","commitment":"confirmed"}]),
                96 * 1024 * 1024,
            )
            .await?;
        ensure!(
            result["value"]
                .as_array()
                .is_some_and(|v| v.len() == keys.len()),
            "complete atomic account response"
        );
        Ok(result)
    }
}
fn data(v: &Value) -> Result<Vec<u8>> {
    ensure!(v["data"][1] == "base64", "base64 account encoding");
    Ok(STANDARD.decode(v["data"][0].as_str().context("account bytes")?)?)
}
#[tokio::main]
async fn main() {
    if run().await.is_err() {
        eprintln!("branch capture failed [details redacted]; no retry, wallet or send");
        std::process::exit(2);
    }
}
#[allow(clippy::too_many_lines)] // Keep capture, deployment and atomic-bank proof in one audit boundary.
async fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: split-prep-capture PUBLIC_INPUT_JSON NEW_OUTPUT_DIR"
    );
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 8192,
        "public input budget"
    );
    let inputs: Vec<Target> = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    ensure!(
        !inputs.is_empty() && inputs.len() <= 3,
        "one to three targets"
    );
    let out = Path::new(&args[2]);
    ensure!(out.is_absolute(), "absolute output");
    std::fs::create_dir(out)?;
    let spec: Value = serde_json::from_str(include_str!("../../../idl/split_prep_supported.json"))?;
    let pins = spec["controlled_programs"]
        .as_array()
        .context("pinned programs")?;
    ensure!(pins.len() <= 8, "fixed program count");
    let programs: Vec<String> = pins
        .iter()
        .map(|p| p["program"].as_str().context("program").map(str::to_owned))
        .collect::<Result<_>>()?;
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("MONITOR_RPC_URL")
        .map_err(|_| anyhow::anyhow!("MONITOR_RPC_URL required"))?;
    let mut rpc = Rpc {
        client: reqwest::Client::builder()
            .timeout(Duration::from_secs(35))
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        endpoint,
        calls: 0,
    };
    ensure!(
        rpc.call("getGenesisHash", json!([]), 1024).await?
            == "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
        "mainnet genesis"
    );
    let mut rows = Vec::new();
    for (n, input) in inputs.iter().enumerate() {
        let _: solana_signature::Signature = input.signature.parse()?;
        let r=rpc.call("getTransaction",json!([input.signature,{"encoding":"base64","commitment":"confirmed","maxSupportedTransactionVersion":1}]),512*1024).await?;
        ensure!(
            r["slot"].as_u64() == Some(input.slot) && r["meta"]["err"].is_null(),
            "successful original target slot"
        );
        let encoded = r["transaction"][0]
            .as_str()
            .context("original transaction")?;
        let mut bytes = wire::fixture_batch(&[]);
        bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
        bytes.extend(STANDARD.decode(encoded)?);
        let mut decoded = wire::decode_batch(&bytes)?;
        ensure!(
            decoded.transactions.len() == 1 && decoded.counters.padding_bytes == 0,
            "exact original transaction"
        );
        let tx = decoded.transactions.remove(0);
        tx.validate()
            .map_err(|_| anyhow::anyhow!("invalid transaction"))?;

        ensure!(
            tx.signatures().first().map(ToString::to_string).as_deref()
                == Some(input.signature.as_str()),
            "original identity"
        );
        let mut keys: Vec<_> = tx.keys().iter().map(ToString::to_string).collect();
        for kind in ["writable", "readonly"] {
            if let Some(loaded) = r["meta"]["loadedAddresses"][kind].as_array() {
                keys.extend(
                    loaded
                        .iter()
                        .map(|v| v.as_str().context("loaded key").map(str::to_owned))
                        .collect::<Result<Vec<_>>>()?,
                );
            }
        }
        ensure!(keys.len() <= 256, "resolved keys budget");
        let lookup_tables: Vec<_> = tx
            .lookups()
            .iter()
            .map(|l| l.account_key.to_string())
            .collect();
        let instructions:Vec<_>=tx.instructions().iter().enumerate().map(|(index,ix)|json!({"index":index,"program":keys[usize::from(ix.program_id_index)],"accounts":ix.accounts.iter().map(|i|&keys[usize::from(*i)]).collect::<Vec<_>>(),"writable":ix.accounts.iter().map(|i|tx.writable(usize::from(*i))).collect::<Vec<_>>(),"data":ix.data})).collect();
        rows.push(json!({"sample":n+1,"signature":input.signature,"slot":input.slot,"transaction_base64":encoded,"instructions":instructions,"keys":keys,"meta":r["meta"],"lookup_tables":lookup_tables}));
    }
    save(
        &out.join("targets.json"),
        &json!({"source":"MONITOR_RPC_URL","historical_prestate":false,"rows":rows}),
    )?;
    let header = rpc.accounts(&programs).await?;
    let mut images = Vec::new();
    for (program, v) in programs
        .iter()
        .zip(header["value"].as_array().context("program values")?)
    {
        ensure!(v["executable"] == true, "executable program");
        let b = data(v)?;
        let pd = if v["owner"] == LOADER {
            ensure!(
                b.len() == 36 && b[..4] == [2, 0, 0, 0],
                "upgradeable pointer"
            );
            Some(solana_pubkey::Pubkey::new_from_array(b[4..36].try_into()?).to_string())
        } else {
            ensure!(
                v["owner"] == "BPFLoader2111111111111111111111111111111111"
                    && b.starts_with(b"\x7fELF"),
                "legacy loader"
            );
            None
        };
        images.push(json!({"program":program,"programdata":pd}));
    }
    for (n, target) in rows.iter().enumerate() {
        let mut keys: BTreeSet<String> = target["keys"]
            .as_array()
            .context("keys")?
            .iter()
            .map(|k| k.as_str().map(str::to_owned).context("key"))
            .collect::<Result<_>>()?;
        keys.extend(programs.iter().cloned());
        keys.extend(
            target["lookup_tables"]
                .as_array()
                .context("lookup tables")?
                .iter()
                .map(|v| v.as_str().context("lookup key").map(str::to_owned))
                .collect::<Result<Vec<_>>>()?,
        );
        // Full pricing state for the existing estimator, in this same atomic
        // bank even when the target's compact CPI does not pass the fee PDA.
        let pump: solana_pubkey::Pubkey = "pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA".parse()?;
        let fee: solana_pubkey::Pubkey = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ".parse()?;
        keys.insert(
            solana_pubkey::Pubkey::find_program_address(&[b"fee_config", pump.as_ref()], &fee)
                .0
                .to_string(),
        );
        for p in &images {
            if let Some(pd) = p["programdata"].as_str() {
                keys.insert(pd.into());
            }
        }
        keys.extend([
            "SysvarC1ock11111111111111111111111111111111".into(),
            "SysvarRent111111111111111111111111111111111".into(),
        ]);
        let keys: Vec<_> = keys.into_iter().collect();
        let result = rpc.accounts(&keys).await?;
        let values = result["value"].as_array().context("atomic values")?;
        let find = |key: &str| -> Result<&Value> {
            keys.iter()
                .position(|k| k == key)
                .map(|i| &values[i])
                .context("atomic key absent")
        };
        let mut checked = Vec::new();
        for (image, pin) in images.iter().zip(pins) {
            let program = image["program"].as_str().context("program")?;
            let (code, slot) = if let Some(pd) = image["programdata"].as_str() {
                let p = find(program)?;
                let b = data(p)?;
                ensure!(
                    p["owner"] == LOADER
                        && p["executable"] == true
                        && b.len() == 36
                        && b[..4] == [2, 0, 0, 0]
                        && solana_pubkey::Pubkey::new_from_array(b[4..36].try_into()?).to_string()
                            == pd,
                    "atomic program pointer"
                );
                let v = find(pd)?;
                ensure!(
                    v["owner"] == LOADER && v["executable"] == false,
                    "atomic programdata owner"
                );
                let b = data(v)?;
                ensure!(
                    b.len() >= 45 && b[..4] == [3, 0, 0, 0],
                    "programdata layout"
                );
                (
                    b[45..].to_vec(),
                    Some(u64::from_le_bytes(b[4..12].try_into()?)),
                )
            } else {
                (data(find(program)?)?, None)
            };
            let hash = format!("{:x}", Sha256::digest(&code));
            ensure!(
                code.starts_with(b"\x7fELF")
                    && pin["code_sha256"] == hash
                    && pin["deployment_slot"].as_u64() == slot,
                "fixed deployment/image mismatch"
            );
            checked.push(json!({"program":program,"code_sha256":hash,"deployment_slot":slot}));
        }
        let accounts: Vec<_> = keys
            .iter()
            .zip(values)
            .map(|(address, value)| json!({"address":address,"value":value}))
            .collect();
        save(
            &out.join(format!("sample-{}.json", n + 1)),
            &json!({"atomic_snapshot":true,"context_slot":result["context"]["slot"],"historical_prestate":false,"source":"MONITOR_RPC_URL","programs":images,"fixed_images_checked":checked,"accounts":accounts,"target":target}),
        )?;
        println!(
            "{}",
            json!({"sample":n+1,"accounts":keys.len(),"fixed_images_match":true,"context_slot":result["context"]["slot"]})
        );
    }
    save(
        &out.join("capture-summary.json"),
        &json!({"read_only":true,"wallet_loaded":false,"rpc_calls":rpc.calls,"targets":rows.len(),"atomic_current_banks":true,"historical_prestate":false}),
    )?;
    Ok(())
}

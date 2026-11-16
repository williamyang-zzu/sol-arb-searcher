//! Bounded public evidence capture for one OKX Entry compatibility specimen.
//! Uses only the configured `MONITOR_RPC_URL` internally; no wallet or send API.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::{view::TransactionView, wire};
use solana_pubkey::Pubkey;
use std::{collections::BTreeSet, io::Write, path::Path, time::Duration};

const SIGNATURE: &str =
    "5cPpSM18QQVeGFeDXBn3odSuDQ5cTLtT27znHoTwjyZ8fy4PsAU1FBgWcsUC1C3NRWQBKu3hvrMTuXF1wfuwFVoT";
const OKX: &str = "proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u";
const LOADER: &str = "BPFLoaderUpgradeab1e11111111111111111111111";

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

async fn rpc(client: &reqwest::Client, url: &str, method: &str, params: Value) -> Result<Value> {
    let mut response = client
        .post(url)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= 96 * 1024 * 1024,
            "response budget"
        );
        bytes.extend(chunk);
    }
    let body: Value = serde_json::from_slice(&bytes)?;
    body.get("result")
        .filter(|v| !v.is_null())
        .cloned()
        .context("RPC result unavailable")
}

#[tokio::main]
async fn main() {
    if run().await.is_err() {
        eprintln!("OKX public capture failed [details redacted]; no retry, fallback or send");
        std::process::exit(2);
    }
}

#[allow(clippy::too_many_lines)] // Keep the finite capture and its provenance together.
async fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    ensure!(
        args.len() == 2 || (args.len() == 3 && args[2] == "--predecessor"),
        "absolute new output directory, optionally --predecessor"
    );
    let predecessor = args.len() == 3;
    let (signature, target_slot) = if predecessor {
        ("2y11dLEF7yozWj3BM2Xt8x8FE5qRWMXYLhqr5gkBW1xhCijn4sr1va5tXgTSQ3ifCiyjcJZrAKo5ewWywvSwZRo3",470_075_103_u64)
    } else {
        (SIGNATURE, 469_390_620_u64)
    };
    let out = Path::new(&args[1]);
    ensure!(out.is_absolute(), "absolute output required");
    std::fs::create_dir(out)?;
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("MONITOR_RPC_URL")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(40))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let target = rpc(&client, &endpoint, "getTransaction", json!([signature,{"encoding":"base64","commitment":"confirmed","maxSupportedTransactionVersion":1}])).await?;
    ensure!(
        target["slot"] == target_slot && target["meta"]["err"].is_null(),
        "original identity/result"
    );
    let encoded = target["transaction"][0].as_str().context("wire")?;
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
    batch.extend(STANDARD.decode(encoded)?);
    let tx = wire::decode_batch(&batch)?.transactions.remove(0);
    ensure!(
        tx.signatures()[0].to_string() == signature,
        "signature identity"
    );
    let mut keys: Vec<_> = tx.keys().iter().map(ToString::to_string).collect();
    for field in ["writable", "readonly"] {
        if let Some(loaded) = target["meta"]["loadedAddresses"][field].as_array() {
            for key in loaded {
                keys.push(key.as_str().context("loaded key")?.to_owned());
            }
        }
    }
    ensure!(keys.len() <= 256, "key budget");
    let instructions: Vec<_> = tx.instructions().iter().enumerate().map(|(index, ix)| json!({"index":index,"program":keys[usize::from(ix.program_id_index)],"accounts":ix.accounts.iter().map(|i|&keys[usize::from(*i)]).collect::<Vec<_>>(),"data":ix.data})).collect();
    let row = json!({"sample":1,"signature":signature,"slot":target["slot"],"transaction_base64":encoded,"keys":keys,"instructions":instructions,"meta":target["meta"]});
    save(&out.join("target.json"), &row)?;
    let programs = [
        OKX,
        "pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA",
        "LBUZKhRxPF3XUpBCjp4YzTKgLccjZhTSDM9YuVaPwxo",
        "3TK9D8aoBFYjYZtKCjciPrVrRStsnvo7KmpcJqDavpaU",
        if predecessor {
            "ZERor4xhbUycZ6gb9ntrhqscUcZmAbQDjEAtCf4hbZY"
        } else {
            "BiSoNHVpsVZW2F7rx2eQ59yQwKxzU5NvBcmKshCSUypi"
        },
        "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ",
        "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
        "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb",
        "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL",
    ];
    let okx: Pubkey = OKX.parse()?;
    let idl = Pubkey::create_with_seed(
        &Pubkey::find_program_address(&[], &okx).0,
        "anchor:idl",
        &okx,
    )?
    .to_string();
    let mut discovery_keys: Vec<_> = programs.iter().map(ToString::to_string).collect();
    discovery_keys.push(idl.clone());
    let info = rpc(
        &client,
        &endpoint,
        "getMultipleAccounts",
        json!([discovery_keys,{"encoding":"base64","commitment":"confirmed"}]),
    )
    .await?;
    let values = info["value"].as_array().context("program discovery")?;
    ensure!(values.len() == discovery_keys.len(), "complete discovery");
    save(
        &out.join("discovery.json"),
        &json!({"addresses":discovery_keys,"result":info}),
    )?;
    let mut executable = Vec::new();
    let mut bank_keys: BTreeSet<String> = keys.into_iter().collect();
    for (program, value) in programs.iter().zip(values) {
        ensure!(value["executable"] == true, "executable required");
        let bytes = STANDARD.decode(value["data"][0].as_str().context("program data")?)?;
        let data = if value["owner"] == LOADER {
            ensure!(
                bytes.len() == 36 && bytes[..4] == [2, 0, 0, 0],
                "loader layout"
            );
            Some(Pubkey::new_from_array(bytes[4..36].try_into()?).to_string())
        } else {
            ensure!(bytes.starts_with(b"\x7fELF"), "legacy image");
            None
        };
        bank_keys.insert((*program).to_owned());
        if let Some(key) = &data {
            bank_keys.insert(key.clone());
        }
        executable.push(json!({"program":program,"programdata":data}));
    }
    let pump: Pubkey = programs[1].parse()?;
    let fee: Pubkey = programs[5].parse()?;
    bank_keys.insert(
        Pubkey::find_program_address(&[b"fee_config", pump.as_ref()], &fee)
            .0
            .to_string(),
    );
    bank_keys.insert("SysvarC1ock11111111111111111111111111111111".into());
    bank_keys.insert("SysvarRent111111111111111111111111111111111".into());
    ensure!(bank_keys.len() <= 100, "atomic bank account budget");
    let bank_keys: Vec<_> = bank_keys.into_iter().collect();
    let bank = rpc(
        &client,
        &endpoint,
        "getMultipleAccounts",
        json!([bank_keys,{"encoding":"base64","commitment":"confirmed"}]),
    )
    .await?;
    let accounts: Vec<_> = bank_keys
        .iter()
        .zip(bank["value"].as_array().context("bank")?)
        .map(|(key, value)| json!({"address":key,"value":value}))
        .collect();
    ensure!(accounts.len() == bank_keys.len(), "complete bank");
    save(
        &out.join("bank.json"),
        &json!({"atomic_snapshot":true,"context_slot":bank["context"]["slot"],"historical_prestate":false,"source":"MONITOR_RPC_URL","programs":executable,"accounts":accounts,"target":row}),
    )?;
    println!(
        "{}",
        json!({"requests":3,"accounts":bank_keys.len(),"context_slot":bank["context"]["slot"],"idl_present":!values[programs.len()].is_null(),"no_wallet_or_send":true})
    );
    Ok(())
}

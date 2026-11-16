//! Read-only deployment fence for the pinned compatibility evidence. No wallet.
//! Run from the repository with `--output /absolute/nonsecret-report.json`.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io::Write, path::PathBuf, time::Duration};

const LOADER: &str = "BPFLoaderUpgradeab1e11111111111111111111111";

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        let label = error.to_string();
        let class = match label.as_str() {
            "conflicting deployment pins" => "conflicting-pins",
            "deployment changed" => "deployment-changed",
            "RPC result" => "rpc-result-absent",
            "complete response" => "rpc-result-incomplete",
            "loader" | "programdata owner" | "program layout" | "programdata layout"
            | "program pointer" => "deployment-layout",
            _ => {
                if error.downcast_ref::<reqwest::Error>().is_some() {
                    "rpc-transport-or-http"
                } else {
                    "configuration-or-local-evidence"
                }
            }
        };
        eprintln!("router deployment verification failed class={class}; no fallback/send");
        std::process::exit(2);
    }
}

#[allow(clippy::too_many_lines)] // Keep finite deployment-fence capture and provenance together.
async fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    ensure!(
        args.next().as_deref() == Some(std::ffi::OsStr::new("--output")),
        "output required"
    );
    let output = PathBuf::from(args.next().context("output required")?);
    ensure!(output.is_absolute(), "absolute output required");
    let scoped = match args.next() {
        None => None,
        Some(flag) => {
            let scope = args.next();
            ensure!(
                flag == "--scope"
                    && matches!(
                        scope.as_deref().and_then(|s| s.to_str()),
                        Some(
                            "jupiter-route-v2"
                                | "pump-app-limit-sell"
                                | "axiom-pump-extended-buy"
                                | "pump-buy-exact-quote-v2"
                        )
                    )
                    && args.next().is_none(),
                "invalid fixed evidence scope"
            );
            scope
        }
    };
    let spec: Value = serde_json::from_str(include_str!("../../../idl/pump_app_supported.json"))?;
    let mut programs = spec["controlled_programs"]
        .as_array()
        .context("pinned programs")?
        .clone();
    if let Some(scope) = scoped.as_deref().and_then(|s| s.to_str()) {
        let current: Value = serde_json::from_str(if scope == "pump-app-limit-sell" {
            include_str!("../../../idl/pump_app_limit_supported.json")
        } else if scope == "axiom-pump-extended-buy" {
            include_str!("../../../idl/axiom_extended_buy_supported.json")
        } else if scope == "pump-buy-exact-quote-v2" {
            include_str!("../../../idl/pump_buy_exact_quote_v2_supported.json")
        } else {
            include_str!("../../../idl/jupiter_route_v2_supported.json")
        })?;
        programs.clone_from(
            current["controlled_programs"]
                .as_array()
                .context("RouteV2 controlled programs")?,
        );
    } else {
        let extra: Value =
            serde_json::from_str(include_str!("../../../idl/split_prep_supported.json"))?;
        programs.extend(
            extra["controlled_programs"]
                .as_array()
                .context("split/prep programs")?
                .iter()
                .cloned(),
        );
        let okx: Value =
            serde_json::from_str(include_str!("../../../idl/okx_pump_split_supported.json"))?;
        programs.extend(
            okx["controlled_programs"]
                .as_array()
                .context("OKX controlled programs")?
                .iter()
                .cloned(),
        );
        let dflow: Value =
            serde_json::from_str(include_str!("../../../idl/dflow_entry_evidence.json"))?;
        programs.extend(
            dflow["controlled_programs"]
                .as_array()
                .context("DFlow controlled programs")?
                .iter()
                .cloned(),
        );
        let limit: Value =
            serde_json::from_str(include_str!("../../../idl/pump_app_limit_supported.json"))?;
        programs.extend(
            limit["controlled_programs"]
                .as_array()
                .context("limit-order controlled programs")?
                .iter()
                .cloned(),
        );
    }
    let extended: Value = serde_json::from_str(include_str!(
        "../../../idl/axiom_extended_buy_supported.json"
    ))?;
    if scoped.is_none() {
        programs.extend(
            extended["controlled_programs"]
                .as_array()
                .context("extended Axiom pins")?
                .iter()
                .cloned(),
        );
        // Evidence from different Pump deployments cannot certify one current
        // all-profile deployment. Scoped checks keep that boundary explicit.
        let compact: Value = serde_json::from_str(include_str!(
            "../../../idl/pump_buy_exact_quote_v2_supported.json"
        ))?;
        programs.extend(
            compact["controlled_programs"]
                .as_array()
                .context("compact buy pins")?
                .iter()
                .cloned(),
        );
    }
    let mut keys = Vec::new();
    let mut pinned = BTreeMap::new();
    for p in programs {
        // Immutable legacy-loader images have no ProgramData/deployment slot.
        let Some(slot) = p["deployment_slot"].as_u64() else {
            continue;
        };
        let program: solana_pubkey::Pubkey = p["program"].as_str().context("program")?.parse()?;
        let data =
            solana_pubkey::Pubkey::find_program_address(&[program.as_ref()], &LOADER.parse()?).0;
        let value = (data.to_string(), slot);
        if let Some(old) = pinned.insert(program.to_string(), value.clone()) {
            if old != value {
                eprintln!(
                    "{}",
                    json!({"public_program":program.to_string(),"expected_slots":[old.1,slot],"class":"conflicting-pins"})
                );
                anyhow::bail!("conflicting deployment pins");
            }
        } else {
            keys.extend([program.to_string(), data.to_string()]);
        }
    }
    ensure!(keys.len() <= 32, "read bound");
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("MONITOR_RPC_URL")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut response = client.post(endpoint).json(&json!({"jsonrpc":"2.0","id":1,"method":"getMultipleAccounts","params":[keys,{"encoding":"base64","commitment":"confirmed","dataSlice":{"offset":0,"length":45}}]})).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= 65536,
            "response bound"
        );
        bytes.extend(chunk);
    }
    let body: Value = serde_json::from_slice(&bytes)?;
    let values = body["result"]["value"].as_array().context("RPC result")?;
    ensure!(values.len() == keys.len(), "complete response");
    for (i, pair) in values.chunks_exact(2).enumerate() {
        let program = &keys[i * 2];
        let (data_address, slot) = &pinned[program];
        ensure!(
            pair[0]["owner"] == LOADER && pair[0]["executable"] == true,
            "loader"
        );
        let p = STANDARD.decode(pair[0]["data"][0].as_str().context("program data")?)?;
        ensure!(p.len() == 36 && p[..4] == [2, 0, 0, 0], "program layout");
        let actual = solana_pubkey::Pubkey::new_from_array(p[4..36].try_into()?);
        ensure!(actual.to_string() == *data_address, "program pointer");
        ensure!(
            pair[1]["owner"] == LOADER && pair[1]["executable"] == false,
            "programdata owner"
        );
        let d = STANDARD.decode(pair[1]["data"][0].as_str().context("programdata")?)?;
        ensure!(
            d.len() == 45 && d[..4] == [3, 0, 0, 0],
            "programdata layout"
        );
        let actual_slot = u64::from_le_bytes(d[4..12].try_into()?);
        if actual_slot != *slot {
            eprintln!(
                "{}",
                json!({"public_program":program,"expected_slot":slot,"actual_slot":actual_slot,"class":"deployment-changed"})
            );
            anyhow::bail!("deployment changed");
        }
    }
    let report = json!({"matched":true,"source":"MONITOR_RPC_URL","read_only_rpc_calls":1,"programs_checked":pinned.len(),"context_slot":body["result"]["context"]["slot"],"pins":pinned,"full_code_hashes_from_fixed_bank":true,"continuous_upgrade_watch":false,"scope":scoped.as_deref().and_then(|s|s.to_str()).unwrap_or("all-profiles")});
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(output)?
        .write_all(&serde_json::to_vec_pretty(&report)?)?;
    println!("pinned deployment headers matched; no wallet, simulation or send");
    Ok(())
}

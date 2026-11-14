//! Offline inspection of captured public branch inputs through production decoders.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sol_arb_searcher::swap_observation::{decode_successful_swap_logs, SwapObservation};
use std::{io::Write, path::Path, time::Instant};
#[tokio::main]
async fn main() {
    if run().is_err() {
        eprintln!("offline branch inspection failed [details redacted]");
        std::process::exit(2);
    }
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: router-branch-inspect TARGETS_JSON NEW_OUTPUT_JSON"
    );
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 2 * 1024 * 1024,
        "input byte budget"
    );
    let input: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let rows = input["rows"].as_array().context("rows")?;
    ensure!(rows.len() <= 3, "three target limit");
    let mut out = Vec::new();
    for row in rows {
        let keys = row["keys"].as_array().context("keys")?;
        let mut calls = Vec::new();
        for group in row["meta"]["innerInstructions"]
            .as_array()
            .context("inner groups")?
        {
            for ix in group["instructions"]
                .as_array()
                .context("inner instructions")?
            {
                let program = keys
                    .get(usize::try_from(
                        ix["programIdIndex"].as_u64().context("index")?,
                    )?)
                    .context("program")?
                    .as_str()
                    .context("program text")?;
                let data = bs58::decode(ix["data"].as_str().context("inner bytes")?).into_vec()?;
                let accounts: Vec<_> = ix["accounts"]
                    .as_array()
                    .context("inner accounts")?
                    .iter()
                    .map(|i| {
                        keys.get(usize::try_from(i.as_u64().context("account index")?)?)
                            .cloned()
                            .context("account")
                    })
                    .collect::<Result<_>>()?;
                calls.push(json!({"outer_index":group["index"],"stack_height":ix["stackHeight"],"program":program,"accounts":accounts,"data":data}));
            }
        }
        let logs: Vec<String> = row["meta"]["logMessages"]
            .as_array()
            .context("logs")?
            .iter()
            .map(|s| s.as_str().map(str::to_owned).context("log text"))
            .collect::<Result<_>>()?;
        let sig = row["signature"].as_str().context("signature")?;
        let observations = decode_successful_swap_logs(
            row["slot"].as_u64().context("slot")?,
            0,
            Instant::now(),
            sig,
            &logs,
        )
        .map_err(|_| anyhow::anyhow!("executed decoder"))?;
        let events:Vec<_>=observations.into_iter().filter_map(|e|match e {SwapObservation::Pump{pool,kind,base_amount,quote_amount,pool_quote_reserve_delta,pool_base_token_reserves,pool_quote_token_reserves,virtual_quote_reserves,..}=>Some(json!({"pool":pool.to_string(),"kind":format!("{kind:?}"),"base_amount":base_amount,"quote_amount":quote_amount,"quote_vault_delta":pool_quote_reserve_delta,"pre_base":pool_base_token_reserves,"pre_quote":pool_quote_token_reserves,"virtual_quote":virtual_quote_reserves.map(|x|x.to_string())})),SwapObservation::Meteora { .. }=>None}).collect();
        println!(
            "{}",
            json!({"sample":row["sample"],"pump_events":events,"inner_programs":calls.iter().filter_map(|c|c["program"].as_str()).collect::<std::collections::BTreeSet<_>>()})
        );
        out.push(json!({"sample":row["sample"],"signature":sig,"slot":row["slot"],"outer":row["instructions"],"inner_calls":calls,"executed_events":events,"logs":logs}));
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(Path::new(&args[2]))?
        .write_all(&serde_json::to_vec_pretty(
            &json!({"offline":true,"execution_metadata_not_prediction_input":true,"rows":out}),
        )?)?;
    Ok(())
}

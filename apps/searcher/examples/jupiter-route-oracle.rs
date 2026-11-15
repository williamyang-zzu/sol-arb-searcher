//! Offline exact same-message predictor/unchanged executed-decoder comparison.
use anyhow::{ensure, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{impact::ImpactMovement, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::{
    shred::{transaction, wire},
    swap_observation::{decode_successful_swap_logs, SwapObservation},
};
use std::{io::Write, time::Instant};
fn read(path: &str, limit: u64) -> Result<Value> {
    ensure!(std::fs::metadata(path)?.len() <= limit, "file byte budget");
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}
fn main() {
    if let Err(error) = run() {
        eprintln!("offline Jupiter parity failed: {error}");
        std::process::exit(2);
    }
}
#[allow(clippy::too_many_lines)] // Original message, bank and actual result identity stay adjacent.
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 5,
        "usage: jupiter-route-oracle BANK_JSON VARIANTS_JSON RESULTS_JSON NEW_FIXTURE_JSON"
    );
    let bank = read(&args[1], 96 * 1024 * 1024)?;
    let variants = read(&args[2], 128 * 1024)?;
    let results = read(&args[3], 2 * 1024 * 1024)?;
    ensure!(
        results["offline_only"] == true && results["historical_prestate_replay"] == false,
        "local execution provenance"
    );
    let mut rows = Vec::new();
    for case in results["rows"].as_array().context("cases")? {
        let isolated_component = results["isolated_component_only"] == true;
        ensure!(
            !isolated_component,
            "whole-route evidence required for this oracle"
        );
        let component_only = false;
        ensure!(
            (case["success"] == true || component_only)
                && case["state_unchanged"] == true
                && case["context_slot"] == bank["context_slot"],
            "successful same-bank selected component required"
        );
        let variant = variants["rows"]
            .as_array()
            .context("variants")?
            .iter()
            .find(|v| v["scenario"] == case["scenario"])
            .context("original variant")?;
        let raw = STANDARD.decode(variant["transaction_base64"].as_str().context("message")?)?;
        let mut bytes = wire::fixture_batch(&[]);
        bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
        bytes.extend(raw);
        let tx = wire::decode_batch(&bytes)?.transactions.remove(0);
        let keys: Vec<Address> = bank["target"]["keys"]
            .as_array()
            .context("resolved original keys")?
            .iter()
            .map(|v| v.as_str().context("key")?.parse().map_err(Into::into))
            .collect::<Result<_>>()?;
        let (_, intent) = transaction::extract_detailed(&tx, &keys)
            .map_err(|_| anyhow::anyhow!("input extraction"))?;
        let mut needed = intent.prediction_dependencies();
        needed.push("So11111111111111111111111111111111111111112".parse()?);
        needed.sort_unstable();
        needed.dedup();
        let slot = bank["context_slot"].as_u64().context("context")?;
        let mut snapshots = Vec::new();
        let mut timestamp = None;
        for a in bank["accounts"].as_array().context("bank accounts")? {
            let address: Address = a["address"].as_str().context("address")?.parse()?;
            if a["address"] == "SysvarC1ock11111111111111111111111111111111" {
                let d = STANDARD.decode(a["value"]["data"][0].as_str().context("clock")?)?;
                timestamp = Some(i64::from_le_bytes(d[32..40].try_into()?));
            }
            if needed.contains(&address) {
                snapshots.push(AccountSnapshot {
                    address,
                    owner: a["value"]["owner"].as_str().context("owner")?.parse()?,
                    slot,
                    local_sequence: 0,
                    data: STANDARD
                        .decode(a["value"]["data"][0].as_str().context("pricing bytes")?)?,
                });
            }
        }
        ensure!(
            snapshots.len() == needed.len(),
            "complete original pricing cohort"
        );
        let timestamp = timestamp.context("timestamp")?;
        let declared = intent
            .nominal(&snapshots)
            .map_err(|_| anyhow::anyhow!("nominal evidence"))?
            .quote_lamports;
        let emitted: Vec<_> = case["logs"]
            .as_array()
            .context("logs")?
            .iter()
            .filter_map(|l| l.as_str()?.strip_prefix("Program data: "))
            .filter_map(|s| STANDARD.decode(s).ok())
            .filter(|b| b.get(..8) == Some(&arb_protocol_adapters::pump::BUY_EVENT_DISCRIMINATOR))
            .collect();
        ensure!(
            emitted.len() == 1 && emitted[0].len() >= 32,
            "one complete BuyEvent budget"
        );
        // Test oracle only: official pinned BuyEvent prefix is timestamp, base
        // output, max_quote_amount_in. Never supplied to the production decoder.
        let actual_budget = u64::from_le_bytes(emitted[0][24..32].try_into()?);
        ensure!(
            declared == actual_budget,
            "exact forwarded input including final-branch remainder"
        );
        let prediction = intent
            .predict_detailed(&snapshots, timestamp, 256)
            .map_err(|e| anyhow::anyhow!("prediction stage {:?} {:?}", e.stage, e.error))?;
        let logs: Vec<_> = case["logs"]
            .as_array()
            .context("SBF logs")?
            .iter()
            .map(|l| l.as_str().map(str::to_owned).context("log"))
            .collect::<Result<_>>()?;
        let observations =
            decode_successful_swap_logs(slot, 0, Instant::now(), "local-branch-fixture", &logs)
                .map_err(|_| anyhow::anyhow!("executed decoder"))?;
        let actual:Vec<_>=observations.iter().filter_map(|e|match e {SwapObservation::Pump{pool,kind,base_amount,quote_amount,pool_quote_reserve_delta,pool_base_token_reserves,pool_quote_token_reserves,virtual_quote_reserves,..}=>Some(json!({"pool":pool.to_string(),"kind":format!("{kind:?}"),"base_amount":base_amount,"quote_amount":quote_amount,"quote_vault_delta":pool_quote_reserve_delta,"pre_base":pool_base_token_reserves,"pre_quote":pool_quote_token_reserves,"virtual_quote":virtual_quote_reserves.map(|x|x.to_string())})),SwapObservation::Meteora { .. }=>None}).collect();
        ensure!(actual.len() == 1, "one actual target Swap");
        let actual = &actual[0];
        let ImpactMovement::Pump {
            kind,
            base_amount,
            quote_vault_delta,
            pre_base,
            pre_quote,
            virtual_quote,
        } = prediction.movement
        else {
            anyhow::bail!("Pump result")
        };
        let exact = prediction.pool.to_string() == actual["pool"]
            && prediction.quote_lamports == actual["quote_amount"].as_u64().context("quote")?
            && base_amount == actual["base_amount"].as_u64().context("base")?
            && quote_vault_delta == actual["quote_vault_delta"].as_u64().context("delta")?
            && pre_base == actual["pre_base"].as_u64().context("pre base")?
            && pre_quote == actual["pre_quote"].as_u64().context("pre quote")?
            && virtual_quote
                == actual["virtual_quote"]
                    .as_str()
                    .context("virtual quote")?
                    .parse::<u64>()?
            && format!("{kind:?}") == actual["kind"];
        println!(
            "{}",
            json!({"scenario":case["scenario"],"exact":exact,"predicted_quote":prediction.quote_lamports,"executed_quote":actual["quote_amount"],"predicted_base":base_amount,"executed_base":actual["base_amount"],"predicted_vault_delta":quote_vault_delta,"executed_vault_delta":actual["quote_vault_delta"]})
        );
        ensure!(exact, "same-bank prediction must agree");
        rows.push(json!({"scenario":case["scenario"],"amount":case["declared_amount"],"keys":bank["target"]["keys"],"original_signature":bank["target"]["signature"],"original_message_unchanged":variant["original_message_unchanged"],"transaction_base64":variant["transaction_base64"],"execution_transaction_base64":variant["execution_transaction_base64"],"context_slot":slot,"timestamp":timestamp,"cohort":snapshots.iter().map(|a|json!({"address":a.address.to_string(),"owner":a.owner.to_string(),"data":a.data})).collect::<Vec<_>>(),"expected":actual,"executed_logs":logs,"prestate_hash":case["prestate_hash"],"forwarded_input":declared,"exact":exact,"whole_transaction_success":if isolated_component {Value::Null}else{case["success"].clone()},"component_only":component_only}));
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&args[4])?.write_all(&serde_json::to_vec_pretty(&json!({"provenance":"Fixed deployed SBF, atomic current pricing bank and explicit local payer/token funding; original and unsigned controlled inputs. component_only marks selected Swap evidence, never whole-route success; isolated component execution sets whole_transaction_success to null. Expected values come from the unchanged executed decoder. Not historical prestate or original ALT readiness.","programs":results["programs"],"rows":rows}))?)?;
    Ok(())
}

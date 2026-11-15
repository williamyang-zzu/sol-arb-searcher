//! Bounded read-only post-observation audit. Inputs/outputs contain public chain evidence only.
//! Usage: `router_cohort_audit` /absolute/selected-cohorts.json /absolute/new-audit.json
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::{
    shred::{transaction, view::TransactionView, wire},
    swap_observation::{decode_successful_swap_logs, SwapObservation},
};
use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};
#[tokio::main]
async fn main() {
    if run().await.is_err() {
        eprintln!("read-only correlation audit failed [details redacted]");
        std::process::exit(2)
    }
}
async fn run() -> Result<()> {
    let input = PathBuf::from(std::env::args().nth(1).context("input")?);
    let output = PathBuf::from(std::env::args().nth(2).context("output")?);
    ensure!(
        input.is_absolute()
            && output.is_absolute()
            && std::fs::metadata(&input)?.len() <= 16 * 1024 * 1024,
        "bounded absolute input/output"
    );
    let rows: Vec<Value> = serde_json::from_slice(&std::fs::read(input)?)?;
    ensure!(rows.len() <= 96, "count bound");
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("MONITOR_RPC_URL")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let sig = row["signature"].as_str().context("signature")?;
        let result = audit(&client, &endpoint, sig, row, i).await;
        match result {
            Ok(value) => out.push(value),
            Err(_) => {
                out.push(
                    json!({"signature":sig,"classification":"unknown-read-or-evidence-error"}),
                );
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(output)?.write_all(&serde_json::to_vec_pretty(&json!({"source":"MONITOR_RPC_URL","read_only_rpc_calls":rows.len(),"bounded_selection_not_total_coverage":true,"rows":out}))?)?;
    println!(
        "audited {} public signatures; no account reads, wallet or sends",
        rows.len()
    );
    Ok(())
}
#[allow(clippy::too_many_lines)] // One bounded RPC record retains input/executed/replay provenance together.
async fn audit(
    client: &reqwest::Client,
    endpoint: &str,
    sig: &str,
    row: &Value,
    id: usize,
) -> Result<Value> {
    let mut r=client.post(endpoint).json(&json!({"jsonrpc":"2.0","id":id,"method":"getTransaction","params":[sig,{"encoding":"base64","commitment":"confirmed","maxSupportedTransactionVersion":1}]})).send().await?.error_for_status()?;
    let mut b = Vec::new();
    while let Some(c) = r.chunk().await? {
        ensure!(
            b.len().saturating_add(c.len()) <= 4 * 1024 * 1024,
            "byte bound"
        );
        b.extend(c);
    }
    let body: Value = serde_json::from_slice(&b)?;
    let r = &body["result"];
    ensure!(r["slot"] == row["slot"], "slot");
    if !r["meta"]["err"].is_null() {
        return Ok(
            json!({"signature":sig,"slot":r["slot"],"classification":"known-target-failed","profile":row["profile"],"numeric_parity":null}),
        );
    }
    let encoded = r["transaction"][0].as_str().context("transaction")?;
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
    batch.extend(STANDARD.decode(encoded)?);
    let tx = wire::decode_batch(&batch)?.transactions.remove(0);
    ensure!(
        tx.signatures().first().map(ToString::to_string).as_deref() == Some(sig),
        "identity"
    );
    let keys = execution_keys(&tx, &r["meta"])?;
    let (index, intent) = transaction::extract(&tx, &keys)?;
    let profile = intent
        .router_profile()
        .map(arb_protocol_adapters::large_trade::RouterProfile::as_str);
    let logs: Vec<_> = r["meta"]["logMessages"]
        .as_array()
        .context("logs")?
        .iter()
        .map(|l| l.as_str().context("log").map(str::to_owned))
        .collect::<Result<_>>()?;
    let observed =
        decode_successful_swap_logs(row["slot"].as_u64().unwrap(), 0, Instant::now(), sig, &logs)
            .map_err(|_| anyhow::anyhow!("logs rejected"))?;
    let matched:Vec<_>=observed.iter().filter_map(|e|match e {SwapObservation::Pump{pool,kind,quote_amount,base_amount,..}if *pool==intent.pool()=>Some(json!({"pool":pool.to_string(),"side":if format!("{kind:?}")=="Buy"{"buy"}else{"sell"},"quote_lamports":quote_amount,"base_amount":base_amount})),_=>None}).collect();
    let inner: Vec<Value> = r["meta"]["innerInstructions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|group| group["instructions"].as_array().into_iter().flatten())
        .filter_map(|ix| {
            let program = keys.get(usize::try_from(ix["programIdIndex"].as_u64()?).ok()?)?;
            if *program != arb_protocol_adapters::pump::program_id() {
                return None;
            }
            let accounts = ix["accounts"]
                .as_array()?
                .iter()
                .map(|i| {
                    keys.get(usize::try_from(i.as_u64()?).ok()?)
                        .map(ToString::to_string)
                })
                .collect::<Option<Vec<_>>>()?;
            let data = bs58::decode(ix["data"].as_str()?).into_vec().ok()?;
            Some(json!({"program":program.to_string(),"accounts":accounts,"data":data}))
        })
        .collect();
    let replay = replay_cohort(row, &intent, &observed);
    Ok(
        json!({"cohort_replay":replay,"executed_pump_instructions":inner,"signature":sig,"slot":r["slot"],"profile":profile,"classification":if profile.is_some(){"new-profile"}else{"existing-path"},"main_instruction_index":index,"input_pool":intent.pool().to_string(),"executed_pool_matches":matched,"entry_estimate":row,"original_transaction_base64":encoded,"executed_logs":logs,"pool_identity_exact":matched.len()==1&&intent.pool().to_string()==matched[0]["pool"],"side_exact":matched.len()==1&&row["side"]==matched[0]["side"],"quote_exact":matched.len()==1&&row["quote_lamports"]==matched[0]["quote_lamports"]}),
    )
}

// Post-execution forensic evidence only. These addresses cannot establish an
// original Entry-time ALT cache hit or be passed into production ingestion.
fn execution_keys(tx: &impl TransactionView, meta: &Value) -> Result<Vec<arb_contracts::Address>> {
    tx.validate()
        .map_err(|_| anyhow::anyhow!("message validation"))?;
    let mut keys: Vec<_> = tx
        .keys()
        .iter()
        .map(|k| arb_contracts::Address::new(k.to_bytes()))
        .collect();
    for (kind, count) in [
        (
            "writable",
            tx.lookups()
                .iter()
                .map(|l| l.writable_indexes.len())
                .sum::<usize>(),
        ),
        (
            "readonly",
            tx.lookups()
                .iter()
                .map(|l| l.readonly_indexes.len())
                .sum::<usize>(),
        ),
    ] {
        if count == 0 {
            ensure!(
                meta["loadedAddresses"][kind]
                    .as_array()
                    .is_none_or(Vec::is_empty),
                "unexpected executed loaded addresses"
            );
            continue;
        }
        let loaded = meta["loadedAddresses"][kind]
            .as_array()
            .context("executed loaded addresses")?;
        ensure!(
            loaded.len() == count && keys.len().saturating_add(count) <= 256,
            "executed loaded-address count"
        );
        keys.extend(
            loaded
                .iter()
                .map(|v| {
                    v.as_str()
                        .context("loaded address")?
                        .parse::<arb_contracts::Address>()
                        .map_err(Into::into)
                })
                .collect::<Result<Vec<_>>>()?,
        );
    }
    ensure!(keys.len() <= 256, "execution key budget");
    Ok(keys)
}

#[allow(clippy::too_many_lines)] // Keep immutable replay checks and comparison in one audit-only function.
fn replay_cohort(
    row: &Value,
    intent: &arb_protocol_adapters::large_trade::TargetIntent,
    observed: &[SwapObservation],
) -> Value {
    let c = &row["cohort"];
    if c.is_null() {
        return json!({"status":"unknown-original-cohort-not-captured"});
    }
    let result = (|| -> Result<Value> {
        let slot = c["state_slot"].as_u64().context("state slot")?;
        ensure!(
            slot < row["slot"].as_u64().context("target slot")?,
            "prior slot"
        );
        let accounts = c["accounts"].as_array().context("accounts")?;
        ensure!(accounts.len() <= 32, "accounts bound");
        let snapshots: Vec<arb_protocol_adapters::AccountSnapshot> = accounts
            .iter()
            .map(|a| -> Result<_> {
                Ok(arb_protocol_adapters::AccountSnapshot {
                    address: serde_json::from_value(a["address"].clone())?,
                    owner: serde_json::from_value(a["owner"].clone())?,
                    slot: a["slot"].as_u64().context("write slot")?,
                    local_sequence: a["local_sequence"].as_u64().context("sequence")?,
                    data: STANDARD.decode(a["data_base64"].as_str().context("data")?)?,
                })
            })
            .collect::<Result<_>>()?;
        ensure!(
            snapshots.iter().all(|a| a.slot <= slot)
                && snapshots.iter().map(|a| a.data.len()).sum::<usize>() <= 65536,
            "cohort bounds"
        );
        let timestamp =
            i64::try_from(row["received_at_unix_ms"].as_u64().context("receipt")? / 1000)?;
        let p = intent
            .predict_detailed(&snapshots, timestamp, 256)
            .map_err(|_| anyhow::anyhow!("prediction rejected"))?;
        let predicted = match p.movement {
            arb_protocol_adapters::impact::ImpactMovement::Pump {
                base_amount,
                quote_vault_delta,
                pre_base,
                pre_quote,
                virtual_quote,
                ..
            } => {
                json!({"base_amount":base_amount,"quote_vault_delta":quote_vault_delta,"pre_base":pre_base,"pre_quote":pre_quote,"virtual_quote":virtual_quote})
            }
            arb_protocol_adapters::impact::ImpactMovement::Meteora { .. } => Value::Null,
        };
        let executed=observed.iter().find_map(|o|match o{SwapObservation::Pump{pool,base_amount,quote_amount,pool_quote_reserve_delta,pool_base_token_reserves,pool_quote_token_reserves,virtual_quote_reserves,..}if *pool==intent.pool()=>Some(json!({"base_amount":base_amount,"quote_lamports":quote_amount,"quote_vault_delta":pool_quote_reserve_delta,"pre_base":pool_base_token_reserves,"pre_quote":pool_quote_token_reserves,"virtual_quote":virtual_quote_reserves.and_then(|n|u64::try_from(n).ok())})),_=>None});
        let reserve_differences: Vec<_> = executed
            .as_ref()
            .map(|e| {
                ["base_amount", "pre_base", "pre_quote", "virtual_quote"]
                    .into_iter()
                    .filter(|k| predicted[*k] != e[*k])
                    .collect()
            })
            .unwrap_or_default();
        Ok(
            json!({"status":"original-cohort-replayed","recomputed_quote":p.quote_lamports,"matches_recorded_estimate":p.quote_lamports==c["quote_lamports"].as_u64().context("recorded quote")?,"predicted_pricing":predicted,"executed_pricing":executed,"different_input_fields":reserve_differences,"exact_update_cause":"requires write provenance/history; no substitution"}),
        )
    })();
    result.unwrap_or_else(|_| json!({"status":"unknown-replay-rejected"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_v0_forensic_keys_require_exact_executed_loaded_counts() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../crates/protocol-adapters/fixtures/split-prep-originals.json"
        ))
        .unwrap();
        let row = &fixture["rows"][0];
        let mut batch = wire::fixture_batch(&[]);
        batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
        batch.extend(
            STANDARD
                .decode(row["transaction_base64"].as_str().unwrap())
                .unwrap(),
        );
        let tx = wire::decode_batch(&batch).unwrap().transactions.remove(0);
        let offset = tx.keys().len();
        let writable = tx
            .lookups()
            .iter()
            .map(|l| l.writable_indexes.len())
            .sum::<usize>();
        let keys = row["keys"].as_array().unwrap();
        let mut meta = json!({"loadedAddresses":{"writable":keys[offset..offset+writable],"readonly":keys[offset+writable..]}});
        assert_eq!(
            execution_keys(&tx, &meta)
                .unwrap()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            keys.iter()
                .map(|k| k.as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        );
        meta["loadedAddresses"]["writable"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(execution_keys(&tx, &meta).is_err());
        assert!(execution_keys(&tx, &Value::Null).is_err());
    }
}

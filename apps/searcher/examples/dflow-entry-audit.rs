//! Offline independent executed-event evidence for `DFlow`'s balance-limited budget.
//! This does NOT turn successful historical CPI data into a predicted intent.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::{
    shred::{transaction, wire},
    swap_observation::{decode_successful_swap_logs, SwapObservation},
};
use std::{io::Write, time::Instant};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    ensure!(a.len() == 3, "EVIDENCE_DIRECTORY NEW_FIXTURE");
    let dir = std::path::Path::new(&a[1]);
    let read = |name: &str, limit| -> Result<Value> {
        let p = dir.join(name);
        ensure!(std::fs::metadata(&p)?.len() <= limit, "byte budget");
        Ok(serde_json::from_slice(&std::fs::read(p)?)?)
    };
    let bank = read("bank.json", 96 * 1024 * 1024)?;
    let controls = read("balance-controls.json", 1024 * 1024)?;
    let results = read("svm-results.json", 1024 * 1024)?;
    let original = read("original-svm.json", 1024 * 1024)?;
    ensure!(
        original["success"] == false,
        "original whole route must remain failed"
    );
    let r = &bank["target"];
    let mut bytes = wire::fixture_batch(&[]);
    bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
    bytes.extend(STANDARD.decode(r["transaction_base64"].as_str().context("wire")?)?);
    let tx = wire::decode_batch(&bytes)?.transactions.remove(0);
    let keys: Vec<_> = r["keys"]
        .as_array()
        .context("keys")?
        .iter()
        .map(|x| x.as_str().context("key")?.parse().map_err(Into::into))
        .collect::<Result<_>>()?;
    ensure!(transaction::is_entry_target(&tx), "recognized DFlow");
    ensure!(
        transaction::extract_detailed(&tx, &keys)
            .is_err_and(|e| e.stage == "route-balance-dependent-input"),
        "prediction must stay closed"
    );
    let slot = bank["context_slot"].as_u64().context("context")?;
    let event = |row: &Value| -> Result<Value> {
        ensure!(row["success"] == true, "successful isolated control");
        let logs: Vec<String> = row["logs"]
            .as_array()
            .context("logs")?
            .iter()
            .map(|x| x.as_str().map(str::to_owned).context("log"))
            .collect::<Result<_>>()?;
        let observations = decode_successful_swap_logs(
            slot,
            0,
            Instant::now(),
            "offline-dflow-balance-control",
            &logs,
        )
        .map_err(|_| anyhow::anyhow!("executed decoder"))?;
        let values:Vec<_>=observations.iter().filter_map(|o|match o {SwapObservation::Pump{pool,kind,base_amount,quote_amount,pool_quote_reserve_delta,pool_base_token_reserves,pool_quote_token_reserves,..}=>Some(json!({"pool":pool.to_string(),"kind":format!("{kind:?}"),"base_amount":base_amount,"quote_amount":quote_amount,"quote_vault_delta":pool_quote_reserve_delta,"pre_base":pool_base_token_reserves,"pre_quote":pool_quote_token_reserves})),SwapObservation::Meteora{..}=>None}).collect();
        ensure!(values.len() == 1, "one successful selected component");
        Ok(values[0].clone())
    };
    let mut rows = Vec::new();
    for row in controls.as_array().context("controls")? {
        ensure!(
            row["state_unchanged"] == true,
            "balance control must not commit"
        );
        let actual = event(row)?;
        let balance = row["balance"].as_u64().context("balance")?;
        let expected = balance.min(1_000_000_001);
        ensure!(actual["quote_amount"] == expected, "clamping control");
        rows.push(json!({"scenario":row["scenario"],"local_quote_balance":balance,"declared_budget":1_000_000_001_u64,"actual":actual,"executed_logs":row["logs"],"component_only":true,"state_unchanged":row["state_unchanged"],"prestate_hash":row["prestate_hash"]}));
    }
    let mut ample = Vec::new();
    for row in results["rows"].as_array().context("component cases")? {
        ensure!(row["state_unchanged"] == true, "simulation must not commit");
        let actual = event(row)?;
        ample.push(json!({"scenario":row["scenario"],"declared_budget":row["declared_amount"],"actual":actual,"executed_logs":row["logs"],"state_unchanged":true,"prestate_hash":row["prestate_hash"],"component_only":true}));
    }
    let output = json!({"offline_only":true,"historical_prestate":false,"whole_original_success":false,"original_error":original["error"],"snapshot_context":slot,"programs":read("fixed-images.json",65536)?,"controls":rows,"ample_balance_components":ample,"prediction_admission":"route-balance-dependent-input"});
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&a[2])?
        .write_all(&serde_json::to_vec_pretty(&output)?)?;
    println!(
        "{}",
        json!({"balance_controls":rows.len(),"ample_balance_components":ample.len(),"original_predictively_admitted":false,"no_network_wallet_or_send":true})
    );
    Ok(())
}

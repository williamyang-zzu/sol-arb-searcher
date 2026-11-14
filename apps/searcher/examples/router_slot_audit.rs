//! Five bounded read-only block queries to test same-slot ordering explanations.
//! This cannot reconstruct an absent historical in-memory cohort.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::{
    shred::{view::TransactionView, wire},
    swap_observation::{decode_successful_swap_logs, SwapObservation},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[tokio::main]
async fn main() {
    if run().await.is_err() {
        eprintln!("read-only slot audit failed [details redacted]");
        std::process::exit(2);
    }
}
async fn run() -> Result<()> {
    let directory = PathBuf::from(
        std::env::args()
            .nth(1)
            .context("absolute output directory required")?,
    );
    ensure!(
        directory.is_absolute() && directory.is_dir(),
        "existing absolute directory required"
    );
    let flags: Vec<_> = std::env::args().skip(2).collect();
    ensure!(
        flags.len() <= 2 && flags.iter().all(|f| f == "--preceding" || f == "--offline"),
        "known flags required"
    );
    let preceding = flags.iter().any(|f| f == "--preceding");
    let offline = flags.iter().any(|f| f == "--offline");
    let cases: Value = serde_json::from_str(include_str!(
        "../../../crates/protocol-adapters/fixtures/router-quote-differences.json"
    ))?;
    let rows = cases["rows"].as_array().context("cases")?;
    ensure!(rows.len() == 5, "fixed five cases");
    let endpoint = if offline {
        String::new()
    } else {
        dotenvy::dotenv().ok();
        std::env::var("MONITOR_RPC_URL")?
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let mut results = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let result = block(&client, &endpoint, row, &directory, i, preceding, offline).await;
        results.push(result.unwrap_or_else(
            |_| json!({"signature":row["signature"],"status":"unknown-read-or-decode-error"}),
        ));
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    write_new(
        &directory.join(if offline {
            "slot-attribution-offline.json"
        } else {
            "slot-attribution.json"
        }),
        &serde_json::to_vec_pretty(
            &json!({"source":"MONITOR_RPC_URL","read_only_block_queries":if offline {0}else{5},"original_live_cohorts_available":false,"rows":results}),
        )?,
    )?;
    println!("five bounded block audits finished; no wallet or sends");
    Ok(())
}
fn write_new(path: &std::path::Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(data)?;
    Ok(())
}
#[allow(clippy::too_many_lines, clippy::too_many_arguments)] // Preserve one block's public ordering, original bytes and comparison together.
async fn block(
    client: &reqwest::Client,
    endpoint: &str,
    row: &Value,
    directory: &std::path::Path,
    id: usize,
    preceding: bool,
    offline: bool,
) -> Result<Value> {
    let slot = row["slot"]
        .as_u64()
        .context("slot")?
        .checked_sub(u64::from(preceding))
        .context("slot underflow")?;
    let pool = row["pool"].as_str().context("pool")?;
    let bytes = if offline {
        let path = directory.join(format!("block-{slot}.json"));
        ensure!(
            std::fs::metadata(&path)?.len() <= 32 * 1024 * 1024,
            "block bound"
        );
        std::fs::read(path)?
    } else {
        let mut response=client.post(endpoint).json(&json!({"jsonrpc":"2.0","id":id,"method":"getBlock","params":[slot,{"encoding":"base64","transactionDetails":"full","rewards":false,"commitment":"confirmed","maxSupportedTransactionVersion":1}]})).send().await?.error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= 32 * 1024 * 1024,
                "block bound"
            );
            bytes.extend(chunk);
        }
        write_new(&directory.join(format!("block-{slot}.json")), &bytes)?;
        bytes
    };
    let body: Value = serde_json::from_slice(&bytes)?;
    let transactions = body["result"]["transactions"]
        .as_array()
        .context("block transactions")?;
    ensure!(transactions.len() <= 10000, "transaction bound");
    let mut related = Vec::new();
    for (index, tx) in transactions.iter().enumerate() {
        if !tx["meta"]["err"].is_null() {
            continue;
        }
        let logs: Vec<String> = tx["meta"]["logMessages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(str::to_owned))
            .collect();
        let events = decode_successful_swap_logs(
            slot,
            index as u64,
            Instant::now(),
            "block-order-audit",
            &logs,
        )?;
        for e in events {
            if let SwapObservation::Pump {
                pool: address,
                kind,
                base_amount,
                quote_amount,
                pool_quote_reserve_delta,
                pool_base_token_reserves,
                pool_quote_token_reserves,
                virtual_quote_reserves,
                ..
            } = e
            {
                if address.to_string() != pool {
                    continue;
                }
                let mut batch = wire::fixture_batch(&[]);
                batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
                batch.extend(STANDARD.decode(tx["transaction"][0].as_str().context("base64")?)?);
                let decoded = wire::decode_batch(&batch)?;
                let sig = decoded.transactions[0].signatures()[0].to_string();
                related.push(json!({"fee_rates":event_fee_rates(&logs,address,base_amount,quote_amount),"signature":sig,"index":index,"side":format!("{kind:?}"),"base_amount":base_amount,"quote_lamports":quote_amount,"quote_vault_delta":pool_quote_reserve_delta,"pre_base":pool_base_token_reserves,"pre_quote":pool_quote_token_reserves,"virtual_quote":virtual_quote_reserves.and_then(|v|u64::try_from(v).ok())}));
            }
        }
    }
    let target = related
        .iter()
        .position(|r| r["signature"] == row["signature"]);
    ensure!(preceding || target.is_some(), "target not decoded");
    let Some(first) = related.first() else {
        return Ok(
            json!({"signature":row["signature"],"queried_slot":slot,"status":"no-matching-decoded-pool-swap","limitation":"valid retrieved block; not an RPC failure or proof of no other writes"}),
        );
    };
    let actual = target.map_or(Value::Null, |i| related[i].clone());
    let fees = &row["executed_event"];
    let fee =
        |name: &str| -> Result<u16> { Ok(u16::try_from(fees[name].as_u64().context("fee")?)?) };
    let quote = arb_protocol_adapters::impact_math::pump_sell_base_in(
        fees["base_amount_in"].as_u64().context("amount")?,
        first["pre_base"].as_u64().context("base")?,
        first["pre_quote"].as_u64().context("quote")?,
        first["virtual_quote"].as_u64().context("virtual quote")?,
        fee("lp_fee_basis_points")?,
        fee("protocol_fee_basis_points")?,
        fee("coin_creator_fee_basis_points")?,
    )
    .map_err(|_| anyhow::anyhow!("quote arithmetic rejected"))?;
    let original_fee_quote = first["fee_rates"].as_array().and_then(|f| {
        arb_protocol_adapters::impact_math::pump_sell_base_in(
            fees["base_amount_in"].as_u64()?,
            first["pre_base"].as_u64()?,
            first["pre_quote"].as_u64()?,
            first["virtual_quote"].as_u64()?,
            u16::try_from(f[0].as_u64()?).ok()?,
            u16::try_from(f[1].as_u64()?).ok()?,
            u16::try_from(f[2].as_u64()?).ok()?,
        )
        .ok()
        .map(|q| q.amount_out)
    });
    let mut prestate_quotes = Vec::new();
    for event in &related {
        let q = arb_protocol_adapters::impact_math::pump_sell_base_in(
            fees["base_amount_in"].as_u64().context("amount")?,
            event["pre_base"].as_u64().context("base")?,
            event["pre_quote"].as_u64().context("quote")?,
            event["virtual_quote"].as_u64().context("virtual")?,
            fee("lp_fee_basis_points")?,
            fee("protocol_fee_basis_points")?,
            fee("coin_creator_fee_basis_points")?,
        )
        .ok();
        prestate_quotes.push(json!({"signature":event["signature"],"index":event["index"],"quote_at_target_input_and_fees":q.map(|q|q.amount_out),"matches_original_prediction":q.is_some_and(|q|Some(q.amount_out)==row["entry_estimate"]["quote_lamports"].as_u64())}));
    }
    Ok(
        json!({"signature":row["signature"],"slot":slot,"first_pool_swap_prestate_quote_at_first_fees":original_fee_quote,"matches_prediction_at_first_fees":original_fee_quote==row["entry_estimate"]["quote_lamports"].as_u64(),"query_preceding_slot":preceding,"target_index":actual["index"],"prior_same_pool_swaps_in_slot":target,"first_pool_swap_prestate_quote_at_target_fees":quote.amount_out,"original_entry_estimate":row["entry_estimate"]["quote_lamports"],"reproduces_original_entry_quote":Some(quote.amount_out)==row["entry_estimate"]["quote_lamports"].as_u64(),"actual_quote":actual["quote_lamports"],"prestate_quote_replays":prestate_quotes,"ordered_same_pool_swaps":related,"status":"block-order-and-counterfactual-established","limitation":"not original cohort bytes; any intervening non-swap writes/fee changes remain separate evidence"}),
    )
}

// Verification-only fee fields are walked from the pinned IDL; no hardcoded offsets.
fn event_fee_rates(
    logs: &[String],
    pool: arb_contracts::Address,
    base: u64,
    quote: u64,
) -> Option<[u16; 3]> {
    let idl: Value = serde_json::from_str(include_str!("../../../idl/pump_amm.json")).ok()?;
    for line in logs {
        let Some(encoded) = line.strip_prefix("Program data: ") else {
            continue;
        };
        let Ok(data) = STANDARD.decode(encoded) else {
            continue;
        };
        let Ok(Some(event)) = arb_protocol_adapters::pump::parse_swap_event(&data) else {
            continue;
        };
        if event.pool != pool || event.base_amount != base || event.quote_amount != quote {
            continue;
        }
        let name = match event.kind {
            arb_protocol_adapters::pump::PumpSwapKind::Buy => "BuyEvent",
            arb_protocol_adapters::pump::PumpSwapKind::Sell => "SellEvent",
        };
        let fields = idl["types"]
            .as_array()?
            .iter()
            .find(|t| t["name"] == name)?["type"]["fields"]
            .as_array()?;
        let mut offset = 8;
        let mut values = [None; 3];
        for field in fields {
            let t = field["type"].as_str()?;
            let width = match t {
                "u64" | "i64" => 8,
                "pubkey" => 32,
                "bool" => 1,
                _ => return None,
            };
            if let Some(i) = [
                "lp_fee_basis_points",
                "protocol_fee_basis_points",
                "coin_creator_fee_basis_points",
            ]
            .iter()
            .position(|n| field["name"] == *n)
            {
                values[i] = Some(
                    u16::try_from(u64::from_le_bytes(
                        data.get(offset..offset + 8)?.try_into().ok()?,
                    ))
                    .ok()?,
                );
                if let [Some(a), Some(b), Some(c)] = values {
                    return Some([a, b, c]);
                }
            }
            offset += width;
        }
    }
    None
}

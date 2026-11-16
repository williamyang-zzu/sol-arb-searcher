//! Offline component parity only. Upstream SBF execution is an independent oracle,
//! not the runtime quote adapter; historical CPI never rescues a live event.
use anyhow::{ensure, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{
    impact::{ImpactMovement, SwapIntent, METEORA_SWAP2},
    large_trade::TargetIntent,
    meteora,
    router::{compat, okx_plan::Plan},
    AccountSnapshot,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::{
    shred::{view::TransactionView, wire},
    swap_observation::{decode_successful_swap_logs, decode_swap_cpi_event, SwapObservation},
};
use std::{io::Write, time::Instant};

fn read(path: &str, limit: u64) -> Result<Value> {
    ensure!(std::fs::metadata(path)?.len() <= limit, "file budget");
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}
fn event_amount(logs: &[String], dex: &str, field: &str) -> Result<u64> {
    let prefix = format!("Program log: SwapEvent {{ dex: {dex}, ");
    let found: Vec<_> = logs
        .iter()
        .filter_map(|l| l.strip_prefix(&prefix))
        .collect();
    let [line] = found.as_slice() else {
        anyhow::bail!("unique independent SBF event");
    };
    line.split(", ")
        .find_map(|s| s.strip_prefix(&format!("{field}: ")))
        .context("amount field")?
        .trim_end_matches(" }")
        .parse()
        .context("integer amount")
}
fn main() {
    if let Err(error) = run() {
        eprintln!("offline OKX parity failed: {error}");
        std::process::exit(2);
    }
}
#[allow(clippy::too_many_lines)] // Keep same-bank provenance and independent comparisons together.
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 5, "BANK VARIANTS RESULTS NEW_FIXTURE");
    let bank = read(&args[1], 96 * 1024 * 1024)?;
    let variants = read(&args[2], 128 * 1024)?;
    let results = read(&args[3], 2 * 1024 * 1024)?;
    ensure!(
        bank["atomic_snapshot"] == true
            && bank["historical_prestate"] == false
            && results["offline_only"] == true,
        "offline atomic provenance"
    );
    let mut rows = Vec::new();
    for case in results["rows"].as_array().context("results")? {
        ensure!(
            case["state_unchanged"] == true && case["context_slot"] == bank["context_slot"],
            "isolated bank"
        );
        let name = case["scenario"].as_str().context("scenario")?;
        let variant = variants["rows"]
            .as_array()
            .context("variants")?
            .iter()
            .find(|v| v["scenario"] == name)
            .unwrap_or(&variants["rows"][0]);
        let mut bytes = wire::fixture_batch(&[]);
        bytes[48..56].copy_from_slice(&1_u64.to_le_bytes());
        bytes.extend(STANDARD.decode(variant["transaction_base64"].as_str().context("wire")?)?);
        let tx = wire::decode_batch(&bytes)?.transactions.remove(0);
        let keys: Vec<Address> = bank["target"]["keys"]
            .as_array()
            .context("keys")?
            .iter()
            .map(|v| v.as_str().context("key")?.parse().map_err(Into::into))
            .collect::<Result<_>>()?;
        let ix = &tx.instructions()[2];
        let outer: Vec<_> = ix.accounts.iter().map(|i| keys[usize::from(*i)]).collect();
        let plan = Plan::decode(&ix.data).map_err(|e| anyhow::anyhow!("syntax {e:?}"))?;
        let logs: Vec<_> = case["logs"]
            .as_array()
            .context("logs")?
            .iter()
            .map(|v| v.as_str().map(str::to_owned).context("log"))
            .collect::<Result<_>>()?;
        if case["success"] != true {
            rows.push(json!({"scenario":name,"whole_transaction_success":false,"error":case["error"],"state_unchanged":true,"executed_logs":logs}));
            continue;
        }
        // Forced controls test execution but cannot widen production Auto support.
        let mut allocation_plan = plan.clone();
        if let arb_protocol_adapters::router::okx_plan::schema::Dex::DynamicRouteV1(spec) =
            &mut allocation_plan.args.routes[0].dex
        {
            spec.mode = arb_protocol_adapters::router::okx_plan::schema::SelectionMode::Auto;
        }
        let upstream = event_amount(&logs, "DynamicRouteV1", "amount_out")?;
        let amounts = allocation_plan
            .predecessor_buy()
            .map_err(|e| anyhow::anyhow!("topology {e:?}"))?
            .allocate(Some(upstream))
            .map_err(|e| anyhow::anyhow!("allocation {e:?}"))?;
        ensure!(
            amounts[0] == event_amount(&logs, "DynamicRouteV1", "amount_in")?
                && amounts[1] == event_amount(&logs, "PumpswapBuyV2", "amount_in")?
                && amounts[2] == event_amount(&logs, "MeteoraDlmmSwap2", "amount_in")?,
            "exact downstream amount dependency"
        );
        let compact: Vec<_> = [
            51, 48, 52, 53, 54, 50, 49, 55, 56, 57, 58, 59, 60, 61, 62, 63, 47,
        ]
        .map(|i| outer[i])
        .to_vec();
        let mut data = vec![194, 171, 28, 70, 104, 77, 91, 47];
        data.extend(amounts[1].to_le_bytes());
        data.extend(1_u64.to_le_bytes());
        let pump = compat::decode(&[compat::Instruction {
            program: compact[16],
            accounts: compact,
            data: &data,
        }])
        .map_err(|e| anyhow::anyhow!("Pump projection {e:?}"))?
        .intent;
        let dlmm_keys: Vec<_> = [
            68, 64, 70, 71, 66, 67, 72, 73, 74, 64, 65, 76, 77, 78, 79, 64, 80, 81,
        ]
        .map(|i| outer[i])
        .to_vec();
        let mut data = METEORA_SWAP2.to_vec();
        data.extend(amounts[2].to_le_bytes());
        data.extend(1_u64.to_le_bytes());
        data.extend([0; 4]);
        let dlmm = TargetIntent::from(SwapIntent::decode(meteora::program_id(), dlmm_keys, &data)?);
        let slot = bank["context_slot"].as_u64().context("slot")?;
        let snapshots: Vec<_> = bank["accounts"]
            .as_array()
            .context("bank")?
            .iter()
            .filter(|a| !a["value"].is_null())
            .map(|a| {
                Ok(AccountSnapshot {
                    address: a["address"].as_str().context("address")?.parse()?,
                    owner: a["value"]["owner"].as_str().context("owner")?.parse()?,
                    data: STANDARD.decode(a["value"]["data"][0].as_str().context("data")?)?,
                    slot,
                    local_sequence: 0,
                })
            })
            .collect::<Result<_>>()?;
        let before: Vec<_> = snapshots.iter().map(|a| a.data.clone()).collect();
        let timestamp = case["timestamp"].as_i64().context("timestamp")?;
        let pp = pump
            .predict_detailed(&snapshots, timestamp, 256)
            .map_err(|e| anyhow::anyhow!("Pump {e:?}"))?;
        let dp = dlmm
            .predict_detailed(&snapshots, timestamp, 256)
            .map_err(|e| anyhow::anyhow!("DLMM {e:?}"))?;
        let mut observations =
            decode_successful_swap_logs(slot, 0, Instant::now(), "offline-okx-predecessor", &logs)?;
        // Native self-CPI events are independent test outcomes, never runtime
        // route-plan inputs or a substitute for an upstream quote adapter.
        for group in case["inner_instructions"]
            .as_array()
            .context("inner groups")?
        {
            for inner in group.as_array().context("inner group")? {
                let key = usize::try_from(
                    inner["program_id_index"]
                        .as_u64()
                        .context("program index")?,
                )?;
                if keys.get(key) != Some(&meteora::program_id()) {
                    continue;
                }
                let data: Vec<_> = inner["data"]
                    .as_array()
                    .context("event bytes")?
                    .iter()
                    .map(|v| u8::try_from(v.as_u64().context("byte")?).map_err(Into::into))
                    .collect::<Result<_>>()?;
                if let Some(event) = decode_swap_cpi_event(
                    slot,
                    0,
                    Instant::now(),
                    "offline-okx",
                    0,
                    meteora::program_id(),
                    &data,
                )? {
                    observations.push(event);
                }
            }
        }
        let pump_events: Vec<_> = observations
            .iter()
            .filter(|e| matches!(e, SwapObservation::Pump { .. }))
            .collect();
        let [SwapObservation::Pump {
            pool,
            kind,
            base_amount,
            quote_amount,
            pool_quote_reserve_delta,
            pool_base_token_reserves,
            pool_quote_token_reserves,
            virtual_quote_reserves,
            ..
        }] = pump_events.as_slice()
        else {
            anyhow::bail!("one Pump event");
        };
        let ImpactMovement::Pump {
            kind: pk,
            base_amount: pb,
            quote_vault_delta: pd,
            pre_base,
            pre_quote,
            virtual_quote,
        } = pp.movement
        else {
            anyhow::bail!("Pump movement");
        };
        ensure!(
            pp.pool == *pool
                && pk == *kind
                && pb == *base_amount
                && pp.quote_lamports == *quote_amount
                && pd == *pool_quote_reserve_delta
                && pre_base == *pool_base_token_reserves
                && pre_quote == *pool_quote_token_reserves
                && Some(i128::from(virtual_quote)) == *virtual_quote_reserves,
            "complete Pump parity"
        );
        let dlmm_events: Vec<_> = observations
            .iter()
            .filter(|e| matches!(e, SwapObservation::Meteora { .. }))
            .collect();
        let mut dlmm_expected = Value::Null;
        let ImpactMovement::Meteora {
            start_bin, end_bin, ..
        } = dp.movement
        else {
            anyhow::bail!("DLMM movement");
        };
        ensure!(
            (1..=2).contains(&dlmm_events.len()),
            "one invocation with legacy/rich DLMM events"
        );
        for event in dlmm_events {
            let SwapObservation::Meteora {
                pool: pair,
                start_bin_id,
                end_bin_id,
                consumed_amount_in,
                ..
            } = event
            else {
                unreachable!()
            };
            ensure!(
                dp.pool == *pair
                    && dp.quote_lamports == *consumed_amount_in
                    && start_bin == *start_bin_id
                    && end_bin == *end_bin_id,
                "DLMM input/movement parity"
            );
            dlmm_expected = json!({"pool":pair.to_string(),"start_bin":start_bin_id,"end_bin":end_bin_id,"input":consumed_amount_in});
        }
        ensure!(
            before == snapshots.iter().map(|a| a.data.clone()).collect::<Vec<_>>(),
            "immutable cohort"
        );
        let mut needed = pump.prediction_dependencies();
        needed.extend(dlmm.prediction_dependencies());
        needed.extend([outer[70], outer[71]]);
        needed.sort_unstable();
        needed.dedup();
        let quote = logs
            .iter()
            .find_map(|l| {
                l.strip_prefix("Program log: [JIT] quoted: idx=0 protocol=Kipseli amount_out=")
            })
            .map(str::parse::<u64>)
            .transpose()?;
        println!(
            "{}",
            json!({"scenario":name,"upstream_output":upstream,"pump_input":amounts[1],"dlmm_input":amounts[2],"pump_exact":true,"dlmm_movement_exact":true,"selection_quote_equals_execution":quote.map(|q|q==upstream)})
        );
        let expected = json!({"pool":pool.to_string(),"kind":format!("{kind:?}"),"base_amount":base_amount,"quote_amount":quote_amount,"quote_vault_delta":pool_quote_reserve_delta,"pre_base":pool_base_token_reserves,"pre_quote":pool_quote_token_reserves,"virtual_quote":virtual_quote});
        rows.push(json!({"scenario":name,"whole_transaction_success":true,"bank_control":case["bank_control"],"context_slot":slot,"timestamp":timestamp,"transaction_base64":variant["transaction_base64"],"upstream_output_oracle":upstream,"kipseli_selection_quote":quote,"amounts":amounts,"cohort":snapshots.iter().filter(|a|needed.contains(&a.address)).map(|a|json!({"address":a.address.to_string(),"owner":a.owner.to_string(),"data":a.data})).collect::<Vec<_>>(),"pump_expected":expected,"dlmm_expected":dlmm_expected,"executed_logs":logs,"pump_exact":true,"dlmm_movement_exact":true,"state_unchanged":true}));
    }
    let cohort = rows
        .iter()
        .find_map(|r| r.get("cohort"))
        .context("pricing cohort")?
        .clone();
    for row in &mut rows {
        if let Some(removed) = row.as_object_mut().context("row")?.remove("cohort") {
            ensure!(removed == cohort, "same unchanged downstream cohort");
        }
    }
    std::fs::OpenOptions::new().create_new(true).write(true).open(&args[4])?.write_all(&serde_json::to_vec_pretty(&json!({"offline_only":true,"upstream_runtime_quote_implemented":false,"upstream_output_source":"independent fixed-SBF execution; offline downstream parity only","historical_prestate":false,"cohort":cohort,"programs":results["programs"],"rows":rows}))?)?;
    Ok(())
}

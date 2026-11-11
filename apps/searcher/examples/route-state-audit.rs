//! Bounded one-route current-bank audit; no event, READY lease or Feed publication.
//! Privately uses only `SEARCHER_RPC_URL`; no wallet or transaction methods.
use anyhow::{ensure, Context, Result};
use arb_contracts::{
    Address, CandidateKey, CandidateUpdate, ExecutionProfileId, MarketExecutionContext, SnapshotRef,
};
use arb_protocol_adapters::{
    impact, impact_layout as layout, meteora, pump, token, AccountSnapshot,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sol_arb_searcher::{
    config::SnapshotRpcMode,
    coverage::CoveragePolicy,
    materializer::{
        self, AccountReader, MaterializationRequest, MaterializationScope, PairMaterializationRef,
    },
    prewarm::cache::LocalView,
    rpc::RpcReconciler,
};
use solana_pubkey::Pubkey;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[path = "support/pump_reference.rs"]
mod pump_reference;

#[derive(Deserialize)]
struct Input {
    target_mint: String,
    pump_pool: String,
    meteora_pool: String,
    schema: String,
    schema_sha256: String,
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    std::fs::File::open(path)?
        .take(u64::try_from(limit)?.saturating_add(1))
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "public input budget");
    Ok(bytes)
}
fn write(path: &Path, value: &Value) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    writeln!(file)?;
    Ok(())
}
fn get(view: &LocalView, key: Address) -> Result<&AccountSnapshot> {
    view.accounts
        .get(&key)
        .and_then(Option::as_ref)
        .context("required current account absent")
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn var<T: std::str::FromStr>(name: &str, default: &str) -> Result<T> {
    std::env::var(name)
        .unwrap_or_else(|_| default.to_owned())
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid {name}"))
}

#[allow(clippy::too_many_lines)] // One bounded current-bank diagnostic; never a production event path.
async fn audit(input: &Input, run: &Path) -> Result<()> {
    let schema_bytes = read(Path::new(&input.schema), 2 * 1024 * 1024)?;
    ensure!(
        hash(&schema_bytes) == input.schema_sha256,
        "diagnostic reference IDL hash mismatch"
    );
    let schema: Value = serde_json::from_slice(&schema_bytes)?;
    let key = CandidateKey {
        target_mint: input.target_mint.parse()?,
        pump_pool: input.pump_pool.parse()?,
        meteora_pool: input.meteora_pool.parse()?,
    };
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("SEARCHER_RPC_URL")
        .map_err(|_| anyhow::anyhow!("SEARCHER_RPC_URL required"))?;
    ensure!(!endpoint.is_empty(), "SEARCHER_RPC_URL empty");
    let policy = CoveragePolicy::new(
        var("SEARCHER_ACTIVE_ID_DRIFT_BINS", "32")?,
        var("SEARCHER_COVERAGE_BIN_ARRAY_BUDGET", "4")?,
    )
    .map_err(|_| anyhow::anyhow!("invalid current coverage policy"))?;
    let rpc = RpcReconciler::new(
        endpoint.clone(),
        endpoint,
        Duration::from_secs(10),
        Duration::from_secs(10),
        SnapshotRpcMode::Standard,
        1,
    )?;
    let (initial_slot, _) = rpc
        .confirmed_accounts(&BTreeSet::from([key.pump_pool, key.meteora_pool]), 0)
        .await?;
    let request = MaterializationRequest {
        scope: MaterializationScope::Exact(key),
        meteora_pairs: vec![PairMaterializationRef {
            address: key.meteora_pool,
            swap_count_1m: 0,
        }],
        min_context_slot: initial_slot,
    };
    let planning = materializer::materialize(&rpc, &request, policy, true)
        .await
        .map_err(|e| {
            anyhow::anyhow!(
                "planning materialization rejected: {:?}",
                materializer::classify_failure(&e)
            )
        })?;
    let route = planning.route;
    let dependencies = impact::pump_prediction_dependencies(&route.pump);
    let mut keys: BTreeSet<_> = dependencies.iter().copied().collect();
    keys.extend([
        key.meteora_pool,
        route.meteora_pair.reserve_x,
        route.meteora_pair.reserve_y,
        route.meteora_pair.token_x_mint,
        route.meteora_pair.token_y_mint,
        meteora::bitmap_extension_address(key.meteora_pool),
    ]);
    keys.extend(route.bin_arrays.values().map(|a| a.address));
    ensure!(keys.len() <= 24, "single-route cohort account budget");
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (slot, accounts) = rpc.confirmed_accounts(&keys, route.context_slot).await?;
    let mut view = LocalView {
        context_slot: slot,
        accounts: keys.iter().map(|k| (*k, None)).collect(),
    };
    for account in accounts {
        view.accounts.insert(account.address, Some(account));
    }
    let public=view.accounts.iter().map(|(key,value)|json!({"address":key.to_string(),"account":value.as_ref().map(|a|json!({"owner":a.owner.to_string(),"data_base64":STANDARD.encode(&a.data)}))})).collect::<Vec<_>>();
    write(
        &run.join("confirmed-cohort.json"),
        &json!({"context_slot":slot,"accounts":public,"proof_scope":"one confirmed RPC bank, not per-write slots or Yellowstone continuity/READY evidence"}),
    )?;
    let exact = MaterializationRequest {
        min_context_slot: slot,
        ..request
    };
    let checked = materializer::materialize_from(AccountReader::Local(&view), &exact, policy, true)
        .await
        .map_err(|e| {
            anyhow::anyhow!(
                "same-bank materialization rejected: {:?}",
                materializer::classify_failure(&e)
            )
        })?;
    let route = checked.route;
    let fields = pump_reference::pool_fields(&get(&view, key.pump_pool)?.data, &schema)?;
    for flag in [
        "is_cashback_coin",
        "is_holder_reward",
        "is_mayhem_mode",
        "can_edit_creator_fee",
    ] {
        ensure!(
            fields[flag] == false,
            "candidate now has excluded/new pool mode"
        );
    }
    ensure!(
        fields["creator_fee_bps"] == 0,
        "custom creator fee deferred"
    );
    let signed = fields["virtual_quote_reserves"]
        .as_str()
        .context("signed reserve absent")?
        .parse::<i128>()?;
    ensure!(
        signed >= 0 && u64::try_from(signed)? == route.pump.virtual_quote_reserves,
        "signed reserve incompatible"
    );
    let global = pump::parse_global_config(get(&view, dependencies[4])?)?;
    let base = token::token_account_amount(get(&view, route.pump.base_vault)?)?;
    let quote = token::token_account_amount(get(&view, route.pump.quote_vault)?)?;
    let effective = i128::from(quote)
        .checked_add(signed)
        .context("effective reserve overflow")?;
    ensure!(
        u64::try_from(effective)?
            == quote
                .checked_add(route.pump.virtual_quote_reserves)
                .context("effective reserve overflow")?,
        "effective reserve mismatch"
    );
    let state = layout::parse_pump_pool(&get(&view, key.pump_pool)?.data)
        .map_err(|_| anyhow::anyhow!("mirrored pool parse failed"))?;
    let program: Pubkey = "6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P".parse()?;
    let canonical =
        Pubkey::find_program_address(&[b"pool-authority", &key.target_mint.to_bytes()], &program).0;
    let fee_account = get(&view, dependencies[5])?;
    let fee_program: Address = "pfeeUxB6jkeY1Hxd7CsFCAjcbHA9rWtchMGdZ6VojVZ".parse()?;
    ensure!(
        fee_account.owner == fee_program,
        "fee account owner mismatch"
    );
    let mut fees = layout::select_pump_fees_from_data(
        &fee_account.data,
        layout::PumpFees {
            lp_fee_bps: global.fees.lp_fee_bps,
            protocol_fee_bps: global.fees.protocol_fee_bps,
            creator_fee_bps: global.fees.creator_fee_bps,
        },
        state.creator == canonical.to_bytes(),
        layout::mint_supply(&get(&view, key.target_mint)?.data)
            .map_err(|_| anyhow::anyhow!("mint supply decode failed"))?,
        base,
        u64::try_from(effective)?,
    )
    .map_err(|_| anyhow::anyhow!("fee selection failed"))?;
    if route.pump.coin_creator.is_default() {
        fees.creator_fee_bps = 0;
    }
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let ttl: u64 = var("SEARCHER_CANDIDATE_TTL_SLOTS", "96")?;
    ensure!(ttl > 0, "candidate TTL must be positive");
    let candidate = CandidateUpdate {
        candidate_id: key.id(),
        candidate_version: 1,
        execution_profile_id: ExecutionProfileId(var("EXECUTION_PROFILE_ID", "1")?),
        key,
        snapshot: SnapshotRef {
            source_slot: slot,
            version: 1,
            observed_at_unix_ms: now,
        },
        valid_until_slot: slot.checked_add(ttl).context("candidate expiry overflow")?,
        market: MarketExecutionContext {
            target_token_program: route.target_token_program,
            pump_is_cashback_coin: route.pump.is_cashback_coin,
            pump_global_config: global.address,
            pump_base_vault: route.pump.base_vault,
            pump_quote_vault: route.pump.quote_vault,
            pump_protocol_fee_recipient: global.protocol_fee_recipient,
            pump_buyback_fee_recipient: global.buyback_fee_recipient,
            pump_coin_creator: route.pump.coin_creator,
            meteora_bitmap_extension: route.bitmap_extension.map(|b| b.address),
            meteora_reserve_x: route.meteora_pair.reserve_x,
            meteora_reserve_y: route.meteora_pair.reserve_y,
            meteora_oracle: route.meteora_pair.oracle,
            meteora_bin_arrays: route.coverage.provided_bin_arrays,
        },
    };
    candidate.validate(slot)?;
    write(
        &run.join("diagnostic-candidate.json"),
        &serde_json::to_value(&candidate)?,
    )?;
    write(
        &run.join("route-state-result.json"),
        &json!({"context_slot":slot,"cohort_accounts":view.accounts.len(),"coverage_bin_arrays":candidate.market.meteora_bin_arrays.len(),"same_bank_production_materialization":"passed","check_output_liquidity":true,"pump_fields":fields,"pump_raw_quote_reserve":quote,"pump_effective_quote_reserve":effective.to_string(),"effective_reserve_signed_unsigned_equal":true,"selected_pump_fees":{"lp_bps":fees.lp_fee_bps,"protocol_bps":fees.protocol_fee_bps,"creator_bps":fees.creator_fee_bps},"quote_proof":"effective-reserve and existing fee-selector compatibility only; deployed quote/swap parity still requires simulation","rpc_variable":"SEARCHER_RPC_URL","event_or_feed_published":false,"live_ready_proof":false}),
    )?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 2, "usage: route-state-audit RUN_DIR");
    let run = Path::new(&args[1]);
    ensure!(
        !run.join("route-state-result.json").exists()
            && !run.join("confirmed-cohort.json").exists(),
        "refusing output overwrite"
    );
    let input: Input = serde_json::from_slice(&read(&run.join("input.json"), 8192)?)?;
    let result = tokio::time::timeout(Duration::from_secs(60), audit(&input, run))
        .await
        .map_err(|_| anyhow::anyhow!("bounded route audit deadline reached"))?;
    if let Err(error) = &result {
        write(
            &run.join("route-state-error.json"),
            &json!({"error":error.to_string(),"simulation_started":false}),
        )?;
    }
    result
}

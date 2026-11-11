//! One current-route unsigned RPC simulation. Never loads a key or sends a tx.
//! This is not an event/Feed/continuous-wallet-READY acceptance substitute.
use anyhow::{ensure, Context, Result};
use arb_contracts::CandidateUpdate;
use arb_executor_program_client::{
    accounts::{ExecutorAccounts, ProgramIds, TraderAccounts},
    instruction::ExecutionArgs,
    transaction::RouteRequest,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use sol_arb_executor_client::{
    account_preparer::AtaSpec,
    broadcaster::RpcTransport,
    config::{AmountSelectionConfig, ExecutorConfig, SubmissionMode},
    wallet_preparer::backend::Account,
};
use solana_compute_budget_interface::ComputeBudgetInstruction;
use solana_message::{v0, VersionedMessage};
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;
use std::{
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    ensure!(u64::try_from(bytes.len())? <= limit, "public input budget");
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
struct Rpc {
    client: reqwest::Client,
    endpoint: String,
    calls: usize,
    call_limit: usize,
    simulation_started: bool,
}
impl Rpc {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        ensure!(
            matches!(
                method,
                "getGenesisHash" | "getMultipleAccounts" | "simulateTransaction"
            ) && self.calls < self.call_limit,
            "simulation RPC method/budget rejected"
        );
        if method == "simulateTransaction" {
            ensure!(
                !self.simulation_started,
                "at most one simulation is permitted"
            );
            self.simulation_started = true;
        }
        self.calls += 1;
        let mut response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0","id":self.calls,"method":method,"params":params}))
            .send()
            .await
            .map_err(|error| {
                anyhow::anyhow!(if error.is_timeout() {
                    "RPC timeout; no retry"
                } else {
                    "RPC transport failure; no retry"
                })
            })?;
        ensure!(
            response.status().is_success(),
            "HTTP {} (no retry)",
            response.status().as_u16()
        );
        let mut bytes = vec![];
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| anyhow::anyhow!("RPC response read failed"))?
        {
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= 1024 * 1024,
                "RPC response budget"
            );
            bytes.extend_from_slice(&chunk);
        }
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid RPC JSON"))?;
        ensure!(
            value.get("error").is_none(),
            "RPC numeric code {:?}; message redacted; no retry",
            value.pointer("/error/code").and_then(Value::as_i64)
        );
        value.get("result").cloned().context("RPC result missing")
    }
}
fn account(value: &Value) -> Result<Option<Account>> {
    if value.is_null() {
        return Ok(None);
    }
    ensure!(
        value.pointer("/data/1").and_then(Value::as_str) == Some("base64"),
        "unexpected account encoding"
    );
    let bytes = value
        .pointer("/data/0")
        .and_then(Value::as_str)
        .context("account bytes absent")?;
    ensure!(bytes.len() <= 32768, "account size budget");
    Ok(Some(Account {
        owner: value["owner"]
            .as_str()
            .context("account owner absent")?
            .parse()?,
        lamports: value["lamports"]
            .as_u64()
            .context("account lamports absent")?,
        data: STANDARD.decode(bytes)?,
    }))
}

fn unsigned(message: v0::Message) -> Result<VersionedTransaction> {
    let tx = VersionedTransaction {
        signatures: vec![Signature::default(); usize::from(message.header.num_required_signatures)],
        message: VersionedMessage::V0(message),
    };
    tx.sanitize()
        .map_err(|_| anyhow::anyhow!("unsigned diagnostic transaction sanitize failed"))?;
    ensure!(
        tx.signatures.len() == 1 && tx.signatures[0] == Signature::default(),
        "only public-payer placeholder signature allowed"
    );
    Ok(tx)
}

#[allow(clippy::too_many_lines)] // Audit-only complete guards, account check and single simulation stay together.
async fn audit(run: &Path, accounts_only: bool) -> Result<()> {
    let input: Value = serde_json::from_slice(&read(&run.join("input.json"), 8192)?)?;
    let trader: Pubkey = input["signer"]
        .as_str()
        .context("public signer absent")?
        .parse()?;
    let candidate: CandidateUpdate =
        serde_json::from_slice(&read(&run.join("diagnostic-candidate.json"), 32768)?)?;
    dotenvy::dotenv().ok();
    for (key, expected) in [
        ("EXECUTOR_SEND_ENABLED", "false"),
        ("EXECUTOR_SIMULATE_ONLY", "true"),
        ("ATA_PREPARER_ENABLED", "false"),
        ("ATA_PREPARER_ALLOW_CREATE", "false"),
        ("ATA_PREPARER_ALLOW_CLOSE", "false"),
        ("EXECUTOR_DRY_RUN_SKIP_ACCOUNT_READINESS", "false"),
    ] {
        ensure!(
            std::env::var(key).as_deref() == Ok(expected),
            "{key} must be explicitly {expected}"
        );
    }
    let config = ExecutorConfig::from_env()?;
    ensure!(
        config.submission_mode == SubmissionMode::Simulate && config.ata_preparer.is_none(),
        "simulation-only account-safe configuration required"
    );
    ensure!(
        config
            .wallet_preparer
            .as_ref()
            .is_none_or(|s| !s.allow_create && !s.allow_close),
        "wallet account operations forbidden"
    );
    ensure!(
        candidate.execution_profile_id == config.profile_id,
        "diagnostic profile mismatch"
    );
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(config.rpc_timeout)
        .build()
        .map_err(|_| anyhow::anyhow!("RPC client unavailable"))?;
    let mut rpc = Rpc {
        client,
        endpoint: config.rpc_url.clone(),
        calls: 0,
        call_limit: if accounts_only { 8 } else { 4 },
        simulation_started: false,
    };
    let genesis = rpc.call("getGenesisHash", json!([])).await?;
    ensure!(
        genesis == "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
        "configured RPC is not mainnet-beta"
    );
    let transport = RpcTransport::new(config.rpc_url.clone(), config.rpc_timeout)?;
    let ids = ProgramIds::default();
    let full = ExecutorAccounts::derive(trader, &candidate, &ids);
    if accounts_only {
        let metas = full.metas(&ids);
        ensure!(metas.len() <= 48, "ABI account metadata budget");
        let mut values = vec![];
        let mut contexts = vec![];
        for chunk in metas.chunks(8) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let result=rpc.call("getMultipleAccounts",json!([chunk.iter().map(|m|m.pubkey.to_string()).collect::<Vec<_>>(),{"commitment":"confirmed","encoding":"base64","minContextSlot":candidate.snapshot.source_slot,"dataSlice":{"offset":0,"length":0}}])).await?;
            let batch = result["value"]
                .as_array()
                .context("ABI account metadata absent")?;
            ensure!(
                batch.len() == chunk.len(),
                "ABI metadata chunk count mismatch"
            );
            values.extend(batch.iter().cloned());
            contexts.push(result["context"]["slot"].clone());
        }
        ensure!(
            values.len() == metas.len(),
            "ABI account metadata count mismatch"
        );
        let interface: Value =
            serde_json::from_str(include_str!("../../../idl/sol_arb_executor.json"))?;
        let fixed = interface["instructions"]
            .as_array()
            .context("pinned instructions absent")?
            .iter()
            .find(|i| i["name"] == "execute_best_direction_dynamic")
            .and_then(|i| i["accounts"].as_array())
            .context("pinned instruction account names absent")?;
        let entries=metas.iter().zip(values).enumerate().map(|(index,(meta,value))|json!({"index":index,"name":fixed.get(index).and_then(|v|v["name"].as_str()).map_or_else(||format!("remaining_bin_array_{}",index.saturating_sub(fixed.len())),ToOwned::to_owned),"address":meta.pubkey.to_string(),"present":!value.is_null(),"owner":value["owner"],"executable":value["executable"],"signer":meta.is_signer,"writable":meta.is_writable})).collect::<Vec<_>>();
        write(
            &run.join("abi-account-metadata.json"),
            &json!({"batch_context_slots":contexts,"batch_max_accounts":8,"rpc_calls":rpc.calls,"accounts":entries,"proof_scope":"post-run multi-bank confirmed existence/owner only; absent unchecked/optional accounts need interpretation, not automatic acceptance or rejection","simulations":0,"operator_key_file_loaded":false}),
        )?;
        return Ok(());
    }
    let table = transport.load_lookup_table(config.lookup_table).await?;
    let derived = TraderAccounts::derive(trader, full.target_mint, full.target_token_program, &ids);
    let keys = [
        full.target_mint,
        derived.user_target,
        derived.user_wsol,
        derived.volume,
        derived.cashback_wsol,
    ];
    let result=rpc.call("getMultipleAccounts",json!([keys.iter().map(ToString::to_string).collect::<Vec<_>>(),{"commitment":"confirmed","encoding":"base64","minContextSlot":candidate.snapshot.source_slot}])).await?;
    let values = result["value"].as_array().context("wallet values absent")?;
    ensure!(values.len() == 5, "wallet batch malformed");
    let accounts = values.iter().map(account).collect::<Result<Vec<_>>>()?;
    let target = AtaSpec {
        address: derived.user_target,
        authority: trader,
        mint: full.target_mint,
        token_program: full.target_token_program,
    };
    let shared = AtaSpec {
        address: derived.user_wsol,
        authority: trader,
        mint: ids.wsol_mint,
        token_program: ids.token_program,
    };
    let cashback = AtaSpec {
        address: derived.cashback_wsol,
        authority: derived.volume,
        ..shared
    };
    let mint_valid = accounts[0].as_ref().is_some_and(|a| {
        a.supported_mint_account_size(full.target_token_program)
            .is_some()
    });
    let target_valid = accounts[1]
        .as_ref()
        .is_some_and(|a| a.matches_token(target));
    let shared_valid = accounts[2]
        .as_ref()
        .is_some_and(|a| a.matches_token(shared));
    let cashback_valid = accounts[3]
        .as_ref()
        .is_some_and(|a| a.owner == ids.pump_program)
        && accounts[4]
            .as_ref()
            .is_some_and(|a| a.matches_token(cashback));
    write(
        &run.join("simulation-wallet-check.json"),
        &json!({"context_slot":result["context"]["slot"],"mint_valid":mint_valid,"target_valid":target_valid,"shared_wsol_valid":shared_valid,"cashback_valid":cashback_valid,"certificate_proof":false}),
    )?;
    ensure!(
        mint_valid
            && target_valid
            && shared_valid
            && (!candidate.market.pump_is_cashback_coin || cashback_valid),
        "current wallet prerequisites failed"
    );
    let blockhash = transport.latest_blockhash().await?;
    let args = match config.amount_selection {
        AmountSelectionConfig::Fixed { wsol_amount_in } => ExecutionArgs::Fixed(
            arb_executor_program_client::instruction::FixedExecutionArgs {
                wsol_amount_in,
                min_profit_lamports: config.min_profit_lamports,
            },
        ),
        AmountSelectionConfig::Dynamic {
            min_wsol_amount_in,
            max_wsol_amount_in,
        } => ExecutionArgs::Dynamic(
            arb_executor_program_client::instruction::DynamicExecutionArgs {
                min_wsol_amount_in,
                max_wsol_amount_in,
                min_profit_lamports: config.min_profit_lamports,
            },
        ),
    };
    let request = RouteRequest {
        candidate: candidate.clone(),
        mode: config.mode,
        args,
    };
    let route = request.instruction(trader, blockhash.context_slot)?;
    let mut instructions = vec![
        ComputeBudgetInstruction::set_compute_unit_price(config.compute_unit_price_micro_lamports),
        ComputeBudgetInstruction::set_compute_unit_limit(config.compute_unit_limit),
        route,
    ];
    if let Some(sender) = &config.sender {
        instructions.push(sender.tip(0).instruction(trader)?);
    }
    let message = v0::Message::try_compile(&trader, &instructions, &[table], blockhash.blockhash)
        .map_err(|_| anyhow::anyhow!("v0/ALT compilation failed"))?;
    let tx = unsigned(message)?;
    let wire = bincode::serialize(&tx)?;
    ensure!(wire.len() <= 1232, "diagnostic packet exceeds1232 bytes");
    let snapshot_age = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?
        .checked_sub(candidate.snapshot.observed_at_unix_ms)
        .context("diagnostic snapshot timestamp is in the future")?;
    ensure!(
        u128::from(snapshot_age) <= config.source_freshness.max_age.as_millis(),
        "current diagnostic snapshot age expired; no refresh or rescue"
    );
    ensure!(
        blockhash.fetched_at.elapsed() <= config.blockhash_max_age,
        "blockhash age expired"
    );
    write(
        &run.join("simulation-boundary.json"),
        &json!({"network":"mainnet-beta","real_sending":false,"simulate_only":true,"ata_create":false,"ata_close":false,"operator_key_file_loaded":false,"signature_verification":false,"signature_placeholders_only":true,"maximum_simulations":1,"mode":format!("{:?}",config.mode),"amount_mode":config.amount_selection.name(),"min_amount":config.amount_selection.minimum(),"max_amount":config.amount_selection.maximum(),"min_profit":config.min_profit_lamports,"cu_limit":config.compute_unit_limit,"cu_price":config.compute_unit_price_micro_lamports,"configured_tip":config.sender.as_ref().map_or(0,|s|s.tip_lamports),"snapshot_context":candidate.snapshot.source_slot,"snapshot_age_ms":snapshot_age,"blockhash_context":blockhash.context_slot,"wire_bytes":wire.len(),"instruction_builder":"pinned RouteRequest::instruction","proof_limit":"unsigned current-route simulation, not production signer, event, Feed, wallet certificate or Sender acceptance"}),
    )?;
    let began = Instant::now();
    let minimum_context = candidate.snapshot.source_slot.max(blockhash.context_slot);
    let simulation=rpc.call("simulateTransaction",json!([STANDARD.encode(&wire),{"encoding":"base64","sigVerify":false,"commitment":"processed","minContextSlot":minimum_context}])).await?;
    ensure!(
        simulation["context"]["slot"]
            .as_u64()
            .is_some_and(|slot| slot >= minimum_context),
        "simulation returned below current route/blockhash fence"
    );
    write(
        &run.join("simulation-result.json"),
        &json!({"rpc_result":simulation,"elapsed_ms":began.elapsed().as_millis(),"direct_rpc_calls":rpc.calls,"production_alt_and_blockhash_rpc_calls":3,"operator_key_file_loaded":false,"real_sends":0,"account_operations":0,"synthetic_event":false,"diagnostic_route_only":true}),
    )?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 2 || (args.len() == 3 && args[1] == "--accounts-only"),
        "usage: route-unsigned-sim [--accounts-only] RUN_DIR"
    );
    let run = Path::new(args.last().context("run directory absent")?);
    let accounts_only = args.len() == 3;
    if accounts_only {
        ensure!(
            !run.join("abi-account-metadata.json").exists(),
            "refusing metadata evidence overwrite"
        );
    } else {
        ensure!(
            !run.join("simulation-result.json").exists()
                && !run.join("simulation-wallet-check.json").exists(),
            "refusing simulation evidence overwrite"
        );
    }
    let result = tokio::time::timeout(Duration::from_secs(30), audit(run, accounts_only))
        .await
        .map_err(|_| anyhow::anyhow!("diagnostic simulation deadline reached"))?;
    if let Err(error) = &result {
        write(
            &run.join(if accounts_only {
                "account-metadata-error.json"
            } else {
                "simulation-error.json"
            }),
            &json!({"error":error.to_string(),"real_sends":0,"account_operations":0}),
        )?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_transaction_has_placeholder_only_and_rejects_extra_signers() {
        let payer = Pubkey::new_unique();
        let message =
            v0::Message::try_compile(&payer, &[], &[], solana_hash::Hash::default()).unwrap();
        let tx = unsigned(message).unwrap();
        assert_eq!(tx.signatures, [Signature::default()]);
        let additional = solana_instruction::Instruction {
            program_id: Pubkey::new_unique(),
            accounts: vec![solana_instruction::AccountMeta::new_readonly(
                Pubkey::new_unique(),
                true,
            )],
            data: vec![],
        };
        let message =
            v0::Message::try_compile(&payer, &[additional], &[], solana_hash::Hash::default())
                .unwrap();
        assert!(unsigned(message).is_err());
    }
}

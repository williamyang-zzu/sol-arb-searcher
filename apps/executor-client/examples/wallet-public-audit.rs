//! Read-only public-key prerequisite audit. No signing wallet or journal is loaded.
//! The application loads its configured RPC internally through standard dotenv.
//! Uses only `EXECUTOR_RPC_URL`; never schedules, signs or prepares accounts.
//! At most16 read-only calls, including optional rent and unsigned-message fee
//! estimates for absent targets. Estimates do not authorize account operations.
use anyhow::{ensure, Context, Result};
use arb_executor_program_client::accounts::{ProgramIds, TraderAccounts};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use sol_arb_executor_client::{
    account_preparer::{create_idempotent_instruction, AtaSpec},
    wallet_preparer::backend::Account,
};
use solana_message::v0::Message;
use solana_pubkey::Pubkey;
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

#[derive(Deserialize)]
struct Input {
    signer: String,
    targets: Vec<Target>,
}
#[derive(Deserialize)]
struct Target {
    mint: String,
    needs_cashback: bool,
}

fn private_file(path: &Path) -> Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .context("cannot create new public audit output")
}

struct Rpc {
    client: reqwest::Client,
    endpoint: String,
    evidence: std::fs::File,
    calls: usize,
}
impl Rpc {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        ensure!(
            matches!(
                method,
                "getGenesisHash"
                    | "getMultipleAccounts"
                    | "getMinimumBalanceForRentExemption"
                    | "getLatestBlockhash"
                    | "getFeeForMessage"
            ) && self.calls < 16,
            "read-only RPC budget"
        );
        if self.calls > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        self.calls += 1;
        let response = self.request(method, &params).await;
        let row = match &response {
            Ok(result) => json!({"method":method,"params":params,"result":result}),
            Err(error) => json!({"method":method,"error":error.to_string()}),
        };
        writeln!(self.evidence, "{row}")?;
        self.evidence.flush()?;
        response
    }
    async fn request(&self, method: &str, params: &Value) -> Result<Value> {
        let mut response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0","id":self.calls,"method":method,"params":params}))
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("RPC transport-or-timeout; no retry"))?;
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
                bytes.len().saturating_add(chunk.len()) <= 512 * 1024,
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
        value.get("result").cloned().context("missing RPC result")
    }
    async fn accounts(
        &mut self,
        keys: &[Pubkey],
        min_slot: Option<u64>,
    ) -> Result<(u64, Vec<Option<Account>>)> {
        ensure!(
            !keys.is_empty() && keys.len() <= 8,
            "public account batch budget"
        );
        let mut config = json!({"encoding":"base64","commitment":"confirmed"});
        if let Some(slot) = min_slot {
            config["minContextSlot"] = json!(slot);
        }
        let result = self
            .call(
                "getMultipleAccounts",
                json!([
                    keys.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    config
                ]),
            )
            .await?;
        let slot = result["context"]["slot"]
            .as_u64()
            .context("account context absent")?;
        let values = result["value"]
            .as_array()
            .context("account values absent")?;
        ensure!(values.len() == keys.len(), "account count mismatch");
        Ok((slot, values.iter().map(account).collect::<Result<_>>()?))
    }
}

fn account(value: &Value) -> Result<Option<Account>> {
    if value.is_null() {
        return Ok(None);
    }
    ensure!(
        value.pointer("/data/1").and_then(Value::as_str) == Some("base64"),
        "unexpected public account encoding"
    );
    let encoded = value
        .pointer("/data/0")
        .and_then(Value::as_str)
        .context("account bytes absent")?;
    ensure!(encoded.len() <= 32768, "public account byte budget");
    Ok(Some(Account {
        owner: value["owner"].as_str().context("owner absent")?.parse()?,
        lamports: value["lamports"].as_u64().context("lamports absent")?,
        data: STANDARD.decode(encoded)?,
    }))
}

fn inspect(
    trader: Pubkey,
    mint: Pubkey,
    token_program: Pubkey,
    needs_cashback: bool,
    accounts: &[Option<Account>],
) -> Result<Value> {
    ensure!(accounts.len() == 5, "prerequisite count mismatch");
    let ids = ProgramIds::default();
    let derived = TraderAccounts::derive(trader, mint, token_program, &ids);
    let target = AtaSpec {
        address: derived.user_target,
        authority: trader,
        mint,
        token_program,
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
    let account_size = accounts[0]
        .as_ref()
        .and_then(|a| a.supported_mint_account_size(token_program));
    let mint_supported = account_size.is_some();
    let target_present = accounts[1].is_some();
    let target_valid = accounts[1]
        .as_ref()
        .is_some_and(|a| a.matches_token(target));
    let shared_valid = accounts[2]
        .as_ref()
        .is_some_and(|a| a.matches_token(shared));
    let volume_valid = accounts[3]
        .as_ref()
        .is_some_and(|a| a.owner == ids.pump_program);
    let cashback_valid = accounts[4]
        .as_ref()
        .is_some_and(|a| a.matches_token(cashback));
    Ok(
        json!({"mint":mint.to_string(),"token_program":token_program.to_string(),"mint_supported":mint_supported,"target_account_size":account_size,"target_ata":derived.user_target.to_string(),"target_present":target_present,"target_valid":target_valid,"shared_wsol_valid":shared_valid,"volume_valid":volume_valid,"cashback_wsol_valid":cashback_valid,"needs_cashback":needs_cashback,"current_account_prerequisites_valid":mint_supported && target_valid && shared_valid && (!needs_cashback || (volume_valid && cashback_valid)),"proof_limit":"current public account prerequisites only; not historical ingress, directory/capacity, certificate or transaction simulation proof"}),
    )
}

async fn audit(input: &Input, rpc: &mut Rpc) -> Result<Value> {
    let trader: Pubkey = input.signer.parse().context("invalid public signer")?;
    let mints = input
        .targets
        .iter()
        .map(|t| t.mint.parse::<Pubkey>().context("invalid public mint"))
        .collect::<Result<Vec<_>>>()?;
    let genesis = rpc.call("getGenesisHash", json!([])).await?;
    ensure!(
        genesis == "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
        "configured RPC is not mainnet-beta"
    );
    let (mint_slot, mint_accounts) = rpc.accounts(&mints, None).await?;
    let mut rows = vec![];
    for ((target, mint), mint_account) in input.targets.iter().zip(mints).zip(mint_accounts) {
        let Some(mint_account) = mint_account else {
            rows.push(json!({"mint":target.mint,"mint_present":false}));
            continue;
        };
        let program = mint_account.owner;
        if mint_account.supported_mint_account_size(program).is_none() {
            rows.push(json!({"mint":target.mint,"mint_supported":false}));
            continue;
        }
        let a = TraderAccounts::derive(trader, mint, program, &ProgramIds::default());
        let (slot, accounts) = rpc
            .accounts(
                &[mint, a.user_target, a.user_wsol, a.volume, a.cashback_wsol],
                Some(mint_slot),
            )
            .await?;
        let mut row = inspect(trader, mint, program, target.needs_cashback, &accounts)?;
        if row["target_present"] == false {
            let size = row["target_account_size"]
                .as_u64()
                .context("target size unknown")?;
            let rent = rpc
                .call(
                    "getMinimumBalanceForRentExemption",
                    json!([size, {"commitment":"confirmed"}]),
                )
                .await?;
            let hash = rpc
                .call("getLatestBlockhash", json!([{"commitment":"processed"}]))
                .await?;
            let hash = hash
                .pointer("/value/blockhash")
                .and_then(Value::as_str)
                .context("blockhash unknown")?
                .parse()?;
            let spec = AtaSpec {
                address: a.user_target,
                authority: trader,
                mint,
                token_program: program,
            };
            // Same instruction and v0 envelope as the production control-plane
            // builder, with no signing key, signature, submit method or send flag.
            let message = Message::try_compile(
                &trader,
                &[create_idempotent_instruction(trader, spec)],
                &[],
                hash,
            )?;
            let encoded =
                STANDARD.encode(solana_message::VersionedMessage::V0(message).serialize());
            let fee = rpc
                .call(
                    "getFeeForMessage",
                    json!([encoded, {"commitment":"processed"}]),
                )
                .await?;
            row["creation_plan"] = json!({"rent_lamports":rent,"fee_lamports":fee.get("value"),"fee_context_slot":fee.pointer("/context/slot"),"unsigned_message_only":true,"account_operation_authorized":false,"requires_fresh_validation_before_creation":true});
        }
        row["context_slot"] = json!(slot);
        rows.push(row);
    }
    Ok(
        json!({"signer":input.signer,"rpc_variable":"EXECUTOR_RPC_URL","rpc_calls":rpc.calls,"targets":rows,"read_only":true,"signer_or_wallet_file_loaded":false}),
    )
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 2, "usage: wallet-public-audit RUN_DIR");
    let run = Path::new(&args[1]);
    let mut bytes = vec![];
    std::fs::File::open(run.join("wallet-public-input.json"))?
        .take(8193)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 8192, "public input budget");
    let input: Input = serde_json::from_slice(&bytes)?;
    ensure!(
        !input.targets.is_empty() && input.targets.len() <= 8,
        "public mint count must be 1..8"
    );
    let mut output = private_file(&run.join("wallet-current-prerequisites.json"))?;
    let evidence = private_file(&run.join("wallet-rpc-evidence.jsonl"))?;
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("EXECUTOR_RPC_URL")
        .map_err(|_| anyhow::anyhow!("EXECUTOR_RPC_URL required"))?;
    ensure!(!endpoint.is_empty(), "EXECUTOR_RPC_URL empty");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| anyhow::anyhow!("RPC client unavailable"))?;
    let mut rpc = Rpc {
        client,
        endpoint,
        evidence,
        calls: 0,
    };
    let result = audit(&input, &mut rpc).await;
    let report = match &result {
        Ok(v) => v.clone(),
        Err(error) => json!({"error":error.to_string(),"rpc_calls":rpc.calls,"complete":false}),
    };
    serde_json::to_writer_pretty(&mut output, &report)?;
    writeln!(output)?;
    println!(
        "{}",
        json!({"rpc_calls":rpc.calls,"completed":result.is_ok()})
    );
    result.map(|_| ())
}

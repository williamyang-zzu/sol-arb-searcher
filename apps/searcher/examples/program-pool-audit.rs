//! Bounded read-only deployment/state audit. No wallet, signing or send methods.
//! Only `SEARCHER_RPC_URL` is loaded privately; no alternate endpoint or retries.
//! Historical checkpoint supplies directory candidates, never current state proof.
use anyhow::{bail, ensure, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sol_arb_searcher::checkpoint::{CheckpointLoad, CheckpointStore};
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const LOADER: &str = "BPFLoaderUpgradeab1e11111111111111111111111";
// Official solana-loader-v3-interface state.rs: Program=36, ProgramData header=45.
const HEADER: usize = 45;

#[derive(Deserialize)]
struct Input {
    #[serde(deserialize_with = "address_string")]
    program: Address,
    expected_sha256: String,
    expected_size: usize,
    #[serde(deserialize_with = "address_strings")]
    anchors: Vec<Address>,
    checkpoint: String,
    schema: String,
    schema_sha256: String,
}

fn address_string<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Address, D::Error> {
    String::deserialize(deserializer)?
        .parse()
        .map_err(serde::de::Error::custom)
}

fn address_strings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<Address>, D::Error> {
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|v| v.parse().map_err(serde::de::Error::custom))
        .collect()
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn bounded_read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    std::fs::File::open(path)?
        .take(u64::try_from(limit)?.saturating_add(1))
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "public input byte budget");
    Ok(bytes)
}

fn private_file(path: &Path) -> Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).context("cannot create new audit output")
}

struct Rpc {
    client: reqwest::Client,
    endpoint: String,
    evidence: std::fs::File,
    count: usize,
}

impl Rpc {
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        ensure!(self.count < 96, "RPC request budget exhausted");
        ensure!(
            matches!(
                method,
                "getGenesisHash"
                    | "getSlot"
                    | "getAccountInfo"
                    | "getMultipleAccounts"
                    | "getSignaturesForAddress"
            ),
            "method not read-only allowlisted"
        );
        if self.count > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        self.count += 1;
        let result = self.request(method, &params).await;
        match &result {
            Ok(value) => writeln!(
                self.evidence,
                "{}",
                json!({"request":self.count,"method":method,"params":params,"result":value})
            )?,
            Err(error) => writeln!(
                self.evidence,
                "{}",
                json!({"request":self.count,"method":method,"error":error.to_string()})
            )?,
        }
        self.evidence.flush()?;
        println!(
            "{}",
            json!({"request":self.count,"method":method,"ok":result.is_ok()})
        );
        result
    }

    async fn request(&self, method: &str, params: &Value) -> Result<Value> {
        let mut response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0","id":self.count,"method":method,"params":params}))
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("transport-or-timeout"))?;
        ensure!(
            response.status().is_success(),
            "HTTP status {} (no retry)",
            response.status().as_u16()
        );
        let mut bytes = Vec::new();
        loop {
            let chunk = response
                .chunk()
                .await
                .map_err(|_| anyhow::anyhow!("response-read-error"))?;
            let Some(chunk) = chunk else { break };
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= 8 * 1024 * 1024,
                "response byte budget"
            );
            bytes.extend_from_slice(&chunk);
        }
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid RPC JSON"))?;
        if let Some(error) = value.get("error") {
            bail!(
                "RPC numeric code {:?} (message redacted; no retry)",
                error["code"].as_i64()
            );
        }
        value.get("result").cloned().context("missing RPC result")
    }
}

fn snapshot(address: Address, value: &Value, slot: u64) -> Result<AccountSnapshot> {
    ensure!(!value.is_null(), "account absent");
    ensure!(
        value.pointer("/data/1").and_then(Value::as_str) == Some("base64"),
        "unexpected encoding"
    );
    let data = STANDARD
        .decode(
            value
                .pointer("/data/0")
                .and_then(Value::as_str)
                .context("missing account data")?,
        )
        .context("invalid public account base64")?;
    ensure!(data.len() <= 4 * 1024 * 1024, "account byte budget");
    let owner = value["owner"]
        .as_str()
        .context("missing owner")?
        .parse()
        .context("invalid public owner")?;
    Ok(AccountSnapshot {
        address,
        owner,
        slot,
        local_sequence: 0,
        data,
    })
}

fn program_pointer(account: &AccountSnapshot, executable: bool) -> Result<Address> {
    ensure!(
        account.owner.to_string() == LOADER && executable,
        "Program owner/executable mismatch"
    );
    ensure!(
        account.data.len() == 36 && account.data[..4] == 2_u32.to_le_bytes(),
        "invalid loader Program layout"
    );
    Ok(Address::new(account.data[4..36].try_into()?))
}

fn program_data(
    account: &AccountSnapshot,
    expected_size: usize,
    expected_hash: &str,
) -> Result<Value> {
    ensure!(
        account.owner.to_string() == LOADER,
        "ProgramData owner mismatch"
    );
    ensure!(
        account.data.len() >= HEADER && account.data[..4] == 3_u32.to_le_bytes(),
        "invalid ProgramData layout"
    );
    let authority = match account.data[12] {
        0 => Value::Null,
        1 => json!(Address::new(account.data[13..HEADER].try_into()?).to_string()),
        _ => bail!("invalid loader authority option"),
    };
    let code = &account.data[HEADER..];
    let prefix = code.get(..expected_size);
    let prefix_hash = prefix.map(hash);
    let suffix_zero = code
        .get(expected_size..)
        .is_some_and(|v| v.iter().all(|b| *b == 0));
    Ok(
        json!({"programdata":account.address.to_string(),"context_slot":account.slot,"last_deployed_slot":u64::from_le_bytes(account.data[4..12].try_into()?),"upgrade_authority":authority,"code_capacity_bytes":code.len(),"capacity_sha256":hash(code),"pinned_prefix_bytes":expected_size,"pinned_prefix_sha256":prefix_hash,"capacity_suffix_all_zero":suffix_zero,"matches_pinned_artifact":prefix_hash.as_deref()==Some(expected_hash) && suffix_zero,"proof_limit":"hash comparison only; pinned source worktree was dirty; no reproducible-build proof"}),
    )
}

// Diagnostic scalar inspection derives offsets/types from the hash-checked official
// reference IDL. It never quotes a trade or changes the production protocol pin.
fn pool_fields(data: &[u8], schema: &Value) -> Result<Value> {
    let fields = schema["types"]
        .as_array()
        .context("IDL types absent")?
        .iter()
        .find(|v| v["name"] == "Pool")
        .and_then(|v| v.pointer("/type/fields"))
        .and_then(Value::as_array)
        .context("IDL Pool fields absent")?;
    let discriminator: Vec<u8> = schema["accounts"]
        .as_array()
        .context("IDL accounts absent")?
        .iter()
        .find(|v| v["name"] == "Pool")
        .context("IDL Pool account absent")?["discriminator"]
        .as_array()
        .context("IDL discriminator absent")?
        .iter()
        .map(|v| {
            v.as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .context("invalid discriminator")
        })
        .collect::<Result<_>>()?;
    ensure!(
        discriminator.len() == 8 && data.starts_with(&discriminator),
        "Pool discriminator mismatch"
    );
    let mut offset = 8_usize;
    let mut result = json!({});
    for field in fields {
        let name = field["name"].as_str().context("IDL field name absent")?;
        let kind = field["type"]
            .as_str()
            .context("unsupported diagnostic IDL type")?;
        let size = match kind {
            "u8" | "bool" => 1,
            "u16" => 2,
            "u64" => 8,
            "i128" => 16,
            "pubkey" => 32,
            _ => bail!("unsupported diagnostic scalar"),
        };
        let end = offset.checked_add(size).context("IDL offset overflow")?;
        let value = match data.get(offset..end) {
            None => json!({"unavailable":"account shorter than reference layout"}),
            Some(bytes) => match kind {
                "u8" => json!(bytes[0]),
                "bool" => {
                    ensure!(bytes[0] <= 1, "invalid Pool bool");
                    json!(bytes[0] == 1)
                }
                "u16" => json!(u16::from_le_bytes(bytes.try_into()?)),
                "u64" => json!(u64::from_le_bytes(bytes.try_into()?)),
                "i128" => json!(i128::from_le_bytes(bytes.try_into()?).to_string()),
                "pubkey" => json!(Address::new(bytes.try_into()?).to_string()),
                _ => unreachable!(),
            },
        };
        result[name] = value;
        offset = end;
    }
    Ok(result)
}

fn parse_state(account: &AccountSnapshot, schema: &Value) -> Value {
    if account.owner == pump::program_id() {
        json!({"venue":"pump","directory_decode":format!("{:?}",pump::parse_pool_directory(account).map(|_| ())),"production_pool_decode":format!("{:?}",pump::parse_pool(account).map(|_| ())),"reference_fields":pool_fields(&account.data,schema).unwrap_or_else(|_| json!({"error":"reference layout validation failed"}))})
    } else if account.owner == meteora::program_id() {
        json!({"venue":"meteora","directory_decode":format!("{:?}",meteora::parse_pair_directory(account).map(|_| ())),"production_pool_decode":format!("{:?}",meteora::parse_pair(account).map(|_| ()))})
    } else {
        json!({"venue":"unsupported-owner"})
    }
}

fn target(a: Address, b: Address, wsol: Address) -> Option<Address> {
    match (a == wsol, b == wsol) {
        (true, false) => Some(b),
        (false, true) => Some(a),
        _ => None,
    }
}

async fn select(input: &Input) -> Result<(u64, BTreeSet<Address>, Vec<Value>)> {
    let CheckpointLoad::Ready(cp) = CheckpointStore::new(input.checkpoint.clone().into())
        .load()
        .await
    else {
        bail!("checkpoint unavailable or rejected; no state replacement")
    };
    let wsol: Address = "So11111111111111111111111111111111111111112".parse()?;
    let mut selected: BTreeSet<_> = input.anchors.iter().copied().collect();
    let mut routes = vec![];
    for anchor in &input.anchors {
        let pump = cp.pump_pools.iter().find(|p| p.address == *anchor);
        let dlmm = cp.meteora_pairs.iter().find(|p| p.address == *anchor);
        let pair = if let Some(p) = pump {
            target(p.base_mint, p.quote_mint, wsol).and_then(|t| {
                cp.meteora_pairs
                    .iter()
                    .filter(|d| target(d.token_x_mint, d.token_y_mint, wsol) == Some(t))
                    .min_by_key(|d| d.address)
                    .map(|d| (t, p.address, d.address))
            })
        } else if let Some(d) = dlmm {
            target(d.token_x_mint, d.token_y_mint, wsol).and_then(|t| {
                cp.pump_pools
                    .iter()
                    .filter(|p| target(p.base_mint, p.quote_mint, wsol) == Some(t))
                    .min_by_key(|p| p.address)
                    .map(|p| (t, p.address, d.address))
            })
        } else {
            None
        };
        if let Some((mint, pump, meteora)) = pair {
            selected.extend([pump, meteora]);
            routes.push(json!({"anchor":anchor.to_string(),"target":mint.to_string(),"pump":pump.to_string(),"meteora":meteora.to_string()}));
        } else {
            routes.push(json!({"anchor":anchor.to_string(),"error":"no checkpoint counterpart; current intersection unknown"}));
        }
    }
    ensure!(selected.len() <= 64, "selected pool budget");
    Ok((cp.slot, selected, routes))
}

async fn audit(input: &Input, run: &Path, rpc: &mut Rpc, schema: &Value) -> Result<Value> {
    let genesis = rpc.call("getGenesisHash", json!([])).await?;
    ensure!(
        genesis == "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
        "configured RPC cluster is not mainnet-beta"
    );
    let head = rpc
        .call("getSlot", json!([{"commitment":"confirmed"}]))
        .await?;
    let program = rpc
        .call(
            "getAccountInfo",
            json!([input.program.to_string(),{"commitment":"confirmed","encoding":"base64"}]),
        )
        .await?;
    let slot = program["context"]["slot"]
        .as_u64()
        .context("missing Program context")?;
    let account = snapshot(input.program, &program["value"], slot)?;
    let pointer = program_pointer(&account, program["value"]["executable"] == true)?;
    let data = rpc.call("getAccountInfo",json!([pointer.to_string(),{"commitment":"confirmed","encoding":"base64","minContextSlot":slot}])).await?;
    let data = snapshot(
        pointer,
        &data["value"],
        data["context"]["slot"]
            .as_u64()
            .context("missing ProgramData context")?,
    )?;
    let deployment = program_data(&data, input.expected_size, &input.expected_sha256)?;
    private_file(&run.join("chain-program-code-capacity.bin"))?.write_all(&data.data[HEADER..])?;
    let (checkpoint_slot, pools, routes) = select(input).await?;
    let addresses: Vec<_> = pools.iter().map(ToString::to_string).collect();
    let result = rpc
        .call(
            "getMultipleAccounts",
            json!([addresses,{"commitment":"confirmed","encoding":"base64","minContextSlot":head}]),
        )
        .await?;
    let pool_slot = result["context"]["slot"]
        .as_u64()
        .context("missing pool context")?;
    let values = result["value"].as_array().context("missing pool values")?;
    ensure!(values.len() == pools.len(), "pool count mismatch");
    let mut states = vec![];
    for (address, value) in pools.iter().zip(values) {
        let mut row = match snapshot(*address, value, pool_slot) {
            Ok(account) => {
                let mut row = parse_state(&account, schema);
                row["data_bytes"] = json!(account.data.len());
                row
            }
            Err(_) => json!({"error":"missing or invalid public pool account"}),
        };
        row["address"] = json!(address.to_string());
        states.push(row);
    }
    let mut activities = vec![];
    for anchor in &input.anchors {
        let latest = rpc
            .call(
                "getSignaturesForAddress",
                json!([anchor.to_string(),{"limit":1,"commitment":"confirmed"}]),
            )
            .await?;
        activities.push(json!({"anchor":anchor.to_string(),"latest":latest,"proof_limit":"latest address activity only; not necessarily a successful Swap"}));
    }
    Ok(
        json!({"genesis_hash":genesis,"reference_confirmed_slot":head,"program_id":input.program.to_string(),"deployment":deployment,"checkpoint_seed_slot":checkpoint_slot,"pool_context_slot":pool_slot,"routes":routes,"pool_states":states,"recent_address_activity":activities,"rpc_calls":rpc.count,"scope":"bounded historical-activity sample; counterpart chosen deterministically, not production route selection; no vault/mint/extensions/Bin liquidity, full route READY, simulation or source reproducibility proof"}),
    )
}

fn inspect_evidence(input: &Input, run: &Path) -> Result<()> {
    let evidence = bounded_read(&run.join("rpc-evidence.jsonl"), 16 * 1024 * 1024)?;
    let report: Value =
        serde_json::from_slice(&bounded_read(&run.join("result.json"), 2 * 1024 * 1024)?)?;
    let batch = evidence
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .map(serde_json::from_slice::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?
        .into_iter()
        .find(|r| r["method"] == "getMultipleAccounts")
        .context("pool batch evidence absent")?;
    let addresses = batch["params"][0]
        .as_array()
        .context("pool addresses absent")?;
    let values = batch["result"]["value"]
        .as_array()
        .context("pool values absent")?;
    let slot = batch
        .pointer("/result/context/slot")
        .and_then(Value::as_u64)
        .context("pool slot absent")?;
    ensure!(
        addresses.len() == values.len() && addresses.len() <= 64,
        "pool evidence count mismatch"
    );
    let mut directories = std::collections::BTreeMap::new();
    for (address, value) in addresses.iter().zip(values) {
        let address: Address = address.as_str().context("invalid pool key")?.parse()?;
        let account = snapshot(address, value, slot)?;
        let pair = if account.owner == pump::program_id() {
            let p = pump::parse_pool_directory(&account)?;
            (p.base_mint, p.quote_mint)
        } else {
            let p = meteora::parse_pair_directory(&account)?;
            (p.token_x_mint, p.token_y_mint)
        };
        directories.insert(address, pair);
    }
    let wsol = "So11111111111111111111111111111111111111112".parse()?;
    let mut routes = vec![];
    for row in report["routes"]
        .as_array()
        .context("route evidence absent")?
    {
        let mut checked = row.clone();
        let agrees = (|| -> Result<bool> {
            let pump = row["pump"].as_str().context("missing Pump")?.parse()?;
            let meteora = row["meteora"]
                .as_str()
                .context("missing Meteora")?
                .parse()?;
            let mint = row["target"].as_str().context("missing target")?.parse()?;
            let (pa, pb) = *directories.get(&pump).context("Pump absent")?;
            let (da, db) = *directories.get(&meteora).context("Meteora absent")?;
            Ok(target(pa, pb, wsol) == Some(mint) && target(da, db, wsol) == Some(mint))
        })();
        checked["current_mint_relationship_verified"] = json!(agrees.unwrap_or(false));
        routes.push(checked);
    }
    ensure!(
        routes.len() == input.anchors.len(),
        "route evidence mismatch"
    );
    let output = json!({"pool_context_slot":slot,"routes":routes,"proof_limit":"offline production directory decoding of original current RPC evidence; no new RPC, no vault/extensions/liquidity or tradability proof"});
    let mut file = private_file(&run.join("pool-relationship-validation.json"))?;
    serde_json::to_writer_pretty(&mut file, &output)?;
    writeln!(file)?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 2 || (args.len() == 3 && args[1] == "--inspect-evidence"),
        "usage: program-pool-audit [--inspect-evidence] RUN_DIR"
    );
    let run = Path::new(args.last().context("missing run directory")?);
    let input_bytes = bounded_read(&run.join("input.json"), 128 * 1024)?;
    let input: Input = serde_json::from_slice(&input_bytes)?;
    ensure!(
        !input.anchors.is_empty() && input.anchors.len() <= 32,
        "anchor count budget"
    );
    ensure!(
        (1..=4 * 1024 * 1024).contains(&input.expected_size),
        "artifact size budget"
    );
    let schema_bytes = bounded_read(Path::new(&input.schema), 2 * 1024 * 1024)?;
    ensure!(
        schema_bytes.len() <= 2 * 1024 * 1024 && hash(&schema_bytes) == input.schema_sha256,
        "reference IDL size/hash mismatch"
    );
    let schema = serde_json::from_slice(&schema_bytes)?;
    if args.len() == 3 {
        return inspect_evidence(&input, run);
    }
    let mut output = private_file(&run.join("result.json"))?;
    let evidence = private_file(&run.join("rpc-evidence.jsonl"))?;
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("SEARCHER_RPC_URL")
        .map_err(|_| anyhow::anyhow!("SEARCHER_RPC_URL required"))?;
    ensure!(!endpoint.is_empty(), "SEARCHER_RPC_URL empty");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| anyhow::anyhow!("HTTP client unavailable"))?;
    let mut rpc = Rpc {
        client,
        endpoint,
        evidence,
        count: 0,
    };
    let result = audit(&input, run, &mut rpc, &schema).await;
    let record = match &result {
        Ok(value) => value.clone(),
        Err(error) => json!({"error":error.to_string(),"rpc_calls":rpc.count,"complete":false}),
    };
    serde_json::to_writer_pretty(&mut output, &record)?;
    writeln!(output)?;
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loader(data: Vec<u8>) -> AccountSnapshot {
        AccountSnapshot {
            address: Address::new([7; 32]),
            owner: LOADER.parse().unwrap(),
            slot: 99,
            local_sequence: 0,
            data,
        }
    }

    #[test]
    fn program_pointer_requires_owner_tag_length_and_executable() {
        let mut data = 2_u32.to_le_bytes().to_vec();
        data.extend_from_slice(&[8; 32]);
        let mut account = loader(data);
        assert_eq!(
            program_pointer(&account, true).unwrap(),
            Address::new([8; 32])
        );
        assert!(program_pointer(&account, false).is_err());
        account.data.pop();
        assert!(program_pointer(&account, true).is_err());
        account.data.push(8);
        account.data[0] = 1;
        assert!(program_pointer(&account, true).is_err());
        account.data[0] = 2;
        account.owner = Address::new([0; 32]);
        assert!(program_pointer(&account, true).is_err());
    }

    #[test]
    fn pinned_length_preserves_legal_code_zero_and_checks_entire_suffix() {
        let code = [1, 2, 0];
        let mut data = vec![0; HEADER];
        data[..4].copy_from_slice(&3_u32.to_le_bytes());
        data.extend_from_slice(&code);
        data.extend_from_slice(&[0; 5]);
        let mut account = loader(data);
        assert_eq!(
            program_data(&account, 3, &hash(&code)).unwrap()["matches_pinned_artifact"],
            true
        );
        *account.data.last_mut().unwrap() = 1;
        assert_eq!(
            program_data(&account, 3, &hash(&code)).unwrap()["matches_pinned_artifact"],
            false
        );
        assert_eq!(
            program_data(&account, 99, &hash(&code)).unwrap()["matches_pinned_artifact"],
            false
        );
    }

    #[test]
    fn malformed_programdata_rejected() {
        assert!(program_data(&loader(vec![0; 44]), 1, "").is_err());
        let mut data = vec![0; 45];
        data[..4].copy_from_slice(&3_u32.to_le_bytes());
        data[12] = 2;
        assert!(program_data(&loader(data), 1, "").is_err());
    }

    #[test]
    fn signed_reference_field_is_observational_and_missing_appendix_unknown() {
        let schema = json!({"accounts":[{"name":"Pool","discriminator":[1,1,1,1,1,1,1,1]}],"types":[{"name":"Pool","type":{"fields":[{"name":"virtual_quote_reserves","type":"i128"},{"name":"creator_fee_bps","type":"u64"}]}}]});
        let mut data = vec![1; 8];
        data.extend_from_slice(&(-37_i128).to_le_bytes());
        let fields = pool_fields(&data, &schema).unwrap();
        assert_eq!(fields["virtual_quote_reserves"], "-37");
        assert!(fields["creator_fee_bps"].get("unavailable").is_some());
        data[0] = 0;
        assert!(pool_fields(&data, &schema).is_err());
    }
}

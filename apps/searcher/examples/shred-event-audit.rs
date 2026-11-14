//! Bounded post-run public transaction audit; never starts ingestion or loads a wallet.
//! Execution metadata is used ONLY to replay extraction, never as pre-Entry proof.
//! Legacy/v0/v1 reuse the production official wire decoder. V1 leave-one-out
//! mutation is deliberately unrun; the original projection remains immutable.
//! The application privately loads `SEARCHER_RPC_URL` (required; no fallback).
//! At most64 getTransaction calls, 1s spacing, 10s timeout, 512KiB per response.
//! Explicit current-dependency inspection adds at most8 separate bounded cohort
//! reads; their current confirmed banks cannot prove historical pre-Entry state.
//! HTTP429 stops without retry. Public response bytes stay in a new private output.
use anyhow::{bail, ensure, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{impact::SwapIntent, meteora, pump};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use sol_arb_searcher::shred::{
    transaction::{extract, extract_detailed, is_entry_target},
    view::{EntryTransaction, TransactionView},
    wire,
};
use sol_arb_searcher::{config::SnapshotRpcMode, rpc::RpcReconciler};
use solana_message::VersionedMessage;
use solana_signature::Signature;
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

#[derive(Deserialize)]
struct Request {
    signature: String,
    slot: u64,
    reason: String,
    expected_pools: Vec<String>,
    #[serde(default)]
    inspect_current_dependencies: bool,
}

/// A separate current confirmed bank, never historical pre-Entry/cache proof.
async fn current_dependencies(inspection: &Value, endpoint: &str) -> Result<Value> {
    let selected = inspection["instructions"]
        .as_array()
        .context("instructions absent")?
        .iter()
        .find(|i| i["decode"] == "supported" && i["pool_matches_observed"] == true)
        .context("supported observed instruction absent")?;
    let pool: Address = selected["pool"].as_str().context("pool absent")?.parse()?;
    let keys = selected["dependencies"]
        .as_array()
        .context("dependencies absent")?
        .iter()
        .map(|v| {
            v.as_str()
                .context("key absent")?
                .parse::<Address>()
                .map_err(Into::into)
        })
        .collect::<Result<std::collections::BTreeSet<_>>>()?;
    ensure!(
        !keys.is_empty() && keys.len() <= 8,
        "current dependency probe budget"
    );
    let rpc = RpcReconciler::new(
        endpoint.to_owned(),
        endpoint.to_owned(),
        Duration::from_secs(10),
        Duration::from_secs(10),
        SnapshotRpcMode::Standard,
        100,
    )?;
    let (slot, accounts) = rpc.confirmed_accounts(&keys, 0).await?;
    let pool = accounts
        .iter()
        .find(|a| a.address == pool)
        .context("pool missing")?;
    let parsed = pump::parse_pool(pool);
    let status = match parsed {
        Ok(p) => {
            json!({"accepted":true,"base_mint":p.base_mint.to_string(),"cashback":p.is_cashback_coin,"canonical_prediction_dependencies":arb_protocol_adapters::impact::pump_prediction_dependencies(&p).iter().map(ToString::to_string).collect::<Vec<_>>()})
        }
        Err(error) => json!({"accepted":false,"error":format!("{error:?}")}),
    };
    Ok(
        json!({"context_slot":slot,"pump_parser":status,"accounts":accounts.iter().map(|a| json!({"address":a.address.to_string(),"owner":a.owner.to_string(),"data_base64":STANDARD.encode(&a.data)})).collect::<Vec<_>>(),"proof_scope":"current RPC bank only; not original history or READY proof"}),
    )
}

async fn fetch(client: &reqwest::Client, endpoint: &str, signature: &str) -> Value {
    let response = client
        .post(endpoint)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"getTransaction","params":[signature,{"encoding":"base64","commitment":"confirmed","maxSupportedTransactionVersion":1}]}))
        .send()
        .await;
    let Ok(mut response) = response else {
        return json!({"fetch":"transport-or-timeout"});
    };
    if !response.status().is_success() {
        return json!({"fetch":"http-error","status":response.status().as_u16()});
    }
    let mut bytes = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if bytes.len().saturating_add(chunk.len()) <= 512 * 1024 => {
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Ok(Some(_)) => return json!({"fetch":"response-budget"}),
            Err(_) => return json!({"fetch":"response-read-error"}),
        }
    }
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return json!({"fetch":"invalid-json"});
    };
    if value.get("error").is_some() {
        // Provider messages may contain URLs; export the numeric code only.
        return json!({"fetch":"rpc-error","code":value.pointer("/error/code")});
    }
    value.get("result").filter(|v| !v.is_null()).map_or_else(
        || json!({"fetch":"not-found"}),
        |result| json!({"fetch":"ok","result":result}),
    )
}

fn decode_transaction(bytes: &[u8]) -> Result<EntryTransaction> {
    ensure!(
        bytes.len() <= wire::MAX_ENTRY_BYTES - 56,
        "transaction byte budget"
    );
    // Reuse the production official wire decoder, including its per-version limits.
    // This synthetic one-transaction Entry is only a post-run parsing container.
    let mut batch = wire::fixture_batch(&[]);
    batch[48..56].copy_from_slice(&1_u64.to_le_bytes());
    batch.extend_from_slice(bytes);
    let mut decoded = wire::decode_batch(&batch)?;
    ensure!(
        decoded.transactions.len() == 1 && decoded.counters.padding_bytes == 0,
        "one exact transaction required; raw RPC bytes cannot contain Entry padding"
    );
    let tx = decoded.transactions.remove(0);
    tx.validate()
        .map_err(|_| anyhow::anyhow!("transaction sanitize failed"))?;
    Ok(tx)
}

#[allow(clippy::too_many_lines)] // All post-run validation remains auditable together.
fn inspect(request: &Request, result: &Value) -> Result<Value> {
    ensure!(
        result["slot"].as_u64() == Some(request.slot),
        "slot mismatch"
    );
    let encoded = result
        .pointer("/transaction/0")
        .and_then(Value::as_str)
        .context("missing public transaction bytes")?;
    let bytes = STANDARD.decode(encoded).context("invalid public base64")?;
    let tx = decode_transaction(&bytes)?;
    ensure!(
        tx.signatures().first().map(ToString::to_string).as_deref() == Some(&request.signature),
        "signature mismatch"
    );
    let mut keys: Vec<Address> = tx
        .keys()
        .iter()
        .map(|p| Address::new(p.to_bytes()))
        .collect();
    let expected_writable: usize = tx.lookups().iter().map(|l| l.writable_indexes.len()).sum();
    let expected_readonly: usize = tx.lookups().iter().map(|l| l.readonly_indexes.len()).sum();
    let lookups: Vec<_> = tx.lookups().iter().map(|l| json!({"table":l.account_key.to_string(),"writable_indexes":l.writable_indexes,"readonly_indexes":l.readonly_indexes})).collect();
    for (name, expected) in [
        ("writable", expected_writable),
        ("readonly", expected_readonly),
    ] {
        let loaded = result
            .pointer(&format!("/meta/loadedAddresses/{name}"))
            .and_then(Value::as_array);
        ensure!(
            loaded.map_or(0, Vec::len) == expected,
            "execution metadata address count mismatch"
        );
        for value in loaded.into_iter().flatten() {
            keys.push(
                value
                    .as_str()
                    .context("invalid loaded key")?
                    .parse()
                    .context("invalid public address")?,
            );
        }
    }
    ensure!(keys.len() <= 256, "resolved key budget");
    let mut instructions = vec![];
    for (index, ix) in tx.instructions().iter().enumerate() {
        let program = *keys
            .get(usize::from(ix.program_id_index))
            .context("program index invalid")?;
        let accounts = ix
            .accounts
            .iter()
            .map(|i| {
                keys.get(usize::from(*i))
                    .copied()
                    .context("account index invalid")
            })
            .collect::<Result<Vec<_>>>()?;
        let mut item = json!({"index":index,"program":program.to_string(),"account_count":accounts.len(),"data_length":ix.data.len(),"discriminator":ix.data.iter().take(8).copied().collect::<Vec<_>>()});
        if program == pump::program_id() || program == meteora::program_id() {
            match SwapIntent::decode(program, accounts, &ix.data) {
                Ok(intent) => {
                    item["decode"] = json!("supported");
                    item["pool"] = json!(intent.pool().to_string());
                    item["pool_matches_observed"] =
                        json!(request.expected_pools.contains(&intent.pool().to_string()));
                    item["dependencies"] = json!(intent
                        .dependencies()
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>());
                }
                Err(error) => {
                    item["decode"] = json!(format!("{error:?}"));
                }
            }
        }
        instructions.push(item);
    }
    let extraction = match extract_detailed(&tx, &keys) {
        Ok((index, intent)) => {
            json!({"status":"supported","instruction_index":index,"pool":intent.pool().to_string(),"pool_matches_observed":request.expected_pools.contains(&intent.pool().to_string())})
        }
        Err(failure) => json!({"status":format!("{:?}",failure.error),"stage":failure.stage}),
    };
    // Leave-one-out replays identify blocking instructions through the production
    // extractor itself. Modified messages are diagnostics, never signed/sent.
    let mut removals = vec![];
    if let EntryTransaction::LegacyOrV0(original) = &tx {
        if extraction["status"] != "supported" {
            for index in 0..original.message.instructions().len() {
                let mut subset = original.clone();
                match &mut subset.message {
                    VersionedMessage::Legacy(m) => {
                        m.instructions.remove(index);
                    }
                    VersionedMessage::V0(m) => {
                        m.instructions.remove(index);
                    }
                }
                if extract(&subset, &keys).is_ok() {
                    removals.push(index);
                }
            }
        }
    }
    Ok(
        json!({"version":result["version"],"executed_successfully":result.pointer("/meta/err").is_some_and(Value::is_null),"direct_prefilter":is_entry_target(&tx),"lookups":lookups,"instructions":instructions,"extraction":extraction,"removal_probe_supported":matches!(tx,EntryTransaction::LegacyOrV0(_)),"removing_instruction_allows_extraction":removals,"transaction_base64":encoded,"resolved_execution_keys":keys.iter().map(ToString::to_string).collect::<Vec<_>>(),"proof_scope":"post-run executed bytes/loaded keys only; no historical ALT/cache/READY proof"}),
    )
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: shred-event-audit PUBLIC_INPUT_JSON NEW_OUTPUT_JSONL"
    );
    let mut input = Vec::new();
    std::fs::File::open(&args[1])
        .context("cannot read public audit input")?
        .take(128 * 1024 + 1)
        .read_to_end(&mut input)
        .context("cannot read public audit input")?;
    ensure!(input.len() <= 128 * 1024, "input byte budget");
    let requests: Vec<Request> =
        serde_json::from_slice(&input).context("invalid public audit input")?;
    ensure!(
        !requests.is_empty() && requests.len() <= 64,
        "request count must be 1..64"
    );
    ensure!(
        requests
            .iter()
            .filter(|r| r.inspect_current_dependencies)
            .count()
            <= 8,
        "current cohort probe count budget"
    );
    for request in &requests {
        let _: Signature = request
            .signature
            .parse()
            .context("invalid public signature")?;
        ensure!(request.expected_pools.len() <= 8, "observed pool budget");
    }
    ensure!(
        !Path::new(&args[2]).exists(),
        "output exists; refusing overwrite"
    );
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("SEARCHER_RPC_URL")
        .map_err(|_| anyhow::anyhow!("SEARCHER_RPC_URL is required"))?;
    ensure!(!endpoint.is_empty(), "SEARCHER_RPC_URL is empty");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| anyhow::anyhow!("HTTP client unavailable"))?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&args[2])
        .context("cannot create private audit output")?;
    for (index, request) in requests.iter().enumerate() {
        let fetched = fetch(&client, &endpoint, &request.signature).await;
        let mut row = json!({"signature":request.signature,"slot":request.slot,"reason":request.reason,"fetch":fetched["fetch"]});
        if fetched["fetch"] == "ok" {
            match inspect(request, &fetched["result"]) {
                Ok(mut inspection) => {
                    if request.inspect_current_dependencies {
                        inspection["current_dependencies"] = match current_dependencies(
                            &inspection,
                            &endpoint,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(error) => {
                                json!({"unavailable":true,"failure_class":format!("{:?}",sol_arb_searcher::materializer::classify_failure(&error))})
                            }
                        };
                    }
                    row["inspection"] = inspection;
                }
                Err(_) => {
                    row["inspection_error"] =
                        json!("public transaction validation failed; no partial classification");
                }
            }
        } else {
            row["status"] = fetched.get("status").cloned().unwrap_or(Value::Null);
            row["rpc_code"] = fetched.get("code").cloned().unwrap_or(Value::Null);
        }
        writeln!(file, "{row}")?;
        file.flush()?;
        println!(
            "{}",
            json!({"completed":index+1,"total":requests.len(),"fetch":row["fetch"],"validation_ok":row.get("inspection").is_some()})
        );
        if fetched["status"] == 429 {
            bail!("HTTP 429: audit stopped without retries");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_v1_router_inputs_use_production_extraction_and_preserve_identity() {
        let cases: Value = serde_json::from_str(include_str!(
            "../../../crates/protocol-adapters/fixtures/router-original-targets.json"
        ))
        .unwrap();
        for row in cases["rows"].as_array().unwrap() {
            let request = Request {
                signature: row["signature"].as_str().unwrap().into(),
                slot: row["slot"].as_u64().unwrap(),
                reason: "offline-regression".into(),
                expected_pools: vec![row["expected"]["pool"].as_str().unwrap().into()],
                inspect_current_dependencies: false,
            };
            let result = json!({"slot":request.slot,"version":1,"transaction":[row["transaction_base64"],"base64"],"meta":{"err":null}});
            let inspected = inspect(&request, &result).unwrap();
            assert_eq!(inspected["extraction"]["status"], "supported");
            assert_eq!(inspected["extraction"]["pool_matches_observed"], true);
            assert_eq!(inspected["removal_probe_supported"], false);
            let mut raw = STANDARD
                .decode(row["transaction_base64"].as_str().unwrap())
                .unwrap();
            assert!(decode_transaction(&raw[..raw.len() - 1]).is_err());
            raw.push(0);
            assert!(decode_transaction(&raw).is_err());
            let mut wrong_signature = request;
            wrong_signature.signature = "wrong-public-identity".into();
            assert!(inspect(&wrong_signature, &result).is_err());
        }
    }

    #[test]
    fn legacy_v0_remain_valid_and_raw_transaction_padding_is_not_entry_padding() {
        use solana_message::{v0, Message, MessageHeader};
        use solana_pubkey::Pubkey;
        use solana_transaction::versioned::VersionedTransaction;
        let header = MessageHeader {
            num_required_signatures: 1,
            num_readonly_unsigned_accounts: 1,
            ..MessageHeader::default()
        };
        let keys = vec![Pubkey::new_unique(), Pubkey::new_unique()];
        for message in [
            VersionedMessage::Legacy(Message {
                header,
                account_keys: keys.clone(),
                ..Message::default()
            }),
            VersionedMessage::V0(v0::Message {
                header,
                account_keys: keys.clone(),
                ..v0::Message::default()
            }),
        ] {
            let tx = VersionedTransaction {
                signatures: vec![Signature::default()],
                message,
            };
            let bytes = bincode::serialize(&tx).unwrap();
            assert_eq!(
                decode_transaction(&bytes).unwrap(),
                EntryTransaction::LegacyOrV0(tx)
            );
            assert!(decode_transaction(&bytes[..bytes.len() - 1]).is_err());
            let mut padded = bytes;
            padded.push(0);
            assert!(decode_transaction(&padded).is_err());
        }
        assert!(decode_transaction(&[]).is_err());
        assert!(decode_transaction(&[0x82]).is_err());
    }

    #[test]
    fn retrospective_v0_loaded_keys_require_exact_metadata_counts() {
        use solana_message::{v0, MessageHeader};
        use solana_pubkey::Pubkey;
        use solana_transaction::versioned::VersionedTransaction;
        let tx = VersionedTransaction {
            signatures: vec![Signature::default()],
            message: VersionedMessage::V0(v0::Message {
                header: MessageHeader {
                    num_required_signatures: 1,
                    ..MessageHeader::default()
                },
                account_keys: vec![Pubkey::new_unique()],
                address_table_lookups: vec![v0::MessageAddressTableLookup {
                    account_key: Pubkey::new_unique(),
                    writable_indexes: vec![0],
                    readonly_indexes: vec![1],
                }],
                ..v0::Message::default()
            }),
        };
        let request = Request {
            signature: tx.signatures[0].to_string(),
            slot: 100,
            reason: "post-run-key-validation".into(),
            expected_pools: vec![],
            inspect_current_dependencies: false,
        };
        let mut result = json!({"slot":100,"version":0,"transaction":[STANDARD.encode(bincode::serialize(&tx).unwrap()),"base64"],"meta":{"err":null}});
        assert!(inspect(&request, &result).is_err());
        result["meta"]["loadedAddresses"] = json!({"writable":[Pubkey::new_unique().to_string()],"readonly":[Pubkey::new_unique().to_string()]});
        let inspected = inspect(&request, &result).unwrap();
        assert_eq!(
            inspected["resolved_execution_keys"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(inspected["extraction"]["status"], "Unsupported");
        result["meta"]["loadedAddresses"]["readonly"] = json!([]);
        assert!(inspect(&request, &result).is_err());
    }
}

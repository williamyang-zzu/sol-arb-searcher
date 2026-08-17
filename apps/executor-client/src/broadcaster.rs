//! Broadcasts serialized signed transactions through replaceable transports.

use std::{
    str::FromStr,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};
use solana_address_lookup_table_interface::state::AddressLookupTable;
use solana_message::AddressLookupTableAccount;
use solana_pubkey::Pubkey;
use tokio::time::Instant;

use crate::transaction_builder::{BlockhashSnapshot, PreparedTransaction};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimulationOutcome {
    pub units_consumed: Option<u64>,
    pub program_error: Option<String>,
}

#[derive(Clone)]
pub struct RpcTransport {
    endpoint: String,
    client: Client,
    request_id: std::sync::Arc<AtomicU64>,
}

impl RpcTransport {
    /// Creates a redacting JSON-RPC transport with a bounded request timeout.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying HTTP client cannot be configured.
    pub fn new(endpoint: String, timeout: Duration) -> Result<Self> {
        Ok(Self {
            endpoint,
            client: Client::builder()
                .timeout(timeout)
                .build()
                .context("failed to configure executor RPC client")?,
            request_id: std::sync::Arc::new(AtomicU64::new(1)),
        })
    }

    /// Fetches a processed recent blockhash and its validity metadata.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, or malformed-response failures.
    pub async fn latest_blockhash(&self) -> Result<BlockhashSnapshot> {
        let result = self
            .call("getLatestBlockhash", json!([{"commitment":"processed"}]))
            .await?;
        Ok(BlockhashSnapshot {
            blockhash: result["value"]["blockhash"]
                .as_str()
                .ok_or_else(|| anyhow!("blockhash result is malformed"))?
                .parse()?,
            context_slot: result["context"]["slot"]
                .as_u64()
                .ok_or_else(|| anyhow!("blockhash context slot is missing"))?,
            last_valid_block_height: result["value"]["lastValidBlockHeight"]
                .as_u64()
                .ok_or_else(|| anyhow!("last valid block height is missing"))?,
            fetched_at: Instant::now(),
        })
    }

    /// Loads and validates a pre-created, activated lookup table.
    ///
    /// # Errors
    ///
    /// Returns an error when the table is missing, invalid, deactivating,
    /// not yet active, or cannot be fetched safely.
    pub async fn load_lookup_table(&self, key: Pubkey) -> Result<AddressLookupTableAccount> {
        let result = self
            .call(
                "getAccountInfo",
                json!([key.to_string(), {"commitment":"confirmed", "encoding":"base64"}]),
            )
            .await?;
        let account = &result["value"];
        if account.is_null() {
            return Err(anyhow!("configured address lookup table does not exist"));
        }
        let expected_owner = Pubkey::from_str("AddressLookupTab1e1111111111111111111111111")?;
        if account["owner"].as_str() != Some(&expected_owner.to_string()) {
            return Err(anyhow!("configured account is not an address lookup table"));
        }
        let encoded = account["data"]
            .as_array()
            .and_then(|parts| parts.first())
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("lookup table data is malformed"))?;
        let data = STANDARD.decode(encoded)?;
        let table = AddressLookupTable::deserialize(&data)
            .map_err(|_| anyhow!("lookup table data cannot be decoded"))?;
        if table.meta.deactivation_slot != u64::MAX {
            return Err(anyhow!("configured address lookup table is deactivating"));
        }
        let current_slot = self.current_slot().await?;
        if current_slot <= table.meta.last_extended_slot {
            return Err(anyhow!(
                "configured address lookup table is not activated yet"
            ));
        }
        Ok(AddressLookupTableAccount {
            key,
            addresses: table.addresses.into_owned(),
        })
    }

    /// Returns the current processed slot.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, or malformed-response failures.
    pub async fn current_slot(&self) -> Result<u64> {
        self.call("getSlot", json!([{"commitment":"processed"}]))
            .await?
            .as_u64()
            .ok_or_else(|| anyhow!("getSlot result is malformed"))
    }

    /// Checks that every requested account currently exists.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, or malformed-response failures.
    pub async fn accounts_exist(&self, addresses: &[Pubkey]) -> Result<bool> {
        let keys: Vec<_> = addresses.iter().map(ToString::to_string).collect();
        let result = self
            .call(
                "getMultipleAccounts",
                json!([keys, {"commitment":"processed", "encoding":"base64"}]),
            )
            .await?;
        let values = result["value"]
            .as_array()
            .ok_or_else(|| anyhow!("getMultipleAccounts result is malformed"))?;
        Ok(values.len() == addresses.len() && values.iter().all(|value| !value.is_null()))
    }

    /// Simulates an already signed transaction against current RPC state without
    /// broadcasting or committing any account changes.
    ///
    /// # Errors
    ///
    /// Returns an error for transport/RPC failures or malformed responses.
    pub async fn simulate(&self, transaction: &PreparedTransaction) -> Result<SimulationOutcome> {
        let encoded = STANDARD.encode(&transaction.wire_bytes);
        let result = self
            .call(
                "simulateTransaction",
                json!([encoded, {
                    "encoding":"base64",
                    "sigVerify":true,
                    "replaceRecentBlockhash":false,
                    "commitment":"processed",
                    "innerInstructions":false,
                    "minContextSlot":transaction.blockhash_context_slot
                }]),
            )
            .await?;
        parse_simulation_outcome(&result)
    }

    /// Sends an already signed transaction without transport-side retries.
    ///
    /// # Errors
    ///
    /// Returns an error for transport/RPC failures or a signature mismatch.
    pub async fn broadcast(&self, transaction: &PreparedTransaction) -> Result<String> {
        let encoded = STANDARD.encode(&transaction.wire_bytes);
        let result = self
            .call(
                "sendTransaction",
                json!([encoded, {
                    "encoding":"base64",
                    "skipPreflight":true,
                    "maxRetries":0,
                    "preflightCommitment":"processed"
                }]),
            )
            .await?;
        let signature = result
            .as_str()
            .ok_or_else(|| anyhow!("sendTransaction result is malformed"))?;
        if signature != transaction.signature.to_string() {
            return Err(anyhow!("RPC returned an unexpected transaction signature"));
        }
        Ok(signature.to_owned())
    }

    async fn call(&self, method: &'static str, params: Value) -> Result<Value> {
        let id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
            .send()
            .await
            .with_context(|| format!("{method} transport failed [endpoint redacted]"))?;
        let status = response.status();
        let body: Value = response
            .json()
            .await
            .with_context(|| format!("{method} returned invalid JSON [endpoint redacted]"))?;
        if !status.is_success() {
            return Err(anyhow!("{method} returned HTTP {status}"));
        }
        if let Some(error) = body.get("error") {
            let code = error
                .get("code")
                .and_then(Value::as_i64)
                .unwrap_or_default();
            return Err(anyhow!("{method} RPC error {code}"));
        }
        body.get("result")
            .cloned()
            .ok_or_else(|| anyhow!("{method} response is missing result"))
    }
}

fn parse_simulation_outcome(result: &Value) -> Result<SimulationOutcome> {
    let value = result
        .get("value")
        .filter(|value| value.is_object())
        .ok_or_else(|| anyhow!("simulateTransaction result is malformed"))?;
    Ok(SimulationOutcome {
        units_consumed: value.get("unitsConsumed").and_then(Value::as_u64),
        program_error: value
            .get("err")
            .filter(|error| !error.is_null())
            .map(ToString::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_successful_simulation_without_retaining_logs() {
        let result = json!({
            "context": {"slot": 10},
            "value": {
                "err": null,
                "logs": ["sensitive operational detail"],
                "unitsConsumed": 218_000
            }
        });
        let outcome = parse_simulation_outcome(&result).unwrap();
        assert_eq!(outcome.units_consumed, Some(218_000));
        assert_eq!(outcome.program_error, None);
    }

    #[test]
    fn preserves_structured_program_error_for_classification() {
        let result = json!({
            "value": {
                "err": {"InstructionError": [2, {"Custom": 6001}]},
                "unitsConsumed": 201_000
            }
        });
        let outcome = parse_simulation_outcome(&result).unwrap();
        assert_eq!(outcome.units_consumed, Some(201_000));
        assert_eq!(
            outcome.program_error.as_deref(),
            Some("{\"InstructionError\":[2,{\"Custom\":6001}]}")
        );
    }

    #[test]
    fn rejects_malformed_simulation_response() {
        assert!(parse_simulation_outcome(&json!({"value": null})).is_err());
    }
}

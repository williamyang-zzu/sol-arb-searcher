//! Cold-start and gap-recovery snapshots from the configured public RPC.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{anyhow, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{pump, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};
use solana_pubkey::Pubkey;

const TOKEN_OWNER_BATCH_SIZE: usize = 100;

pub struct ReconciliationSnapshot {
    pub accounts: Vec<AccountSnapshot>,
    pub mint_owners: Vec<(Address, Address)>,
    pub context_slot: u64,
}

#[derive(Clone)]
pub struct RpcReconciler {
    endpoint: String,
    client: Client,
    request_id: std::sync::Arc<AtomicU64>,
}

impl RpcReconciler {
    /// Creates a redacting RPC reconciler with a bounded timeout.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying HTTP client cannot be configured.
    pub fn new(endpoint: String, timeout: Duration) -> Result<Self> {
        let client = Client::builder()
            .timeout(timeout)
            .build()
            .context("failed to configure RPC client")?;
        Ok(Self {
            endpoint,
            client,
            request_id: std::sync::Arc::new(AtomicU64::new(1)),
        })
    }

    /// Fetches the fixed state required before the live account stream can
    /// incrementally assemble active markets.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, decoding, or relationship failures.
    pub async fn bootstrap(&self) -> Result<ReconciliationSnapshot> {
        let mut sequence = 0_u64;
        let global = pump_global_config_address();
        let (context_slot, accounts) = self.accounts(vec![global], &mut sequence).await?;
        if accounts.len() != 1 || pump::parse_global_config(&accounts[0]).is_err() {
            return Err(anyhow!("Pump global config is missing or incompatible"));
        }
        Ok(ReconciliationSnapshot {
            accounts,
            mint_owners: Vec::new(),
            context_slot,
        })
    }

    /// Fetches and classifies the owner of one account.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, or malformed-response failures.
    pub async fn account_owner(&self, address: Address) -> Result<Option<Address>> {
        Ok(self
            .account_owners(vec![address])
            .await?
            .into_iter()
            .next()
            .map(|(_, owner)| owner))
    }

    async fn account_owners(&self, addresses: Vec<Address>) -> Result<Vec<(Address, Address)>> {
        let mut output = Vec::with_capacity(addresses.len());
        for chunk in addresses.chunks(TOKEN_OWNER_BATCH_SIZE) {
            let keys: Vec<_> = chunk.iter().map(ToString::to_string).collect();
            let result = self
                .call(
                    "getMultipleAccounts",
                    json!([keys, {"commitment": "processed", "encoding": "base64"}]),
                )
                .await?;
            let values = result["value"]
                .as_array()
                .ok_or_else(|| anyhow!("getMultipleAccounts result is missing values"))?;
            if values.len() != chunk.len() {
                return Err(anyhow!("getMultipleAccounts result length mismatch"));
            }
            for (address, account) in chunk.iter().zip(values) {
                let Some(owner) = account.get("owner").and_then(Value::as_str) else {
                    continue;
                };
                output.push((*address, owner.parse()?));
            }
        }
        Ok(output)
    }

    async fn accounts(
        &self,
        addresses: Vec<Address>,
        sequence: &mut u64,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        let mut context_slot = 0_u64;
        let mut output = Vec::new();
        for chunk in addresses.chunks(TOKEN_OWNER_BATCH_SIZE) {
            let keys: Vec<_> = chunk.iter().map(ToString::to_string).collect();
            let result = self
                .call(
                    "getMultipleAccounts",
                    json!([keys, {"commitment": "processed", "encoding": "base64"}]),
                )
                .await?;
            let slot = result["context"]["slot"]
                .as_u64()
                .ok_or_else(|| anyhow!("getMultipleAccounts context slot is missing"))?;
            context_slot = context_slot.max(slot);
            let values = result["value"]
                .as_array()
                .ok_or_else(|| anyhow!("getMultipleAccounts result is missing values"))?;
            if values.len() != chunk.len() {
                return Err(anyhow!("getMultipleAccounts result length mismatch"));
            }
            for (address, account) in chunk.iter().zip(values) {
                if account.is_null() {
                    continue;
                }
                *sequence = sequence.saturating_add(1);
                output.push(parse_account(*address, account, slot, *sequence)?);
            }
        }
        Ok((context_slot, output))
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
        if !status.is_success() {
            return Err(anyhow!("{method} returned HTTP {status}"));
        }
        let body: Value = response
            .json()
            .await
            .with_context(|| format!("{method} returned invalid JSON [endpoint redacted]"))?;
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

fn pump_global_config_address() -> Address {
    let program = Pubkey::new_from_array(pump::program_id().to_bytes());
    let key = Pubkey::find_program_address(&[b"global_config"], &program).0;
    Address::new(key.to_bytes())
}

fn parse_account(
    address: Address,
    account: &Value,
    slot: u64,
    sequence: u64,
) -> Result<AccountSnapshot> {
    let owner = account["owner"]
        .as_str()
        .ok_or_else(|| anyhow!("program account is missing owner"))?
        .parse()?;
    let encoded = account["data"]
        .as_array()
        .and_then(|parts| parts.first())
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("program account is missing base64 data"))?;
    Ok(AccountSnapshot {
        address,
        owner,
        slot,
        local_sequence: sequence,
        data: STANDARD.decode(encoded)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_account_without_endpoint_data() {
        let account = json!({
            "owner": pump::program_id().to_string(),
            "data": [STANDARD.encode([9_u8; 8]), "base64"]
        });
        let parsed = parse_account(Address::new([1; 32]), &account, 7, 3).unwrap();
        assert_eq!(parsed.slot, 7);
        assert_eq!(parsed.local_sequence, 3);
        assert_eq!(parsed.data, [9_u8; 8]);
    }

    #[test]
    fn derives_pinned_pump_global_config() {
        assert_eq!(
            pump_global_config_address().to_string(),
            "ADyA8hdefvWN2dbGGWFotbzWxrAvLW83WG6QCVXvJKqw"
        );
    }
}

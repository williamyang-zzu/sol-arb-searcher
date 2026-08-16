//! Cold-start and gap-recovery snapshots from the configured public RPC.

use std::{
    collections::HashSet,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{anyhow, Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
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

    /// Fetches a consistent-enough full supported-market reconciliation set.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, decoding, or relationship failures.
    pub async fn bootstrap(&self) -> Result<ReconciliationSnapshot> {
        let mut sequence = 0_u64;
        let mut context_slot = 0_u64;
        let mut accounts = Vec::new();
        for (program, discriminator) in [
            (pump::program_id(), pump::POOL_DISCRIMINATOR),
            (pump::program_id(), pump::GLOBAL_CONFIG_DISCRIMINATOR),
            (meteora::program_id(), meteora::LB_PAIR_DISCRIMINATOR),
        ] {
            let (slot, mut page) = self
                .program_accounts(program, discriminator, &mut sequence)
                .await?;
            context_slot = context_slot.max(slot);
            accounts.append(&mut page);
        }

        let mints: HashSet<_> = accounts
            .iter()
            .filter_map(|account| pump::parse_pool(account).ok())
            .map(|pool| pool.base_mint)
            .collect();
        let mint_owners = self.account_owners(mints.iter().copied().collect()).await?;
        let wsol: Address = "So11111111111111111111111111111111111111112".parse()?;
        let mut relevant_accounts = HashSet::new();
        for pair in accounts
            .iter()
            .filter_map(|account| meteora::parse_pair(account).ok())
        {
            let target = if pair.token_x_mint == wsol {
                pair.token_y_mint
            } else if pair.token_y_mint == wsol {
                pair.token_x_mint
            } else {
                continue;
            };
            if !mints.contains(&target) {
                continue;
            }
            let pair_key = Pubkey::new_from_array(pair.address.to_bytes());
            let program = Pubkey::new_from_array(meteora::program_id().to_bytes());
            let active_index = i64::from(pair.active_id).div_euclid(70);
            for delta in [0_i64, -1, 1, -2, 2] {
                let index = active_index.saturating_add(delta);
                let key = Pubkey::find_program_address(
                    &[b"bin_array", pair_key.as_ref(), &index.to_le_bytes()],
                    &program,
                )
                .0;
                relevant_accounts.insert(Address::new(key.to_bytes()));
            }
            let bitmap = Pubkey::find_program_address(&[b"bitmap", pair_key.as_ref()], &program).0;
            relevant_accounts.insert(Address::new(bitmap.to_bytes()));
        }
        let (slot, mut market_accounts) = self
            .accounts(relevant_accounts.into_iter().collect(), &mut sequence)
            .await?;
        context_slot = context_slot.max(slot);
        accounts.append(&mut market_accounts);
        Ok(ReconciliationSnapshot {
            accounts,
            mint_owners,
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

    async fn program_accounts(
        &self,
        program: Address,
        discriminator: [u8; 8],
        sequence: &mut u64,
    ) -> Result<(u64, Vec<AccountSnapshot>)> {
        let params = json!([
            program.to_string(),
            {
                "commitment": "processed",
                "encoding": "base64",
                "withContext": true,
                "filters": [{
                    "memcmp": {
                        "offset": 0,
                        "bytes": bs58::encode(discriminator).into_string()
                    }
                }]
            }
        ]);
        let result = self.call("getProgramAccounts", params).await?;
        let slot = result["context"]["slot"]
            .as_u64()
            .ok_or_else(|| anyhow!("getProgramAccounts result is missing context slot"))?;
        let values = result["value"]
            .as_array()
            .ok_or_else(|| anyhow!("getProgramAccounts result is missing values"))?;
        let mut output = Vec::with_capacity(values.len());
        for value in values {
            *sequence = sequence.saturating_add(1);
            output.push(parse_program_account(value, slot, *sequence)?);
        }
        Ok((slot, output))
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

fn parse_program_account(value: &Value, slot: u64, sequence: u64) -> Result<AccountSnapshot> {
    let address: Address = value["pubkey"]
        .as_str()
        .ok_or_else(|| anyhow!("program account is missing pubkey"))?
        .parse()?;
    parse_account(address, &value["account"], slot, sequence)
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
    fn parses_contextual_program_account_without_endpoint_data() {
        let value = json!({
            "pubkey": Address::new([1; 32]).to_string(),
            "account": {
                "owner": pump::program_id().to_string(),
                "data": [STANDARD.encode([9_u8; 8]), "base64"]
            }
        });
        let parsed = parse_program_account(&value, 7, 3).unwrap();
        assert_eq!(parsed.slot, 7);
        assert_eq!(parsed.local_sequence, 3);
        assert_eq!(parsed.data, [9_u8; 8]);
    }
}

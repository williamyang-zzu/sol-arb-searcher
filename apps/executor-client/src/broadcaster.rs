//! Broadcasts serialized signed transactions through replaceable transports.

use std::{
    str::FromStr,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use solana_address_lookup_table_interface::state::AddressLookupTable;
use solana_message::AddressLookupTableAccount;
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use tokio::time::Instant;

use crate::sender::{ConnectionWarmer, SenderConfig, SenderTransport};
use crate::transaction_builder::{BlockhashSnapshot, PreparedTransaction};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimulationOutcome {
    pub units_consumed: Option<u64>,
    pub program_error: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TokenAccountSnapshot {
    pub program_owner: Pubkey,
    pub mint: Pubkey,
    pub authority: Pubkey,
    pub amount: u64,
    pub state: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SignatureOutcome {
    Pending,
    Confirmed,
    Failed(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LandedTransaction {
    pub landed_slot: u64,
    pub succeeded: bool,
    pub units_consumed: Option<u64>,
    pub fee_lamports: Option<u64>,
    pub gross_wsol_delta_lamports: Option<i64>,
    pub net_wsol_delta_after_tx_fee_lamports: Option<i64>,
    pub paid_tip_lamports: Option<u64>,
    pub net_wsol_delta_after_all_fees_lamports: Option<i64>,
    pub program_error: Option<String>,
}

#[derive(Clone)]
pub struct RpcTransport {
    endpoint: String,
    client: Client,
    request_id: std::sync::Arc<AtomicU64>,
    sender: Option<SenderTransport>,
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
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .context("failed to configure executor RPC client")?,
            request_id: std::sync::Arc::new(AtomicU64::new(1)),
            sender: None,
        })
    }

    /// Installs an optional arbitrage-only submission transport.
    /// # Errors
    /// Returns a sanitized Sender client configuration error.
    pub fn with_sender(mut self, config: Option<SenderConfig>, timeout: Duration) -> Result<Self> {
        self.sender = config
            .map(|config| SenderTransport::new(config, timeout))
            .transpose()?;
        Ok(self)
    }

    #[must_use]
    pub fn warm_sender(&self) -> Option<ConnectionWarmer> {
        self.sender.as_ref().map(SenderTransport::warm)
    }

    /// Broadcasts an arbitrage envelope; account-preparation calls use `broadcast`.
    /// # Errors
    /// Returns a sanitized submission failure, without fallback or retries.
    pub async fn broadcast_arbitrage(&self, transaction: &PreparedTransaction) -> Result<String> {
        if let Some(sender) = &self.sender {
            sender.broadcast(transaction).await
        } else {
            self.broadcast(transaction).await
        }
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

    /// Returns the current processed block height used for blockhash expiry.
    ///
    /// # Errors
    ///
    /// Returns an error for transport, RPC, or malformed-response failures.
    pub async fn current_block_height(&self) -> Result<u64> {
        self.call("getBlockHeight", json!([{"commitment":"processed"}]))
            .await?
            .as_u64()
            .ok_or_else(|| anyhow!("getBlockHeight result is malformed"))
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

    /// Loads the common SPL Token account prefix used by legacy Token and the
    /// supported Token-2022 subset.
    ///
    /// # Errors
    ///
    /// Returns an error for transport/RPC failures or malformed account data.
    pub async fn token_account(&self, address: Pubkey) -> Result<Option<TokenAccountSnapshot>> {
        let result = self
            .call(
                "getAccountInfo",
                json!([address.to_string(), {"commitment":"processed", "encoding":"base64"}]),
            )
            .await?;
        parse_token_account(&result)
    }

    /// Returns the current confirmed/finalized state of one signature.
    ///
    /// # Errors
    ///
    /// Returns an error for transport/RPC failures or malformed status data.
    pub async fn signature_outcome(&self, signature: &Signature) -> Result<SignatureOutcome> {
        self.signature_outcomes(std::slice::from_ref(signature))
            .await?
            .pop()
            .ok_or_else(|| anyhow!("signature status result is empty"))
    }

    /// Returns states for up to 256 signatures in one RPC request.
    ///
    /// # Errors
    ///
    /// Returns an error for an empty/oversized request, transport/RPC failure,
    /// or malformed status data.
    pub async fn signature_outcomes(
        &self,
        signatures: &[Signature],
    ) -> Result<Vec<SignatureOutcome>> {
        if signatures.is_empty() || signatures.len() > 256 {
            return Err(anyhow!(
                "signature status batch must contain 1 to 256 signatures"
            ));
        }
        let signatures: Vec<_> = signatures.iter().map(ToString::to_string).collect();
        let result = self
            .call(
                "getSignatureStatuses",
                json!([signatures, {"searchTransactionHistory":true}]),
            )
            .await?;
        parse_signature_outcomes(&result)
    }

    /// Loads redacted execution metrics for a landed transaction.
    ///
    /// # Errors
    ///
    /// Returns an error for transport/RPC failures or malformed transaction
    /// metadata. No logs, instructions, or account addresses are retained.
    pub async fn landed_transaction(
        &self,
        signature: &Signature,
    ) -> Result<Option<LandedTransaction>> {
        let result = self
            .call(
                "getTransaction",
                json!([signature.to_string(), {
                    "commitment":"confirmed",
                    "encoding":"json",
                    "maxSupportedTransactionVersion":0
                }]),
            )
            .await?;
        parse_landed_transaction(&result)
    }

    /// Finds the canonical transaction position inside a landed slot.
    ///
    /// # Errors
    ///
    /// Returns an error for RPC failures or malformed block signature data.
    pub async fn transaction_index(
        &self,
        landed_slot: u64,
        signature: &Signature,
    ) -> Result<Option<u32>> {
        let signatures = self.block_signatures(landed_slot).await?;
        signatures
            .iter()
            .position(|value| value == &signature.to_string())
            .map(|index| u32::try_from(index).context("transaction index exceeds u32"))
            .transpose()
    }

    /// Fetches canonical block signatures for a caller-owned bounded slot cache.
    /// # Errors
    /// Returns a sanitized RPC or malformed-response failure.
    pub async fn block_signatures(&self, landed_slot: u64) -> Result<Vec<String>> {
        let result = self
            .call(
                "getBlock",
                json!([landed_slot, {
                    "commitment":"confirmed",
                    "transactionDetails":"signatures",
                    "rewards":false,
                    "maxSupportedTransactionVersion":0
                }]),
            )
            .await?;
        let signatures = result
            .get("signatures")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("getBlock signatures are malformed"))?;
        signatures
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(ToOwned::to_owned)
                    .ok_or_else(|| anyhow!("getBlock signature is malformed"))
            })
            .collect()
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

    pub(crate) async fn call(&self, method: &'static str, params: Value) -> Result<Value> {
        let id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let response = self
            .client
            .post(&self.endpoint)
            .json(&json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    anyhow!("{method} transport timeout [endpoint redacted]")
                } else {
                    anyhow!("{method} transport failed [endpoint redacted]")
                }
            })?;
        let status = response.status();
        ensure_success_status(method, status)?;
        let body: Value = response.json().await.map_err(|_| {
            anyhow!("{method} returned invalid JSON with HTTP {status} [endpoint redacted]")
        })?;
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

fn ensure_success_status(method: &'static str, status: StatusCode) -> Result<()> {
    if !status.is_success() {
        return Err(anyhow!("{method} returned HTTP {status}"));
    }
    Ok(())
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

fn parse_token_account(result: &Value) -> Result<Option<TokenAccountSnapshot>> {
    let Some(account) = result.get("value").filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let program_owner: Pubkey = account["owner"]
        .as_str()
        .ok_or_else(|| anyhow!("token account owner is missing"))?
        .parse()?;
    let encoded = account["data"]
        .as_array()
        .and_then(|parts| parts.first())
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("token account data is malformed"))?;
    let data = STANDARD.decode(encoded)?;
    if data.len() < 109 {
        return Err(anyhow!("token account data is too short"));
    }
    Ok(Some(TokenAccountSnapshot {
        program_owner,
        mint: Pubkey::new_from_array(data[0..32].try_into()?),
        authority: Pubkey::new_from_array(data[32..64].try_into()?),
        amount: u64::from_le_bytes(data[64..72].try_into()?),
        state: data[108],
    }))
}

fn parse_signature_outcomes(result: &Value) -> Result<Vec<SignatureOutcome>> {
    let values = result["value"]
        .as_array()
        .ok_or_else(|| anyhow!("signature status result is malformed"))?;
    values.iter().map(parse_signature_status).collect()
}

fn parse_signature_status(status: &Value) -> Result<SignatureOutcome> {
    if status.is_null() {
        return Ok(SignatureOutcome::Pending);
    }
    if let Some(error) = status.get("err").filter(|error| !error.is_null()) {
        return Ok(SignatureOutcome::Failed(error.to_string()));
    }
    match status.get("confirmationStatus").and_then(Value::as_str) {
        Some("confirmed" | "finalized") => Ok(SignatureOutcome::Confirmed),
        Some("processed") | None => Ok(SignatureOutcome::Pending),
        Some(_) => Err(anyhow!("signature confirmation status is malformed")),
    }
}

fn parse_landed_transaction(result: &Value) -> Result<Option<LandedTransaction>> {
    if result.is_null() {
        return Ok(None);
    }
    let meta = result
        .get("meta")
        .filter(|meta| meta.is_object())
        .ok_or_else(|| anyhow!("getTransaction metadata is malformed"))?;
    let error = meta
        .get("err")
        .ok_or_else(|| anyhow!("getTransaction metadata is missing execution status"))?;
    let fee_lamports = meta.get("fee").and_then(Value::as_u64);
    let gross_wsol_delta_lamports = trader_wsol_delta(result, meta);
    let net_wsol_delta_after_tx_fee_lamports = gross_wsol_delta_lamports.map(|gross| {
        gross.saturating_sub(
            fee_lamports
                .and_then(|fee| i64::try_from(fee).ok())
                .unwrap_or_default(),
        )
    });
    let paid_tip_lamports = paid_sender_tip(result, meta);
    let net_wsol_delta_after_all_fees_lamports = net_wsol_delta_after_tx_fee_lamports
        .filter(|_| fee_lamports.is_some())
        .zip(paid_tip_lamports)
        .and_then(|(net, tip)| net.checked_sub(i64::try_from(tip).ok()?));
    Ok(Some(LandedTransaction {
        landed_slot: result
            .get("slot")
            .and_then(Value::as_u64)
            .ok_or_else(|| anyhow!("getTransaction slot is missing"))?,
        succeeded: error.is_null(),
        units_consumed: meta.get("computeUnitsConsumed").and_then(Value::as_u64),
        fee_lamports,
        gross_wsol_delta_lamports,
        net_wsol_delta_after_tx_fee_lamports,
        paid_tip_lamports,
        net_wsol_delta_after_all_fees_lamports,
        program_error: (!error.is_null()).then(|| error.to_string()),
    }))
}

/// Measures only top-level allowlisted System tip transfers from the fee payer.
/// Missing/malformed evidence is unknown, never silently treated as a zero tip.
fn paid_sender_tip(result: &Value, meta: &Value) -> Option<u64> {
    if !meta.get("err")?.is_null() {
        return Some(0);
    }
    let message = result.pointer("/transaction/message")?;
    let mut keys: Vec<&str> = message["accountKeys"]
        .as_array()?
        .iter()
        .map(|key| key.as_str().or_else(|| key["pubkey"].as_str()))
        .collect::<Option<_>>()?;
    for field in ["writable", "readonly"] {
        if let Some(loaded) = meta
            .pointer(&format!("/loadedAddresses/{field}"))
            .and_then(Value::as_array)
        {
            keys.extend(
                loaded
                    .iter()
                    .map(Value::as_str)
                    .collect::<Option<Vec<_>>>()?,
            );
        }
    }
    let payer = *keys.first()?;
    let mut total = 0_u64;
    for instruction in message["instructions"].as_array()? {
        let program = *keys.get(usize::try_from(instruction["programIdIndex"].as_u64()?).ok()?)?;
        if program != "11111111111111111111111111111111" {
            continue;
        }
        let accounts = instruction["accounts"].as_array()?;
        if accounts.len() != 2 {
            continue;
        }
        let source = *keys.get(usize::try_from(accounts[0].as_u64()?).ok()?)?;
        let destination = *keys.get(usize::try_from(accounts[1].as_u64()?).ok()?)?;
        if source != payer || !crate::sender::is_tip_account(destination) {
            continue;
        }
        let data = bs58::decode(instruction["data"].as_str()?)
            .into_vec()
            .ok()?;
        if data.len() != 12 || data[..4] != 2_u32.to_le_bytes() {
            return None;
        }
        total = total.checked_add(u64::from_le_bytes(data[4..12].try_into().ok()?))?;
    }
    Some(total)
}

fn trader_wsol_delta(result: &Value, meta: &Value) -> Option<i64> {
    const WSOL_MINT: &str = "So11111111111111111111111111111111111111112";
    let fee_payer = result
        .pointer("/transaction/message/accountKeys/0")
        .and_then(|key| {
            key.as_str()
                .or_else(|| key.get("pubkey").and_then(Value::as_str))
        })?;
    let sum = |field: &str| -> Option<i128> {
        let balances = meta.get(field)?.as_array()?;
        Some(
            balances
                .iter()
                .filter(|balance| {
                    balance.get("mint").and_then(Value::as_str) == Some(WSOL_MINT)
                        && balance.get("owner").and_then(Value::as_str) == Some(fee_payer)
                })
                .filter_map(|balance| {
                    balance
                        .pointer("/uiTokenAmount/amount")
                        .and_then(Value::as_str)
                        .and_then(|amount| amount.parse::<i128>().ok())
                })
                .sum(),
        )
    };
    let delta = sum("postTokenBalances")?.checked_sub(sum("preTokenBalances")?)?;
    i64::try_from(delta).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paid_tip_and_net_profit_follow_atomic_success_not_ack() {
        let owner = Pubkey::new_unique().to_string();
        let mut transfer = 2_u32.to_le_bytes().to_vec();
        transfer.extend_from_slice(&5_000_u64.to_le_bytes());
        let mut result = json!({"slot":12,
            "meta":{"err":null,"fee":6_050,
                "loadedAddresses":{"writable":[crate::sender::TIP_ACCOUNTS[0]],"readonly":[]},
                "preTokenBalances":[{"mint":"So11111111111111111111111111111111111111112","owner":owner,"uiTokenAmount":{"amount":"5000000"}}],
                "postTokenBalances":[{"mint":"So11111111111111111111111111111111111111112","owner":owner,"uiTokenAmount":{"amount":"5020000"}}]},
            "transaction":{"message":{"accountKeys":[owner,"11111111111111111111111111111111"],
                "instructions":[{"programIdIndex":1,"accounts":[0,2],"data":bs58::encode(transfer).into_string()}]}}});
        let landed = parse_landed_transaction(&result).unwrap().unwrap();
        assert_eq!(landed.paid_tip_lamports, Some(5_000));
        assert_eq!(landed.net_wsol_delta_after_tx_fee_lamports, Some(13_950));
        assert_eq!(landed.net_wsol_delta_after_all_fees_lamports, Some(8_950));
        result["meta"]["err"] = json!({"InstructionError":[2,{"Custom":6017}]});
        result["meta"]["postTokenBalances"] = result["meta"]["preTokenBalances"].clone();
        let reverted = parse_landed_transaction(&result).unwrap().unwrap();
        assert_eq!(reverted.paid_tip_lamports, Some(0));
        assert_eq!(
            reverted.net_wsol_delta_after_all_fees_lamports,
            Some(-6_050)
        );
        result["meta"]["err"] = Value::Null;
        result["transaction"]["message"]["instructions"] = json!([]);
        assert_eq!(
            parse_landed_transaction(&result)
                .unwrap()
                .unwrap()
                .paid_tip_lamports,
            Some(0)
        );
        result["transaction"]["message"]["instructions"] = Value::Null;
        assert_eq!(
            parse_landed_transaction(&result)
                .unwrap()
                .unwrap()
                .net_wsol_delta_after_all_fees_lamports,
            None
        );
    }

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

    #[test]
    fn parses_common_token_account_prefix() {
        let mint = Pubkey::new_unique();
        let authority = Pubkey::new_unique();
        let program = Pubkey::new_unique();
        let mut data = vec![0_u8; 165];
        data[0..32].copy_from_slice(mint.as_ref());
        data[32..64].copy_from_slice(authority.as_ref());
        data[64..72].copy_from_slice(&42_u64.to_le_bytes());
        data[108] = 1;
        let result = json!({"value": {
            "owner": program.to_string(),
            "data": [STANDARD.encode(data), "base64"]
        }});
        let snapshot = parse_token_account(&result).unwrap().unwrap();
        assert_eq!(snapshot.program_owner, program);
        assert_eq!(snapshot.mint, mint);
        assert_eq!(snapshot.authority, authority);
        assert_eq!(snapshot.amount, 42);
        assert_eq!(snapshot.state, 1);
    }

    #[test]
    fn parses_signature_terminal_states() {
        let confirmed = json!({"value": [{"err": null, "confirmationStatus":"confirmed"}]});
        assert_eq!(
            parse_signature_outcomes(&confirmed).unwrap(),
            vec![SignatureOutcome::Confirmed]
        );
        let failed = json!({"value": [{
            "err": {"InstructionError":[0,"InvalidAccountData"]},
            "confirmationStatus":"confirmed"
        }]});
        assert!(matches!(
            parse_signature_outcomes(&failed).unwrap().as_slice(),
            [SignatureOutcome::Failed(_)]
        ));
    }

    #[test]
    fn preserves_batch_order_and_pending_entries() {
        let statuses = json!({"value": [
            null,
            {"err": null, "confirmationStatus":"processed"},
            {"err": null, "confirmationStatus":"finalized"}
        ]});
        assert_eq!(
            parse_signature_outcomes(&statuses).unwrap(),
            vec![
                SignatureOutcome::Pending,
                SignatureOutcome::Pending,
                SignatureOutcome::Confirmed
            ]
        );
    }

    #[test]
    fn extracts_only_safe_landed_metrics() {
        let result = json!({
            "slot": 10,
            "meta": {
                "err": null,
                "fee": 5_900,
                "computeUnitsConsumed": 217_595,
                "logMessages": ["sensitive operational detail"]
            },
            "transaction": {"message": {"accountKeys": ["sensitive address"]}}
        });
        assert_eq!(
            parse_landed_transaction(&result).unwrap(),
            Some(LandedTransaction {
                landed_slot: 10,
                succeeded: true,
                units_consumed: Some(217_595),
                fee_lamports: Some(5_900),
                gross_wsol_delta_lamports: None,
                net_wsol_delta_after_tx_fee_lamports: None,
                paid_tip_lamports: None,
                net_wsol_delta_after_all_fees_lamports: None,
                program_error: None,
            })
        );
    }

    #[test]
    fn derives_trader_wsol_profit_without_retaining_wallet_identity() {
        let owner = Pubkey::new_unique().to_string();
        let result = json!({
            "slot": 11,
            "meta": {
                "err": null,
                "fee": 6_000,
                "preTokenBalances": [{
                    "accountIndex": 1,
                    "mint": "So11111111111111111111111111111111111111112",
                    "owner": owner,
                    "uiTokenAmount": {"amount": "5000000"}
                }, {
                    "accountIndex": 2,
                    "mint": "So11111111111111111111111111111111111111112",
                    "owner": Pubkey::new_unique().to_string(),
                    "uiTokenAmount": {"amount": "9000000"}
                }],
                "postTokenBalances": [{
                    "accountIndex": 1,
                    "mint": "So11111111111111111111111111111111111111112",
                    "owner": owner,
                    "uiTokenAmount": {"amount": "5020000"}
                }, {
                    "accountIndex": 2,
                    "mint": "So11111111111111111111111111111111111111112",
                    "owner": Pubkey::new_unique().to_string(),
                    "uiTokenAmount": {"amount": "8000000"}
                }]
            },
            "transaction": {"message": {"accountKeys": [owner]}}
        });
        let landed = parse_landed_transaction(&result).unwrap().unwrap();
        assert_eq!(landed.gross_wsol_delta_lamports, Some(20_000));
        assert_eq!(landed.net_wsol_delta_after_tx_fee_lamports, Some(14_000));
    }

    #[test]
    fn reports_http_rate_limits_before_body_parsing() {
        let error =
            ensure_success_status("getLatestBlockhash", StatusCode::TOO_MANY_REQUESTS).unwrap_err();
        assert_eq!(
            error.to_string(),
            "getLatestBlockhash returned HTTP 429 Too Many Requests"
        );
    }
}

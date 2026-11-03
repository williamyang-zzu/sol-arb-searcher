//! Query/control transport, intentionally unavailable to local readiness lookups.

use super::ControlGuard;
use crate::{
    account_preparer::{close_account_instruction, create_idempotent_instruction, AtaSpec},
    broadcaster::{RpcTransport, SignatureOutcome},
    query_budget::QueryBudget,
    signer::SigningKey,
    transaction_builder::{build_and_sign_instructions, PreparedTransaction},
};
use anyhow::{ensure, Context, Result};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::json;
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Account {
    pub owner: Pubkey,
    pub lamports: u64,
    pub data: Vec<u8>,
}

impl Account {
    /// Existing supported prefix plus strict metadata-only extension policy.
    #[must_use]
    pub fn matches_token(&self, spec: AtaSpec) -> bool {
        self.owner == spec.token_program
            && self.data.len() >= 165
            && self.data[..32] == spec.mint.to_bytes()
            && self.data[32..64] == spec.authority.to_bytes()
            && self.data[108] == 1
            && self.extensions(165, &[7])
    }

    #[must_use]
    pub fn amount(&self) -> Option<u64> {
        Some(u64::from_le_bytes(self.data.get(64..72)?.try_into().ok()?))
    }

    #[must_use]
    pub fn supported_mint_account_size(&self, program: Pubkey) -> Option<usize> {
        if self.owner != program || self.data.get(45) != Some(&1) || !self.extensions(82, &[18, 19])
        {
            return None;
        }
        Some(
            if program == arb_executor_program_client::accounts::ProgramIds::default().token_program
            {
                165
            } else {
                170
            },
        )
    }

    fn extensions(&self, base: usize, allowed: &[u16]) -> bool {
        let legacy = arb_executor_program_client::accounts::ProgramIds::default().token_program;
        if self.owner == legacy {
            return self.data.len() == base;
        }
        if self.owner.to_string() != "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb" {
            return false;
        }
        if self.data.len() == base {
            return true;
        }
        if self.data.len() < 166 || self.data[165] != if base == 82 { 1 } else { 2 } {
            return false;
        }
        let mut offset = 166;
        while offset < self.data.len() {
            if self.data[offset..].iter().all(|b| *b == 0) {
                return true;
            }
            let Some(header) = self.data.get(offset..offset + 4) else {
                return false;
            };
            let kind = u16::from_le_bytes([header[0], header[1]]);
            let size = usize::from(u16::from_le_bytes([header[2], header[3]]));
            if !allowed.contains(&kind) || (kind == 7 && size != 0) {
                return false;
            }
            let Some(end) = offset
                .checked_add(4)
                .and_then(|n| n.checked_add(size))
                .filter(|n| *n <= self.data.len())
            else {
                return false;
            };
            offset = end;
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum OperationKind {
    Create,
    Close,
}

pub struct ControlTransaction {
    pub prepared: PreparedTransaction,
    pub fee: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlSubmission {
    NotStarted,
    Started,
}

pub(super) fn query_error_class(error: &anyhow::Error) -> (&'static str, Option<i64>) {
    let text = error.to_string();
    let code = text
        .contains(" RPC error ")
        .then(|| {
            text.split_whitespace()
                .last()
                .and_then(|v| v.parse::<i64>().ok())
        })
        .flatten();
    let class = if text.contains("429") {
        "rate-limited"
    } else if text.contains("timeout") || text.contains("deadline") {
        "timeout"
    } else if code.is_some() {
        "rpc-error"
    } else if text.contains("wallet account too large") {
        "account-too-large"
    } else if text.contains("wallet account data missing") {
        "account-data-shape"
    } else if text.contains("wallet owner missing") {
        "account-owner-shape"
    } else if text.contains("wallet lamports missing") {
        "account-lamports-shape"
    } else if text.contains("wallet batch") {
        "batch-shape"
    } else {
        "transport-or-decode"
    };
    (class, code)
}

#[async_trait]
pub trait WalletBackend: Send + Sync {
    fn query_admissions(&self) -> u64;
    async fn genesis(&self) -> Result<String>;
    async fn accounts(&self, keys: &[Pubkey]) -> Result<Vec<Option<Account>>>;
    async fn finalized_height(&self) -> Result<u64>;
    async fn latest_valid_height(&self) -> Result<u64>;
    async fn rent(&self, size: usize) -> Result<u64>;
    async fn prepare(&self, spec: AtaSpec, kind: OperationKind) -> Result<ControlTransaction>;
    async fn submit(
        &self,
        tx: &ControlTransaction,
        guard: &ControlGuard,
    ) -> Result<ControlSubmission>;
    async fn outcome(&self, signature: &Signature) -> Result<SignatureOutcome>;
    async fn paid_fee(&self, signature: &Signature) -> Result<Option<u64>>;
    async fn operation_balances(
        &self,
        signature: &Signature,
        address: Pubkey,
        payer: Pubkey,
    ) -> Result<(u64, u64)>;
}

pub struct RpcWalletBackend {
    pub transport: RpcTransport,
    pub signer: Arc<SigningKey>,
    pub queries: QueryBudget,
    pub stop_at: Option<tokio::time::Instant>,
}

#[async_trait]
impl WalletBackend for RpcWalletBackend {
    fn query_admissions(&self) -> u64 {
        self.queries.started_requests()
    }
    async fn genesis(&self) -> Result<String> {
        let v = self
            .queries
            .call(
                self.stop_at,
                self.transport.call("getGenesisHash", json!([])),
            )
            .await?;
        Ok(v.as_str().context("genesis hash missing")?.to_owned())
    }
    async fn accounts(&self, keys: &[Pubkey]) -> Result<Vec<Option<Account>>> {
        ensure!(
            !keys.is_empty() && keys.len() <= 100,
            "wallet batch outside bounded range"
        );
        let v=self.queries.call(self.stop_at,self.transport.call("getMultipleAccounts",json!([keys.iter().map(ToString::to_string).collect::<Vec<_>>(),{"commitment":"confirmed","encoding":"base64"}]))).await?;
        let values = v["value"].as_array().context("wallet batch missing")?;
        ensure!(values.len() == keys.len(), "wallet batch shape mismatch");
        values
            .iter()
            .map(|v| {
                if v.is_null() {
                    return Ok(None);
                }
                let data = v["data"][0]
                    .as_str()
                    .context("wallet account data missing")?;
                ensure!(data.len() <= 32_768, "wallet account too large");
                Ok(Some(Account {
                    owner: v["owner"]
                        .as_str()
                        .context("wallet owner missing")?
                        .parse()?,
                    lamports: v["lamports"].as_u64().context("wallet lamports missing")?,
                    data: STANDARD.decode(data)?,
                }))
            })
            .collect()
    }
    async fn finalized_height(&self) -> Result<u64> {
        self.queries
            .call(
                self.stop_at,
                self.transport
                    .call("getBlockHeight", json!([{"commitment":"finalized"}])),
            )
            .await?
            .as_u64()
            .context("finalized height missing")
    }
    async fn latest_valid_height(&self) -> Result<u64> {
        Ok(self
            .queries
            .call(self.stop_at, self.transport.latest_blockhash())
            .await?
            .last_valid_block_height)
    }
    async fn rent(&self, size: usize) -> Result<u64> {
        self.queries
            .call(
                self.stop_at,
                self.transport.call(
                    "getMinimumBalanceForRentExemption",
                    json!([size,{"commitment":"confirmed"}]),
                ),
            )
            .await?
            .as_u64()
            .context("rent missing")
    }
    async fn prepare(&self, spec: AtaSpec, kind: OperationKind) -> Result<ControlTransaction> {
        let hash = self
            .queries
            .call(self.stop_at, self.transport.latest_blockhash())
            .await?;
        let ix = match kind {
            OperationKind::Create => create_idempotent_instruction(self.signer.pubkey(), spec),
            OperationKind::Close => close_account_instruction(spec, self.signer.pubkey()),
        };
        let prepared = build_and_sign_instructions(&[ix], &[], &hash, &self.signer)?;
        let tx: VersionedTransaction = bincode::deserialize(&prepared.wire_bytes)?;
        let encoded = STANDARD.encode(tx.message.serialize());
        let fee = self
            .queries
            .call(
                self.stop_at,
                self.transport.call(
                    "getFeeForMessage",
                    json!([encoded,{"commitment":"processed"}]),
                ),
            )
            .await?["value"]
            .as_u64()
            .context("control fee unknown")?;
        Ok(ControlTransaction { prepared, fee })
    }
    async fn submit(
        &self,
        tx: &ControlTransaction,
        guard: &ControlGuard,
    ) -> Result<ControlSubmission> {
        let started = std::sync::atomic::AtomicBool::new(false);
        let _ = self
            .queries
            .call(self.stop_at, async {
                ensure!(
                    guard.allows(),
                    "wallet control guard no longer permits submission"
                );
                started.store(true, std::sync::atomic::Ordering::SeqCst);
                self.transport.broadcast(&tx.prepared).await
            })
            .await;
        Ok(if started.load(std::sync::atomic::Ordering::SeqCst) {
            ControlSubmission::Started
        } else {
            ControlSubmission::NotStarted
        })
    }
    async fn outcome(&self, signature: &Signature) -> Result<SignatureOutcome> {
        self.queries
            .call(self.stop_at, self.transport.signature_outcome(signature))
            .await
    }
    async fn paid_fee(&self, signature: &Signature) -> Result<Option<u64>> {
        Ok(self
            .queries
            .call(self.stop_at, self.transport.landed_transaction(signature))
            .await?
            .and_then(|t| t.fee_lamports))
    }
    async fn operation_balances(
        &self,
        signature: &Signature,
        address: Pubkey,
        payer: Pubkey,
    ) -> Result<(u64, u64)> {
        let result=self.queries.call(self.stop_at,self.transport.call("getTransaction",json!([signature.to_string(),{"commitment":"confirmed","maxSupportedTransactionVersion":0,"encoding":"json"}]))).await?;
        let keys = result
            .pointer("/transaction/message/accountKeys")
            .and_then(serde_json::Value::as_array)
            .context("creation provenance unavailable")?;
        ensure!(
            keys.first().and_then(serde_json::Value::as_str) == Some(payer.to_string().as_str()),
            "creation provenance payer mismatch"
        );
        let index = keys
            .iter()
            .position(|k| k.as_str() == Some(address.to_string().as_str()))
            .context("creation provenance account missing")?;
        ensure!(
            result
                .pointer("/meta/err")
                .is_some_and(serde_json::Value::is_null),
            "creation provenance execution failed"
        );
        let before = result["meta"]["preBalances"][index]
            .as_u64()
            .context("creation prebalance unavailable")?;
        let after = result["meta"]["postBalances"][index]
            .as_u64()
            .context("creation postbalance unavailable")?;
        Ok((before, after))
    }
}

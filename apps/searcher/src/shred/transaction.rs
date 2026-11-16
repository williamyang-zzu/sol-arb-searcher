//! Versioned-message resolution and conservative direct/known-router intent extraction.
use super::{diagnostics::Diagnostics, view::TransactionView};
use crate::rpc::RpcReconciler;
use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;
use arb_protocol_adapters::{
    impact::{ImpactError, SwapIntent},
    large_trade::TargetIntent,
    meteora, pump, router,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct LookupCache {
    tables: BTreeMap<Address, (Instant, AccountSnapshot)>,
    diagnostics: Diagnostics,
}

impl LookupCache {
    #[must_use]
    pub fn diagnosed(diagnostics: Diagnostics) -> Self {
        Self {
            diagnostics,
            ..Self::default()
        }
    }
    /// # Errors
    /// Missing, stale, unactivated or malformed lookup tables are Unknown.
    pub async fn resolve(
        &mut self,
        transaction: &impl TransactionView,
        slot: u64,
        rpc: &RpcReconciler,
    ) -> Result<Vec<Address>, ImpactError> {
        let _timer = self.diagnostics.timer("lookup-total");
        let signature = if self.diagnostics.enabled() {
            transaction.signatures().first().map(ToString::to_string)
        } else {
            None
        };
        let point = |stage| {
            if let Some(signature) = &signature {
                self.diagnostics.point(signature, slot, stage);
            }
        };
        let before = self.tables.len();
        self.tables
            .retain(|_, (at, _)| at.elapsed() < Duration::from_secs(30));
        self.diagnostics.count_n(
            "alt-cache-expired",
            before.saturating_sub(self.tables.len()),
        );
        if !transaction.lookups().is_empty() {
            if transaction.lookups().len() > 8 {
                point("lookup-table-budget");
                return Err(ImpactError::Unsupported);
            }
            for lookup in transaction.lookups() {
                self.diagnostics.count(
                    if self
                        .tables
                        .contains_key(&Address::new(lookup.account_key.to_bytes()))
                    {
                        "alt-table-hit"
                    } else {
                        "alt-table-miss"
                    },
                );
            }
            let missing = transaction
                .lookups()
                .iter()
                .map(|l| Address::new(l.account_key.to_bytes()))
                .filter(|a| !self.tables.contains_key(a))
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                self.diagnostics.count("alt-rpc-started");
                let timer = self.diagnostics.timer("alt-rpc");
                let response = rpc.accounts(missing, None, None).await;
                drop(timer);
                let (_, accounts) = if let Ok(value) = response {
                    self.diagnostics.count("alt-rpc-ok");
                    value
                } else {
                    self.diagnostics.count("alt-rpc-error");
                    point("lookup-rpc-error");
                    return Err(ImpactError::State);
                };
                for account in accounts {
                    if account.data.len() > 8_248 {
                        point("lookup-account-budget");
                        return Err(ImpactError::State);
                    }
                    while self.tables.len() >= 128 {
                        if let Some(key) =
                            self.tables.iter().min_by_key(|(_, v)| v.0).map(|(k, _)| *k)
                        {
                            self.diagnostics.count("alt-cache-evicted");
                            self.tables.remove(&key);
                        }
                    }
                    self.tables
                        .insert(account.address, (Instant::now(), account));
                }
            }
        }
        let tables = transaction
            .lookups()
            .iter()
            .filter_map(|l| {
                self.tables
                    .get(&Address::new(l.account_key.to_bytes()))
                    .map(|(_, a)| a.clone())
            })
            .collect::<Vec<_>>();
        let result = resolve_keys(transaction, slot, &tables);
        if result.is_err() {
            point("lookup-state-invalid");
            self.diagnostics
                .count("alt-cache-cleared-invalid-resolution");
            self.tables.clear();
        } // Appended address miss may be retried on a later event.
        result
    }
}

/// Cheap prefilter before any lookup RPC. Unknown CPI/program attribution stays
/// on the executed path instead of causing whole-chain ALT hydration.
#[must_use]
pub fn is_entry_target(transaction: &impl TransactionView) -> bool {
    transaction.instructions().iter().any(|ix| {
        transaction
            .keys()
            .get(usize::from(ix.program_id_index))
            .is_some_and(|p| {
                (p.to_bytes() == router::program_id().to_bytes()
                    && (router::is_supported_plan(&ix.data)
                        || router::route_v2::candidate(&ix.data)))
                    || p.to_bytes() == pump::program_id().to_bytes()
                    || p.to_bytes() == meteora::program_id().to_bytes()
                    || router::compat::is_wrapper(Address::new(p.to_bytes()))
            })
    })
}

/// Explain recognized Jupiter syntax/graph failures before any ALT hint. This
/// does not broaden target discovery or authorize an account/state read.
#[must_use]
pub fn entry_rejection_stage(transaction: &impl TransactionView) -> &'static str {
    for ix in transaction.instructions() {
        if transaction
            .keys()
            .get(usize::from(ix.program_id_index))
            .is_some_and(|p| p.to_bytes() == router::program_id().to_bytes())
        {
            return router::route_v2::prebinding_stage(&ix.data);
        }
    }
    "no-supported-target-program"
}

/// Resolve v0 lookup addresses with activation/deactivation checks at the target slot.
/// # Errors
/// Never guess missing lookup addresses or accept malformed index/header data.
pub fn resolve_keys(
    transaction: &impl TransactionView,
    slot: u64,
    tables: &[AccountSnapshot],
) -> Result<Vec<Address>, ImpactError> {
    transaction.validate()?;
    let mut keys = transaction
        .keys()
        .iter()
        .map(|p| Address::new(p.to_bytes()))
        .collect::<Vec<_>>();
    if !transaction.lookups().is_empty() {
        if transaction.lookups().len() > 8 {
            return Err(ImpactError::Unsupported);
        }
        let mut writable = Vec::new();
        let mut readonly = Vec::new();
        for lookup in transaction.lookups() {
            let table = tables
                .iter()
                .find(|a| a.address.to_bytes() == lookup.account_key.to_bytes())
                .ok_or(ImpactError::State)?;
            if table.owner.to_bytes()
                != solana_address_lookup_table_interface::program::id().to_bytes()
            {
                return Err(ImpactError::State);
            }
            let table =
                solana_address_lookup_table_interface::state::AddressLookupTable::deserialize(
                    &table.data,
                )
                .map_err(|_| ImpactError::State)?;
            // Append-only addresses are safe only after activation; deactivated tables fallback.
            if table.meta.deactivation_slot != u64::MAX || table.meta.last_extended_slot >= slot {
                return Err(ImpactError::State);
            }
            for (indexes, result) in [
                (&lookup.writable_indexes, &mut writable),
                (&lookup.readonly_indexes, &mut readonly),
            ] {
                for index in indexes {
                    result.push(Address::new(
                        table
                            .addresses
                            .get(usize::from(*index))
                            .ok_or(ImpactError::State)?
                            .to_bytes(),
                    ));
                }
            }
        }
        keys.extend(writable);
        keys.extend(readonly);
    }
    if keys.len() > 256 {
        return Err(ImpactError::Unsupported);
    }
    Ok(keys)
}

/// Admit exactly one direct Swap or one schema-pinned single-hop router instruction.
/// Arbitrary CPI, multi-hop and multi-Swap calls remain unsupported; no signature-wide guessing.
/// # Errors
/// Rejects unknown programs, duplicate swaps, malformed indexes and state mutations.
pub fn extract(
    transaction: &impl TransactionView,
    keys: &[Address],
) -> Result<(u32, TargetIntent), ImpactError> {
    extract_detailed(transaction, keys).map_err(|failure| failure.error)
}

#[derive(Clone, Copy, Debug)]
pub struct ExtractionFailure {
    pub error: ImpactError,
    pub stage: &'static str,
}
impl From<router::compat::Reject> for ExtractionFailure {
    fn from(reason: router::compat::Reject) -> Self {
        Self {
            error: ImpactError::Unsupported,
            stage: reason.stage(),
        }
    }
}

/// Preserve the existing decoder first; compatibility profiles are a bounded fallback.
/// # Errors
/// Typed local rejection is diagnostic only and cannot authorize a prediction.
pub fn extract_detailed(
    transaction: &impl TransactionView,
    keys: &[Address],
) -> Result<(u32, TargetIntent), ExtractionFailure> {
    let original_error = match extract_existing(transaction, keys) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    let compatible = transaction.instructions().iter().any(|ix| {
        keys.get(usize::from(ix.program_id_index))
            .is_some_and(|program| {
                router::compat::is_wrapper(*program)
                    || router::compat::is_isolation_wrapper(*program)
                    || (*program == pump::program_id() && router::compat::is_sell_v2(&ix.data))
                    || (*program == pump::program_id()
                        && router::compat::is_buy_exact_quote_v2(&ix.data))
                    || (*program == router::program_id()
                        && ((ix.accounts.len() == 30 && ix.data.len() == 40)
                            || router::compat::is_supported_split_plan(&ix.data)
                            || router::compat::is_fee_sell_plan(&ix.data)
                            || router::route_v2::candidate(&ix.data)))
            })
    });
    if !compatible {
        let stage = match original_error {
            ImpactError::Unsupported => "extract-unsupported",
            ImpactError::State => "extract-state",
            ImpactError::Arithmetic => "extract-arithmetic",
            ImpactError::Coverage => "extract-coverage",
        };
        return Err(ExtractionFailure {
            error: original_error,
            stage,
        });
    }
    transaction
        .validate()
        .map_err(|_| router::compat::Reject::Envelope)?;
    if keys.len() > 256 || transaction.instructions().len() > 64 {
        return Err(router::compat::Reject::Envelope.into());
    }
    let instructions = transaction
        .instructions()
        .iter()
        .map(|ix| {
            Ok(router::compat::Instruction {
                program: *keys
                    .get(usize::from(ix.program_id_index))
                    .ok_or(router::compat::Reject::Accounts)?,
                accounts: ix
                    .accounts
                    .iter()
                    .map(|i| {
                        keys.get(usize::from(*i))
                            .copied()
                            .ok_or(router::compat::Reject::Accounts)
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                data: ix.data.as_slice(),
            })
        })
        .collect::<Result<Vec<_>, router::compat::Reject>>()?;
    let result = router::compat::decode(&instructions)?;
    validate_new_profile_signer(transaction, &result)?;
    let dependencies = result.intent.prediction_dependencies();
    if result.intent.router_profile()
        == Some(arb_protocol_adapters::large_trade::RouterProfile::StbotPumpSell)
    {
        let prep = &transaction.instructions()[result.consumed[0]];
        let payer = usize::from(prep.accounts[1]);
        if payer >= transaction.signatures().len()
            || !transaction.writable(payer)
            || !transaction.writable(usize::from(prep.accounts[0]))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    for (index, ix) in transaction.instructions().iter().enumerate() {
        if index == result.instruction_index {
            continue;
        }
        let program = keys
            .get(usize::from(ix.program_id_index))
            .copied()
            .ok_or(router::compat::Reject::Accounts)?;
        if !result.consumed.contains(&index) && !benign_program(program) {
            return Err(router::compat::Reject::Envelope.into());
        }
        if ix.accounts.iter().any(|i| {
            keys.get(usize::from(*i))
                .is_none_or(|a| dependencies.contains(a) && transaction.writable(usize::from(*i)))
        }) {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    Ok((
        u32::try_from(result.instruction_index).map_err(|_| router::compat::Reject::Envelope)?,
        result.intent,
    ))
}

fn validate_new_profile_signer(
    transaction: &impl TransactionView,
    result: &router::compat::Attributed,
) -> Result<(), ExtractionFailure> {
    use arb_protocol_adapters::large_trade::RouterProfile;
    let profile = result.intent.router_profile();
    if matches!(
        profile,
        Some(
            RouterProfile::PumpSellV2
                | RouterProfile::JupiterPumpFeeSell
                | RouterProfile::PumpIsolatedBuy
                | RouterProfile::OkxPumpSplitSell
                | RouterProfile::JupiterPumpParallelBuy
                | RouterProfile::PumpAppLimitSell
                | RouterProfile::AxiomPumpExtendedBuy
                | RouterProfile::PumpBuyExactQuoteV2
        )
    ) {
        let position = usize::from(!matches!(
            profile,
            Some(
                RouterProfile::JupiterPumpFeeSell
                    | RouterProfile::OkxPumpSplitSell
                    | RouterProfile::JupiterPumpParallelBuy
                    | RouterProfile::PumpAppLimitSell
            )
        ));
        let user = transaction
            .instructions()
            .get(result.instruction_index)
            .and_then(|ix| ix.accounts.get(position))
            .copied()
            .ok_or(router::compat::Reject::Accounts)?;
        if usize::from(user) >= transaction.signatures().len()
            || !transaction.writable(usize::from(user))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    if profile == Some(RouterProfile::JupiterPumpParallelBuy) {
        let ix = &transaction.instructions()[result.instruction_index];
        // Both root mints are shared with every sibling CPI. No writable pricing
        // mint, transfer hook or arbitrary mint operation is modelled.
        if [3, 4]
            .iter()
            .any(|i| transaction.writable(usize::from(ix.accounts[*i])))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    if profile == Some(RouterProfile::PumpAppLimitSell) {
        let ix = &transaction.instructions()[result.instruction_index];
        if [2, 3, 7, 9, 21, 22, 33, 34, 56, 57, 81, 83]
            .iter()
            .any(|i| transaction.writable(usize::from(ix.accounts[*i])))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    if profile == Some(RouterProfile::AxiomPumpExtendedBuy) {
        let ix = &transaction.instructions()[result.instruction_index];
        if [9, 10]
            .iter()
            .any(|i| transaction.writable(usize::from(ix.accounts[*i])))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    if profile == Some(RouterProfile::PumpBuyExactQuoteV2) {
        let ix = &transaction.instructions()[result.instruction_index];
        if [3, 4]
            .iter()
            .any(|i| transaction.writable(usize::from(ix.accounts[*i])))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    if profile == Some(RouterProfile::OkxPumpSplitSell) {
        let ix = &transaction.instructions()[result.instruction_index];
        // Shared mints are passed through all sibling CPIs. This profile models
        // transfers only, never mint mutations or a token transfer hook.
        if [3, 4, 24, 25, 41, 42, 60, 61, 79, 80, 97, 98]
            .iter()
            .any(|i| transaction.writable(usize::from(ix.accounts[*i])))
        {
            return Err(router::compat::Reject::Envelope.into());
        }
    }
    Ok(())
}

fn extract_existing(
    transaction: &impl TransactionView,
    keys: &[Address],
) -> Result<(u32, TargetIntent), ImpactError> {
    transaction.validate()?;
    let mut found = None;
    for (index, ix) in transaction.instructions().iter().enumerate() {
        let program = *keys
            .get(usize::from(ix.program_id_index))
            .ok_or(ImpactError::Unsupported)?;
        if program == pump::program_id()
            || program == meteora::program_id()
            || program == router::program_id()
        {
            if found.is_some() {
                return Err(ImpactError::Unsupported);
            }
            let accounts = ix
                .accounts
                .iter()
                .map(|i| {
                    keys.get(usize::from(*i))
                        .copied()
                        .ok_or(ImpactError::Unsupported)
                })
                .collect::<Result<Vec<_>, _>>()?;
            found = Some((
                u32::try_from(index).map_err(|_| ImpactError::Unsupported)?,
                if program == router::program_id() {
                    TargetIntent::Routed(Box::new(router::decode(program, &accounts, &ix.data)?))
                } else {
                    TargetIntent::Direct(SwapIntent::decode(program, accounts, &ix.data)?)
                },
            ));
        } else if !benign_program(program) {
            return Err(ImpactError::Unsupported);
        }
    }
    let result = found.ok_or(ImpactError::Unsupported)?;
    let dependencies = match &result.1 {
        TargetIntent::Direct(v) => v.dependencies(),
        TargetIntent::Routed(_) => result.1.dependencies(),
    };
    // Auxiliary instructions must not mutate protocol pricing dependencies.
    // User funding/ATA setup can exist, but their success is not proven here.
    for (index, ix) in transaction.instructions().iter().enumerate() {
        if u32::try_from(index).ok() == Some(result.0) {
            continue;
        }
        if ix.accounts.iter().any(|i| {
            keys.get(usize::from(*i))
                .is_none_or(|a| dependencies.contains(a) && transaction.writable(usize::from(*i)))
        }) {
            return Err(ImpactError::Unsupported);
        }
    }
    Ok(result)
}

fn benign_program(program: Address) -> bool {
    [
        "11111111111111111111111111111111",
        "ComputeBudget111111111111111111111111111111",
        "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr",
        "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
        "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb",
        "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL",
    ]
    .iter()
    .any(|s| s.parse::<Address>().ok() == Some(program))
}

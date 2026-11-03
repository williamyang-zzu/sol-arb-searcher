//! Bounded public preparation hints, without any execution authority.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Address, ExecutionProfileId};

pub const ACCOUNT_PREPARATION_SCHEMA: u16 = 1;
pub const MAX_ACCOUNT_PREPARATION_SCOPES: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AccountPreparationHint {
    pub scope_id: Address,
    pub target_mint: Address,
    pub token_program: Address,
    pub needs_cashback: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AccountPreparationDirectory {
    pub schema_version: u16,
    pub profile_id: ExecutionProfileId,
    pub stream_epoch: u64,
    pub sequence: u64,
    /// False means unknown membership, never a request to delete all accounts.
    pub authoritative: bool,
    /// Complete membership, including scopes whose mint metadata is not ready.
    pub retained_scope_ids: Vec<Address>,
    pub retained_target_mints: Vec<Address>,
    pub scopes: Vec<AccountPreparationHint>,
}

impl AccountPreparationDirectory {
    /// Validates the complete replacement snapshot; no partial admission.
    ///
    /// # Errors
    /// Rejects unknown versions, zero identities, duplicate scopes and overflow.
    pub fn validate(&self) -> Result<(), PreparationContractError> {
        if self.schema_version != ACCOUNT_PREPARATION_SCHEMA
            || self.stream_epoch == 0
            || self.sequence == 0
            || self.scopes.len() > MAX_ACCOUNT_PREPARATION_SCOPES
            || self.retained_scope_ids.len() > MAX_ACCOUNT_PREPARATION_SCOPES
            || self.retained_target_mints.len() != self.retained_scope_ids.len()
            || self.retained_target_mints.iter().any(|a| a.is_default())
            || self.retained_scope_ids.iter().any(|a| a.is_default())
            || self
                .retained_scope_ids
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != self.retained_scope_ids.len()
            || (!self.authoritative && !self.scopes.is_empty())
            || (!self.authoritative && !self.retained_scope_ids.is_empty())
        {
            return Err(PreparationContractError);
        }
        let mut seen = BTreeSet::new();
        for hint in &self.scopes {
            if hint.scope_id.is_default()
                || hint.target_mint.is_default()
                || hint.token_program.is_default()
                || !seen.insert(hint.scope_id)
                || !self.retained_scope_ids.contains(&hint.scope_id)
                || !self
                    .retained_scope_ids
                    .iter()
                    .zip(&self.retained_target_mints)
                    .any(|(id, mint)| *id == hint.scope_id && *mint == hint.target_mint)
            {
                return Err(PreparationContractError);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
#[error("invalid account preparation directory")]
pub struct PreparationContractError;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_rejects_partial_unknown_duplicate_and_unbounded_state() {
        let hint = AccountPreparationHint {
            scope_id: Address::new([1; 32]),
            target_mint: Address::new([2; 32]),
            token_program: Address::new([3; 32]),
            needs_cashback: false,
        };
        let mut d = AccountPreparationDirectory {
            schema_version: ACCOUNT_PREPARATION_SCHEMA,
            profile_id: ExecutionProfileId(1),
            stream_epoch: 1,
            sequence: 1,
            authoritative: true,
            retained_scope_ids: vec![hint.scope_id],
            retained_target_mints: vec![hint.target_mint],
            scopes: vec![hint.clone()],
        };
        assert!(d.validate().is_ok());
        d.scopes.push(hint.clone());
        assert!(d.validate().is_err());
        d.scopes = vec![hint; MAX_ACCOUNT_PREPARATION_SCOPES + 1];
        assert!(d.validate().is_err());
        d.scopes.truncate(1);
        d.authoritative = false;
        assert!(d.validate().is_err());
        d.scopes.clear();
        d.retained_scope_ids.clear();
        d.retained_target_mints.clear();
        assert!(d.validate().is_ok());
        d.schema_version += 1;
        assert!(d.validate().is_err());
    }
}

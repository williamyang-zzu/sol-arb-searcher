//! Read-only Entry transaction view. Modern wire SDK types never cross this boundary.
use arb_protocol_adapters::impact::ImpactError;
use solana_message::{compiled_instruction::CompiledInstruction, v0::MessageAddressTableLookup};
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;

/// The original envelope version is retained; V1 is never re-encoded as an older transaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EntryTransaction {
    LegacyOrV0(VersionedTransaction),
    V1(V1View),
}

/// Owned projection after official V1 decoding/validation, not a signable transaction.
/// Budget/lifetime metadata is retained, but prediction does not prove transaction success.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V1View {
    pub(super) valid: bool,
    pub(super) signatures: Vec<Signature>,
    pub(super) keys: Vec<Pubkey>,
    pub(super) instructions: Vec<CompiledInstruction>,
    pub(super) writable: Vec<bool>,
    pub(super) lifetime: [u8; 32],
    pub(super) priority_fee: Option<u64>,
    pub(super) compute_unit_limit: Option<u32>,
    pub(super) loaded_accounts_data_size_limit: Option<u32>,
    pub(super) heap_size: Option<u32>,
}

/// Only the information required for conservative instruction extraction and ALT resolution.
pub trait TransactionView {
    /// # Errors
    /// Rejects invalid message headers, signatures, configuration or instruction indices.
    fn validate(&self) -> Result<(), ImpactError>;
    fn signatures(&self) -> &[Signature];
    fn keys(&self) -> &[Pubkey];
    fn instructions(&self) -> &[CompiledInstruction];
    fn lookups(&self) -> &[MessageAddressTableLookup];
    fn writable(&self, index: usize) -> bool;
}

impl TransactionView for VersionedTransaction {
    fn validate(&self) -> Result<(), ImpactError> {
        self.sanitize().map_err(|_| ImpactError::Unsupported)
    }
    fn signatures(&self) -> &[Signature] {
        &self.signatures
    }
    fn keys(&self) -> &[Pubkey] {
        self.message.static_account_keys()
    }
    fn instructions(&self) -> &[CompiledInstruction] {
        self.message.instructions()
    }
    fn lookups(&self) -> &[MessageAddressTableLookup] {
        self.message.address_table_lookups().unwrap_or_default()
    }
    fn writable(&self, index: usize) -> bool {
        self.message.is_maybe_writable(index, None)
    }
}

impl TransactionView for EntryTransaction {
    fn validate(&self) -> Result<(), ImpactError> {
        match self {
            Self::LegacyOrV0(tx) => tx.validate(),
            Self::V1(tx) if tx.valid => Ok(()),
            Self::V1(_) => Err(ImpactError::Unsupported),
        }
    }
    fn signatures(&self) -> &[Signature] {
        match self {
            Self::LegacyOrV0(tx) => tx.signatures(),
            Self::V1(tx) => &tx.signatures,
        }
    }
    fn keys(&self) -> &[Pubkey] {
        match self {
            Self::LegacyOrV0(tx) => tx.keys(),
            Self::V1(tx) => &tx.keys,
        }
    }
    fn instructions(&self) -> &[CompiledInstruction] {
        match self {
            Self::LegacyOrV0(tx) => tx.instructions(),
            Self::V1(tx) => &tx.instructions,
        }
    }
    fn lookups(&self) -> &[MessageAddressTableLookup] {
        match self {
            Self::LegacyOrV0(tx) => tx.lookups(),
            Self::V1(_) => &[],
        }
    }
    fn writable(&self, index: usize) -> bool {
        match self {
            Self::LegacyOrV0(tx) => tx.writable(index),
            Self::V1(tx) => tx.writable.get(index).copied().unwrap_or(false),
        }
    }
}

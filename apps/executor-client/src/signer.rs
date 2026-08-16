//! Signs prepared messages without exposing private key material.

use std::path::Path;

use anyhow::{Context, Result};
use solana_keypair::{read_keypair_file, Keypair};
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use solana_signer::Signer;

pub struct SigningKey {
    keypair: Keypair,
}

impl SigningKey {
    pub fn from_file(path: &Path) -> Result<Self> {
        let keypair = read_keypair_file(path)
            .map_err(|_| anyhow::anyhow!("failed to load configured signer"))
            .context("signer material was not logged")?;
        Ok(Self { keypair })
    }

    #[must_use]
    pub fn pubkey(&self) -> Pubkey {
        self.keypair.pubkey()
    }

    #[must_use]
    pub fn sign_message(&self, message: &[u8]) -> Signature {
        self.keypair.sign_message(message)
    }

    #[cfg(test)]
    pub fn from_test_seed(seed: [u8; 32]) -> Self {
        Self {
            keypair: Keypair::new_from_array(seed),
        }
    }
}

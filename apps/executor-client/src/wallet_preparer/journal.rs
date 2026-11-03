//! Conservative ownership and budget recovery; no private signer material.

use super::{backend::OperationKind, config::WalletConfig, WalletKey};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const DAY_MS: u64 = 86_400_000;
const MAX_JOURNAL_BYTES: u64 = 1_048_576;

async fn bounded_read(path: &Path) -> std::io::Result<Vec<u8>> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(path)?;
        let mut bytes = Vec::new();
        file.take(MAX_JOURNAL_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_JOURNAL_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "wallet journal exceeds byte limit",
            ));
        }
        Ok(bytes)
    })
    .await
    .map_err(std::io::Error::other)?
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub enum Ownership {
    External,
    LegacyUnverified,
    Managed { creation_signature: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub key: WalletKey,
    pub ownership: Ownership,
    pub lamports: Option<u64>,
    pub protected: bool,
    pub last_used_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pending {
    pub key: WalletKey,
    pub kind: OperationKind,
    pub signature: String,
    pub fee_reserved: u64,
    pub rent_reserved: u64,
    pub valid_until_height: u64,
}

#[derive(Debug, Serialize)]
pub struct Receipt {
    pub signature: String,
    pub key: WalletKey,
    pub kind: OperationKind,
    pub succeeded: bool,
    pub fee_lamports: u64,
    pub rent_paid_lamports: u64,
    pub rent_returned_lamports: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Journal {
    /// Durable upper bound for every arbitrage signature allowed in this journal.
    /// Older journals without it cannot automatically release a crash hold.
    #[serde(default)]
    pub submission_expiry_bound: Option<u64>,
    pub budget_epoch: u64,
    pub run_creations: usize,
    pub version: u8,
    pub genesis: String,
    pub signer: String,
    pub records: Vec<Record>,
    pub creation_starts_ms: Vec<u64>,
    pub fees_reserved_or_paid: u64,
    pub pending: Option<Pending>,
}

impl Journal {
    #[allow(clippy::too_many_lines)] // Validate the whole journal and conservative legacy migration before any publication.
    pub async fn load(config: &WalletConfig, genesis: String, signer: String) -> Result<Self> {
        let mut j = match bounded_read(&config.state_file).await {
            Ok(bytes) => {
                serde_json::from_slice::<Self>(&bytes).context("wallet journal invalid")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self {
                submission_expiry_bound: None,
                budget_epoch: 0,
                run_creations: 0,
                version: 2,
                genesis: genesis.clone(),
                signer: signer.clone(),
                records: Vec::new(),
                creation_starts_ms: Vec::new(),
                fees_reserved_or_paid: 0,
                pending: None,
            },
            Err(_) => anyhow::bail!("wallet journal unavailable"),
        };
        ensure!(
            j.version == 2 && j.genesis == genesis && j.signer == signer,
            "wallet journal network/signer/version mismatch"
        );
        ensure!(
            j.submission_expiry_bound != Some(0),
            "wallet submission bound invalid"
        );
        if config.allow_create || config.allow_close {
            ensure!(
                config.budget_epoch >= j.budget_epoch,
                "wallet budget epoch rollback rejected"
            );
            if config.budget_epoch > j.budget_epoch {
                j.budget_epoch = config.budget_epoch;
                j.run_creations = 0;
            }
        }
        ensure!(
            j.records.len() <= config.max_targets && j.creation_starts_ms.len() <= 1000,
            "wallet journal exceeds bounds"
        );
        let mut seen = std::collections::BTreeSet::new();
        ensure!(
            j.records.iter().all(|r| r.key.valid()
                && seen.insert(r.key)
                && match &r.ownership {
                    Ownership::Managed { creation_signature } => creation_signature
                        .parse::<solana_signature::Signature>()
                        .is_ok(),
                    _ => true,
                }),
            "wallet journal invalid identities"
        );
        if j.records.is_empty() && !config.state_file.exists() {
            match bounded_read(&config.legacy_file).await {
                Ok(bytes) => {
                    #[derive(Deserialize)]
                    struct Legacy {
                        version: u8,
                        trader: String,
                        entries: Vec<LegacyEntry>,
                    }
                    #[derive(Deserialize)]
                    struct LegacyEntry {
                        mint: String,
                        token_program: String,
                        last_used_ms: u64,
                        address: String,
                    }
                    let old: Legacy =
                        serde_json::from_slice(&bytes).context("legacy ATA catalog invalid")?;
                    ensure!(
                        old.version == 1
                            && old.trader == signer
                            && old.entries.len() <= config.max_targets,
                        "legacy ATA catalog identity/capacity mismatch"
                    );
                    let trader = signer.parse()?;
                    for old in old.entries {
                        let key = WalletKey {
                            mint: old.mint.parse()?,
                            token_program: old.token_program.parse()?,
                        };
                        ensure!(
                            key.valid()
                                && old.address == key.spec(trader).address.to_string()
                                && seen.insert(key),
                            "legacy ATA catalog contains invalid identity"
                        );
                        j.records.push(Record {
                            key,
                            ownership: Ownership::LegacyUnverified,
                            lamports: None,
                            protected: true,
                            last_used_ms: old.last_used_ms,
                        });
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => anyhow::bail!("legacy ATA catalog unavailable"),
            }
        }
        if let Some(p) = &j.pending {
            ensure!(
                p.key.valid()
                    && p.signature.parse::<solana_signature::Signature>().is_ok()
                    && j.records.iter().any(|r| r.key == p.key),
                "wallet pending operation invalid"
            );
        }
        Ok(j)
    }

    pub fn record_mut(&mut self, key: WalletKey) -> Option<&mut Record> {
        self.records.iter_mut().find(|r| r.key == key)
    }

    pub fn reserve(
        &mut self,
        config: &WalletConfig,
        pending: Pending,
        now_ms: u64,
        smoke_limit: Option<usize>,
    ) -> Result<()> {
        ensure!(
            config.budget_epoch > 0 && self.budget_epoch == config.budget_epoch,
            "wallet budget epoch not authorized"
        );
        ensure!(
            self.records.len() <= config.max_targets,
            "wallet slot budget exceeded"
        );
        ensure!(
            self.pending.is_none(),
            "wallet control operation already pending"
        );
        ensure!(
            self.records.iter().any(|r| r.key == pending.key),
            "wallet operation has no reserved slot"
        );
        let fees = self
            .fees_reserved_or_paid
            .checked_add(pending.fee_reserved)
            .context("wallet fee budget overflow")?;
        ensure!(
            fees <= config.fee_limit,
            "wallet maintenance fee budget exhausted"
        );
        if pending.kind == OperationKind::Create {
            ensure!(config.allow_create, "wallet creation disabled");
            self.creation_starts_ms
                .retain(|t| now_ms.saturating_sub(*t) < DAY_MS);
            ensure!(
                self.creation_starts_ms.len() < config.creation_limit
                    && smoke_limit.is_none_or(|limit| self.run_creations < limit),
                "wallet creation-count budget exhausted"
            );
            let mut rent = pending.rent_reserved;
            for r in &self.records {
                if r.key == pending.key || r.ownership == Ownership::External {
                    continue;
                }
                rent = rent
                    .checked_add(r.lamports.context("wallet occupied rent unknown")?)
                    .context("wallet rent overflow")?;
            }
            ensure!(rent <= config.rent_limit, "wallet rent budget exhausted");
            self.creation_starts_ms.push(now_ms);
            self.run_creations = self
                .run_creations
                .checked_add(1)
                .context("wallet creation budget overflow")?;
        } else {
            ensure!(config.allow_close, "wallet closing disabled");
        }
        self.fees_reserved_or_paid = fees;
        self.pending = Some(pending);
        Ok(())
    }

    pub async fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(parent).await?;
        }
        let temp = path.with_extension("wallet-tmp");
        let bytes = serde_json::to_vec_pretty(self)?;
        let mut options = tokio::fs::OpenOptions::new();
        options.create(true).truncate(true).write(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&temp).await?;
        tokio::io::AsyncWriteExt::write_all(&mut file, &bytes).await?;
        file.sync_all().await?;
        drop(file);
        tokio::fs::rename(&temp, path).await?;
        // Sync the directory in a blocking task, never on the submission path.
        let parent = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        tokio::task::spawn_blocking(move || std::fs::File::open(parent)?.sync_all()).await??;
        Ok(())
    }

    pub async fn save_receipt(&self, path: &Path, receipt: &Receipt) -> Result<()> {
        ensure!(
            receipt
                .signature
                .parse::<solana_signature::Signature>()
                .is_ok(),
            "invalid control receipt signature"
        );
        let directory = path.with_extension("wallet-operations");
        tokio::fs::create_dir_all(&directory).await?;
        let output = directory.join(format!("{}.json", receipt.signature));
        let body = serde_json::to_vec_pretty(receipt)?;
        let mut options = tokio::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&output).await {
            Ok(mut file) => {
                tokio::io::AsyncWriteExt::write_all(&mut file, &body).await?;
                file.sync_all().await?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => ensure!(
                tokio::fs::read(&output).await? == body,
                "control receipt conflict requires recovery"
            ),
            Err(_) => anyhow::bail!("control receipt persistence failed"),
        }
        let directory = directory.clone();
        tokio::task::spawn_blocking(move || std::fs::File::open(directory)?.sync_all()).await??;
        Ok(())
    }
}

pub struct OwnerLock(PathBuf);
impl OwnerLock {
    pub fn acquire(genesis: &str, signer: &str) -> Result<Self> {
        let network = genesis
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(64)
            .collect::<String>();
        let lock =
            std::env::temp_dir().join(format!("solarb-wallet-owner-{network}-{signer}.lock"));
        if let Some(parent) = lock.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&lock).map_err(|_| {
            anyhow::anyhow!("wallet owner lock unavailable; verify owner before recovery")
        })?;
        writeln!(file, "{}", std::process::id())?;
        file.sync_all()?;
        Ok(Self(lock))
    }
}
impl Drop for OwnerLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

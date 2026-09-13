//! Compact public market-directory checkpointing for bounded replay recovery.

use std::{
    collections::{BTreeSet, HashMap},
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::rpc::ReconciliationSnapshot;

// Schema 6 persists the compact market directory including the target token's
// X/Y side and bin step in each Meteora pair. Execution-level accounts are
// short-lived materializer output and must never expand the checkpoint with
// every route's BinArrays, bitmap, reserves, or mint owner.
const CHECKPOINT_SCHEMA_VERSION: u32 = 6;
const MAX_CHECKPOINT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_CHECKPOINT_UNCOMPRESSED_BYTES: u64 = 96 * 1024 * 1024;
const MAX_DIRECTORY_ENTRIES: usize = 500_000;
const CHECKPOINT_COMPRESSION_LEVEL: i32 = 3;

#[derive(Clone)]
pub struct CheckpointData {
    pub slot: u64,
    pub pump_global: AccountSnapshot,
    pub pump_pools: Vec<pump::PumpPoolDirectorySnapshot>,
    pub meteora_pairs: Vec<meteora::MeteoraPairDirectorySnapshot>,
}

impl CheckpointData {
    #[must_use]
    pub fn from_reconciliation(snapshot: ReconciliationSnapshot) -> Self {
        Self {
            slot: snapshot.context_slot,
            pump_global: snapshot.pump_global,
            pump_pools: snapshot.pump_pools,
            meteora_pairs: snapshot.meteora_pairs,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckpointRejection {
    Io,
    TooLarge,
    Malformed,
    Schema,
    Protocol,
    InvalidState,
}

pub enum CheckpointLoad {
    Absent,
    Ready(CheckpointData),
    Rejected(CheckpointRejection),
}

#[derive(Clone)]
pub struct CheckpointStore {
    path: PathBuf,
}

impl CheckpointStore {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub async fn load(&self) -> CheckpointLoad {
        let metadata = match tokio::fs::metadata(&self.path).await {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return CheckpointLoad::Absent;
            }
            Err(_) => return CheckpointLoad::Rejected(CheckpointRejection::Io),
        };
        if metadata.len() > MAX_CHECKPOINT_BYTES {
            return CheckpointLoad::Rejected(CheckpointRejection::TooLarge);
        }
        let Ok(bytes) = tokio::fs::read(&self.path).await else {
            return CheckpointLoad::Rejected(CheckpointRejection::Io);
        };
        let Ok(Ok(checkpoint)) =
            tokio::task::spawn_blocking(move || decode_checkpoint(&bytes)).await
        else {
            return CheckpointLoad::Rejected(CheckpointRejection::Malformed);
        };
        checkpoint
            .into_data()
            .map_or_else(CheckpointLoad::Rejected, CheckpointLoad::Ready)
    }

    async fn save(&self, mut data: CheckpointData) -> Result<()> {
        normalize_cross_dex_directory(&mut data);
        validate_checkpoint_data(&data)?;
        let checkpoint = PersistedCheckpoint::from_data(data)?;
        let bytes = tokio::task::spawn_blocking(move || encode_checkpoint(&checkpoint))
            .await
            .context("checkpoint encoder task failed")??;
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .context("checkpoint directory creation failed")?;
        }
        let temporary = temporary_path(&self.path);
        tokio::fs::write(&temporary, bytes)
            .await
            .context("checkpoint temporary write failed")?;
        #[cfg(unix)]
        tokio::fs::set_permissions(
            &temporary,
            std::os::unix::fs::PermissionsExt::from_mode(0o600),
        )
        .await
        .context("checkpoint permission update failed")?;
        tokio::fs::rename(&temporary, &self.path)
            .await
            .context("checkpoint atomic replacement failed")
    }
}

fn normalize_cross_dex_directory(data: &mut CheckpointData) {
    let pump_targets: BTreeSet<_> = data.pump_pools.iter().map(|pool| pool.base_mint).collect();
    let pair_targets: BTreeSet<_> = data
        .meteora_pairs
        .iter()
        .filter_map(target_for_pair)
        .collect();
    let joined: BTreeSet<_> = pump_targets.intersection(&pair_targets).copied().collect();
    data.pump_pools
        .retain(|pool| joined.contains(&pool.base_mint));
    data.meteora_pairs
        .retain(|pair| target_for_pair(pair).is_some_and(|target| joined.contains(&target)));
}

fn validate_checkpoint_data(data: &CheckpointData) -> Result<()> {
    let total = data
        .pump_pools
        .len()
        .saturating_add(data.meteora_pairs.len());
    if data.slot == 0 || total == 0 || total > MAX_DIRECTORY_ENTRIES {
        anyhow::bail!("checkpoint directory is outside its bounded shape");
    }
    if data.pump_global.slot > data.slot || pump::parse_global_config(&data.pump_global).is_err() {
        anyhow::bail!("checkpoint Pump global state is invalid");
    }
    let wsol = wsol_address();
    if data.pump_pools.iter().any(|pool| pool.quote_mint != wsol)
        || data.meteora_pairs.iter().any(|pair| {
            pair.bin_step == 0 || (pair.token_x_mint != wsol && pair.token_y_mint != wsol)
        })
    {
        anyhow::bail!("checkpoint directory contains a non-WSOL market");
    }
    let pump_targets: BTreeSet<_> = data.pump_pools.iter().map(|pool| pool.base_mint).collect();
    let pair_targets: BTreeSet<_> = data
        .meteora_pairs
        .iter()
        .filter_map(target_for_pair)
        .collect();
    if pump_targets != pair_targets {
        anyhow::bail!("checkpoint cross-DEX directory is not self-consistent");
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedCheckpoint {
    schema_version: u32,
    protocol_fingerprint: String,
    saved_at_unix_ms: u64,
    slot: u64,
    pump_global: PersistedAccount,
    pump_pools: Vec<PersistedPumpPool>,
    meteora_pairs: Vec<PersistedMeteoraPair>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedPumpPool {
    address: Address,
    target_mint: Address,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedMeteoraPair {
    address: Address,
    target_mint: Address,
    target_is_x: bool,
    bin_step: u16,
}

impl PersistedCheckpoint {
    fn from_data(mut data: CheckpointData) -> Result<Self> {
        data.pump_pools.sort_unstable_by_key(|pool| pool.address);
        data.pump_pools.dedup_by_key(|pool| pool.address);
        data.meteora_pairs.sort_unstable_by_key(|pair| pair.address);
        data.meteora_pairs.dedup_by_key(|pair| pair.address);
        Ok(Self {
            schema_version: CHECKPOINT_SCHEMA_VERSION,
            protocol_fingerprint: protocol_fingerprint(),
            saved_at_unix_ms: unix_ms()?,
            slot: data.slot,
            pump_global: PersistedAccount::from(data.pump_global),
            pump_pools: data
                .pump_pools
                .into_iter()
                .map(|pool| PersistedPumpPool {
                    address: pool.address,
                    target_mint: pool.base_mint,
                })
                .collect(),
            meteora_pairs: data
                .meteora_pairs
                .into_iter()
                .filter_map(|pair| {
                    target_for_pair(&pair).map(|target_mint| PersistedMeteoraPair {
                        address: pair.address,
                        target_mint,
                        target_is_x: pair.token_x_mint == target_mint,
                        bin_step: pair.bin_step,
                    })
                })
                .collect(),
        })
    }

    fn into_data(self) -> std::result::Result<CheckpointData, CheckpointRejection> {
        if self.schema_version != CHECKPOINT_SCHEMA_VERSION {
            return Err(CheckpointRejection::Schema);
        }
        if self.protocol_fingerprint != protocol_fingerprint() {
            return Err(CheckpointRejection::Protocol);
        }
        if !is_sorted_unique_by(&self.pump_pools, |pool| pool.address)
            || !is_sorted_unique_by(&self.meteora_pairs, |pair| pair.address)
        {
            return Err(CheckpointRejection::InvalidState);
        }
        let wsol = wsol_address();
        let data = CheckpointData {
            slot: self.slot,
            pump_global: self.pump_global.into_snapshot(),
            pump_pools: self
                .pump_pools
                .into_iter()
                .map(|pool| pump::PumpPoolDirectorySnapshot {
                    address: pool.address,
                    base_mint: pool.target_mint,
                    quote_mint: wsol,
                })
                .collect(),
            meteora_pairs: self
                .meteora_pairs
                .into_iter()
                .map(|pair| meteora::MeteoraPairDirectorySnapshot {
                    address: pair.address,
                    token_x_mint: if pair.target_is_x {
                        pair.target_mint
                    } else {
                        wsol
                    },
                    token_y_mint: if pair.target_is_x {
                        wsol
                    } else {
                        pair.target_mint
                    },
                    bin_step: pair.bin_step,
                })
                .collect(),
        };
        validate_checkpoint_data(&data).map_err(|_| CheckpointRejection::InvalidState)?;
        Ok(data)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedAccount {
    address: Address,
    owner: Address,
    slot: u64,
    local_sequence: u64,
    data: Vec<u8>,
}

impl From<AccountSnapshot> for PersistedAccount {
    fn from(account: AccountSnapshot) -> Self {
        Self {
            address: account.address,
            owner: account.owner,
            slot: account.slot,
            local_sequence: account.local_sequence,
            data: account.data,
        }
    }
}

impl PersistedAccount {
    fn into_snapshot(self) -> AccountSnapshot {
        AccountSnapshot {
            address: self.address,
            owner: self.owner,
            slot: self.slot,
            local_sequence: self.local_sequence,
            data: self.data,
        }
    }
}

fn encode_checkpoint(checkpoint: &PersistedCheckpoint) -> Result<Vec<u8>> {
    let uncompressed = bincode::serialize(checkpoint).context("checkpoint serialization failed")?;
    if u64::try_from(uncompressed.len()).unwrap_or(u64::MAX) > MAX_CHECKPOINT_UNCOMPRESSED_BYTES {
        anyhow::bail!("checkpoint exceeds the bounded uncompressed size");
    }
    let compressed =
        zstd::stream::encode_all(Cursor::new(uncompressed), CHECKPOINT_COMPRESSION_LEVEL)
            .context("checkpoint compression failed")?;
    if u64::try_from(compressed.len()).unwrap_or(u64::MAX) > MAX_CHECKPOINT_BYTES {
        anyhow::bail!("checkpoint exceeds the bounded file size");
    }
    Ok(compressed)
}

fn decode_checkpoint(bytes: &[u8]) -> Result<PersistedCheckpoint> {
    let decoder = zstd::stream::read::Decoder::new(Cursor::new(bytes))
        .context("checkpoint decompression failed")?;
    let mut bounded = decoder.take(MAX_CHECKPOINT_UNCOMPRESSED_BYTES.saturating_add(1));
    let mut uncompressed = Vec::new();
    bounded.read_to_end(&mut uncompressed)?;
    if u64::try_from(uncompressed.len()).unwrap_or(u64::MAX) > MAX_CHECKPOINT_UNCOMPRESSED_BYTES {
        anyhow::bail!("checkpoint exceeds the bounded uncompressed size");
    }
    bincode::deserialize(&uncompressed).context("checkpoint deserialization failed")
}

pub enum CheckpointCommand {
    Replace(CheckpointData),
    Account(AccountSnapshot),
    Synced { slot: u64 },
    Recovering,
}

#[derive(Clone)]
pub struct CheckpointHandle {
    sender: mpsc::Sender<CheckpointCommand>,
}

impl CheckpointHandle {
    #[must_use]
    pub fn spawn(
        store: CheckpointStore,
        interval: Duration,
        capacity: usize,
        initial: Option<CheckpointData>,
    ) -> Self {
        let (sender, receiver) = mpsc::channel(capacity);
        tokio::spawn(run_writer(store, interval, initial, receiver));
        Self { sender }
    }

    pub async fn replace(&self, data: CheckpointData) -> bool {
        self.sender
            .send(CheckpointCommand::Replace(data))
            .await
            .is_ok()
    }

    pub async fn synced(&self, slot: u64, _transient_support_accounts: Vec<Address>) -> bool {
        self.sender
            .send(CheckpointCommand::Synced { slot })
            .await
            .is_ok()
    }

    pub async fn account(&self, account: AccountSnapshot) -> bool {
        self.sender
            .send(CheckpointCommand::Account(account))
            .await
            .is_ok()
    }

    pub async fn recovering(&self) -> bool {
        self.sender
            .send(CheckpointCommand::Recovering)
            .await
            .is_ok()
    }
}

struct CheckpointAccumulator {
    data: Option<CheckpointData>,
    pump_indices: HashMap<Address, usize>,
    meteora_indices: HashMap<Address, usize>,
    eligible: bool,
    dirty: bool,
}

impl CheckpointAccumulator {
    fn new(initial: Option<CheckpointData>) -> Self {
        let mut state = Self {
            data: None,
            pump_indices: HashMap::new(),
            meteora_indices: HashMap::new(),
            eligible: false,
            dirty: false,
        };
        if let Some(initial) = initial {
            state.replace(initial);
            state.dirty = false;
        }
        state
    }

    fn replace(&mut self, data: CheckpointData) {
        self.pump_indices = data
            .pump_pools
            .iter()
            .enumerate()
            .map(|(index, pool)| (pool.address, index))
            .collect();
        self.meteora_indices = data
            .meteora_pairs
            .iter()
            .enumerate()
            .map(|(index, pair)| (pair.address, index))
            .collect();
        self.data = Some(data);
        self.eligible = false;
        self.dirty = true;
    }

    fn account(&mut self, account: AccountSnapshot) {
        let Some(data) = self.data.as_mut() else {
            return;
        };
        data.slot = data.slot.max(account.slot);
        if let Ok(global) = pump::parse_global_config(&account) {
            if global.slot >= data.pump_global.slot {
                data.pump_global = account;
                self.dirty = true;
            }
            return;
        }
        if let Ok(pool) = pump::parse_pool_directory(&account) {
            upsert_indexed(
                &mut data.pump_pools,
                &mut self.pump_indices,
                pool.address,
                pool,
            );
            self.dirty = true;
        } else if let Ok(pair) = meteora::parse_pair_directory(&account) {
            upsert_indexed(
                &mut data.meteora_pairs,
                &mut self.meteora_indices,
                pair.address,
                pair,
            );
            self.dirty = true;
        }
    }
}

async fn run_writer(
    store: CheckpointStore,
    interval: Duration,
    initial: Option<CheckpointData>,
    mut receiver: mpsc::Receiver<CheckpointCommand>,
) {
    let mut state = CheckpointAccumulator::new(initial);
    let mut tick = tokio::time::interval(interval);
    let (save_sender, mut save_receiver) = mpsc::channel(1);
    let mut save_in_flight = false;
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if state.eligible && state.dirty && !save_in_flight {
                    if let Some(data) = state.data.clone() {
                        state.dirty = false;
                        save_in_flight = true;
                        let store = store.clone();
                        let save_sender = save_sender.clone();
                        tokio::spawn(async move {
                            let result = store.save(data).await;
                            let _ = save_sender.send(result).await;
                        });
                    }
                }
            }
            result = save_receiver.recv(), if save_in_flight => {
                save_in_flight = false;
                if let Some(Err(error)) = result {
                    tracing::warn!(error = %error, "checkpoint save failed");
                    state.dirty = true;
                }
            }
            command = receiver.recv() => {
                let Some(command) = command else { break; };
                match command {
                    CheckpointCommand::Replace(data) => {
                        state.replace(data);
                    }
                    CheckpointCommand::Account(account) => state.account(account),
                    CheckpointCommand::Synced { slot } => {
                        if let Some(data) = state.data.as_mut() {
                            data.slot = data.slot.max(slot);
                            state.eligible = true;
                            state.dirty = true;
                        }
                    }
                    CheckpointCommand::Recovering => state.eligible = false,
                }
            }
        }
    }
}

fn upsert_indexed<T>(
    values: &mut Vec<T>,
    indices: &mut HashMap<Address, usize>,
    address: Address,
    value: T,
) {
    if let Some(index) = indices.get(&address).copied() {
        values[index] = value;
    } else {
        indices.insert(address, values.len());
        values.push(value);
    }
}

fn target_for_pair(pair: &meteora::MeteoraPairDirectorySnapshot) -> Option<Address> {
    let wsol = wsol_address();
    if pair.token_x_mint == wsol {
        Some(pair.token_y_mint)
    } else if pair.token_y_mint == wsol {
        Some(pair.token_x_mint)
    } else {
        None
    }
}

fn is_sorted_unique_by<T>(values: &[T], key: impl Fn(&T) -> Address) -> bool {
    values.windows(2).all(|pair| key(&pair[0]) < key(&pair[1]))
}

fn protocol_fingerprint() -> String {
    STANDARD.encode(Sha256::digest(include_bytes!(
        "../../../protocol-versions.lock"
    )))
}

fn temporary_path(path: &Path) -> PathBuf {
    path.with_extension("tmp")
}

fn unix_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp does not fit u64")
}

fn wsol_address() -> Address {
    "So11111111111111111111111111111111111111112"
        .parse()
        .expect("hard-coded WSOL mint must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    fn data() -> CheckpointData {
        let target = address(9);
        let wsol = wsol_address();
        let mut global_data = vec![0; pump::GLOBAL_CONFIG_PREFIX_LEN];
        global_data[..8].copy_from_slice(&pump::GLOBAL_CONFIG_DISCRIMINATOR);
        CheckpointData {
            slot: 42,
            pump_global: AccountSnapshot {
                address: address(1),
                owner: pump::program_id(),
                slot: 42,
                local_sequence: 0,
                data: global_data,
            },
            pump_pools: vec![pump::PumpPoolDirectorySnapshot {
                address: address(2),
                base_mint: target,
                quote_mint: wsol,
            }],
            meteora_pairs: vec![meteora::MeteoraPairDirectorySnapshot {
                address: address(3),
                token_x_mint: target,
                token_y_mint: wsol,
                bin_step: 100,
            }],
        }
    }

    #[tokio::test]
    async fn compact_checkpoint_round_trip_preserves_directory() {
        let path = std::env::temp_dir().join(format!(
            "arb-searcher-checkpoint-{}.bin",
            unix_ms().unwrap()
        ));
        let store = CheckpointStore::new(path.clone());
        store.save(data()).await.unwrap();
        let CheckpointLoad::Ready(loaded) = store.load().await else {
            panic!("checkpoint must load");
        };
        assert_eq!(loaded.pump_pools.len(), 1);
        assert_eq!(loaded.meteora_pairs.len(), 1);
        assert_eq!(loaded.meteora_pairs[0].bin_step, 100);
        let _ = tokio::fs::remove_file(path).await;
    }

    #[test]
    fn rejects_directory_without_cross_dex_consistency() {
        let mut invalid = data();
        invalid.meteora_pairs[0].token_x_mint = address(8);
        assert!(validate_checkpoint_data(&invalid).is_err());
    }

    #[test]
    fn rejects_meteora_directory_without_bin_step() {
        let mut invalid = data();
        invalid.meteora_pairs[0].bin_step = 0;
        assert!(validate_checkpoint_data(&invalid).is_err());
    }

    #[test]
    fn schema_six_is_compact_and_preserves_meteora_bin_step() {
        let persisted = PersistedCheckpoint::from_data(data()).unwrap();
        assert_eq!(persisted.schema_version, 6);
        assert_eq!(persisted.pump_pools.len(), 1);
        assert_eq!(persisted.meteora_pairs.len(), 1);
        assert_eq!(persisted.meteora_pairs[0].bin_step, 100);
    }

    #[test]
    fn one_sided_new_pool_is_omitted_instead_of_invalidating_checkpoint() {
        let mut checkpoint = data();
        checkpoint.pump_pools.push(pump::PumpPoolDirectorySnapshot {
            address: address(7),
            base_mint: address(8),
            quote_mint: wsol_address(),
        });
        normalize_cross_dex_directory(&mut checkpoint);
        assert_eq!(checkpoint.pump_pools.len(), 1);
        assert!(validate_checkpoint_data(&checkpoint).is_ok());
    }
}

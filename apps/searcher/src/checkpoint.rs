//! Public-state checkpointing for bounded Yellowstone replay recovery.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use arb_contracts::Address;
use arb_protocol_adapters::{meteora, pump, token, AccountSnapshot};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::rpc::{ReconciliationDiagnostics, ReconciliationSnapshot};

const CHECKPOINT_SCHEMA_VERSION: u32 = 1;
const MAX_CHECKPOINT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CHECKPOINT_ACCOUNTS: usize = 200_000;

#[derive(Clone)]
pub struct CheckpointData {
    pub slot: u64,
    pub accounts: Vec<AccountSnapshot>,
    pub mint_owners: Vec<(Address, Address)>,
    pub support_accounts: Vec<Address>,
}

impl CheckpointData {
    #[must_use]
    pub fn from_reconciliation(snapshot: &ReconciliationSnapshot) -> Self {
        Self {
            slot: snapshot.context_slot,
            accounts: snapshot.accounts.clone(),
            mint_owners: snapshot.mint_owners.clone(),
            support_accounts: snapshot.support_accounts.clone(),
        }
    }

    #[must_use]
    pub fn reconciliation_snapshot(&self) -> ReconciliationSnapshot {
        ReconciliationSnapshot {
            accounts: self.accounts.clone(),
            mint_owners: self.mint_owners.clone(),
            support_accounts: self.support_accounts.clone(),
            context_slot: self.slot,
            diagnostics: ReconciliationDiagnostics::default(),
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
        let checkpoint: PersistedCheckpoint = match serde_json::from_slice(&bytes) {
            Ok(checkpoint) => checkpoint,
            Err(_) => return CheckpointLoad::Rejected(CheckpointRejection::Malformed),
        };
        match checkpoint.into_data() {
            Ok(data) => CheckpointLoad::Ready(data),
            Err(rejection) => CheckpointLoad::Rejected(rejection),
        }
    }

    async fn save(&self, data: &CheckpointData) -> Result<()> {
        let checkpoint = PersistedCheckpoint::from_data(data)?;
        let bytes = serde_json::to_vec(&checkpoint).context("checkpoint serialization failed")?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_CHECKPOINT_BYTES {
            anyhow::bail!("checkpoint exceeds the bounded file size");
        }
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

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedCheckpoint {
    schema_version: u32,
    protocol_fingerprint: String,
    saved_at_unix_ms: u64,
    slot: u64,
    accounts: Vec<PersistedAccount>,
    mint_owners: Vec<(Address, Address)>,
    support_accounts: Vec<Address>,
}

impl PersistedCheckpoint {
    fn from_data(data: &CheckpointData) -> Result<Self> {
        let mut accounts = data.accounts.clone();
        accounts.sort_unstable_by_key(|account| account.address);
        accounts.dedup_by_key(|account| account.address);
        let mut mint_owners = data.mint_owners.clone();
        mint_owners.sort_unstable();
        mint_owners.dedup_by_key(|(mint, _)| *mint);
        let mut support_accounts = data.support_accounts.clone();
        support_accounts.sort_unstable();
        support_accounts.dedup();
        Ok(Self {
            schema_version: CHECKPOINT_SCHEMA_VERSION,
            protocol_fingerprint: protocol_fingerprint(),
            saved_at_unix_ms: unix_ms()?,
            slot: data.slot,
            accounts: accounts.into_iter().map(PersistedAccount::from).collect(),
            mint_owners,
            support_accounts,
        })
    }

    fn into_data(self) -> std::result::Result<CheckpointData, CheckpointRejection> {
        if self.schema_version != CHECKPOINT_SCHEMA_VERSION {
            return Err(CheckpointRejection::Schema);
        }
        if self.protocol_fingerprint != protocol_fingerprint() {
            return Err(CheckpointRejection::Protocol);
        }
        if self.slot == 0
            || self.accounts.is_empty()
            || self.accounts.len() > MAX_CHECKPOINT_ACCOUNTS
        {
            return Err(CheckpointRejection::InvalidState);
        }
        if !is_strictly_sorted_unique(&self.support_accounts)
            || !is_sorted_unique_by(&self.mint_owners, |(mint, _)| *mint)
            || !is_sorted_unique_by(&self.accounts, |account| account.address)
        {
            return Err(CheckpointRejection::InvalidState);
        }
        let accounts = self
            .accounts
            .into_iter()
            .map(PersistedAccount::into_snapshot)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if accounts
            .iter()
            .any(|account| account.slot > self.slot || !recognized_account(account))
            || self
                .mint_owners
                .iter()
                .any(|(_, owner)| token::classify_owner(*owner).is_err())
        {
            return Err(CheckpointRejection::InvalidState);
        }
        if expected_support_accounts(&accounts) != self.support_accounts {
            return Err(CheckpointRejection::InvalidState);
        }
        Ok(CheckpointData {
            slot: self.slot,
            accounts,
            mint_owners: self.mint_owners,
            support_accounts: self.support_accounts,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedAccount {
    address: Address,
    owner: Address,
    slot: u64,
    local_sequence: u64,
    data_base64: String,
}

impl From<AccountSnapshot> for PersistedAccount {
    fn from(account: AccountSnapshot) -> Self {
        Self {
            address: account.address,
            owner: account.owner,
            slot: account.slot,
            local_sequence: account.local_sequence,
            data_base64: STANDARD.encode(account.data),
        }
    }
}

impl PersistedAccount {
    fn into_snapshot(self) -> std::result::Result<AccountSnapshot, CheckpointRejection> {
        Ok(AccountSnapshot {
            address: self.address,
            owner: self.owner,
            slot: self.slot,
            local_sequence: self.local_sequence,
            data: STANDARD
                .decode(self.data_base64)
                .map_err(|_| CheckpointRejection::Malformed)?,
        })
    }
}

fn recognized_account(account: &AccountSnapshot) -> bool {
    if account.owner == pump::program_id() {
        pump::parse_pool(account).is_ok() || pump::parse_global_config(account).is_ok()
    } else if account.owner == meteora::program_id() {
        meteora::parse_pair(account).is_ok()
            || meteora::parse_bin_array(account).is_ok()
            || meteora::parse_bitmap_extension(account).is_ok()
    } else {
        false
    }
}

fn expected_support_accounts(accounts: &[AccountSnapshot]) -> Vec<Address> {
    let wsol: Address = "So11111111111111111111111111111111111111112"
        .parse()
        .expect("hard-coded WSOL mint must be valid");
    let pump_targets: BTreeSet<_> = accounts
        .iter()
        .filter_map(|account| pump::parse_pool(account).ok())
        .filter(|pool| pool.quote_mint == wsol)
        .map(|pool| pool.base_mint)
        .collect();
    let mut support = BTreeSet::new();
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
        if !pump_targets.contains(&target) {
            continue;
        }
        support.insert(meteora::bitmap_extension_address(pair.address));
        let active_index = meteora::bin_array_index(pair.active_id);
        for delta in [0_i64, -1, 1, -2, 2] {
            support.insert(meteora::bin_array_address(
                pair.address,
                active_index.saturating_add(delta),
            ));
        }
    }
    support.into_iter().collect()
}

fn is_strictly_sorted_unique(values: &[Address]) -> bool {
    values.windows(2).all(|pair| pair[0] < pair[1])
}

fn is_sorted_unique_by<T, F>(values: &[T], key: F) -> bool
where
    F: Fn(&T) -> Address,
{
    values.windows(2).all(|pair| key(&pair[0]) < key(&pair[1]))
}

fn protocol_fingerprint() -> String {
    let digest = Sha256::digest(include_bytes!("../../../protocol-versions.lock"));
    STANDARD.encode(digest)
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

pub enum CheckpointCommand {
    Replace(CheckpointData),
    Account(AccountSnapshot),
    TokenProgram {
        mint: Address,
        program: Address,
    },
    Synced {
        slot: u64,
        support_accounts: Vec<Address>,
    },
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

    pub async fn synced(&self, slot: u64, support_accounts: Vec<Address>) -> bool {
        self.sender
            .send(CheckpointCommand::Synced {
                slot,
                support_accounts,
            })
            .await
            .is_ok()
    }

    pub async fn account(&self, account: AccountSnapshot) -> bool {
        self.sender
            .send(CheckpointCommand::Account(account))
            .await
            .is_ok()
    }

    pub async fn token_program(&self, mint: Address, program: Address) -> bool {
        self.sender
            .send(CheckpointCommand::TokenProgram { mint, program })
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
    accounts: BTreeMap<Address, AccountSnapshot>,
    mint_owners: BTreeMap<Address, Address>,
    support_accounts: Vec<Address>,
    slot: u64,
    eligible: bool,
    dirty: bool,
}

impl CheckpointAccumulator {
    fn new(initial: Option<CheckpointData>) -> Self {
        let mut state = Self {
            accounts: BTreeMap::new(),
            mint_owners: BTreeMap::new(),
            support_accounts: Vec::new(),
            slot: 0,
            eligible: false,
            dirty: false,
        };
        if let Some(initial) = initial {
            state.replace(initial);
        }
        state
    }

    fn replace(&mut self, data: CheckpointData) {
        self.accounts = data
            .accounts
            .into_iter()
            .map(|account| (account.address, account))
            .collect();
        self.mint_owners = data.mint_owners.into_iter().collect();
        self.support_accounts = data.support_accounts;
        self.slot = data.slot;
        self.eligible = false;
        self.dirty = true;
    }

    fn account(&mut self, account: AccountSnapshot) {
        let replace = self.accounts.get(&account.address).is_none_or(|current| {
            (account.slot, account.local_sequence) >= (current.slot, current.local_sequence)
        });
        if replace {
            self.slot = self.slot.max(account.slot);
            self.accounts.insert(account.address, account);
            self.dirty = true;
        }
    }

    fn data(&self) -> CheckpointData {
        let support: std::collections::BTreeSet<_> =
            self.support_accounts.iter().copied().collect();
        let accounts = self
            .accounts
            .values()
            .filter(|account| {
                account.owner == pump::program_id()
                    || account.owner == meteora::program_id()
                        && (account.data.get(..8)
                            == Some(meteora::LB_PAIR_DISCRIMINATOR.as_slice())
                            || support.contains(&account.address))
            })
            .cloned()
            .collect();
        CheckpointData {
            slot: self.slot,
            accounts,
            mint_owners: self
                .mint_owners
                .iter()
                .map(|(mint, owner)| (*mint, *owner))
                .collect(),
            support_accounts: self.support_accounts.clone(),
        }
    }
}

async fn run_writer(
    store: CheckpointStore,
    interval_duration: Duration,
    initial: Option<CheckpointData>,
    mut receiver: mpsc::Receiver<CheckpointCommand>,
) {
    let mut state = CheckpointAccumulator::new(initial);
    let mut tick = tokio::time::interval(interval_duration);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if state.eligible && state.dirty {
                    let data = state.data();
                    if store.save(&data).await.is_ok() {
                        state.dirty = false;
                    } else {
                        tracing::warn!("checkpoint persistence failed");
                    }
                }
            }
            command = receiver.recv() => {
                let Some(command) = command else {
                    return;
                };
                match command {
                    CheckpointCommand::Replace(data) => state.replace(data),
                    CheckpointCommand::Account(account) => state.account(account),
                    CheckpointCommand::TokenProgram { mint, program } => {
                        if token::classify_owner(program).is_ok() {
                            state.mint_owners.insert(mint, program);
                            state.dirty = true;
                        }
                    }
                    CheckpointCommand::Synced { slot, mut support_accounts } => {
                        support_accounts.sort_unstable();
                        support_accounts.dedup();
                        state.slot = state.slot.max(slot);
                        state.support_accounts = support_accounts;
                        state.eligible = true;
                        state.dirty = true;
                    }
                    CheckpointCommand::Recovering => state.eligible = false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> AccountSnapshot {
        let mut data = vec![0_u8; pump::GLOBAL_CONFIG_PREFIX_LEN];
        data[..8].copy_from_slice(&pump::GLOBAL_CONFIG_DISCRIMINATOR);
        AccountSnapshot {
            address: Address::new([1; 32]),
            owner: pump::program_id(),
            slot: 42,
            local_sequence: 7,
            data,
        }
    }

    fn data() -> CheckpointData {
        CheckpointData {
            slot: 42,
            accounts: vec![account()],
            mint_owners: vec![(Address::new([2; 32]), token::legacy_program_id())],
            support_accounts: Vec::new(),
        }
    }

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "sol-arb-searcher-{name}-{}-{}.json",
            std::process::id(),
            unix_ms().unwrap()
        ))
    }

    #[tokio::test]
    async fn checkpoint_round_trip_preserves_public_state() {
        let path = test_path("round-trip");
        let store = CheckpointStore::new(path.clone());
        store.save(&data()).await.unwrap();
        let CheckpointLoad::Ready(loaded) = store.load().await else {
            panic!("checkpoint must load");
        };
        assert_eq!(loaded.slot, 42);
        assert_eq!(loaded.accounts, data().accounts);
        assert_eq!(loaded.mint_owners, data().mint_owners);
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn incompatible_schema_is_rejected_without_panicking() {
        let path = test_path("schema");
        let store = CheckpointStore::new(path.clone());
        let mut persisted = PersistedCheckpoint::from_data(&data()).unwrap();
        persisted.schema_version = CHECKPOINT_SCHEMA_VERSION + 1;
        tokio::fs::write(&path, serde_json::to_vec(&persisted).unwrap())
            .await
            .unwrap();
        assert!(matches!(
            store.load().await,
            CheckpointLoad::Rejected(CheckpointRejection::Schema)
        ));
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn incompatible_protocol_fingerprint_is_rejected() {
        let path = test_path("protocol");
        let store = CheckpointStore::new(path.clone());
        let mut persisted = PersistedCheckpoint::from_data(&data()).unwrap();
        persisted.protocol_fingerprint = "incompatible".to_owned();
        tokio::fs::write(&path, serde_json::to_vec(&persisted).unwrap())
            .await
            .unwrap();
        assert!(matches!(
            store.load().await,
            CheckpointLoad::Rejected(CheckpointRejection::Protocol)
        ));
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn background_writer_commits_only_after_synced_boundary() {
        let path = test_path("writer");
        let store = CheckpointStore::new(path.clone());
        let handle =
            CheckpointHandle::spawn(store.clone(), Duration::from_millis(1), 64, Some(data()));
        assert!(handle.synced(42, Vec::new()).await);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(matches!(store.load().await, CheckpointLoad::Ready(_)));
        drop(handle);
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn inconsistent_support_dependency_set_is_rejected() {
        let path = test_path("dependencies");
        let store = CheckpointStore::new(path.clone());
        let mut persisted = PersistedCheckpoint::from_data(&data()).unwrap();
        persisted.support_accounts = vec![Address::new([9; 32])];
        tokio::fs::write(&path, serde_json::to_vec(&persisted).unwrap())
            .await
            .unwrap();
        assert!(matches!(
            store.load().await,
            CheckpointLoad::Rejected(CheckpointRejection::InvalidState)
        ));
        let _ = tokio::fs::remove_file(path).await;
    }

    #[test]
    fn accumulator_keeps_newest_account_ordering() {
        let mut state = CheckpointAccumulator::new(Some(data()));
        let mut older = account();
        older.local_sequence = 1;
        older.data[8] = 99;
        state.account(older);
        assert_eq!(state.accounts[&Address::new([1; 32])].data[8], 0);
    }
}

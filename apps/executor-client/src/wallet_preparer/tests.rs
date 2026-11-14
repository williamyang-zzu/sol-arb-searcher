use super::backend::{Account, ControlSubmission, ControlTransaction, OperationKind};
use super::journal::{Journal, Ownership, Pending, Record};
use super::*;
use crate::{
    account_preparer::AtaSpec, broadcaster::SignatureOutcome,
    transaction_builder::PreparedTransaction,
};
use async_trait::async_trait;
use solana_signature::Signature;
use std::{
    collections::BTreeMap,
    sync::{atomic::AtomicUsize, Mutex},
};

static IDS: AtomicUsize = AtomicUsize::new(0);

#[tokio::test]
async fn queue_eviction_readiness_channel_and_revoke_hold_exact_account_permits() {
    use crate::trigger_queue::{tests::trigger, TriggerQueue};
    let local = handle();
    for byte in [1, 2] {
        let now = Instant::now();
        ready(&local, key(byte), now, now + Duration::from_secs(60), false);
    }
    let queue = TriggerQueue::new(1);
    queue.set_wallet(local.clone());
    let gate = |key| local.state.read().unwrap().entries[&key].gate.clone();
    let mut first = trigger(1);
    first.candidate.market.target_token_program = key(1).token_program;
    first.candidate.market.pump_is_cashback_coin = false;
    queue.push(first.clone()).await;
    assert_eq!(gate(key(1)).users.load(Ordering::SeqCst), 1);
    let mut second = trigger(2);
    second.candidate.market.target_token_program = key(2).token_program;
    second.candidate.market.pump_is_cashback_coin = false;
    assert!(queue.push(second).await);
    assert_eq!(gate(key(1)).users.load(Ordering::SeqCst), 0);
    let (sender, mut channel) = tokio::sync::mpsc::channel(1);
    sender.send(queue.pop_with_receipt().await).await.unwrap();
    assert_eq!(gate(key(2)).users.load(Ordering::SeqCst), 1);
    drop(channel.recv().await);
    assert_eq!(gate(key(2)).users.load(Ordering::SeqCst), 0);
    queue.push(first.clone()).await;
    queue.revoke(first.trigger_id).await;
    assert_eq!(gate(key(1)).users.load(Ordering::SeqCst), 0);
}

pub(super) fn config() -> WalletConfig {
    let id = IDS.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("wallet-prewarm-test-{}-{id}", std::process::id()));
    WalletConfig::from_lookup(|k| match k {
        "EXECUTOR_ACCOUNT_PREWARM_ENABLED" => Some("true".into()),
        "ATA_PREPARER_STATE_FILE" => Some(dir.join("legacy.json").to_string_lossy().into_owned()),
        _ => None,
    })
    .unwrap()
    .unwrap()
}
pub(super) fn key(byte: u8) -> WalletKey {
    WalletKey {
        mint: Address::new([byte; 32]),
        token_program: Address::new(ProgramIds::default().token_program.to_bytes()),
    }
}
pub(super) fn token(spec: AtaSpec, amount: u64) -> Account {
    let mut data = vec![0; 165];
    data[..32].copy_from_slice(spec.mint.as_ref());
    data[32..64].copy_from_slice(spec.authority.as_ref());
    data[64..72].copy_from_slice(&amount.to_le_bytes());
    data[108] = 1;
    Account {
        owner: spec.token_program,
        lamports: 2_000_000,
        data,
    }
}
pub(super) fn directory(keys: &[(WalletKey, bool)]) -> DirectorySample {
    use arb_contracts::{
        account_preparation::{
            AccountPreparationDirectory, AccountPreparationHint, ACCOUNT_PREPARATION_SCHEMA,
        },
        ExecutionProfileId,
    };
    let scopes = keys
        .iter()
        .enumerate()
        .map(|(i, (key, cashback))| AccountPreparationHint {
            scope_id: Address::new([u8::try_from(i + 1).unwrap(); 32]),
            target_mint: key.mint,
            token_program: key.token_program,
            needs_cashback: *cashback,
        })
        .collect::<Vec<_>>();
    DirectorySample {
        received: Instant::now(),
        continuous_since: Instant::now(),
        directory: AccountPreparationDirectory {
            schema_version: ACCOUNT_PREPARATION_SCHEMA,
            profile_id: ExecutionProfileId(1),
            stream_epoch: 1,
            sequence: 1,
            authoritative: true,
            retained_scope_ids: scopes.iter().map(|h| h.scope_id).collect(),
            retained_target_mints: scopes.iter().map(|h| h.target_mint).collect(),
            scopes,
        },
    }
}

#[derive(Default)]
pub(super) struct Mock {
    pub batch_lengths: Mutex<Vec<usize>>,
    pub accounts: Mutex<BTreeMap<Pubkey, Option<Account>>>,
    pub queries: AtomicUsize,
    pub mutations: AtomicUsize,
    pub delay: Mutex<Duration>,
    pub pending: AtomicBool,
    pub fail: AtomicBool,
    prepared: Mutex<BTreeMap<String, (AtaSpec, OperationKind)>>,
}
impl Mock {
    pub fn existing(&self, trader: Pubkey, key: WalletKey, cashback: bool) {
        let spec = key.spec(trader);
        let ids = ProgramIds::default();
        let a = TraderAccounts::derive(trader, spec.mint, spec.token_program, &ids);
        let shared = AtaSpec {
            address: a.user_wsol,
            authority: trader,
            mint: ids.wsol_mint,
            token_program: ids.token_program,
        };
        let mut entries = self.accounts.lock().unwrap();
        entries.insert(a.user_target, Some(token(spec, 0)));
        entries.insert(a.user_wsol, Some(token(shared, 10_000_000)));
        entries.insert(
            trader,
            Some(Account {
                owner: ids.system_program,
                lamports: 1_000_000_000,
                data: Vec::new(),
            }),
        );
        let mut mint = vec![0; 82];
        mint[45] = 1;
        entries.insert(
            spec.mint,
            Some(Account {
                owner: spec.token_program,
                lamports: 1_000_000,
                data: mint,
            }),
        );
        if cashback {
            entries.insert(
                a.volume,
                Some(Account {
                    owner: ids.pump_program,
                    lamports: 1_000_000,
                    data: Vec::new(),
                }),
            );
            entries.insert(
                a.cashback_wsol,
                Some(token(
                    AtaSpec {
                        address: a.cashback_wsol,
                        authority: a.volume,
                        ..shared
                    },
                    0,
                )),
            );
        }
    }
}
#[async_trait]
impl WalletBackend for Mock {
    fn query_admissions(&self) -> u64 {
        u64::try_from(self.queries.load(Ordering::Relaxed)).unwrap()
    }
    async fn genesis(&self) -> Result<String> {
        Ok(format!("test-genesis-{self:p}"))
    }
    async fn accounts(&self, keys: &[Pubkey]) -> Result<Vec<Option<Account>>> {
        self.batch_lengths.lock().unwrap().push(keys.len());
        self.queries.fetch_add(1, Ordering::Relaxed);
        let delay = *self.delay.lock().unwrap();
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        ensure!(!self.fail.load(Ordering::Relaxed), "injected read failure");
        let entries = self.accounts.lock().unwrap();
        Ok(keys
            .iter()
            .map(|k| entries.get(k).cloned().flatten())
            .collect())
    }
    async fn finalized_height(&self) -> Result<u64> {
        Ok(1000)
    }
    async fn latest_valid_height(&self) -> Result<u64> {
        Ok(200)
    }
    async fn rent(&self, _: usize) -> Result<u64> {
        Ok(2_000_000)
    }
    async fn prepare(&self, spec: AtaSpec, kind: OperationKind) -> Result<ControlTransaction> {
        let n = self.prepared.lock().unwrap().len() + 1;
        let signature = Signature::from([u8::try_from(n).unwrap(); 64]);
        self.prepared
            .lock()
            .unwrap()
            .insert(signature.to_string(), (spec, kind));
        Ok(ControlTransaction {
            prepared: PreparedTransaction {
                signature,
                wire_bytes: Vec::new(),
                blockhash_context_slot: 100,
                last_valid_block_height: 200,
                sender_tip_lamports: 0,
            },
            fee: 5000,
        })
    }
    async fn submit(
        &self,
        tx: &ControlTransaction,
        guard: &ControlGuard,
    ) -> Result<ControlSubmission> {
        if !guard.allows() {
            return Ok(ControlSubmission::NotStarted);
        }
        self.mutations.fetch_add(1, Ordering::Relaxed);
        let (spec, kind) = self.prepared.lock().unwrap()[&tx.prepared.signature.to_string()];
        self.accounts.lock().unwrap().insert(
            spec.address,
            if kind == OperationKind::Create {
                Some(token(spec, 0))
            } else {
                None
            },
        );
        Ok(ControlSubmission::Started)
    }
    async fn outcome(&self, _: &Signature) -> Result<SignatureOutcome> {
        Ok(if self.pending.load(Ordering::Relaxed) {
            SignatureOutcome::Pending
        } else {
            SignatureOutcome::Confirmed
        })
    }
    async fn paid_fee(&self, _: &Signature) -> Result<Option<u64>> {
        Ok(Some(5000))
    }
    async fn operation_balances(
        &self,
        signature: &Signature,
        _: Pubkey,
        _: Pubkey,
    ) -> Result<(u64, u64)> {
        Ok(
            match self
                .prepared
                .lock()
                .unwrap()
                .get(&signature.to_string())
                .map(|(_, kind)| *kind)
            {
                Some(OperationKind::Close) => (2_000_000, 0),
                _ => (0, 2_000_000),
            },
        )
    }
}

pub(super) fn journal() -> Journal {
    Journal {
        submission_expiry_bound: None,
        budget_epoch: 0,
        run_creations: 0,
        version: 2,
        genesis: "test-genesis".into(),
        signer: Pubkey::new_from_array([9; 32]).to_string(),
        records: Vec::new(),
        creation_starts_ms: Vec::new(),
        fees_reserved_or_paid: 0,
        pending: None,
    }
}

#[tokio::test]
async fn shared_wsol_cannot_be_imported_as_a_managed_target_and_journal_reads_are_bounded() {
    let settings = config();
    let trader = Pubkey::new_from_array([9; 32]);
    let ids = ProgramIds::default();
    let mint = ids.wsol_mint;
    let shared = WalletKey {
        mint: Address::new(mint.to_bytes()),
        token_program: Address::new(ids.token_program.to_bytes()),
    };
    assert!(!shared.valid());
    tokio::fs::create_dir_all(settings.legacy_file.parent().unwrap())
        .await
        .unwrap();
    let old = serde_json::json!({"version":1,"trader":trader.to_string(),"entries":[{"mint":mint.to_string(),"token_program":ids.token_program.to_string(),"address":TraderAccounts::derive(trader,mint,ids.token_program,&ids).user_wsol.to_string(),"last_used_ms":0}]});
    tokio::fs::write(&settings.legacy_file, serde_json::to_vec(&old).unwrap())
        .await
        .unwrap();
    assert!(
        Journal::load(&settings, "genesis".into(), trader.to_string())
            .await
            .is_err()
    );
    tokio::fs::remove_file(&settings.legacy_file).await.unwrap();
    tokio::fs::write(&settings.state_file, vec![b' '; 1_048_577])
        .await
        .unwrap();
    assert!(
        Journal::load(&settings, "genesis".into(), trader.to_string())
            .await
            .is_err()
    );
}
pub(super) fn handle() -> WalletReadiness {
    let (_sender, directory) = watch::channel(Some(directory(&[])));
    WalletReadiness {
        running: Arc::new(AtomicBool::new(true)),
        submission_expiry_bound: Arc::new(AtomicU64::new(0)),
        state: Arc::new(RwLock::new(LocalState::default())),
        stats: Arc::new(Stats::default()),
        directory,
        directory_max_age: Duration::from_secs(60),
    }
}

fn ready(
    local: &WalletReadiness,
    key: WalletKey,
    first: Instant,
    expires: Instant,
    cashback: bool,
) {
    local.state.write().unwrap().entries.insert(
        key,
        LiveEntry {
            gate: Arc::new(Gate::new(false, 0)),
            certificate: Some(Certificate {
                first_ready: first,
                verified_at: first,
                expires_at: expires,
                cashback,
            }),
        },
    );
}

#[test]
fn cold_ingress_cannot_be_rescued_and_later_event_can_use_state() {
    let local = handle();
    let key = key(1);
    let received = Instant::now();
    assert!(local.acquire_key(key, false, received).is_none());
    let warmed = Instant::now();
    ready(&local, key, warmed, warmed + Duration::from_secs(60), false);
    assert!(local.acquire_key(key, false, received).is_none());
    assert!(local.acquire_key(key, false, Instant::now()).is_some());
}

#[test]
fn diagnosed_admission_separates_unadmitted_missing_and_late_certificates() {
    let local = handle();
    let key = key(1);
    let ingress = Instant::now();
    assert_eq!(
        local.acquire_key_diagnosed(key, false, ingress).err(),
        Some(WalletAdmissionMiss::EntryMissing)
    );
    let warmed = Instant::now();
    ready(&local, key, warmed, warmed + Duration::from_secs(60), false);
    assert_eq!(
        local.acquire_key_diagnosed(key, false, ingress).err(),
        Some(WalletAdmissionMiss::ReadyAfterIngress)
    );
    assert!(local
        .acquire_key_diagnosed(key, false, Instant::now())
        .is_ok());
    local
        .state
        .write()
        .unwrap()
        .entries
        .get_mut(&key)
        .unwrap()
        .certificate = None;
    assert_eq!(
        local
            .acquire_key_diagnosed(key, false, Instant::now())
            .err(),
        Some(WalletAdmissionMiss::CertificateMissing)
    );
    assert_eq!(local.stats.local_hits.load(Ordering::Relaxed), 1);
    assert_eq!(local.stats.local_misses.load(Ordering::Relaxed), 3);
}

#[test]
fn diagnosed_admission_never_waits_for_a_busy_local_state() {
    let local = handle();
    let _writer = local.state.write().unwrap();
    assert_eq!(
        local
            .acquire_key_diagnosed(key(1), false, Instant::now())
            .err(),
        Some(WalletAdmissionMiss::StateUnavailable)
    );
}

#[test]
fn diagnosed_admission_retains_expiry_cashback_and_draining_guards() {
    let local = handle();
    let key = key(1);
    let now = Instant::now();
    ready(&local, key, now, now + Duration::from_secs(60), false);
    assert_eq!(
        local.acquire_key_diagnosed(key, true, Instant::now()).err(),
        Some(WalletAdmissionMiss::CashbackMissing)
    );
    local.state.read().unwrap().entries[&key]
        .gate
        .draining
        .store(true, Ordering::SeqCst);
    assert_eq!(
        local
            .acquire_key_diagnosed(key, false, Instant::now())
            .err(),
        Some(WalletAdmissionMiss::Draining)
    );
    ready(&local, key, now, now, false);
    assert_eq!(
        local
            .acquire_key_diagnosed(key, false, Instant::now())
            .err(),
        Some(WalletAdmissionMiss::CertificateExpired)
    );
    local.stop();
    assert_eq!(
        local
            .acquire_key_diagnosed(key, false, Instant::now())
            .err(),
        Some(WalletAdmissionMiss::Stopped)
    );
}

#[test]
fn stale_wrong_program_cashback_and_draining_cannot_authorize() {
    let local = handle();
    let key = key(1);
    let now = Instant::now();
    ready(&local, key, now, now + Duration::from_secs(60), false);
    assert!(local.acquire_key(key, true, Instant::now()).is_none());
    assert!(local
        .acquire_key(
            WalletKey {
                token_program: Address::new([7; 32]),
                ..key
            },
            false,
            Instant::now()
        )
        .is_none());
    let lease = local.acquire_key(key, false, Instant::now()).unwrap();
    lease.record_submission(200);
    assert_eq!(lease.gate.latest_expiry_height.load(Ordering::SeqCst), 200);
    lease.gate.draining.store(true, Ordering::SeqCst);
    assert!(local.acquire_key(key, false, Instant::now()).is_none());
    assert_eq!(lease.gate.users.load(Ordering::SeqCst), 1);
    let gate = lease.gate.clone();
    drop(lease);
    assert_eq!(gate.users.load(Ordering::SeqCst), 0);
    ready(&local, key, now, now, false);
    assert!(local.acquire_key(key, false, Instant::now()).is_none());
}

#[test]
fn local_lookup_never_waits_for_state_writer() {
    let local = handle();
    let guard = local.state.write().unwrap();
    let now = Instant::now();
    assert!(local.acquire_key(key(1), false, now).is_none());
    assert!(now.elapsed() < Duration::from_millis(100));
    drop(guard);
}

#[test]
fn directory_disconnect_and_reconnect_cannot_rescue_a_queued_event() {
    let mut local = handle();
    let key = key(1);
    let now = Instant::now();
    ready(&local, key, now, now + Duration::from_secs(60), false);
    let (sender, stream) = watch::channel(Some(directory(&[])));
    local.directory = stream;
    assert!(local.acquire_key(key, false, Instant::now()).is_some());
    sender.send_replace(None);
    let received = Instant::now();
    assert!(local.acquire_key(key, false, received).is_none());
    sender.send_replace(Some(directory(&[])));
    assert!(local.acquire_key(key, false, received).is_none());
    assert!(local.acquire_key(key, false, Instant::now()).is_some());
}

async fn control_wait_check(stop: bool) {
    use crate::{broadcaster::RpcTransport, query_budget::QueryBudget, signer::SigningKey};
    use backend::RpcWalletBackend;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let query_budget =
        QueryBudget::with_spacing(1, Duration::from_millis(150), Duration::from_secs(1)).unwrap();
    query_budget.call(None, async { Ok(()) }).await.unwrap();
    let signer = Arc::new(SigningKey::from_test_seed([9; 32]));
    let rpc = RpcWalletBackend {
        transport: RpcTransport::new(format!("http://{address}"), Duration::from_secs(1)).unwrap(),
        signer,
        queries: query_budget,
        stop_at: None,
    };
    let key = key(1);
    let (sender, receiver) = watch::channel(Some(directory(&[])));
    let gate = Arc::new(Gate::new(false, 0));
    gate.draining.store(true, Ordering::SeqCst);
    let guard = ControlGuard {
        running: Arc::new(AtomicBool::new(true)),
        directories: receiver,
        lease_age: Duration::from_secs(5),
        key,
        kind: OperationKind::Close,
        gate: Some(gate),
        stop_at: None,
    };
    let tx = ControlTransaction {
        prepared: PreparedTransaction {
            signature: Signature::from([1; 64]),
            wire_bytes: Vec::new(),
            blockhash_context_slot: 1,
            last_valid_block_height: 100,
            sender_tip_lamports: 0,
        },
        fee: 5000,
    };
    let running = guard.running.clone();
    let task = tokio::spawn(async move { rpc.submit(&tx, &guard).await.unwrap() });
    tokio::time::sleep(Duration::from_millis(20)).await;
    if stop {
        running.store(false, Ordering::SeqCst);
    } else {
        sender.send_replace(Some(directory(&[(key, false)])));
    }
    assert_eq!(task.await.unwrap(), ControlSubmission::NotStarted);
    assert!(
        tokio::time::timeout(Duration::from_millis(20), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn actual_control_poll_rechecks_permission_after_waiting_for_budget() {
    control_wait_check(false).await;
}

#[tokio::test]
async fn immediate_stop_blocks_control_even_before_its_outer_deadline() {
    control_wait_check(true).await;
    let local = handle();
    let key = key(1);
    let now = Instant::now();
    ready(&local, key, now, now + Duration::from_secs(60), false);
    assert!(local.acquire_key(key, false, Instant::now()).is_some());
    local.stop();
    assert_eq!(local.ready_count(), 0);
    assert!(local.acquire_key(key, false, Instant::now()).is_none());
}

#[tokio::test]
async fn real_rpc_decoder_handles_fragmented_large_account_batch_on_loopback() {
    use crate::{broadcaster::RpcTransport, query_budget::QueryBudget, signer::SigningKey};
    use backend::{RpcWalletBackend, WalletBackend};
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut input = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let n = socket.read(&mut buffer).await.unwrap();
            assert!(n > 0);
            input.extend_from_slice(&buffer[..n]);
            assert!(input.len() < 32768);
            if let Some(end) = input.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&input[..end]).to_lowercase();
                let length: usize = headers
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                if input.len() >= end + 4 + length {
                    break;
                }
            }
        }
        let account = serde_json::json!({"owner":ProgramIds::default().token_program.to_string(),"lamports":2_000_000,"data":[STANDARD.encode([0_u8;165]),"base64"]});
        let body=serde_json::to_vec(&serde_json::json!({"jsonrpc":"2.0","id":1,"result":{"context":{"slot":100},"value":vec![account;32]}})).unwrap();
        socket
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        for chunk in body.chunks(256) {
            socket.write_all(chunk).await.unwrap();
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });
    let backend = RpcWalletBackend {
        transport: RpcTransport::new(format!("http://{endpoint}"), Duration::from_secs(2)).unwrap(),
        signer: Arc::new(SigningKey::from_test_seed([8; 32])),
        queries: QueryBudget::new(1, 1, Duration::from_secs(2)).unwrap(),
        stop_at: None,
    };
    let accounts = backend
        .accounts(&[Pubkey::new_from_array([9; 32]); 32])
        .await
        .unwrap();
    assert_eq!(accounts.len(), 32);
    assert!(accounts
        .iter()
        .all(|a| a.as_ref().unwrap().data.len() == 165));
    server.await.unwrap();
}

#[test]
fn owner_lock_is_same_wallet_not_same_state_path() {
    let network = format!("owner-test-{}", IDS.fetch_add(1, Ordering::Relaxed));
    let signer = Pubkey::new_from_array([9; 32]).to_string();
    let lock = super::journal::OwnerLock::acquire(&network, &signer).unwrap();
    assert!(super::journal::OwnerLock::acquire(&network, &signer).is_err());
    drop(lock);
    assert!(super::journal::OwnerLock::acquire(&network, &signer).is_ok());
}

#[tokio::test]
async fn same_budget_epoch_restart_cannot_renew_smoke_creation_count() {
    let mut settings = config();
    settings.allow_create = true;
    settings.budget_epoch = 10;
    let mut j = journal();
    j.budget_epoch = 10;
    j.run_creations = 2;
    j.creation_starts_ms = vec![unix_ms(), unix_ms()];
    j.save(&settings.state_file).await.unwrap();
    let loaded = Journal::load(&settings, j.genesis.clone(), j.signer.clone())
        .await
        .unwrap();
    assert_eq!(loaded.run_creations, 2);
    settings.budget_epoch = 9;
    assert!(
        Journal::load(&settings, j.genesis.clone(), j.signer.clone())
            .await
            .is_err()
    );
    settings.budget_epoch = 11;
    let loaded = Journal::load(&settings, j.genesis, j.signer).await.unwrap();
    assert_eq!(loaded.run_creations, 0);
    assert_eq!(loaded.creation_starts_ms.len(), 2);
}

#[tokio::test]
async fn actor_batches_existing_accounts_without_mutations_and_hot_reads_do_not_query() {
    let settings = config();
    let trader = Pubkey::new_from_array([9; 32]);
    let mock = Arc::new(Mock::default());
    let keys = [key(1), key(2)];
    for key in keys {
        mock.existing(trader, key, true);
    }
    let (_sender, receiver) = watch::channel(Some(directory(&[(keys[0], true), (keys[1], false)])));
    let (local, task) = start(
        settings.clone(),
        mock.clone(),
        trader,
        receiver,
        Duration::from_secs(10),
        None,
        None,
    )
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if local.acquire_key(keys[0], true, Instant::now()).is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let before = mock.queries.load(Ordering::Relaxed);
    for _ in 0..1000 {
        assert!(local.acquire_key(keys[1], false, Instant::now()).is_some());
    }
    assert_eq!(mock.queries.load(Ordering::Relaxed), before);
    assert_eq!(before, 1);
    assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    task.abort();
    let _ = task.await;
    assert!(!settings
        .state_file
        .with_extension("wallet-owner-lock")
        .exists());
}

#[tokio::test]
async fn missing_target_without_create_permission_stays_cold_until_independent_readiness() {
    let mut settings = config();
    settings.refresh = Duration::from_millis(50);
    assert!(!settings.allow_create && !settings.allow_close);
    let trader = Pubkey::new_from_array([9; 32]);
    let mock = Arc::new(Mock::default());
    let missing = key(1);
    let existing = key(2);
    mock.existing(trader, missing, false);
    mock.existing(trader, existing, false);
    mock.accounts
        .lock()
        .unwrap()
        .insert(missing.spec(trader).address, None);
    let (_sender, receiver) =
        watch::channel(Some(directory(&[(missing, false), (existing, false)])));
    let (local, task) = start(
        settings,
        mock.clone(),
        trader,
        receiver,
        Duration::from_secs(10),
        None,
        None,
    )
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while local.acquire_key(existing, false, Instant::now()).is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let cold_ingress = Instant::now();
    assert_eq!(
        local
            .acquire_key_diagnosed(missing, false, cold_ingress)
            .err(),
        Some(WalletAdmissionMiss::CertificateMissing)
    );
    assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    // External preparation is represented only in the mock bank; the actor must
    // validate it in a later batch and may not rescue the original cold event.
    mock.existing(trader, missing, false);
    tokio::time::timeout(Duration::from_secs(3), async {
        while local.acquire_key(missing, false, Instant::now()).is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        local
            .acquire_key_diagnosed(missing, false, cold_ingress)
            .err(),
        Some(WalletAdmissionMiss::ReadyAfterIngress)
    );
    assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    task.abort();
    let _ = task.await;
}

#[tokio::test]
async fn slow_background_rpc_cannot_rescue_an_old_event_or_block_other_ready_keys() {
    let settings = config();
    let trader = Pubkey::new_from_array([9; 32]);
    let mock = Arc::new(Mock::default());
    let key = key(1);
    mock.existing(trader, key, false);
    *mock.delay.lock().unwrap() = Duration::from_millis(250);
    let (_sender, receiver) = watch::channel(Some(directory(&[(key, false)])));
    let ingress = Instant::now();
    let (local, task) = start(
        settings,
        mock.clone(),
        trader,
        receiver,
        Duration::from_secs(10),
        None,
        None,
    )
    .await
    .unwrap();
    assert!(local.acquire_key(key, false, ingress).is_none());
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if local.acquire_key(key, false, Instant::now()).is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(local.acquire_key(key, false, ingress).is_none());
    assert_eq!(mock.mutations.load(Ordering::Relaxed), 0);
    task.abort();
    let _ = task.await;
}

#[test]
fn reservations_survive_unknown_outcomes_and_obey_all_limits() {
    let mut settings = config();
    settings.allow_create = true;
    settings.budget_epoch = 1;
    settings.allow_close = true;
    settings.rent_limit = 2_000_000;
    settings.fee_limit = 10_000;
    settings.creation_limit = 1;
    let mut j = journal();
    j.budget_epoch = 1;
    let key = key(1);
    j.records.push(Record {
        key,
        ownership: Ownership::External,
        lamports: Some(0),
        protected: false,
        last_used_ms: 0,
    });
    let pending = Pending {
        key,
        kind: OperationKind::Create,
        signature: Signature::from([1; 64]).to_string(),
        fee_reserved: 5000,
        rent_reserved: 2_000_000,
        valid_until_height: 200,
    };
    j.reserve(&settings, pending.clone(), 1000, Some(1))
        .unwrap();
    assert_eq!(j.fees_reserved_or_paid, 5000);
    assert_eq!(j.creation_starts_ms.len(), 1);
    assert!(j
        .reserve(&settings, pending.clone(), 1001, Some(1))
        .is_err());
    j.pending = None;
    assert!(j
        .reserve(&settings, pending.clone(), 1001, Some(1))
        .is_err());
    // Refund of occupied rent does not refund the rolling creation count.
    assert!(j.reserve(&settings, pending.clone(), 1001, None).is_err());
    settings.creation_limit = 2;
    settings.rent_limit = 1;
    assert!(j.reserve(&settings, pending, 1001, None).is_err());
}

#[tokio::test]
async fn restart_keeps_pending_reservations_and_rejects_another_signer() {
    let settings = config();
    let mut j = journal();
    let key = key(1);
    j.records.push(Record {
        key,
        ownership: Ownership::LegacyUnverified,
        lamports: None,
        protected: true,
        last_used_ms: 0,
    });
    j.pending = Some(Pending {
        key,
        kind: OperationKind::Create,
        signature: Signature::from([1; 64]).to_string(),
        fee_reserved: 5000,
        rent_reserved: 2_000_000,
        valid_until_height: 200,
    });
    j.fees_reserved_or_paid = 5000;
    j.save(&settings.state_file).await.unwrap();
    let loaded = Journal::load(&settings, j.genesis.clone(), j.signer.clone())
        .await
        .unwrap();
    assert!(loaded.pending.is_some());
    assert_eq!(loaded.fees_reserved_or_paid, 5000);
    assert!(loaded.records[0].protected);
    assert!(
        Journal::load(&settings, j.genesis.clone(), "another-signer".into())
            .await
            .is_err()
    );
    assert!(Journal::load(&settings, "another-chain".into(), j.signer)
        .await
        .is_err());
}

#[test]
fn token_2022_unknown_extensions_and_wrong_close_metadata_are_not_ready() {
    let trader = Pubkey::new_from_array([9; 32]);
    let legacy = key(1).spec(trader);
    let mut account = token(legacy, 0);
    assert!(account.matches_token(legacy));
    account.data[108] = 2;
    assert!(!account.matches_token(legacy));
    let key = WalletKey {
        token_program: "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
            .parse()
            .unwrap(),
        ..key(1)
    };
    let spec = key.spec(trader);
    let mut account = token(spec, 0);
    account.data.resize(170, 0);
    account.data[165] = 2;
    account.data[166..168].copy_from_slice(&7_u16.to_le_bytes());
    assert!(account.matches_token(spec));
    account.data[166..168].copy_from_slice(&2_u16.to_le_bytes());
    assert!(!account.matches_token(spec));
}

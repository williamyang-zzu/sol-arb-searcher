//! Deterministic query-only pressure fixtures; no real endpoints or wallets.
use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use tokio::sync::Mutex;

#[derive(Clone)]
struct MockRpc {
    signatures: Arc<Vec<String>>,
    active: Arc<AtomicUsize>,
    high: Arc<AtomicUsize>,
    blocks: Arc<AtomicUsize>,
    starts: Arc<Mutex<Vec<tokio::time::Instant>>>,
}

#[derive(Clone)]
struct FaultRpc {
    inner: MockRpc,
    failures: Arc<AtomicUsize>,
    retry_allowed: Arc<AtomicBool>,
}

impl CollectionRpc for FaultRpc {
    async fn current_block_height(&self) -> Result<u64> {
        self.inner.current_block_height().await
    }
    async fn signature_outcomes(&self, signatures: &[Signature]) -> Result<Vec<SignatureOutcome>> {
        self.inner.signature_outcomes(signatures).await
    }
    async fn landed_transaction(&self, signature: &Signature) -> Result<Option<LandedTransaction>> {
        if signature.to_string() == self.inner.signatures[0] {
            self.failures.fetch_add(1, Ordering::SeqCst);
            if !self.retry_allowed.load(Ordering::SeqCst) {
                return Err(anyhow::anyhow!("RPC rate limited (429)"));
            }
        }
        self.inner.landed_transaction(signature).await
    }
    async fn block_signatures(&self, _: u64) -> Result<Vec<String>> {
        Err(anyhow::anyhow!("RPC server unavailable"))
    }
}

#[tokio::test]
async fn rate_limited_metadata_retries_without_blocking_other_details_or_financial_report() {
    let path = std::env::temp_dir().join(format!(
        "arb-monitor-faults-{}-{}.sqlite3",
        std::process::id(),
        unix_ms()
    ));
    store::initialize(&path, 14).unwrap();
    let writer = store::spawn_writer(path.clone(), 64).unwrap();
    let signatures = vec![
        Signature::from([12; 64]).to_string(),
        Signature::from([13; 64]).to_string(),
    ];
    let rpc = FaultRpc {
        inner: MockRpc {
            signatures: Arc::new(signatures.clone()),
            active: Arc::default(),
            high: Arc::default(),
            blocks: Arc::default(),
            starts: Arc::default(),
        },
        failures: Arc::default(),
        retry_allowed: Arc::default(),
    };
    for (i, signature) in signatures.iter().enumerate() {
        let mut payload = MonitorEventPayload::new(MonitorStage::BroadcastSubmitted);
        payload.signature = Some(signature.clone());
        payload.last_valid_block_height = Some(1000);
        store::persist(
            &writer,
            MonitorEvent {
                schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
                producer: MonitorProducer::ExecutorClient,
                boot_id: [8; 16],
                sequence: u64::try_from(i + 1).unwrap(),
                observed_at_unix_ms: unix_ms(),
                payload,
            },
        )
        .await
        .unwrap();
    }
    let task = tokio::spawn(run(
        path.clone(),
        writer.clone(),
        rpc.clone(),
        Duration::from_millis(100),
        8,
        20,
        Duration::from_millis(100),
    ));
    // Hold the fault until terminal persistence and the other signature's
    // details are observed. A fixed sleep races SQLite under workspace load.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let report = crate::smoke_report::snapshot(&path, &signatures).unwrap();
        if report["reverted"] == 2
            && report["missing_details"] == 1
            && rpc.failures.load(Ordering::SeqCst) > 0
        {
            assert!(report["total_fee_lamports"].is_null());
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "status and other details must persist while metadata is rate limited"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    rpc.retry_allowed.store(true, Ordering::SeqCst);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let report = crate::smoke_report::snapshot(&path, &signatures).unwrap();
        if report["complete"] == true {
            assert_eq!(report["total_fee_lamports"], 10000);
            assert_eq!(
                report["missing_indexes"], 2,
                "index failure must not block financial completeness"
            );
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "metadata retry did not recover"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(rpc.failures.load(Ordering::SeqCst) >= 2);
    task.abort();
    drop(writer);
    let _ = std::fs::remove_file(path);
}

impl MockRpc {
    async fn delay(&self) {
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.high.fetch_max(active, Ordering::SeqCst);
        self.starts.lock().await.push(tokio::time::Instant::now());
        tokio::time::sleep(Duration::from_millis(40)).await;
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

impl CollectionRpc for MockRpc {
    async fn current_block_height(&self) -> Result<u64> {
        self.delay().await;
        Ok(1)
    }
    async fn signature_outcomes(&self, signatures: &[Signature]) -> Result<Vec<SignatureOutcome>> {
        self.delay().await;
        Ok(signatures
            .iter()
            .map(|_| {
                SignatureOutcome::Failed("{\"InstructionError\":[2,{\"Custom\":6017}]}".to_owned())
            })
            .collect())
    }
    async fn landed_transaction(&self, _: &Signature) -> Result<Option<LandedTransaction>> {
        self.delay().await;
        Ok(Some(LandedTransaction {
            landed_slot: 100,
            succeeded: false,
            units_consumed: Some(60_000),
            fee_lamports: Some(5000),
            paid_tip_lamports: Some(0),
            gross_wsol_delta_lamports: Some(0),
            net_wsol_delta_after_tx_fee_lamports: Some(-5000),
            net_wsol_delta_after_all_fees_lamports: Some(-5000),
            program_error: Some("{\"InstructionError\":[2,{\"Custom\":6017}]}".to_owned()),
        }))
    }
    async fn block_signatures(&self, _: u64) -> Result<Vec<String>> {
        self.blocks.fetch_add(1, Ordering::SeqCst);
        self.delay().await;
        Ok((*self.signatures).clone())
    }
}

#[tokio::test]
async fn four_thousand_attempts_at_ten_tps_drain_with_bounded_parallel_queries() {
    let path = std::env::temp_dir().join(format!(
        "arb-monitor-pressure-{}-{}.sqlite3",
        std::process::id(),
        unix_ms()
    ));
    store::initialize(&path, 14).unwrap();
    let writer = store::spawn_writer(path.clone(), 8192).unwrap();
    let signatures: Vec<_> = (0_u32..4000)
        .map(|i| {
            let mut bytes = [1; 64];
            bytes[..4].copy_from_slice(&i.to_le_bytes());
            Signature::from(bytes).to_string()
        })
        .collect();
    let rpc = MockRpc {
        signatures: Arc::new(signatures.clone()),
        active: Arc::default(),
        high: Arc::default(),
        blocks: Arc::default(),
        starts: Arc::default(),
    };
    // Tenfold time compression: 100 inputs/s, 40ms mock RTT and 200 queries/s.
    // Real timers and the SQLite writer must share one clock.
    let collector = tokio::spawn(run(
        path.clone(),
        writer.clone(),
        rpc.clone(),
        Duration::from_millis(50),
        8,
        200,
        Duration::from_secs(5),
    ));
    let began = tokio::time::Instant::now();
    for (i, signature) in signatures.iter().enumerate() {
        let mut payload = MonitorEventPayload::new(MonitorStage::BroadcastSubmitted);
        payload.signature = Some(signature.clone());
        payload.last_valid_block_height = Some(1000);
        store::persist(
            &writer,
            MonitorEvent {
                schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
                producer: MonitorProducer::ExecutorClient,
                boot_id: [7; 16],
                sequence: u64::try_from(i + 1).unwrap(),
                observed_at_unix_ms: unix_ms(),
                payload,
            },
        )
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut report = serde_json::Value::Null;
    for step in 0..9000 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        if step % 50 == 0 {
            let copy = path.clone();
            let ready=tokio::task::spawn_blocking(move|| {
                let connection=rusqlite::Connection::open(copy).unwrap();
                connection.query_row("SELECT COUNT(*) FROM attempts WHERE terminal=1 AND details_ready=1 AND index_ready=1",[],|row|row.get::<_,u64>(0)).unwrap()
            }).await.unwrap();
            if ready == 4000 {
                let copy = path.clone();
                let identities = signatures.clone();
                report = tokio::task::spawn_blocking(move || {
                    crate::smoke_report::snapshot(&copy, &identities)
                })
                .await
                .unwrap()
                .unwrap();
                break;
            }
        }
    }
    let elapsed = began.elapsed();
    collector.abort();
    assert_eq!(
        report["complete"], true,
        "pressure collection did not finish within bounded drain"
    );
    assert_eq!(report["reverted"], 4000);
    assert_eq!(report["total_fee_lamports"], 20_000_000);
    assert_eq!(report["missing_indexes"], 0);
    assert!(rpc.high.load(Ordering::SeqCst) <= 8);
    assert_eq!(
        rpc.blocks.load(Ordering::SeqCst),
        1,
        "one shared slot must be queried once"
    );
    let starts = rpc.starts.lock().await;
    let minimum_spacing = starts.windows(2).map(|p| p[1] - p[0]).min();
    assert!(
        starts
            .windows(2)
            .all(|p| p[1] - p[0] >= Duration::from_millis(5)),
        "minimum observed query-start spacing: {minimum_spacing:?}"
    );
    println!("monitor_pressure attempts=4000 time_compression=10 physical_input_interval_ms=10 physical_query_delay_ms=40 physical_query_budget_rps=200 physical_elapsed_ms={} max_in_flight={} block_queries={}",elapsed.as_millis(),rpc.high.load(Ordering::SeqCst),rpc.blocks.load(Ordering::SeqCst));
    drop(starts);
    drop(writer);
    let _ = std::fs::remove_file(path);
}

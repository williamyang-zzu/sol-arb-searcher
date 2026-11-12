use std::{
    collections::BTreeSet,
    env,
    path::Path,
    str::FromStr,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Context, Result};
use arb_candidate_feed::{
    pb::candidate_feed_server::CandidateFeedServer, server::CandidateFeedService,
};
use arb_contracts::{Address, CandidateUpdate, ExecutionMode, ExecutionProfileId};
use arb_contracts::{
    ExecutionTrigger, TriggerEnvelope, TriggerVenue, CURRENT_TRIGGER_SCHEMA_VERSION,
};
use arb_executor_program_client::{
    accounts::{ExecutorAccounts, ProgramIds},
    instruction::{DynamicExecutionArgs, ExecutionArgs, FixedExecutionArgs},
};
use arb_protocol_adapters::{meteora, pump, token, AccountSnapshot};
use arb_trigger_feed::{pb::trigger_feed_server::TriggerFeedServer, server::TriggerFeedService};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use sol_arb_executor_client::{
    account_preparer::{self, AccountPreparer, AtaBackend, AtaSpec, RpcAtaBackend},
    broadcaster::RpcTransport,
    burst_controller::{BurstAction, BurstController, OfferOutcome},
    config::BurstPolicy,
    intake::CandidateIntake,
    signer::SigningKey,
    transaction_builder::{build_and_sign, EnvelopeConfig, SubmissionNonce},
    trigger_intake::TriggerIntake,
    trigger_queue::TriggerQueue,
};
use sol_arb_searcher::{
    candidate::RankedCandidateSet,
    material_event::{MaterialEventDetector, MaterialEventPolicy},
    opportunity::{OpportunityPolicy, OpportunitySelectionPolicy},
    pool_registry::{PoolRegistry, RegistryHealth, SwapObservationResult},
    publisher::CandidatePublisher,
    swap_observation::{SwapEventId, SwapObservation},
};
use solana_pubkey::Pubkey;
use tokio::{
    net::TcpListener,
    sync::{broadcast, watch},
};
use tokio_stream::wrappers::TcpListenerStream;
use tonic::transport::Server;

const DEFAULT_CU_LIMIT: u32 = 300_000;
const MAX_TEST_CU_LIMIT: u32 = 350_000;

fn configured_cu_limit() -> Result<u32> {
    let value = env::var("SURFPOOL_E2E_CU_LIMIT")
        .unwrap_or_else(|_| DEFAULT_CU_LIMIT.to_string())
        .parse::<u32>()
        .context("SURFPOOL_E2E_CU_LIMIT must be an unsigned integer")?;
    if !(DEFAULT_CU_LIMIT..=MAX_TEST_CU_LIMIT).contains(&value) {
        bail!("SURFPOOL_E2E_CU_LIMIT must be between {DEFAULT_CU_LIMIT} and {MAX_TEST_CU_LIMIT}");
    }
    Ok(value)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeFixture {
    rpc_url: String,
    wallet_path: String,
    lookup_table: String,
    target_mint: String,
    target_token_program: String,
    pump_pool: AccountFixture,
    pump_global: AccountFixture,
    meteora_pair: AccountFixture,
    meteora_bin_arrays: Vec<AccountFixture>,
    meteora_bitmap_extension: Option<AccountFixture>,
    execution_mode: String,
    amount_selection_mode: String,
    expected_first_program: String,
    wsol_amount_in: u64,
    min_wsol_amount_in: u64,
    max_wsol_amount_in: u64,
    min_profit_lamports: u64,
    legacy_ata_probe_mint: String,
    token2022_ata_probe_mint: String,
    ata_state_path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountFixture {
    address: String,
    owner: String,
    slot: u64,
    data_base64: String,
}

impl AccountFixture {
    fn snapshot(&self, sequence: u64) -> Result<AccountSnapshot> {
        Ok(AccountSnapshot {
            address: self.address.parse()?,
            owner: self.owner.parse()?,
            slot: self.slot,
            local_sequence: sequence,
            data: STANDARD
                .decode(&self.data_base64)
                .context("fixture account data is not valid base64")?,
        })
    }
}

#[tokio::test]
#[ignore = "started only by tests/surfpool/run.ts"]
#[allow(clippy::too_many_lines)] // Keep success and atomic tip rollback assertions together.
async fn real_protocol_candidate_to_atomic_execution() -> Result<()> {
    let fixture = load_runtime_fixture()?;
    ensure_loopback_rpc(&fixture.rpc_url)?;

    let candidate = candidate_feed_round_trip(candidate_from_fixture(&fixture)?).await?;

    let signer = SigningKey::from_file(Path::new(&fixture.wallet_path))?;
    let transport = RpcTransport::new(fixture.rpc_url.clone(), Duration::from_secs(30))?;
    let lookup_table = transport
        .load_lookup_table(Pubkey::from_str(&fixture.lookup_table)?)
        .await?;
    let blockhash = transport.latest_blockhash().await?;
    let mode = execution_mode(&fixture.execution_mode)?;
    let accounts = ExecutorAccounts::derive(signer.pubkey(), &candidate, &ProgramIds::default());
    let initial_wsol = token_balance(&fixture.rpc_url, accounts.user_wsol).await?;
    let initial_target = token_balance(&fixture.rpc_url, accounts.user_target).await?;
    let initial_tip_balance = if let Some(tip) = surfpool_tip() {
        Some(native_balance(&fixture.rpc_url, tip.recipient).await?)
    } else {
        None
    };
    let prepared = build_and_sign(
        candidate.clone(),
        mode,
        execution_args(&fixture)?,
        EnvelopeConfig {
            compute_unit_limit: configured_cu_limit()?,
            compute_unit_price_micro_lamports: 300,
            submission_nonce: SubmissionNonce::new(1),
            sender_tip: surfpool_tip(),
        },
        &lookup_table,
        &blockhash,
        &signer,
    )?;
    let signature = transport.broadcast(&prepared).await?;
    let transaction = wait_for_transaction(&fixture.rpc_url, &signature).await?;
    let meta = &transaction["meta"];
    if !meta["err"].is_null() {
        bail!("Surfpool transaction reverted");
    }
    let logs = meta["logMessages"]
        .as_array()
        .context("Surfpool transaction logs are missing")?;
    let first_program = Pubkey::from_str(&fixture.expected_first_program)?;
    assert_cpi_order(logs, first_program)?;
    let consumed = meta["computeUnitsConsumed"]
        .as_u64()
        .context("Surfpool transaction CU value is missing")?;
    if consumed == 0 || consumed > u64::from(configured_cu_limit()?) {
        bail!("Surfpool transaction exceeded the CU acceptance range");
    }
    let final_wsol = token_balance(&fixture.rpc_url, accounts.user_wsol).await?;
    let final_target = token_balance(&fixture.rpc_url, accounts.user_target).await?;
    let required_wsol = initial_wsol
        .checked_add(fixture.min_profit_lamports)
        .context("minimum-profit assertion overflowed")?;
    if final_wsol < required_wsol {
        bail!("Surfpool success path did not preserve the minimum gross profit");
    }
    if final_target != initial_target {
        bail!("Surfpool success path left a target-token residue");
    }
    let gross_profit_lamports = final_wsol
        .checked_sub(initial_wsol)
        .context("Surfpool gross-profit reporting underflowed")?;
    if let (Some(tip), Some(before)) = (surfpool_tip(), initial_tip_balance) {
        let after = native_balance(&fixture.rpc_url, tip.recipient).await?;
        if after.checked_sub(before) != Some(tip.lamports) {
            bail!("successful Surfpool tip transfer mismatch");
        }
        let landed = transport
            .landed_transaction(&prepared.signature)
            .await?
            .context("local landed metadata missing")?;
        if landed.paid_tip_lamports != Some(tip.lamports) {
            bail!("successful tip metadata mismatch");
        }
        let mut rejected_args = execution_args(&fixture)?;
        match &mut rejected_args {
            ExecutionArgs::Fixed(args) => args.min_profit_lamports = 1_000_000_000,
            ExecutionArgs::Dynamic(args) => args.min_profit_lamports = 1_000_000_000,
        }
        let rejected = build_and_sign(
            candidate,
            mode,
            rejected_args,
            EnvelopeConfig {
                compute_unit_limit: configured_cu_limit()?,
                compute_unit_price_micro_lamports: 300,
                submission_nonce: SubmissionNonce::new(999),
                sender_tip: Some(tip),
            },
            &lookup_table,
            &transport.latest_blockhash().await?,
            &signer,
        )?;
        let simulation = transport.simulate(&rejected).await?;
        if simulation.program_error.is_none() {
            bail!("rejection fixture unexpectedly profitable");
        }
        let rejected_signature = transport.broadcast(&rejected).await?;
        let rejection = wait_for_transaction(&fixture.rpc_url, &rejected_signature).await?;
        if rejection["meta"]["err"].is_null() {
            bail!("local rejection fixture unexpectedly succeeded");
        }
        if native_balance(&fixture.rpc_url, tip.recipient).await? != after
            || token_balance(&fixture.rpc_url, accounts.user_wsol).await? != final_wsol
            || token_balance(&fixture.rpc_url, accounts.user_target).await? != final_target
        {
            bail!("failed local transaction did not atomically roll back token and tip changes");
        }
        let reverted = transport
            .landed_transaction(&rejected.signature)
            .await?
            .context("local rejection metadata missing")?;
        if reverted.paid_tip_lamports != Some(0) || reverted.fee_lamports.is_none_or(|fee| fee == 0)
        {
            bail!("local rollback fee/tip accounting mismatch");
        }
        println!("surfpool_sender_tip_result paid_on_success={} rollback_tip=0 net_after_all_fees_lamports={:?}",tip.lamports,landed.net_wsol_delta_after_all_fees_lamports);
    }
    println!(
        "surfpool_e2e_result signature={signature} execution_mode={} first_program={} cu_consumed={consumed} gross_profit_lamports={gross_profit_lamports}",
        fixture.execution_mode, fixture.expected_first_program,
    );
    Ok(())
}

#[tokio::test]
#[ignore = "started only by tests/surfpool/run.ts"]
async fn missing_ata_preparation_to_simulation() -> Result<()> {
    let fixture = load_runtime_fixture()?;
    ensure_loopback_rpc(&fixture.rpc_url)?;
    let candidate = candidate_feed_round_trip(candidate_from_fixture(&fixture)?).await?;
    let signer = Arc::new(SigningKey::from_file(Path::new(&fixture.wallet_path))?);
    let transport = RpcTransport::new(fixture.rpc_url.clone(), Duration::from_secs(30))?;
    let backend = RpcAtaBackend::new(
        transport.clone(),
        signer.clone(),
        Duration::from_secs(5),
        3,
        Duration::from_millis(25),
    );
    assert_supported_ata_programs(&backend, &fixture).await?;

    let accounts = ExecutorAccounts::derive(signer.pubkey(), &candidate, &ProgramIds::default());
    if transport
        .token_account(accounts.user_target)
        .await?
        .is_some()
    {
        bail!("target ATA must be absent before account preparation");
    }
    let ready = prepare_candidate(&fixture, candidate.clone(), &signer, backend).await?;
    validate_prepared_target(&transport, &signer, &accounts).await?;
    let consumed = simulate_ready_candidate(&fixture, ready, &signer, &transport, 2).await?;
    println!("surfpool_ata_preparation_result ready=true simulation=true cu_consumed={consumed}");
    Ok(())
}

#[tokio::test]
#[ignore = "started only by tests/surfpool/run.ts"]
#[allow(clippy::too_many_lines)] // Keep the full gated boundary visible in one test.
async fn material_event_to_trigger_feed_simulation() -> Result<()> {
    let fixture = load_runtime_fixture()?;
    ensure_loopback_rpc(&fixture.rpc_url)?;
    let (mut registry, target_mint, _) = registry_from_fixture(&fixture)?;
    let candidate = candidate_from_registry(&registry)?;
    let pump_pool: Address = fixture.pump_pool.address.parse()?;
    let observed_slot = registry.latest_slot();
    let now = Instant::now();
    let policy = MaterialEventPolicy {
        minimum_quote_lamports: 50_000_000,
        minimum_price_move_bps: 700,
    };
    let pump_baseline = deterministic_pump_observation(
        pump_pool,
        observed_slot,
        now,
        "surfpool-material-baseline",
        1_000,
    );
    let pump_trigger = deterministic_pump_observation(
        pump_pool,
        observed_slot,
        now + Duration::from_millis(1),
        "surfpool-material-trigger",
        50_000,
    );

    let mut detector = MaterialEventDetector::default();
    if detector
        .observe(target_mint, &pump_baseline, None, 1, policy)
        .is_some()
    {
        bail!("Material Event baseline unexpectedly produced a trigger");
    }
    if registry.observe_swap(pump_baseline) != SwapObservationResult::Mapped(target_mint) {
        bail!("deterministic Pump observation did not map to the public fixture");
    }
    let signal = detector
        .observe(target_mint, &pump_trigger, None, 2, policy)
        .context("deterministic material Swap did not produce a signal")?;
    if registry.observe_swap(pump_trigger) != SwapObservationResult::Mapped(target_mint) {
        bail!("deterministic trigger observation did not map to the public fixture");
    }
    let selection = registry
        .evaluate_material_route_for_event(target_mint, signal.trigger_venue, signal.trigger_pool)
        .selection
        .context("deterministic material event failed structural route selection")?;
    if selection.key != candidate.key {
        bail!("Material Event selected an invalid Surfpool route");
    }
    let valid_until_slot = candidate.valid_until_slot;
    let trigger = ExecutionTrigger {
        reason: arb_contracts::TriggerReason::PriceMovement,
        evidence: arb_contracts::TriggerEvidence::Executed,
        trigger_id: signal.trigger_id,
        execution_profile_id: ExecutionProfileId(1),
        trigger_venue: TriggerVenue::Pump,
        trigger_slot: signal.trigger_slot,
        observed_at_unix_ms: signal.observed_at_unix_ms,
        trigger_signature: signal.trigger_signature,
        trigger_trade_quote_lamports: signal.trigger_trade_quote_lamports,
        trigger_price_move_bps: signal.price_move_bps,
        observed_route: None,
        valid_until_slot,
        candidate,
    };
    trigger.validate(observed_slot)?;
    let accepted = trigger_feed_round_trip(TriggerEnvelope {
        target_failed: false,
        schema_version: CURRENT_TRIGGER_SCHEMA_VERSION,
        stream_epoch: 1,
        sequence: 1,
        trigger,
    })
    .await?;
    let signer = SigningKey::from_file(Path::new(&fixture.wallet_path))?;
    let transport = RpcTransport::new(fixture.rpc_url.clone(), Duration::from_secs(30))?;
    let burst_now = tokio::time::Instant::now();
    let burst_policy = BurstPolicy {
        duration: Duration::from_secs(20),
        max_transactions: 20,
        activation_max_age: Duration::from_secs(2),
        preempt_price_move_margin_bps: 200,
    };
    let mut controller = BurstController::new(burst_policy, Duration::from_secs(1));
    if controller.offer_ready(accepted, burst_now, 2, observed_slot) != OfferOutcome::Started {
        bail!("deterministic Material Event did not activate a burst");
    }
    let BurstAction::Send { trigger: first, .. } = controller.poll(burst_now, 2, observed_slot)
    else {
        bail!("deterministic burst did not schedule its immediate attempt");
    };
    let trigger_id = first.trigger_id;
    let first_consumed =
        simulate_ready_candidate(&fixture, first.candidate, &signer, &transport, 2).await?;
    controller.mark_submitted(trigger_id);
    let BurstAction::Send {
        trigger: second,
        send_index: 2,
        ..
    } = controller.poll(burst_now + Duration::from_secs(1), 1_002, observed_slot)
    else {
        bail!("deterministic burst did not schedule the second absolute tick");
    };
    let second_consumed =
        simulate_ready_candidate(&fixture, second.candidate, &signer, &transport, 3).await?;
    println!(
        "surfpool_material_event_result signal=true route=true trigger_feed=true burst=true simulations=2 first_cu={first_consumed} second_cu={second_consumed}"
    );
    Ok(())
}

fn deterministic_pump_observation(
    pool: Address,
    slot: u64,
    observed_at: Instant,
    signature: &str,
    trade_base_amount: u64,
) -> SwapObservation {
    SwapObservation::Pump {
        slot,
        ingress_observed_at: observed_at,
        id: SwapEventId {
            signature: signature.to_owned(),
            transaction_index: 0,
            event_ordinal: 0,
        },
        pool,
        kind: pump::PumpSwapKind::Buy,
        base_amount: trade_base_amount,
        quote_amount: 100_000_000,
        pool_quote_reserve_delta: trade_base_amount,
        pool_base_token_reserves: 1_000_000,
        pool_quote_token_reserves: 1_000_000 + trade_base_amount,
        virtual_quote_reserves: Some(0),
    }
}

async fn trigger_feed_round_trip(envelope: TriggerEnvelope) -> Result<ExecutionTrigger> {
    let (sender, _) = broadcast::channel(8);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let service = TriggerFeedService::new(sender.clone(), ExecutionProfileId(1));
    let server = tokio::spawn(async move {
        Server::builder()
            .add_service(TriggerFeedServer::new(service))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await
    });
    let queue = TriggerQueue::new(2);
    let intake = TriggerIntake::new(format!("http://{address}"), ExecutionProfileId(1));
    let consumer = tokio::spawn(intake.run(queue.clone()));
    tokio::time::timeout(Duration::from_secs(2), async {
        while sender.receiver_count() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .context("trigger feed subscriber did not connect")?;
    sender
        .send(envelope.clone())
        .map_err(|_| anyhow!("trigger feed rejected the deterministic envelope"))?;
    sender
        .send(envelope)
        .map_err(|_| anyhow!("trigger feed rejected the duplicate envelope"))?;
    let accepted = tokio::time::timeout(Duration::from_secs(2), queue.pop())
        .await
        .context("trigger feed round-trip timed out")?;
    if tokio::time::timeout(Duration::from_millis(100), queue.pop())
        .await
        .is_ok()
    {
        bail!("duplicate TriggerEnvelope produced a second execution attempt");
    }
    consumer.abort();
    server.abort();
    Ok(accepted)
}

async fn assert_supported_ata_programs(
    backend: &RpcAtaBackend,
    fixture: &RuntimeFixture,
) -> Result<()> {
    assert_real_ata_creation(
        backend,
        fixture.legacy_ata_probe_mint.parse()?,
        ProgramIds::default().token_program,
    )
    .await?;
    assert_real_ata_creation(
        backend,
        fixture.token2022_ata_probe_mint.parse()?,
        Pubkey::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")?,
    )
    .await
}

async fn prepare_candidate(
    fixture: &RuntimeFixture,
    candidate: CandidateUpdate,
    signer: &Arc<SigningKey>,
    backend: RpcAtaBackend,
) -> Result<CandidateUpdate> {
    let preparer = AccountPreparer::load(
        backend,
        signer.pubkey(),
        50,
        Duration::from_secs(300),
        fixture.ata_state_path.clone().into(),
    )
    .await?;
    let (candidate_sender, candidate_receiver) = watch::channel(None);
    let (ready_sender, mut ready_receiver) = watch::channel(None);
    let worker = tokio::spawn(account_preparer::run(
        candidate_receiver,
        ready_sender,
        preparer,
    ));
    candidate_sender.send_replace(Some(candidate.clone()));
    let ready = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            ready_receiver.changed().await?;
            if let Some(candidate) = ready_receiver.borrow().clone() {
                return Ok::<CandidateUpdate, watch::error::RecvError>(candidate);
            }
        }
    })
    .await
    .context("ATA preparation did not publish a ready candidate")??;
    worker.abort();
    if ready.candidate_id != candidate.candidate_id
        || ready.candidate_version != candidate.candidate_version
    {
        bail!("ATA preparation published a different candidate");
    }
    Ok(ready)
}

async fn validate_prepared_target(
    transport: &RpcTransport,
    signer: &SigningKey,
    accounts: &ExecutorAccounts,
) -> Result<()> {
    let target = transport
        .token_account(accounts.user_target)
        .await?
        .context("target ATA is missing after preparation")?;
    if target.mint != accounts.target_mint
        || target.authority != signer.pubkey()
        || target.program_owner != accounts.target_token_program
        || target.state != 1
    {
        bail!("prepared target ATA metadata is incompatible");
    }
    Ok(())
}

async fn simulate_ready_candidate(
    fixture: &RuntimeFixture,
    ready: CandidateUpdate,
    signer: &SigningKey,
    transport: &RpcTransport,
    submission_nonce: u64,
) -> Result<u64> {
    let lookup_table = transport
        .load_lookup_table(Pubkey::from_str(&fixture.lookup_table)?)
        .await?;
    let blockhash = transport.latest_blockhash().await?;
    let route_transaction = build_and_sign(
        ready,
        execution_mode(&fixture.execution_mode)?,
        execution_args(fixture)?,
        EnvelopeConfig {
            compute_unit_limit: configured_cu_limit()?,
            compute_unit_price_micro_lamports: 300,
            submission_nonce: SubmissionNonce::new(u128::from(submission_nonce)),
            sender_tip: surfpool_tip(),
        },
        &lookup_table,
        &blockhash,
        signer,
    )?;
    let simulation = transport.simulate(&route_transaction).await?;
    if let Some(program_error) = simulation.program_error {
        bail!(
            "prepared-candidate Surfpool simulation reverted: {program_error}; cu_consumed={:?}",
            simulation.units_consumed,
        );
    }
    let consumed = simulation
        .units_consumed
        .context("prepared-candidate simulation CU value is missing")?;
    if consumed == 0 || consumed > u64::from(configured_cu_limit()?) {
        bail!("prepared-candidate simulation exceeded the CU acceptance range");
    }
    Ok(consumed)
}

fn load_runtime_fixture() -> Result<RuntimeFixture> {
    if env::var("SURFPOOL_E2E_CHILD_GATE").as_deref() != Ok("isolated-local-surfnet") {
        bail!("Surfpool E2E child gate is not enabled");
    }
    let fixture_path = env::var("SURFPOOL_E2E_RUNTIME_FIXTURE")
        .context("missing ephemeral Surfpool runtime fixture")?;
    serde_json::from_slice(
        &std::fs::read(fixture_path).context("failed to read ephemeral runtime fixture")?,
    )
    .map_err(Into::into)
}

async fn assert_real_ata_creation(
    backend: &RpcAtaBackend,
    mint: Pubkey,
    token_program: Pubkey,
) -> Result<()> {
    let authority = Pubkey::new_unique();
    let ids = ProgramIds::default();
    let address = Pubkey::find_program_address(
        &[authority.as_ref(), token_program.as_ref(), mint.as_ref()],
        &ids.associated_token_program,
    )
    .0;
    let spec = AtaSpec {
        address,
        authority,
        mint,
        token_program,
    };
    if backend.token_account(address).await?.is_some() {
        bail!("ATA probe must begin absent");
    }
    backend.create_idempotent(spec).await?;
    let snapshot = backend
        .token_account(address)
        .await?
        .context("ATA probe account was not created")?;
    if snapshot.program_owner != token_program
        || snapshot.mint != mint
        || snapshot.authority != authority
        || snapshot.state != 1
    {
        bail!("ATA probe account metadata is incompatible");
    }
    Ok(())
}

async fn candidate_feed_round_trip(candidate: CandidateUpdate) -> Result<CandidateUpdate> {
    let (mut publisher, feed_receiver) = CandidatePublisher::new(1);
    // Isolated fixture evidence, not a production freshness bypass.
    publisher.refresh_health(arb_contracts::SourceHealth {
        ready: true,
        observed_slot: candidate.snapshot.source_slot,
    });
    publisher.set(vec![candidate]);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let service = CandidateFeedService::new(feed_receiver, ExecutionProfileId(1));
    let server = tokio::spawn(async move {
        Server::builder()
            .add_service(CandidateFeedServer::new(service))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await
    });
    let (sender, mut receiver) = watch::channel(Vec::new());
    let intake = CandidateIntake::new(format!("http://{address}"), ExecutionProfileId(1));
    let consumer = tokio::spawn(intake.run(sender));
    let accepted_candidate = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            receiver.changed().await?;
            if let Some(candidate) = receiver.borrow().first().cloned() {
                return Ok::<CandidateUpdate, watch::error::RecvError>(candidate);
            }
        }
    })
    .await
    .context("candidate feed round-trip timed out")??;
    consumer.abort();
    server.abort();
    Ok(accepted_candidate)
}

fn candidate_from_fixture(fixture: &RuntimeFixture) -> Result<CandidateUpdate> {
    let (registry, _, _) = registry_from_fixture(fixture)?;
    let candidate = candidate_from_registry(&registry)?;
    if candidate.key.pump_pool != fixture.pump_pool.address.parse()?
        || candidate.key.meteora_pool != fixture.meteora_pair.address.parse()?
    {
        bail!("Searcher selected a market other than the isolated fixture");
    }
    Ok(candidate)
}

fn registry_from_fixture(fixture: &RuntimeFixture) -> Result<(PoolRegistry, Address, bool)> {
    let target_mint: Address = fixture.target_mint.parse()?;
    let target_token_program: Address = fixture.target_token_program.parse()?;
    token::classify_owner(target_token_program)?;
    let pump_pool = pump::parse_pool(&fixture.pump_pool.snapshot(1)?)?;
    let pump_global = pump::parse_global_config(&fixture.pump_global.snapshot(2)?)?;
    let meteora_pair = meteora::parse_pair(&fixture.meteora_pair.snapshot(3)?)?;
    let wsol: Address = "So11111111111111111111111111111111111111112".parse()?;
    if pump_pool.base_mint != target_mint || pump_pool.quote_mint != wsol {
        bail!("Pump fixture mint relationship is invalid");
    }
    if !((meteora_pair.token_x_mint == target_mint && meteora_pair.token_y_mint == wsol)
        || (meteora_pair.token_y_mint == target_mint && meteora_pair.token_x_mint == wsol))
    {
        bail!("Meteora fixture mint relationship is invalid");
    }
    let target_is_x = meteora_pair.token_x_mint == target_mint;

    let mut registry = PoolRegistry::default();
    registry.set_health(RegistryHealth::Synced);
    registry.set_token_program(target_mint, target_token_program);
    registry.set_pump_global(pump_global);
    registry.upsert_pump(pump_pool, 1);
    registry.upsert_meteora(meteora_pair, 1);
    for (index, account) in fixture.meteora_bin_arrays.iter().enumerate() {
        let sequence = u64::try_from(index)?.saturating_add(4);
        registry.upsert_bin_array(meteora::parse_bin_array(&account.snapshot(sequence)?)?);
    }
    if let Some(account) = &fixture.meteora_bitmap_extension {
        registry.upsert_bitmap_extension(meteora::parse_bitmap_extension(
            &account.snapshot(u64::MAX)?,
        )?);
    }
    Ok((registry, target_mint, target_is_x))
}

fn candidate_from_registry(registry: &PoolRegistry) -> Result<CandidateUpdate> {
    let observed_slot = registry.latest_slot();
    let mut ranked = RankedCandidateSet::new(
        ExecutionProfileId(1),
        10_000,
        20_000,
        BTreeSet::new(),
        OpportunitySelectionPolicy {
            tracker: OpportunityPolicy::default(),
            minimum_pump_trades_10s: 0,
            minimum_pump_trades_60s: 0,
            maximum_pump_last_trade_age: Duration::from_secs(1),
            candidate_hold_duration: Duration::from_secs(1),
            minimum_opportunity_starts_60s: 0,
            minimum_average_started_duration: Duration::ZERO,
        },
    );
    ranked.replace(registry.candidates());
    ranked
        .best(1, observed_slot)
        .context("Searcher did not produce a candidate from the Surfpool fixture")
}

fn execution_mode(value: &str) -> Result<ExecutionMode> {
    match value {
        "best-direction" => Ok(ExecutionMode::BestDirection),
        "pump-to-meteora" => Ok(ExecutionMode::PumpToMeteora),
        "meteora-to-pump" => Ok(ExecutionMode::MeteoraToPump),
        _ => bail!("unsupported Surfpool execution mode"),
    }
}

fn execution_args(fixture: &RuntimeFixture) -> Result<ExecutionArgs> {
    match fixture.amount_selection_mode.as_str() {
        "fixed" => Ok(ExecutionArgs::Fixed(FixedExecutionArgs {
            wsol_amount_in: fixture.wsol_amount_in,
            min_profit_lamports: fixture.min_profit_lamports,
        })),
        "dynamic" if fixture.execution_mode == "best-direction" => {
            Ok(ExecutionArgs::Dynamic(DynamicExecutionArgs {
                min_wsol_amount_in: fixture.min_wsol_amount_in,
                max_wsol_amount_in: fixture.max_wsol_amount_in,
                min_profit_lamports: fixture.min_profit_lamports,
            }))
        }
        "dynamic" => bail!("dynamic amount selection requires best-direction execution"),
        _ => bail!("unsupported Surfpool amount selection mode"),
    }
}

fn ensure_loopback_rpc(endpoint: &str) -> Result<()> {
    let url = reqwest::Url::parse(endpoint)?;
    if !matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "::1")) {
        bail!("Rust Surfpool E2E child accepts loopback RPC only");
    }
    Ok(())
}

async fn rpc_call(endpoint: &str, method: &'static str, params: Value) -> Result<Value> {
    let response = reqwest::Client::new()
        .post(endpoint)
        .json(&json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params}))
        .send()
        .await
        .with_context(|| format!("{method} transport failed [endpoint redacted]"))?;
    let body: Value = response.json().await?;
    if body.get("error").is_some() {
        bail!("{method} returned a local Surfpool RPC error");
    }
    body.get("result")
        .cloned()
        .ok_or_else(|| anyhow!("{method} response is missing result"))
}

async fn token_balance(endpoint: &str, account: Pubkey) -> Result<u64> {
    let result = rpc_call(
        endpoint,
        "getTokenAccountBalance",
        json!([account.to_string(), {"commitment":"processed"}]),
    )
    .await?;
    result["value"]["amount"]
        .as_str()
        .context("token balance amount is missing")?
        .parse()
        .context("token balance amount is invalid")
}

async fn wait_for_transaction(endpoint: &str, signature: &str) -> Result<Value> {
    for _ in 0..100 {
        let result = rpc_call(
            endpoint,
            "getTransaction",
            json!([signature, {
                "commitment":"confirmed",
                "encoding":"json",
                "maxSupportedTransactionVersion":0
            }]),
        )
        .await?;
        if !result.is_null() {
            return Ok(result);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    bail!("Surfpool transaction did not reach confirmed state")
}

fn assert_cpi_order(logs: &[Value], expected_first: Pubkey) -> Result<()> {
    let ids = ProgramIds::default();
    let pump = format!("Program {} invoke [2]", ids.pump_program);
    let meteora = format!("Program {} invoke [2]", ids.meteora_program);
    let pump_index = logs
        .iter()
        .position(|line| line.as_str().is_some_and(|line| line.contains(&pump)))
        .context("Pump CPI was not invoked")?;
    let meteora_index = logs
        .iter()
        .position(|line| line.as_str().is_some_and(|line| line.contains(&meteora)))
        .context("Meteora CPI was not invoked")?;
    if expected_first == ids.pump_program && pump_index >= meteora_index {
        bail!("Pump CPI was not first");
    }
    if expected_first == ids.meteora_program && meteora_index >= pump_index {
        bail!("Meteora CPI was not first");
    }
    if expected_first != ids.pump_program && expected_first != ids.meteora_program {
        bail!("expected first CPI program is unsupported");
    }
    Ok(())
}

fn surfpool_tip() -> Option<sol_arb_executor_client::sender::SenderTip> {
    (env::var("SURFPOOL_E2E_WITH_SENDER_TIP").as_deref() == Ok("true")).then(|| {
        sol_arb_executor_client::sender::SenderTip {
            recipient: sol_arb_executor_client::sender::TIP_ACCOUNTS[0]
                .parse()
                .expect("pinned public tip account"),
            lamports: 5_000,
        }
    })
}

async fn native_balance(rpc_url: &str, address: Pubkey) -> Result<u64> {
    ensure_loopback_rpc(rpc_url)?;
    let response:Value=reqwest::Client::new().post(rpc_url).json(&json!({"jsonrpc":"2.0","id":1,"method":"getBalance","params":[address.to_string(),{"commitment":"processed"}]}))
        .send().await?.json().await?;
    response["result"]["value"]
        .as_u64()
        .context("local native balance response malformed")
}

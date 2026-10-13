use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    thread,
};

use anyhow::{Context, Result};
use arb_contracts::{MonitorEvent, MonitorProducer};
use rusqlite::{params, Connection, Transaction};
use tokio::sync::{mpsc, oneshot};

const MAX_BATCH: usize = 100;

pub struct WriteRequest {
    pub event: MonitorEvent,
    pub acknowledgement: oneshot::Sender<Result<(), String>>,
}

#[derive(Clone, Debug)]
pub struct PendingAttempt {
    pub trigger_id: Option<arb_contracts::TriggerId>,
    pub attempt_id: Option<arb_contracts::AttemptId>,
    pub candidate_id: Option<arb_contracts::CandidateId>,
    pub target_mint: Option<arb_contracts::Address>,
    pub pump_pool: Option<arb_contracts::Address>,
    pub meteora_pool: Option<arb_contracts::Address>,
    pub signature: String,
    pub last_valid_block_height: u64,
    pub burst_send_index: Option<u32>,
}

#[allow(clippy::too_many_lines)] // Keep the declarative SQLite schema visible in one place.
pub fn initialize(path: &Path, retention_days: u64) -> Result<()> {
    if let Some(parent) = path.parent() {
        let created = !parent.exists();
        fs::create_dir_all(parent).context("failed to create Monitor state directory")?;
        if created {
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .context("failed to secure Monitor state directory")?;
        }
    }
    let connection = open(path)?;
    connection.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA busy_timeout = 5000;
        CREATE TABLE IF NOT EXISTS runs (
            producer TEXT NOT NULL,
            boot_id BLOB NOT NULL,
            first_observed_at_ms INTEGER NOT NULL,
            last_observed_at_ms INTEGER NOT NULL,
            PRIMARY KEY (producer, boot_id)
        );
        CREATE TABLE IF NOT EXISTS events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            schema_version INTEGER NOT NULL,
            producer TEXT NOT NULL,
            boot_id BLOB NOT NULL,
            sequence INTEGER NOT NULL,
            observed_at_ms INTEGER NOT NULL,
            stage TEXT NOT NULL,
            trigger_venue TEXT,
            trigger_pool TEXT,
            trigger_slot INTEGER,
            trigger_signature TEXT,
            trigger_trade_side TEXT,
            trigger_trade_quote_lamports INTEGER,
            trigger_price_move_bps INTEGER,
            route_rejection_reason TEXT,
            trigger_id TEXT,
            attempt_id INTEGER,
            attempt_key TEXT,
            candidate_id TEXT,
            target_mint TEXT,
            pump_pool TEXT,
            meteora_pool TEXT,
            signature TEXT,
            source_slot INTEGER,
            valid_until_slot INTEGER,
            blockhash_context_slot INTEGER,
            last_valid_block_height INTEGER,
            landed_slot INTEGER,
            transaction_index INTEGER,
            compute_units INTEGER,
            fee_lamports INTEGER,
            burst_send_index INTEGER,
            burst_elapsed_ms INTEGER,
            burst_end_reason TEXT,
            gross_wsol_delta_lamports INTEGER,
            net_wsol_delta_after_tx_fee_lamports INTEGER,
            error_class TEXT,
            normalized_error TEXT,
            UNIQUE (producer, boot_id, sequence)
        );
        CREATE INDEX IF NOT EXISTS events_observed_idx ON events(observed_at_ms);
        CREATE INDEX IF NOT EXISTS events_signature_idx ON events(signature);
        CREATE INDEX IF NOT EXISTS events_trigger_idx ON events(trigger_id);
        CREATE TABLE IF NOT EXISTS attempts (
            attempt_key TEXT PRIMARY KEY,
            trigger_id TEXT,
            attempt_id INTEGER,
            candidate_id TEXT,
            target_mint TEXT,
            pump_pool TEXT,
            meteora_pool TEXT,
            signature TEXT,
            first_observed_at_ms INTEGER NOT NULL,
            latest_observed_at_ms INTEGER NOT NULL,
            latest_stage TEXT NOT NULL,
            source_slot INTEGER,
            valid_until_slot INTEGER,
            blockhash_context_slot INTEGER,
            last_valid_block_height INTEGER,
            landed_slot INTEGER,
            transaction_index INTEGER,
            compute_units INTEGER,
            fee_lamports INTEGER,
            burst_send_index INTEGER,
            burst_elapsed_ms INTEGER,
            gross_wsol_delta_lamports INTEGER,
            net_wsol_delta_after_tx_fee_lamports INTEGER,
            error_class TEXT,
            normalized_error TEXT,
            terminal INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS attempts_observed_idx ON attempts(first_observed_at_ms);
        CREATE INDEX IF NOT EXISTS attempts_signature_idx ON attempts(signature);
        CREATE TABLE IF NOT EXISTS bursts (
            trigger_id TEXT PRIMARY KEY,
            candidate_id TEXT,
            target_mint TEXT,
            pump_pool TEXT,
            meteora_pool TEXT,
            trigger_venue TEXT,
            trigger_trade_quote_lamports INTEGER,
            trigger_price_move_bps INTEGER,
            started_at_ms INTEGER,
            last_observed_at_ms INTEGER NOT NULL,
            ended_at_ms INTEGER,
            end_reason TEXT,
            scheduled_count INTEGER NOT NULL DEFAULT 0,
            submitted_count INTEGER NOT NULL DEFAULT 0,
            landed_success_count INTEGER NOT NULL DEFAULT 0,
            no_profit_reject_count INTEGER NOT NULL DEFAULT 0,
            other_failure_count INTEGER NOT NULL DEFAULT 0,
            realized_gross_wsol_lamports INTEGER NOT NULL DEFAULT 0,
            realized_net_wsol_lamports INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS bursts_observed_idx ON bursts(last_observed_at_ms);
        ",
    )?;
    ensure_columns(&connection, "events", &event_column_definitions())?;
    ensure_columns(&connection, "attempts", &attempt_column_definitions())?;
    ensure_columns(
        &connection,
        "bursts",
        &[
            "realized_paid_tip_lamports INTEGER NOT NULL DEFAULT 0",
            "realized_net_all_fees_lamports INTEGER NOT NULL DEFAULT 0",
        ],
    )?;
    let cutoff = unix_ms()?.saturating_sub(retention_days.saturating_mul(86_400_000));
    connection.execute(
        "DELETE FROM events WHERE observed_at_ms < ?1",
        params![to_i64(cutoff)?],
    )?;
    connection.execute(
        "DELETE FROM attempts WHERE latest_observed_at_ms < ?1 AND terminal = 1",
        params![to_i64(cutoff)?],
    )?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .context("failed to secure Monitor database")?;
    Ok(())
}

pub fn spawn_writer(path: PathBuf, capacity: usize) -> Result<mpsc::Sender<WriteRequest>> {
    let (sender, mut receiver) = mpsc::channel::<WriteRequest>(capacity);
    thread::Builder::new()
        .name("monitor-sqlite-writer".to_owned())
        .spawn(move || {
            let Ok(mut connection) = open(&path) else {
                while let Some(request) = receiver.blocking_recv() {
                    let _ = request
                        .acknowledgement
                        .send(Err("Monitor database unavailable".to_owned()));
                }
                return;
            };
            while let Some(first) = receiver.blocking_recv() {
                let mut batch = Vec::with_capacity(MAX_BATCH);
                batch.push(first);
                while batch.len() < MAX_BATCH {
                    match receiver.try_recv() {
                        Ok(request) => batch.push(request),
                        Err(_) => break,
                    }
                }
                let result = write_batch(&mut connection, &batch)
                    .map_err(|_| "Monitor database write failed".to_owned());
                for request in batch {
                    let _ = request.acknowledgement.send(result.clone());
                }
            }
        })
        .context("failed to start Monitor SQLite writer")?;
    Ok(sender)
}

pub async fn persist(
    sender: &mpsc::Sender<WriteRequest>,
    event: MonitorEvent,
) -> Result<(), String> {
    let (acknowledgement, receiver) = oneshot::channel();
    sender
        .send(WriteRequest {
            event,
            acknowledgement,
        })
        .await
        .map_err(|_| "Monitor writer stopped".to_owned())?;
    receiver
        .await
        .map_err(|_| "Monitor writer acknowledgement dropped".to_owned())?
}

pub fn pending_attempts(path: &Path) -> Result<Vec<PendingAttempt>> {
    let connection = open(path)?;
    let mut statement = connection.prepare(
        "SELECT trigger_id, attempt_id, candidate_id, target_mint, pump_pool, meteora_pool, signature, last_valid_block_height, burst_send_index FROM attempts WHERE terminal = 0 AND signature IS NOT NULL AND last_valid_block_height IS NOT NULL AND latest_stage IN ('broadcast-submitted','broadcast-acknowledged','broadcast-uncertain') ORDER BY first_observed_at_ms LIMIT 256",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(PendingAttempt {
            trigger_id: decode_trigger(row.get::<_, Option<String>>(0)?),
            attempt_id: row.get::<_, Option<u64>>(1)?.map(arb_contracts::AttemptId),
            candidate_id: decode_candidate(row.get::<_, Option<String>>(2)?),
            target_mint: decode_address(row.get::<_, Option<String>>(3)?),
            pump_pool: decode_address(row.get::<_, Option<String>>(4)?),
            meteora_pool: decode_address(row.get::<_, Option<String>>(5)?),
            signature: row.get(6)?,
            last_valid_block_height: row.get(7)?,
            burst_send_index: row.get(8)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

fn ensure_columns(connection: &Connection, table: &str, definitions: &[&str]) -> Result<()> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    drop(statement);
    for definition in definitions {
        let definition = *definition;
        let name = definition
            .split_once(' ')
            .map_or(definition, |(name, _)| name);
        if !columns.contains(name) {
            connection.execute(&format!("ALTER TABLE {table} ADD COLUMN {definition}"), [])?;
        }
    }
    Ok(())
}

fn event_column_definitions() -> [&'static str; 18] {
    [
        "trigger_venue TEXT",
        "trigger_pool TEXT",
        "trigger_slot INTEGER",
        "trigger_signature TEXT",
        "trigger_trade_side TEXT",
        "trigger_trade_quote_lamports INTEGER",
        "trigger_price_move_bps INTEGER",
        "route_rejection_reason TEXT",
        "burst_send_index INTEGER",
        "burst_elapsed_ms INTEGER",
        "burst_end_reason TEXT",
        "gross_wsol_delta_lamports INTEGER",
        "net_wsol_delta_after_tx_fee_lamports INTEGER",
        "broadcast_mode TEXT",
        "configured_tip_lamports INTEGER",
        "paid_tip_lamports INTEGER",
        "broadcast_ack_latency_ms INTEGER",
        "net_wsol_delta_after_all_fees_lamports INTEGER",
    ]
}

fn attempt_column_definitions() -> [&'static str; 9] {
    [
        "burst_send_index INTEGER",
        "burst_elapsed_ms INTEGER",
        "gross_wsol_delta_lamports INTEGER",
        "net_wsol_delta_after_tx_fee_lamports INTEGER",
        "broadcast_mode TEXT",
        "configured_tip_lamports INTEGER",
        "paid_tip_lamports INTEGER",
        "broadcast_ack_latency_ms INTEGER",
        "net_wsol_delta_after_all_fees_lamports INTEGER",
    ]
}

fn open(path: &Path) -> Result<Connection> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(connection)
}

fn write_batch(connection: &mut Connection, batch: &[WriteRequest]) -> Result<()> {
    let transaction = connection.transaction()?;
    for request in batch {
        insert_event(&transaction, &request.event)?;
    }
    transaction.commit()?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn insert_event(transaction: &Transaction<'_>, event: &MonitorEvent) -> Result<()> {
    event.validate().context("invalid Monitor event")?;
    let producer = producer_name(event.producer);
    transaction.execute(
        "INSERT INTO runs(producer, boot_id, first_observed_at_ms, last_observed_at_ms) VALUES(?1,?2,?3,?3) ON CONFLICT(producer,boot_id) DO UPDATE SET last_observed_at_ms=MAX(last_observed_at_ms,excluded.last_observed_at_ms)",
        params![producer, event.boot_id.as_slice(), to_i64(event.observed_at_unix_ms)?],
    )?;
    let payload = &event.payload;
    let trigger_id = payload
        .trigger_id
        .map(|id| bs58::encode(id.0).into_string());
    let candidate_id = payload
        .candidate_id
        .map(|id| bs58::encode(id.0).into_string());
    let computed_attempt_key = attempt_key(event, trigger_id.as_deref());
    let inserted = transaction.execute(
        "INSERT OR IGNORE INTO events(schema_version,producer,boot_id,sequence,observed_at_ms,stage,trigger_venue,trigger_pool,trigger_slot,trigger_signature,trigger_trade_side,trigger_trade_quote_lamports,trigger_price_move_bps,route_rejection_reason,trigger_id,attempt_id,attempt_key,candidate_id,target_mint,pump_pool,meteora_pool,signature,source_slot,valid_until_slot,blockhash_context_slot,last_valid_block_height,landed_slot,transaction_index,compute_units,fee_lamports,burst_send_index,burst_elapsed_ms,burst_end_reason,gross_wsol_delta_lamports,net_wsol_delta_after_tx_fee_lamports,error_class,normalized_error) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36,?37)",
        params![
            event.schema_version,
            producer,
            event.boot_id.as_slice(),
            to_i64(event.sequence)?,
            to_i64(event.observed_at_unix_ms)?,
            payload.stage.as_str(),
            payload.trigger_venue.map(trigger_venue_name),
            payload.trigger_pool.map(|value| value.to_string()),
            payload.trigger_slot,
            payload.trigger_signature,
            payload.trigger_trade_side.map(arb_contracts::MonitorTradeSide::as_str),
            payload.trigger_trade_quote_lamports,
            payload.trigger_price_move_bps,
            payload
                .route_rejection_reason
                .map(arb_contracts::MonitorRouteRejectionReason::as_str),
            trigger_id,
            payload.attempt_id.map(|id| id.0),
            computed_attempt_key,
            candidate_id,
            payload.target_mint.map(|value| value.to_string()),
            payload.pump_pool.map(|value| value.to_string()),
            payload.meteora_pool.map(|value| value.to_string()),
            payload.signature,
            payload.source_slot,
            payload.valid_until_slot,
            payload.blockhash_context_slot,
            payload.last_valid_block_height,
            payload.landed_slot,
            payload.transaction_index,
            payload.compute_units_consumed,
            payload.total_fee_lamports,
            payload.burst_send_index,
            payload.elapsed_since_burst_start_ms,
            payload.burst_end_reason.map(arb_contracts::MonitorBurstEndReason::as_str),
            payload.gross_wsol_delta_lamports,
            payload.net_wsol_delta_after_tx_fee_lamports,
            payload.error_class.map(arb_contracts::MonitorErrorClass::as_str),
            payload.normalized_error,
        ],
    )?;
    if inserted == 0 {
        return Ok(());
    }
    transaction.execute(
        "UPDATE events SET broadcast_mode=?1,configured_tip_lamports=?2,paid_tip_lamports=?3,broadcast_ack_latency_ms=?4,net_wsol_delta_after_all_fees_lamports=?5 WHERE producer=?6 AND boot_id=?7 AND sequence=?8",
        params![payload.broadcast_mode.map(arb_contracts::monitor::MonitorBroadcastMode::as_str),
            payload.configured_tip_lamports, payload.paid_tip_lamports, payload.broadcast_ack_latency_ms,
            payload.net_wsol_delta_after_all_fees_lamports, producer, event.boot_id.as_slice(), to_i64(event.sequence)?],
    )?;
    upsert_burst(
        transaction,
        event,
        trigger_id.as_deref(),
        candidate_id.as_deref(),
    )?;
    let Some(attempt_key) = computed_attempt_key else {
        return Ok(());
    };
    transaction.execute(
        "INSERT INTO attempts(attempt_key,trigger_id,attempt_id,candidate_id,target_mint,pump_pool,meteora_pool,signature,first_observed_at_ms,latest_observed_at_ms,latest_stage,source_slot,valid_until_slot,blockhash_context_slot,last_valid_block_height,landed_slot,transaction_index,compute_units,fee_lamports,burst_send_index,burst_elapsed_ms,gross_wsol_delta_lamports,net_wsol_delta_after_tx_fee_lamports,error_class,normalized_error,terminal) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25) ON CONFLICT(attempt_key) DO UPDATE SET trigger_id=COALESCE(excluded.trigger_id,trigger_id),attempt_id=COALESCE(excluded.attempt_id,attempt_id),candidate_id=COALESCE(excluded.candidate_id,candidate_id),target_mint=COALESCE(excluded.target_mint,target_mint),pump_pool=COALESCE(excluded.pump_pool,pump_pool),meteora_pool=COALESCE(excluded.meteora_pool,meteora_pool),signature=COALESCE(excluded.signature,signature),latest_observed_at_ms=MAX(latest_observed_at_ms,excluded.latest_observed_at_ms),latest_stage=CASE WHEN excluded.latest_observed_at_ms>=latest_observed_at_ms THEN excluded.latest_stage ELSE latest_stage END,source_slot=COALESCE(excluded.source_slot,source_slot),valid_until_slot=COALESCE(excluded.valid_until_slot,valid_until_slot),blockhash_context_slot=COALESCE(excluded.blockhash_context_slot,blockhash_context_slot),last_valid_block_height=COALESCE(excluded.last_valid_block_height,last_valid_block_height),landed_slot=COALESCE(excluded.landed_slot,landed_slot),transaction_index=COALESCE(excluded.transaction_index,transaction_index),compute_units=COALESCE(excluded.compute_units,compute_units),fee_lamports=COALESCE(excluded.fee_lamports,fee_lamports),burst_send_index=COALESCE(excluded.burst_send_index,burst_send_index),burst_elapsed_ms=COALESCE(excluded.burst_elapsed_ms,burst_elapsed_ms),gross_wsol_delta_lamports=COALESCE(excluded.gross_wsol_delta_lamports,gross_wsol_delta_lamports),net_wsol_delta_after_tx_fee_lamports=COALESCE(excluded.net_wsol_delta_after_tx_fee_lamports,net_wsol_delta_after_tx_fee_lamports),error_class=COALESCE(excluded.error_class,error_class),normalized_error=COALESCE(excluded.normalized_error,normalized_error),terminal=MAX(terminal,excluded.terminal)",
        params![
            attempt_key,
            trigger_id,
            payload.attempt_id.map(|id| id.0),
            candidate_id,
            payload.target_mint.map(|value| value.to_string()),
            payload.pump_pool.map(|value| value.to_string()),
            payload.meteora_pool.map(|value| value.to_string()),
            payload.signature,
            to_i64(event.observed_at_unix_ms)?,
            payload.stage.as_str(),
            payload.source_slot,
            payload.valid_until_slot,
            payload.blockhash_context_slot,
            payload.last_valid_block_height,
            payload.landed_slot,
            payload.transaction_index,
            payload.compute_units_consumed,
            payload.total_fee_lamports,
            payload.burst_send_index,
            payload.elapsed_since_burst_start_ms,
            payload.gross_wsol_delta_lamports,
            payload.net_wsol_delta_after_tx_fee_lamports,
            payload.error_class.map(arb_contracts::MonitorErrorClass::as_str),
            payload.normalized_error,
            i64::from(payload.stage.is_terminal()),
        ],
    )?;
    transaction.execute(
        "UPDATE attempts SET broadcast_mode=COALESCE(?1,broadcast_mode),configured_tip_lamports=COALESCE(?2,configured_tip_lamports),paid_tip_lamports=COALESCE(?3,paid_tip_lamports),broadcast_ack_latency_ms=COALESCE(?4,broadcast_ack_latency_ms),net_wsol_delta_after_all_fees_lamports=COALESCE(?5,net_wsol_delta_after_all_fees_lamports) WHERE attempt_key=?6",
        params![payload.broadcast_mode.map(arb_contracts::monitor::MonitorBroadcastMode::as_str),
            payload.configured_tip_lamports, payload.paid_tip_lamports, payload.broadcast_ack_latency_ms,
            payload.net_wsol_delta_after_all_fees_lamports, attempt_key],
    )?;
    Ok(())
}

fn trigger_venue_name(venue: arb_contracts::TriggerVenue) -> &'static str {
    match venue {
        arb_contracts::TriggerVenue::Pump => "pump",
        arb_contracts::TriggerVenue::Meteora => "meteora",
    }
}

fn producer_name(producer: MonitorProducer) -> &'static str {
    match producer {
        MonitorProducer::Searcher => "searcher",
        MonitorProducer::ExecutorClient => "executor-client",
        MonitorProducer::Monitor => "monitor",
    }
}

fn upsert_burst(
    transaction: &Transaction<'_>,
    event: &MonitorEvent,
    trigger_id: Option<&str>,
    candidate_id: Option<&str>,
) -> Result<()> {
    let Some(trigger_id) = trigger_id else {
        return Ok(());
    };
    let payload = &event.payload;
    let is_started = payload.stage == arb_contracts::MonitorStage::BurstStarted;
    let is_ended = matches!(
        payload.stage,
        arb_contracts::MonitorStage::BurstEnded | arb_contracts::MonitorStage::BurstPreempted
    );
    let scheduled = u64::from(payload.stage == arb_contracts::MonitorStage::BurstAttemptScheduled);
    let submitted = u64::from(payload.stage == arb_contracts::MonitorStage::BroadcastSubmitted);
    let landed = u64::from(payload.stage == arb_contracts::MonitorStage::TransactionLanded);
    let no_profit = u64::from(
        payload.stage == arb_contracts::MonitorStage::TransactionReverted
            && payload
                .normalized_error
                .as_deref()
                .is_some_and(|label| label.ends_with("-no-profitable-direction")),
    );
    let other_failure = u64::from(
        matches!(
            payload.stage,
            arb_contracts::MonitorStage::TransactionReverted
                | arb_contracts::MonitorStage::TransactionExpired
        ) && no_profit == 0,
    );
    transaction.execute(
        "INSERT INTO bursts(trigger_id,candidate_id,target_mint,pump_pool,meteora_pool,trigger_venue,trigger_trade_quote_lamports,trigger_price_move_bps,started_at_ms,last_observed_at_ms,ended_at_ms,end_reason,scheduled_count,submitted_count,landed_success_count,no_profit_reject_count,other_failure_count,realized_gross_wsol_lamports,realized_net_wsol_lamports) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19) ON CONFLICT(trigger_id) DO UPDATE SET candidate_id=COALESCE(excluded.candidate_id,candidate_id),target_mint=COALESCE(excluded.target_mint,target_mint),pump_pool=COALESCE(excluded.pump_pool,pump_pool),meteora_pool=COALESCE(excluded.meteora_pool,meteora_pool),trigger_venue=COALESCE(excluded.trigger_venue,trigger_venue),trigger_trade_quote_lamports=COALESCE(excluded.trigger_trade_quote_lamports,trigger_trade_quote_lamports),trigger_price_move_bps=COALESCE(excluded.trigger_price_move_bps,trigger_price_move_bps),started_at_ms=COALESCE(started_at_ms,excluded.started_at_ms),last_observed_at_ms=MAX(last_observed_at_ms,excluded.last_observed_at_ms),ended_at_ms=COALESCE(excluded.ended_at_ms,ended_at_ms),end_reason=COALESCE(excluded.end_reason,end_reason),scheduled_count=scheduled_count+excluded.scheduled_count,submitted_count=submitted_count+excluded.submitted_count,landed_success_count=landed_success_count+excluded.landed_success_count,no_profit_reject_count=no_profit_reject_count+excluded.no_profit_reject_count,other_failure_count=other_failure_count+excluded.other_failure_count,realized_gross_wsol_lamports=realized_gross_wsol_lamports+excluded.realized_gross_wsol_lamports,realized_net_wsol_lamports=realized_net_wsol_lamports+excluded.realized_net_wsol_lamports",
        params![
            trigger_id,
            candidate_id,
            payload.target_mint.map(|value| value.to_string()),
            payload.pump_pool.map(|value| value.to_string()),
            payload.meteora_pool.map(|value| value.to_string()),
            payload.trigger_venue.map(trigger_venue_name),
            payload.trigger_trade_quote_lamports,
            payload.trigger_price_move_bps,
            is_started.then_some(to_i64(event.observed_at_unix_ms)?),
            to_i64(event.observed_at_unix_ms)?,
            is_ended.then_some(to_i64(event.observed_at_unix_ms)?),
            payload.burst_end_reason.map(arb_contracts::MonitorBurstEndReason::as_str),
            scheduled,
            submitted,
            landed,
            no_profit,
            other_failure,
            payload.gross_wsol_delta_lamports.unwrap_or_default(),
            payload.net_wsol_delta_after_tx_fee_lamports.unwrap_or_default(),
        ],
    )?;
    transaction.execute(
        "UPDATE bursts SET realized_paid_tip_lamports=realized_paid_tip_lamports+?1,realized_net_all_fees_lamports=realized_net_all_fees_lamports+?2 WHERE trigger_id=?3",
        params![payload.paid_tip_lamports.unwrap_or_default(), payload.net_wsol_delta_after_all_fees_lamports.unwrap_or_default(), trigger_id],
    )?;
    Ok(())
}

fn attempt_key(event: &MonitorEvent, trigger_id: Option<&str>) -> Option<String> {
    if event.payload.stage.is_pre_execution_telemetry() {
        return None;
    }
    if let (Some(trigger_id), Some(send_index)) = (trigger_id, event.payload.burst_send_index) {
        return Some(format!("burst:{trigger_id}:{send_index}"));
    }
    if let Some(signature) = event.payload.signature.as_deref() {
        return Some(format!("signature:{signature}"));
    }
    if let Some(attempt_id) = event.payload.attempt_id {
        return Some(format!(
            "{}:{}:{}",
            producer_name(event.producer),
            hex(&event.boot_id),
            attempt_id.0
        ));
    }
    trigger_id.map(|trigger_id| format!("trigger:{trigger_id}:{}", event.sequence,))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}

fn decode_trigger(value: Option<String>) -> Option<arb_contracts::TriggerId> {
    value
        .and_then(|value| bs58::decode(value).into_vec().ok())
        .and_then(|bytes| bytes.try_into().ok())
        .map(arb_contracts::TriggerId)
}

fn decode_candidate(value: Option<String>) -> Option<arb_contracts::CandidateId> {
    value
        .and_then(|value| bs58::decode(value).into_vec().ok())
        .and_then(|bytes| bytes.try_into().ok())
        .map(arb_contracts::CandidateId)
}

fn decode_address(value: Option<String>) -> Option<arb_contracts::Address> {
    value.and_then(|value| value.parse().ok())
}

fn unix_ms() -> Result<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp exceeds u64")
}

fn to_i64(value: u64) -> Result<i64> {
    value
        .try_into()
        .context("value exceeds SQLite integer range")
}

#[cfg(test)]
mod tests {
    use arb_contracts::{
        MonitorEventPayload, MonitorRouteRejectionReason, MonitorStage, MonitorTradeSide,
        TriggerVenue, CURRENT_MONITOR_SCHEMA_VERSION,
    };

    use super::*;

    fn event(sequence: u64, stage: MonitorStage) -> MonitorEvent {
        let mut payload = MonitorEventPayload::new(stage);
        payload.trigger_id = Some(arb_contracts::TriggerId([3; 32]));
        payload.signature = stage.is_terminal().then(|| "public-signature".to_owned());
        MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::ExecutorClient,
            boot_id: [4; 16],
            sequence,
            observed_at_unix_ms: 1_000 + sequence,
            payload,
        }
    }

    fn material_event(sequence: u64, stage: MonitorStage) -> MonitorEvent {
        let mut payload = MonitorEventPayload::new(stage);
        payload.trigger_id = Some(arb_contracts::TriggerId([13; 32]));
        payload.target_mint = Some(arb_contracts::Address::new([14; 32]));
        payload.trigger_venue = Some(TriggerVenue::Pump);
        payload.trigger_pool = Some(arb_contracts::Address::new([15; 32]));
        payload.trigger_slot = Some(99);
        payload.trigger_signature = Some("public-trigger-signature".to_owned());
        payload.trigger_trade_side = Some(MonitorTradeSide::Buy);
        payload.trigger_trade_quote_lamports = Some(50_000_000);
        payload.trigger_price_move_bps = Some(700);
        payload.pump_pool = Some(arb_contracts::Address::new([15; 32]));
        payload.meteora_pool = Some(arb_contracts::Address::new([16; 32]));
        if stage == MonitorStage::CrossVenueRouteRejected {
            payload.route_rejection_reason =
                Some(MonitorRouteRejectionReason::InsufficientObservedGap);
        }
        MonitorEvent {
            schema_version: CURRENT_MONITOR_SCHEMA_VERSION,
            producer: MonitorProducer::Searcher,
            boot_id: [17; 16],
            sequence,
            observed_at_unix_ms: 2_000 + sequence,
            payload,
        }
    }

    #[test]
    fn duplicate_events_are_idempotent_and_terminal_state_is_replayable() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-store-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let first = WriteRequest {
            event: event(1, MonitorStage::TriggerReceived),
            acknowledgement: oneshot::channel().0,
        };
        write_batch(&mut connection, std::slice::from_ref(&first)).unwrap();
        write_batch(&mut connection, std::slice::from_ref(&first)).unwrap();
        let terminal = WriteRequest {
            event: event(2, MonitorStage::SimulationSucceeded),
            acknowledgement: oneshot::channel().0,
        };
        write_batch(&mut connection, &[terminal]).unwrap();
        let event_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let stage: String = connection
            .query_row("SELECT latest_stage FROM attempts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(event_count, 2);
        assert_eq!(stage, "simulation-succeeded");
        drop(connection);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn material_events_persist_without_creating_execution_attempts() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-material-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let detected = WriteRequest {
            event: material_event(1, MonitorStage::MaterialEventDetected),
            acknowledgement: oneshot::channel().0,
        };
        let rejected = WriteRequest {
            event: material_event(2, MonitorStage::CrossVenueRouteRejected),
            acknowledgement: oneshot::channel().0,
        };
        write_batch(&mut connection, &[detected, rejected]).unwrap();
        let event_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let attempt_count: u64 = connection
            .query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))
            .unwrap();
        let (target, pump, meteora, reason): (String, String, String, String) = connection
            .query_row(
                "SELECT target_mint, pump_pool, meteora_pool, route_rejection_reason FROM events WHERE stage = 'cross-venue-route-rejected'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(event_count, 2);
        assert_eq!(attempt_count, 0);
        assert_eq!(target, arb_contracts::Address::new([14; 32]).to_string());
        assert_eq!(pump, arb_contracts::Address::new([15; 32]).to_string());
        assert_eq!(meteora, arb_contracts::Address::new([16; 32]).to_string());
        assert_eq!(reason, "insufficient-observed-gap");
        drop(connection);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn event_column_migration_is_idempotent() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-migration-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        let connection = Connection::open(&path).unwrap();
        connection
            .execute("CREATE TABLE events (id INTEGER PRIMARY KEY)", [])
            .unwrap();
        ensure_columns(&connection, "events", &event_column_definitions()).unwrap();
        ensure_columns(&connection, "events", &event_column_definitions()).unwrap();
        let mut statement = connection.prepare("PRAGMA table_info(events)").unwrap();
        let columns = statement
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<rusqlite::Result<BTreeSet<_>>>()
            .unwrap();
        assert!(columns.contains("trigger_pool"));
        assert!(columns.contains("route_rejection_reason"));
        assert!(columns.contains("burst_send_index"));
        assert!(columns.contains("paid_tip_lamports"));
        assert!(columns.contains("broadcast_ack_latency_ms"));
        drop(statement);
        drop(connection);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn sender_costs_survive_replay_without_double_counting() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-sender-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let mut submitted = event(1, MonitorStage::BroadcastSubmitted);
        submitted.payload.signature = Some("public-sender-fixture-signature".to_owned());
        submitted.payload.broadcast_mode =
            Some(arb_contracts::monitor::MonitorBroadcastMode::HeliusSwqos);
        submitted.payload.configured_tip_lamports = Some(5_000);
        submitted.payload.last_valid_block_height = Some(200);
        let mut acknowledged = submitted.clone();
        acknowledged.sequence = 2;
        acknowledged.payload.stage = MonitorStage::BroadcastAcknowledged;
        acknowledged.payload.broadcast_ack_latency_ms = Some(450);
        let mut landed = submitted.clone();
        landed.sequence = 3;
        landed.payload.stage = MonitorStage::TransactionLanded;
        landed.payload.total_fee_lamports = Some(6_050);
        landed.payload.paid_tip_lamports = Some(5_000);
        landed.payload.gross_wsol_delta_lamports = Some(20_000);
        landed.payload.net_wsol_delta_after_tx_fee_lamports = Some(13_950);
        landed.payload.net_wsol_delta_after_all_fees_lamports = Some(8_950);
        for event in [submitted, acknowledged, landed.clone(), landed] {
            write_batch(
                &mut connection,
                &[WriteRequest {
                    event,
                    acknowledgement: oneshot::channel().0,
                }],
            )
            .unwrap();
        }
        let costs:(String,u64,u64,u64,i64)=connection.query_row("SELECT broadcast_mode,configured_tip_lamports,paid_tip_lamports,broadcast_ack_latency_ms,net_wsol_delta_after_all_fees_lamports FROM attempts",[],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?))).unwrap();
        assert_eq!(costs, ("helius-swqos".to_owned(), 5_000, 5_000, 450, 8_950));
        let aggregate: (u64, i64) = connection
            .query_row(
                "SELECT realized_paid_tip_lamports,realized_net_all_fees_lamports FROM bursts",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(aggregate, (5_000, 8_950));
        drop(connection);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn one_trigger_keeps_multiple_burst_attempts_distinct() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-burst-attempts-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let mut first = event(1, MonitorStage::BurstAttemptScheduled);
        first.payload.attempt_id = Some(arb_contracts::AttemptId(101));
        first.payload.burst_send_index = Some(1);
        let mut second = event(2, MonitorStage::BurstAttemptScheduled);
        second.payload.attempt_id = Some(arb_contracts::AttemptId(102));
        second.payload.burst_send_index = Some(2);
        let requests = [
            WriteRequest {
                event: first,
                acknowledgement: oneshot::channel().0,
            },
            WriteRequest {
                event: second,
                acknowledgement: oneshot::channel().0,
            },
        ];
        write_batch(&mut connection, &requests).unwrap();
        let (attempts, bursts, scheduled): (u64, u64, u64) = (
            connection
                .query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))
                .unwrap(),
            connection
                .query_row("SELECT COUNT(*) FROM bursts", [], |row| row.get(0))
                .unwrap(),
            connection
                .query_row("SELECT scheduled_count FROM bursts", [], |row| row.get(0))
                .unwrap(),
        );
        assert_eq!(attempts, 2);
        assert_eq!(bursts, 1);
        assert_eq!(scheduled, 2);
        drop(connection);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}

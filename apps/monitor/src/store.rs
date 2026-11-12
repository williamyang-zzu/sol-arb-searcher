use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    thread,
};

use anyhow::{Context, Result};
use arb_contracts::{MonitorEvent, MonitorProducer};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use sol_arb_executor_client::broadcaster::LandedTransaction;
use tokio::sync::{mpsc, oneshot};

const MAX_BATCH: usize = 100;

pub struct WriteRequest {
    pub event: MonitorEvent,
    pub acknowledgement: oneshot::Sender<Result<(), String>>,
}

pub enum WriteMessage {
    Event(Box<WriteRequest>),
    Collection {
        update: CollectionUpdate,
        acknowledgement: oneshot::Sender<Result<(), String>>,
    },
}

pub enum CollectionUpdate {
    Details {
        key: String,
        details: LandedTransaction,
    },
    Index {
        positions: Vec<(String, u32)>,
    },
    Retry {
        key: String,
        phase: CollectionPhase,
        next_at_ms: u64,
        retry_count: u32,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum CollectionPhase {
    Status,
    Details,
    Index,
}

impl CollectionPhase {
    const fn columns(self) -> (&'static str, &'static str) {
        match self {
            Self::Status => ("status_retry_at_ms", "status_retry_count"),
            Self::Details => ("details_retry_at_ms", "details_retry_count"),
            Self::Index => ("index_retry_at_ms", "index_retry_count"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingAttempt {
    pub key: String,
    pub retries: u32,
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

pub struct CollectionWork {
    pub statuses: Vec<PendingAttempt>,
    pub details: Vec<PendingAttempt>,
    pub indexes: Vec<(String, String, u64, u32)>,
}

pub fn collection_progress(path: &Path) -> Result<(u64, u64, u64, Option<u64>)> {
    let connection = open(path)?;
    connection.query_row("SELECT COALESCE(SUM(CASE WHEN terminal=0 AND signature IS NOT NULL THEN 1 ELSE 0 END),0),COALESCE(SUM(CASE WHEN terminal=1 AND details_ready=0 AND latest_stage IN ('transaction-landed','transaction-reverted') THEN 1 ELSE 0 END),0),COALESCE(SUM(CASE WHEN landed_slot IS NOT NULL AND index_ready=0 THEN 1 ELSE 0 END),0),MIN(CASE WHEN signature IS NOT NULL AND (terminal=0 OR (details_ready=0 AND latest_stage IN ('transaction-landed','transaction-reverted'))) THEN first_observed_at_ms END) FROM attempts",[],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?))).map_err(Into::into)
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
        "attempts",
        &[
            "details_ready INTEGER NOT NULL DEFAULT 0",
            "index_ready INTEGER NOT NULL DEFAULT 0",
            "status_retry_at_ms INTEGER NOT NULL DEFAULT 0",
            "status_retry_count INTEGER NOT NULL DEFAULT 0",
            "details_retry_at_ms INTEGER NOT NULL DEFAULT 0",
            "details_retry_count INTEGER NOT NULL DEFAULT 0",
            "index_retry_at_ms INTEGER NOT NULL DEFAULT 0",
            "index_retry_count INTEGER NOT NULL DEFAULT 0",
        ],
    )?;
    connection.execute_batch("CREATE INDEX IF NOT EXISTS attempts_trigger_idx ON attempts(trigger_id);
        CREATE TABLE IF NOT EXISTS collection_updates(id INTEGER PRIMARY KEY,attempt_key TEXT NOT NULL,kind TEXT NOT NULL,body TEXT NOT NULL);
        UPDATE attempts SET details_ready=1 WHERE fee_lamports IS NOT NULL AND paid_tip_lamports IS NOT NULL AND net_wsol_delta_after_all_fees_lamports IS NOT NULL;
        UPDATE attempts SET index_ready=1 WHERE transaction_index IS NOT NULL;")?;
    connection.execute_batch("UPDATE attempts SET latest_stage=(SELECT stage FROM events WHERE events.attempt_key=attempts.attempt_key AND stage IN ('transaction-landed','transaction-reverted','transaction-expired') ORDER BY id DESC LIMIT 1) WHERE terminal=1 AND latest_stage NOT IN ('transaction-landed','transaction-reverted','transaction-expired') AND EXISTS(SELECT 1 FROM events WHERE events.attempt_key=attempts.attempt_key AND stage IN ('transaction-landed','transaction-reverted','transaction-expired'));")?;
    ensure_columns(
        &connection,
        "bursts",
        &[
            "trigger_reason TEXT",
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
    connection.execute("DELETE FROM collection_updates WHERE NOT EXISTS(SELECT 1 FROM attempts WHERE attempts.attempt_key=collection_updates.attempt_key)",[])?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .context("failed to secure Monitor database")?;
    Ok(())
}

pub fn spawn_writer(path: PathBuf, capacity: usize) -> Result<mpsc::Sender<WriteMessage>> {
    let (sender, mut receiver) = mpsc::channel::<WriteMessage>(capacity);
    thread::Builder::new()
        .name("monitor-sqlite-writer".to_owned())
        .spawn(move || {
            let Ok(mut connection) = open(&path) else {
                while let Some(request) = receiver.blocking_recv() {
                    let acknowledgement = match request {
                        WriteMessage::Event(request) => request.acknowledgement,
                        WriteMessage::Collection {
                            acknowledgement, ..
                        } => acknowledgement,
                    };
                    let _ = acknowledgement.send(Err("Monitor database unavailable".to_owned()));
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
                let result = write_messages(&mut connection, &batch)
                    .map_err(|_| "Monitor database write failed".to_owned());
                for request in batch {
                    let acknowledgement = match request {
                        WriteMessage::Event(request) => request.acknowledgement,
                        WriteMessage::Collection {
                            acknowledgement, ..
                        } => acknowledgement,
                    };
                    let _ = acknowledgement.send(result.clone());
                }
            }
        })
        .context("failed to start Monitor SQLite writer")?;
    Ok(sender)
}

pub async fn persist(
    sender: &mpsc::Sender<WriteMessage>,
    event: MonitorEvent,
) -> Result<(), String> {
    let (acknowledgement, receiver) = oneshot::channel();
    sender
        .send(WriteMessage::Event(Box::new(WriteRequest {
            event,
            acknowledgement,
        })))
        .await
        .map_err(|_| "Monitor writer stopped".to_owned())?;
    receiver
        .await
        .map_err(|_| "Monitor writer acknowledgement dropped".to_owned())?
}

pub fn collection_work(path: &Path, now_ms: u64) -> Result<CollectionWork> {
    let connection = open(path)?;
    let statuses = read_work(&connection, CollectionPhase::Status, now_ms)?;
    let details = read_work(&connection, CollectionPhase::Details, now_ms)?;
    let mut statement = connection.prepare("SELECT attempt_key,signature,landed_slot,index_retry_count FROM attempts WHERE terminal=1 AND landed_slot IS NOT NULL AND index_ready=0 AND index_retry_at_ms<=?1 ORDER BY index_retry_at_ms,first_observed_at_ms LIMIT 512")?;
    let indexes = statement
        .query_map(params![to_i64(now_ms)?], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(CollectionWork {
        statuses,
        details,
        indexes,
    })
}

fn read_work(
    connection: &Connection,
    phase: CollectionPhase,
    now_ms: u64,
) -> Result<Vec<PendingAttempt>> {
    let (next, retries) = phase.columns();
    let condition = match phase {
        CollectionPhase::Status => "terminal=0 AND latest_stage IN ('broadcast-submitted','broadcast-acknowledged','broadcast-uncertain')",
        CollectionPhase::Details => "terminal=1 AND details_ready=0 AND latest_stage IN ('transaction-landed','transaction-reverted')",
        CollectionPhase::Index => unreachable!("index work is slot-scoped"),
    };
    let mut statement = connection.prepare(&format!("SELECT trigger_id,attempt_id,candidate_id,target_mint,pump_pool,meteora_pool,signature,last_valid_block_height,burst_send_index,attempt_key,{retries} FROM attempts WHERE {condition} AND signature IS NOT NULL AND last_valid_block_height IS NOT NULL AND {next}<=?1 ORDER BY {next},first_observed_at_ms LIMIT 256"))?;
    let rows = statement.query_map(params![to_i64(now_ms)?], |row| {
        Ok(PendingAttempt {
            key: row.get(9)?,
            retries: row.get(10)?,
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

pub async fn update(
    sender: &mpsc::Sender<WriteMessage>,
    update: CollectionUpdate,
) -> Result<(), String> {
    let (acknowledgement, receiver) = oneshot::channel();
    sender
        .send(WriteMessage::Collection {
            update,
            acknowledgement,
        })
        .await
        .map_err(|_| "Monitor writer stopped".to_owned())?;
    receiver
        .await
        .map_err(|_| "Monitor writer acknowledgement dropped".to_owned())?
}

fn write_messages(connection: &mut Connection, batch: &[WriteMessage]) -> Result<()> {
    let transaction = connection.transaction()?;
    for message in batch {
        match message {
            WriteMessage::Event(request) => insert_event(&transaction, &request.event)?,
            WriteMessage::Collection { update, .. } => {
                apply_collection_update(&transaction, update)?;
            }
        }
    }
    transaction.commit()?;
    Ok(())
}

fn apply_collection_update(transaction: &Transaction<'_>, update: &CollectionUpdate) -> Result<()> {
    match update {
        CollectionUpdate::Retry {
            key,
            phase,
            next_at_ms,
            retry_count,
        } => {
            let (next, retries) = phase.columns();
            transaction.execute(
                &format!("UPDATE attempts SET {next}=?1,{retries}=?2 WHERE attempt_key=?3"),
                params![to_i64(*next_at_ms)?, retry_count, key],
            )?;
        }
        CollectionUpdate::Details { key, details } => {
            let stage = if details.succeeded {
                "transaction-landed"
            } else {
                "transaction-reverted"
            };
            let error = details
                .program_error
                .as_deref()
                .map(crate::classifier::program_error);
            transaction.execute("UPDATE attempts SET terminal=1,latest_stage=?1,landed_slot=?2,compute_units=?3,fee_lamports=?4,paid_tip_lamports=?5,gross_wsol_delta_lamports=?6,net_wsol_delta_after_tx_fee_lamports=?7,net_wsol_delta_after_all_fees_lamports=?8,error_class=COALESCE(?9,error_class),normalized_error=COALESCE(?10,normalized_error),details_ready=1 WHERE attempt_key=?11", params![stage,details.landed_slot,details.units_consumed,details.fee_lamports,details.paid_tip_lamports,details.gross_wsol_delta_lamports,details.net_wsol_delta_after_tx_fee_lamports,details.net_wsol_delta_after_all_fees_lamports,error.as_ref().map(|e|e.0.as_str()),error.as_ref().map(|e|&e.1),key])?;
            let body = serde_json::json!({"observed_at_ms":unix_ms()?,"stage":stage,"landed_slot":details.landed_slot,"compute_units":details.units_consumed,"fee_lamports":details.fee_lamports,"paid_tip_lamports":details.paid_tip_lamports,"gross_wsol_delta_lamports":details.gross_wsol_delta_lamports,"net_after_all_fees_lamports":details.net_wsol_delta_after_all_fees_lamports});
            transaction.execute(
                "INSERT INTO collection_updates(attempt_key,kind,body) VALUES(?1,'details',?2)",
                params![key, body.to_string()],
            )?;
            refresh_attempt_burst(transaction, key)?;
        }
        CollectionUpdate::Index { positions } => {
            for (key, index) in positions {
                let changed = transaction.execute("UPDATE attempts SET transaction_index=?1,index_ready=1 WHERE attempt_key=?2 AND index_ready=0",params![index,key])?;
                if changed != 0 {
                    transaction.execute("INSERT INTO collection_updates(attempt_key,kind,body) VALUES(?1,'index',?2)",params![key,serde_json::json!({"transaction_index":index}).to_string()])?;
                }
            }
        }
    }
    Ok(())
}

fn refresh_attempt_burst(transaction: &Transaction<'_>, key: &str) -> Result<()> {
    transaction.execute("UPDATE bursts SET
        landed_success_count=(SELECT COUNT(*) FROM attempts WHERE trigger_id=bursts.trigger_id AND latest_stage='transaction-landed'),
        no_profit_reject_count=(SELECT COUNT(*) FROM attempts WHERE trigger_id=bursts.trigger_id AND latest_stage='transaction-reverted' AND normalized_error LIKE '%-no-profitable-direction'),
        other_failure_count=(SELECT COUNT(*) FROM attempts WHERE trigger_id=bursts.trigger_id AND (latest_stage='transaction-expired' OR (latest_stage='transaction-reverted' AND COALESCE(normalized_error,'') NOT LIKE '%-no-profitable-direction'))),
        realized_gross_wsol_lamports=COALESCE((SELECT SUM(gross_wsol_delta_lamports) FROM attempts WHERE trigger_id=bursts.trigger_id),0),
        realized_net_wsol_lamports=COALESCE((SELECT SUM(net_wsol_delta_after_tx_fee_lamports) FROM attempts WHERE trigger_id=bursts.trigger_id),0),
        realized_paid_tip_lamports=COALESCE((SELECT SUM(paid_tip_lamports) FROM attempts WHERE trigger_id=bursts.trigger_id),0),
        realized_net_all_fees_lamports=COALESCE((SELECT SUM(net_wsol_delta_after_all_fees_lamports) FROM attempts WHERE trigger_id=bursts.trigger_id),0)
        WHERE trigger_id=(SELECT trigger_id FROM attempts WHERE attempt_key=?1)",params![key])?;
    Ok(())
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

fn event_column_definitions() -> [&'static str; 26] {
    [
        "trigger_evidence TEXT",
        "shred_lead_ms INTEGER",
        "shred_counters TEXT",
        "trigger_reason TEXT",
        "executed_trade_quote_lamports INTEGER",
        "shred_receipt_lead_us INTEGER",
        "shred_intent_ready_lead_us INTEGER",
        "executed_price_move_bps INTEGER",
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

#[cfg(test)]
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
    transaction.execute("UPDATE events SET trigger_evidence=?1,shred_lead_ms=?2,shred_counters=?3,executed_price_move_bps=?4 WHERE producer=?5 AND boot_id=?6 AND sequence=?7",params![payload.trigger_evidence.map(|e|serde_json::to_string(&e)).transpose()?,payload.shred_lead_ms,payload.shred_counters.as_ref().map(serde_json::to_string).transpose()?,payload.executed_price_move_bps,producer,event.boot_id.as_slice(),to_i64(event.sequence)?])?;
    transaction.execute(
        "UPDATE events SET broadcast_mode=?1,configured_tip_lamports=?2,paid_tip_lamports=?3,broadcast_ack_latency_ms=?4,net_wsol_delta_after_all_fees_lamports=?5 WHERE producer=?6 AND boot_id=?7 AND sequence=?8",
        params![payload.broadcast_mode.map(arb_contracts::monitor::MonitorBroadcastMode::as_str),
            payload.configured_tip_lamports, payload.paid_tip_lamports, payload.broadcast_ack_latency_ms,
            payload.net_wsol_delta_after_all_fees_lamports, producer, event.boot_id.as_slice(), to_i64(event.sequence)?],
    )?;
    transaction.execute(
        "UPDATE events SET trigger_reason=?1 WHERE producer=?2 AND boot_id=?3 AND sequence=?4",
        params![
            payload
                .trigger_reason
                .map(|r| serde_json::to_string(&r))
                .transpose()?,
            producer,
            event.boot_id.as_slice(),
            to_i64(event.sequence)?
        ],
    )?;
    transaction.execute("UPDATE events SET executed_trade_quote_lamports=?1,shred_receipt_lead_us=?2,shred_intent_ready_lead_us=?3 WHERE producer=?4 AND boot_id=?5 AND sequence=?6",
        params![payload.executed_trade_quote_lamports,payload.shred_receipt_lead_us,payload.shred_intent_ready_lead_us,producer,event.boot_id.as_slice(),to_i64(event.sequence)?])?;
    upsert_burst(
        transaction,
        event,
        trigger_id.as_deref(),
        candidate_id.as_deref(),
    )?;
    let Some(attempt_key) = computed_attempt_key else {
        return Ok(());
    };
    let incoming_stage = if payload.stage.is_terminal() {
        payload.stage.as_str().to_owned()
    } else {
        transaction.query_row("SELECT CASE WHEN terminal=1 THEN latest_stage ELSE ?1 END FROM attempts WHERE attempt_key=?2",params![payload.stage.as_str(),attempt_key],|row|row.get::<_,String>(0)).optional()?.unwrap_or_else(||payload.stage.as_str().to_owned())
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
            incoming_stage,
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
    if payload.stage.is_terminal() {
        // Outcome authority outranks cross-producer wall-clock ordering.
        transaction.execute(
            "UPDATE attempts SET latest_stage=?1 WHERE attempt_key=?2",
            params![payload.stage.as_str(), attempt_key],
        )?;
        refresh_attempt_burst(transaction, &attempt_key)?;
    }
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
        "UPDATE bursts SET trigger_reason=COALESCE(?1,trigger_reason) WHERE trigger_id=?2",
        params![
            payload
                .trigger_reason
                .map(|r| serde_json::to_string(&r))
                .transpose()?,
            trigger_id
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
        assert!(columns.contains("trigger_evidence"));
        assert!(columns.contains("shred_counters"));
        assert!(columns.contains("executed_price_move_bps"));
        drop(statement);
        drop(connection);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn prediction_evidence_and_correlation_are_durable_without_an_execution_attempt() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-shred-journal-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let mut item = material_event(1, MonitorStage::ShredConfirmed);
        item.payload.trigger_evidence = Some(arb_contracts::TriggerEvidence::Predicted {
            state_slot: 98,
            state_version: 7,
            instruction_index: 2,
        });
        item.payload.shred_lead_ms = Some(-20);
        item.payload.executed_price_move_bps = Some(800);
        let counters = arb_contracts::monitor::ShredCounters {
            entry_batches: 12,
            wire: Some(arb_contracts::monitor::ShredWireCounters {
                decoded_batches: 10,
                v1_transactions: 3,
                skipped_v1_transactions: 3,
                padding_bytes: 155,
                ..Default::default()
            }),
            ..Default::default()
        };
        item.payload.shred_counters = Some(counters.clone());
        assert!(item.validate().is_ok());
        write_batch(
            &mut connection,
            &[WriteRequest {
                event: item,
                acknowledgement: oneshot::channel().0,
            }],
        )
        .unwrap();
        let (evidence, lead, movement): (String, i64, u32) = connection
            .query_row(
                "SELECT trigger_evidence,shred_lead_ms,executed_price_move_bps FROM events",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<arb_contracts::TriggerEvidence>(&evidence).unwrap(),
            arb_contracts::TriggerEvidence::Predicted {
                state_slot: 98,
                state_version: 7,
                instruction_index: 2
            }
        );
        assert_eq!(lead, -20);
        assert_eq!(movement, 800);
        let stored: String = connection
            .query_row("SELECT shred_counters FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            serde_json::from_str::<arb_contracts::monitor::ShredCounters>(&stored).unwrap(),
            counters
        );
        let attempts: u64 = connection
            .query_row("SELECT COUNT(*) FROM attempts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(attempts, 0);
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
    fn phased_collection_preserves_terminal_and_does_not_double_count_costs() {
        let path = std::env::temp_dir().join(format!(
            "arb-monitor-phases-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let mut terminal = event(1, MonitorStage::TransactionReverted);
        terminal.payload.burst_send_index = Some(1);
        terminal.payload.last_valid_block_height = Some(100);
        terminal.payload.normalized_error =
            Some("instruction-2-no-profitable-direction".to_owned());
        write_batch(
            &mut connection,
            &[WriteRequest {
                event: terminal.clone(),
                acknowledgement: oneshot::channel().0,
            }],
        )
        .unwrap();
        let work = collection_work(&path, unix_ms().unwrap()).unwrap();
        assert!(work.statuses.is_empty());
        assert_eq!(work.details.len(), 1);
        let key = work.details[0].key.clone();
        let details = LandedTransaction {
            landed_slot: 99,
            succeeded: false,
            units_consumed: Some(60_000),
            fee_lamports: Some(5090),
            gross_wsol_delta_lamports: Some(0),
            net_wsol_delta_after_tx_fee_lamports: Some(-5090),
            paid_tip_lamports: Some(0),
            net_wsol_delta_after_all_fees_lamports: Some(-5090),
            program_error: None,
        };
        for _ in 0..2 {
            let tx = connection.transaction().unwrap();
            apply_collection_update(
                &tx,
                &CollectionUpdate::Details {
                    key: key.clone(),
                    details: details.clone(),
                },
            )
            .unwrap();
            tx.commit().unwrap();
        }
        let mut late_ack = terminal;
        late_ack.sequence = 2;
        late_ack.observed_at_unix_ms += 10;
        late_ack.payload.stage = MonitorStage::BroadcastAcknowledged;
        write_batch(
            &mut connection,
            &[WriteRequest {
                event: late_ack,
                acknowledgement: oneshot::channel().0,
            }],
        )
        .unwrap();
        let (stage,count,net):(String,u64,i64)=connection.query_row("SELECT a.latest_stage,b.no_profit_reject_count,b.realized_net_all_fees_lamports FROM attempts a JOIN bursts b ON a.trigger_id=b.trigger_id",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!(stage, "transaction-reverted");
        assert_eq!(count, 1);
        assert_eq!(net, -5090);
        let work = collection_work(&path, unix_ms().unwrap()).unwrap();
        assert!(work.details.is_empty());
        assert_eq!(work.indexes.len(), 1);
        let tx = connection.transaction().unwrap();
        apply_collection_update(
            &tx,
            &CollectionUpdate::Index {
                positions: vec![(key, 0)],
            },
        )
        .unwrap();
        tx.commit().unwrap();
        assert!(collection_work(&path, unix_ms().unwrap())
            .unwrap()
            .indexes
            .is_empty());
        initialize(&path, 14).unwrap();
        assert!(collection_work(&path, unix_ms().unwrap())
            .unwrap()
            .statuses
            .is_empty());
        drop(connection);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn older_terminal_observation_outranks_newer_broadcast_timestamp() {
        let path = std::env::temp_dir().join(format!(
            "arb-monitor-clock-order-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let mut submitted = event(1, MonitorStage::BroadcastSubmitted);
        submitted.payload.signature = Some("clock-order-public-signature".to_owned());
        submitted.payload.burst_send_index = Some(1);
        submitted.payload.last_valid_block_height = Some(100);
        submitted.observed_at_unix_ms = 2000;
        let mut terminal = submitted.clone();
        terminal.sequence = 2;
        terminal.observed_at_unix_ms = 1900;
        terminal.payload.stage = MonitorStage::TransactionReverted;
        for item in [submitted, terminal] {
            write_batch(
                &mut connection,
                &[WriteRequest {
                    event: item,
                    acknowledgement: oneshot::channel().0,
                }],
            )
            .unwrap();
        }
        let (stage, terminal): (String, bool) = connection
            .query_row("SELECT latest_stage,terminal FROM attempts", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(stage, "transaction-reverted");
        assert!(terminal);
        assert_eq!(
            collection_work(&path, unix_ms().unwrap())
                .unwrap()
                .details
                .len(),
            1
        );
        drop(connection);
        let _ = fs::remove_file(path);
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
    #[test]
    fn amount_intent_persists_null_movement_and_public_receive_leads() {
        let path = std::env::temp_dir().join(format!(
            "intent-journal-{}-{}.sqlite3",
            std::process::id(),
            unix_ms().unwrap()
        ));
        initialize(&path, 14).unwrap();
        let mut connection = open(&path).unwrap();
        let mut item = material_event(1, MonitorStage::ShredConfirmed);
        item.payload.trigger_evidence = Some(arb_contracts::TriggerEvidence::Predicted {
            state_slot: 98,
            state_version: 7,
            instruction_index: 2,
        });
        item.payload.trigger_reason = Some(arb_contracts::TriggerReason::LargeTradeIntent {
            valuation: arb_contracts::TradeValuation::LocalTokenInput,
        });
        item.payload.trigger_price_move_bps = None;
        item.payload.executed_trade_quote_lamports = Some(123);
        item.payload.shred_receipt_lead_us = Some(10_548);
        item.payload.shred_intent_ready_lead_us = Some(-3_793);
        assert!(item.validate().is_ok());
        write_batch(
            &mut connection,
            &[WriteRequest {
                event: item,
                acknowledgement: oneshot::channel().0,
            }],
        )
        .unwrap();
        let row:(String,Option<u32>,u64,i64,i64)=connection.query_row("SELECT trigger_reason,trigger_price_move_bps,executed_trade_quote_lamports,shred_receipt_lead_us,shred_intent_ready_lead_us FROM events",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap();
        assert!(row.0.contains("large-trade-intent"));
        assert_eq!((row.1, row.2, row.3, row.4), (None, 123, 10_548, -3_793));
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM attempts", [], |r| r.get::<_, u64>(0))
                .unwrap(),
            0
        );
        drop(connection);
        crate::reporter::material_events(&path, 0, 10).unwrap();
        let _ = std::fs::remove_file(path);
    }
}

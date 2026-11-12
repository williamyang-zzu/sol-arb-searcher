//! Queries replayable operational records and aggregate measurements.

use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

pub fn summary(path: &Path, since_ms: u64) -> Result<()> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    let mut statement = connection.prepare(
        "SELECT stage, COUNT(*) FROM events WHERE observed_at_ms >= ?1 GROUP BY stage ORDER BY COUNT(*) DESC",
    )?;
    println!("monitor_summary since_unix_ms={since_ms}");
    let rows = statement.query_map(params![to_i64(since_ms)?], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?))
    })?;
    for row in rows {
        let (stage, count) = row?;
        println!("stage={stage} count={count}");
    }
    let (attempts, average_cu, average_fee): (u64, Option<u64>, Option<u64>) = connection
        .query_row(
            "SELECT COUNT(*), CAST(AVG(compute_units) AS INTEGER), CAST(AVG(fee_lamports) AS INTEGER) FROM attempts WHERE first_observed_at_ms >= ?1",
            params![to_i64(since_ms)?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
    println!("attempts={attempts} average_cu={average_cu:?} average_fee_lamports={average_fee:?}");
    let (tip, net, missing): (u64, i64, u64) = connection.query_row(
        "SELECT COALESCE(SUM(paid_tip_lamports),0),COALESCE(SUM(net_wsol_delta_after_all_fees_lamports),0),SUM(CASE WHEN terminal=1 AND latest_stage IN ('transaction-landed','transaction-reverted') AND net_wsol_delta_after_all_fees_lamports IS NULL THEN 1 ELSE 0 END) FROM attempts WHERE first_observed_at_ms>=?1",
        params![to_i64(since_ms)?], |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, Option<u64>>(2)?.unwrap_or_default())),
    )?;
    println!("known_paid_tip_subtotal_lamports={tip} known_net_subtotal_lamports={net} missing_all_fee_metrics={missing}");
    let mut transports = connection.prepare("SELECT COALESCE(broadcast_mode,'legacy-unknown'),COUNT(*),CAST(AVG(broadcast_ack_latency_ms) AS INTEGER) FROM attempts WHERE first_observed_at_ms>=?1 GROUP BY broadcast_mode")?;
    for row in transports.query_map(params![to_i64(since_ms)?], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u64>(1)?,
            row.get::<_, Option<u64>>(2)?,
        ))
    })? {
        let (mode, count, ack) = row?;
        println!("broadcast_mode={mode} attempts={count} average_ack_latency_ms={ack:?}");
    }
    Ok(())
}

pub fn material_events(path: &Path, since_ms: u64, limit: usize) -> Result<()> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    // Read-only reporting must also work against archived pre-v6 databases.
    let has_reason = connection
        .prepare("PRAGMA table_info(events)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .any(|name| name == "trigger_reason");
    let reason_column = if has_reason { "trigger_reason" } else { "NULL" };
    let mut events = connection.prepare(&format!(
        "SELECT observed_at_ms, trigger_id, target_mint, trigger_venue, trigger_pool, trigger_slot, trigger_trade_side, trigger_trade_quote_lamports, trigger_price_move_bps, stage, trigger_evidence, shred_lead_ms, executed_price_move_bps, {reason_column} FROM events WHERE observed_at_ms >= ?1 AND stage IN ('material-event-detected','shred-predicted','shred-confirmed','shred-target-failed') ORDER BY observed_at_ms DESC, id DESC LIMIT ?2"
    ))?;
    let mut routes = connection.prepare(
        "SELECT stage, COALESCE(pump_pool,''), COALESCE(meteora_pool,''), COALESCE(route_rejection_reason,'') FROM events WHERE trigger_id = ?1 AND stage IN ('cross-venue-route-rejected','cross-venue-route-selected') ORDER BY observed_at_ms, id",
    )?;
    let rows = events.query_map(params![to_i64(since_ms)?, limit], |row| {
        Ok((
            row.get::<_, u64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, u64>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, u64>(7)?,
            row.get::<_, Option<u32>>(8)?,
            row.get::<_, String>(9)?,
            row.get::<_, Option<String>>(10)?,
            row.get::<_, Option<i64>>(11)?,
            row.get::<_, Option<u32>>(12)?,
            row.get::<_, Option<String>>(13)?,
        ))
    })?;
    for row in rows {
        let (
            observed,
            trigger_id,
            target,
            venue,
            trigger_pool,
            slot,
            side,
            quote,
            price_move,
            stage,
            evidence,
            lead,
            executed_movement,
            reason,
        ) = row?;
        println!(
            "material_event observed_at_ms={observed} trigger_id={trigger_id} target_mint={target} trigger_venue={venue} trigger_pool={trigger_pool} trigger_slot={slot} side={side} quote_lamports={quote} price_move_bps={price_move:?} reason={reason:?} stage={stage} evidence={evidence:?} shred_lead_ms={lead:?} executed_price_move_bps={executed_movement:?}"
        );
        let route_rows = routes.query_map(params![&trigger_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        for route in route_rows {
            let (stage, pump_pool, meteora_pool, reason) = route?;
            println!(
                "material_route trigger_id={trigger_id} stage={stage} pump_pool={pump_pool} meteora_pool={meteora_pool} reason={reason}"
            );
        }
    }
    Ok(())
}

pub fn attempts(path: &Path, since_ms: u64, successful_only: bool) -> Result<()> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    let condition = if successful_only {
        "AND latest_stage = 'transaction-landed'"
    } else {
        ""
    };
    let sql = format!(
        "SELECT attempt_key, COALESCE(signature,''), latest_stage, first_observed_at_ms, landed_slot, transaction_index, compute_units, fee_lamports, COALESCE(normalized_error,'') FROM attempts WHERE first_observed_at_ms >= ?1 {condition} ORDER BY first_observed_at_ms DESC LIMIT 500"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params![to_i64(since_ms)?], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, u64>(3)?,
            row.get::<_, Option<u64>>(4)?,
            row.get::<_, Option<u32>>(5)?,
            row.get::<_, Option<u64>>(6)?,
            row.get::<_, Option<u64>>(7)?,
            row.get::<_, String>(8)?,
        ))
    })?;
    for row in rows {
        let (key, signature, stage, observed, slot, index, cu, fee, error) = row?;
        println!(
            "attempt={key} signature={signature} stage={stage} observed_at_ms={observed} landed_slot={slot:?} transaction_index={index:?} cu={cu:?} fee_lamports={fee:?} error={error}"
        );
    }
    Ok(())
}

pub fn bursts(path: &Path, since_ms: u64) -> Result<()> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    let mut statement = connection.prepare(
        "SELECT trigger_id,COALESCE(target_mint,''),COALESCE(pump_pool,''),COALESCE(meteora_pool,''),COALESCE(trigger_venue,''),trigger_trade_quote_lamports,trigger_price_move_bps,COALESCE(started_at_ms,0),COALESCE(ended_at_ms,0),COALESCE(end_reason,''),scheduled_count,submitted_count,landed_success_count,no_profit_reject_count,other_failure_count,realized_gross_wsol_lamports,realized_net_wsol_lamports FROM bursts WHERE last_observed_at_ms >= ?1 ORDER BY last_observed_at_ms DESC LIMIT 500",
    )?;
    let rows = statement.query_map(params![to_i64(since_ms)?], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<u64>>(5)?,
            row.get::<_, Option<u32>>(6)?,
            row.get::<_, u64>(7)?,
            row.get::<_, u64>(8)?,
            row.get::<_, String>(9)?,
            row.get::<_, u64>(10)?,
            row.get::<_, u64>(11)?,
            row.get::<_, u64>(12)?,
            row.get::<_, u64>(13)?,
            row.get::<_, u64>(14)?,
            row.get::<_, i64>(15)?,
            row.get::<_, i64>(16)?,
        ))
    })?;
    for row in rows {
        let (
            trigger_id,
            mint,
            pump,
            meteora,
            venue,
            amount,
            move_bps,
            started,
            ended,
            reason,
            scheduled,
            submitted,
            landed,
            no_profit,
            other_failure,
            gross,
            net,
        ) = row?;
        println!(
            "burst={trigger_id} mint={mint} pump_pool={pump} meteora_pool={meteora} trigger_venue={venue} trigger_quote_lamports={amount:?} trigger_move_bps={move_bps:?} started_at_ms={started} ended_at_ms={ended} end_reason={reason} scheduled={scheduled} submitted={submitted} landed_success={landed} no_profit_rejects={no_profit} other_failures={other_failure} gross_wsol_delta_lamports={gross} net_after_tx_fee_lamports={net}"
        );
        let (paid_tip,net_all):(u64,i64)=connection.query_row(
            "SELECT realized_paid_tip_lamports,realized_net_all_fees_lamports FROM bursts WHERE trigger_id=?1",
            params![trigger_id],|row|Ok((row.get(0)?,row.get(1)?)))?;
        let missing:u64=connection.query_row("SELECT COUNT(*) FROM attempts WHERE trigger_id=?1 AND terminal=1 AND latest_stage IN ('transaction-landed','transaction-reverted') AND net_wsol_delta_after_all_fees_lamports IS NULL",params![trigger_id],|row|row.get(0))?;
        println!("burst_costs={trigger_id} paid_tip_lamports={paid_tip} net_after_all_fees_lamports={net_all} missing_all_fee_metrics={missing}");
    }
    Ok(())
}

pub fn failures(path: &Path, since_ms: u64) -> Result<()> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    let mut statement = connection.prepare(
        "SELECT COALESCE(normalized_error, latest_stage), COUNT(*) FROM attempts WHERE first_observed_at_ms >= ?1 AND (normalized_error IS NOT NULL OR latest_stage IN ('simulation-reverted','simulation-rpc-failed','broadcast-uncertain','transaction-reverted','transaction-expired')) GROUP BY COALESCE(normalized_error, latest_stage) ORDER BY COUNT(*) DESC",
    )?;
    let rows = statement.query_map(params![to_i64(since_ms)?], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?))
    })?;
    for row in rows {
        let (class, count) = row?;
        println!("error={class} count={count}");
    }
    Ok(())
}

pub fn show(path: &Path, identity: &str) -> Result<()> {
    let connection = Connection::open(path).context("failed to open Monitor database")?;
    let mut statement = connection.prepare(
        "SELECT producer, sequence, observed_at_ms, stage, COALESCE(signature,''), source_slot, landed_slot, transaction_index, compute_units, fee_lamports, COALESCE(normalized_error,'') FROM events WHERE signature = ?1 OR trigger_id = ?1 OR attempt_key = ?1 ORDER BY observed_at_ms, id",
    )?;
    let rows = statement.query_map(params![identity], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u64>(1)?,
            row.get::<_, u64>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<u64>>(5)?,
            row.get::<_, Option<u64>>(6)?,
            row.get::<_, Option<u32>>(7)?,
            row.get::<_, Option<u64>>(8)?,
            row.get::<_, Option<u64>>(9)?,
            row.get::<_, String>(10)?,
        ))
    })?;
    let mut found = false;
    for row in rows {
        found = true;
        let (producer, sequence, observed, stage, signature, source, landed, index, cu, fee, error) =
            row?;
        println!(
            "producer={producer} sequence={sequence} observed_at_ms={observed} stage={stage} signature={signature} source_slot={source:?} landed_slot={landed:?} transaction_index={index:?} cu={cu:?} fee_lamports={fee:?} error={error}"
        );
    }
    let mut sender = connection.prepare("SELECT COALESCE(broadcast_mode,'legacy-unknown'),configured_tip_lamports,paid_tip_lamports,broadcast_ack_latency_ms,net_wsol_delta_after_all_fees_lamports FROM attempts WHERE signature=?1 OR trigger_id=?1 OR attempt_key=?1 ORDER BY first_observed_at_ms")?;
    for row in sender.query_map(params![identity], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<u64>>(1)?,
            row.get::<_, Option<u64>>(2)?,
            row.get::<_, Option<u64>>(3)?,
            row.get::<_, Option<i64>>(4)?,
        ))
    })? {
        let (mode, configured, paid, ack, net) = row?;
        println!("broadcast_mode={mode} configured_tip_lamports={configured:?} paid_tip_lamports={paid:?} ack_latency_ms={ack:?} net_after_all_fees_lamports={net:?}");
    }
    if !found {
        bail!("no Monitor record matched the public identity");
    }
    let mut updates=connection.prepare("SELECT c.kind,c.body FROM collection_updates c JOIN attempts a ON a.attempt_key=c.attempt_key WHERE a.signature=?1 OR a.trigger_id=?1 OR a.attempt_key=?1 ORDER BY c.id")?;
    for row in updates.query_map(params![identity], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (kind, metrics) = row?;
        println!("collection_update kind={kind} public_metrics={metrics}");
    }
    Ok(())
}

fn to_i64(value: u64) -> Result<i64> {
    value.try_into().context("timestamp exceeds SQLite range")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_event_report_reads_public_route_fields() {
        let path = std::env::temp_dir().join(format!(
            "sol-arb-monitor-report-{}-{}.sqlite3",
            std::process::id(),
            crate::now_ms().unwrap()
        ));
        crate::store::initialize(&path, 14).unwrap();
        let connection = Connection::open(&path).unwrap();
        connection
            .execute(
                "INSERT INTO events(schema_version,producer,boot_id,sequence,observed_at_ms,stage,trigger_id,target_mint,trigger_venue,trigger_pool,trigger_slot,trigger_trade_side,trigger_trade_quote_lamports,trigger_price_move_bps) VALUES(2,'searcher',?1,1,1000,'material-event-detected','trigger','target','pump','trigger-pool',42,'buy',50000000,700)",
                params![[1_u8; 16].as_slice()],
            )
            .unwrap();
        drop(connection);
        material_events(&path, 0, 5).unwrap();
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch("ALTER TABLE events DROP COLUMN trigger_reason")
            .unwrap();
        drop(connection);
        material_events(&path, 0, 5).unwrap(); // Pre-v6 archive: reason remains Unknown, no migration write.
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}

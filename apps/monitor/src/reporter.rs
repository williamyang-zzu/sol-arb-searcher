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
    println!(
        "attempts={attempts} average_cu={} average_fee_lamports={}",
        average_cu.unwrap_or_default(),
        average_fee.unwrap_or_default()
    );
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
        "SELECT attempt_key, COALESCE(signature,''), latest_stage, first_observed_at_ms, COALESCE(landed_slot,0), COALESCE(transaction_index,0), COALESCE(compute_units,0), COALESCE(fee_lamports,0), COALESCE(normalized_error,'') FROM attempts WHERE first_observed_at_ms >= ?1 {condition} ORDER BY first_observed_at_ms DESC LIMIT 500"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params![to_i64(since_ms)?], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, u64>(3)?,
            row.get::<_, u64>(4)?,
            row.get::<_, u32>(5)?,
            row.get::<_, u64>(6)?,
            row.get::<_, u64>(7)?,
            row.get::<_, String>(8)?,
        ))
    })?;
    for row in rows {
        let (key, signature, stage, observed, slot, index, cu, fee, error) = row?;
        println!(
            "attempt={key} signature={signature} stage={stage} observed_at_ms={observed} landed_slot={slot} transaction_index={index} cu={cu} fee_lamports={fee} error={error}"
        );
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
        "SELECT producer, sequence, observed_at_ms, stage, COALESCE(signature,''), COALESCE(source_slot,0), COALESCE(landed_slot,0), COALESCE(transaction_index,0), COALESCE(compute_units,0), COALESCE(fee_lamports,0), COALESCE(normalized_error,'') FROM events WHERE signature = ?1 OR trigger_id = ?1 OR attempt_key = ?1 ORDER BY observed_at_ms, id",
    )?;
    let rows = statement.query_map(params![identity], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u64>(1)?,
            row.get::<_, u64>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, u64>(5)?,
            row.get::<_, u64>(6)?,
            row.get::<_, u32>(7)?,
            row.get::<_, u64>(8)?,
            row.get::<_, u64>(9)?,
            row.get::<_, String>(10)?,
        ))
    })?;
    let mut found = false;
    for row in rows {
        found = true;
        let (producer, sequence, observed, stage, signature, source, landed, index, cu, fee, error) =
            row?;
        println!(
            "producer={producer} sequence={sequence} observed_at_ms={observed} stage={stage} signature={signature} source_slot={source} landed_slot={landed} transaction_index={index} cu={cu} fee_lamports={fee} error={error}"
        );
    }
    if !found {
        bail!("no Monitor record matched the public identity");
    }
    Ok(())
}

fn to_i64(value: u64) -> Result<i64> {
    value.try_into().context("timestamp exceeds SQLite range")
}

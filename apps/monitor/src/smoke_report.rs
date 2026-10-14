//! Exact-manifest reporting reads `SQLite` only; it never performs an RPC query.
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{timeout_at, Instant};

pub fn manifest_signatures(bytes: &[u8]) -> Result<Vec<String>> {
    let value: Value = serde_json::from_slice(bytes).context("invalid broadcast manifest JSON")?;
    let rows = value
        .get("attempts")
        .and_then(Value::as_array)
        .or_else(|| value.as_array())
        .context("manifest must contain attempts")?;
    if rows.len() > 100_000 {
        bail!("broadcast manifest exceeds bounded size");
    }
    let mut unique = BTreeSet::new();
    let mut signatures = Vec::with_capacity(rows.len());
    for row in rows {
        let signature = row
            .get("signature")
            .and_then(Value::as_str)
            .context("manifest signature missing")?;
        signature
            .parse::<solana_signature::Signature>()
            .context("invalid public signature")?;
        if !unique.insert(signature.to_owned()) {
            bail!("duplicate signature in manifest");
        }
        signatures.push(signature.to_owned());
    }
    Ok(signatures)
}

#[allow(clippy::too_many_lines)] // Keep exact-manifest completeness and totals together.
pub fn snapshot(path: &Path, signatures: &[String]) -> Result<Value> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .context("Monitor database unavailable")?;
    connection.busy_timeout(Duration::from_millis(100))?;
    let transaction = connection.unchecked_transaction()?;
    let mut query=transaction.prepare("SELECT latest_stage,terminal,landed_slot,transaction_index,compute_units,fee_lamports,paid_tip_lamports,gross_wsol_delta_lamports,net_wsol_delta_after_all_fees_lamports,normalized_error,details_ready FROM attempts WHERE signature=?1 ORDER BY terminal DESC,latest_observed_at_ms DESC LIMIT 1")?;
    let (
        mut success,
        mut reverted,
        mut expired,
        mut unresolved,
        mut missing_details,
        mut missing_indexes,
        mut missing_financial,
    ) = (0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64, 0_u64);
    let (mut fees, mut tip, mut gross, mut net, mut total_cu, mut cu_count) =
        (0_u64, 0_u64, 0_i64, 0_i64, 0_u64, 0_u64);
    let mut attempts = Vec::with_capacity(signatures.len());
    for signature in signatures {
        let mut rows = query.query([signature])?;
        if let Some(row) = rows.next()? {
            let latest_stage: String = row.get(0)?;
            let terminal: bool = row.get(1)?;
            let landed_slot: Option<u64> = row.get(2)?;
            let index: Option<u32> = row.get(3)?;
            let cu: Option<u64> = row.get(4)?;
            let fee: Option<u64> = row.get(5)?;
            let paid_tip: Option<u64> = row.get(6)?;
            let delta: Option<i64> = row.get(7)?;
            let net_delta: Option<i64> = row.get(8)?;
            let error: Option<String> = row.get(9)?;
            let details_ready: bool = row.get(10)?;
            let state = match (terminal, latest_stage.as_str()) {
                (true, "transaction-landed") => {
                    success += 1;
                    "success"
                }
                (true, "transaction-reverted") => {
                    reverted += 1;
                    "reverted"
                }
                (true, "transaction-expired") => {
                    expired += 1;
                    "expired"
                }
                _ => {
                    unresolved += 1;
                    "unresolved"
                }
            };
            if matches!(state, "success" | "reverted") {
                missing_details += u64::from(!details_ready);
                missing_indexes += u64::from(index.is_none());
                missing_financial += u64::from(
                    fee.is_none() || paid_tip.is_none() || delta.is_none() || net_delta.is_none(),
                );
                fees = fees
                    .checked_add(fee.unwrap_or_default())
                    .context("fee total overflow")?;
                tip = tip
                    .checked_add(paid_tip.unwrap_or_default())
                    .context("tip total overflow")?;
                gross = gross
                    .checked_add(delta.unwrap_or_default())
                    .context("profit total overflow")?;
                net = net
                    .checked_add(net_delta.unwrap_or_default())
                    .context("net total overflow")?;
                if let Some(cu) = cu {
                    total_cu = total_cu.checked_add(cu).context("CU total overflow")?;
                    cu_count += 1;
                }
            }
            attempts.push(json!({"signature":signature,"terminal_state":state,"landed_slot":landed_slot,"transaction_index":index,"compute_units":cu,"fee_lamports":fee,"paid_tip_lamports":paid_tip,"gross_wsol_delta_lamports":delta,"net_wsol_delta_after_all_fees_lamports":net_delta,"normalized_error":error,"details_ready":details_ready}));
        } else {
            unresolved += 1;
            attempts.push(
                json!({"signature":signature,"terminal_state":"unresolved","record_missing":true}),
            );
        }
    }
    let financial_complete = unresolved == 0 && missing_financial == 0;
    Ok(
        json!({"version":3,"collection_source":"monitor","attempted":signatures.len(),"successful":success,"reverted":reverted,"expired":expired,"unresolved":unresolved,
        "missing_details":missing_details,"missing_indexes":missing_indexes,"missing_all_fee_metrics":missing_financial,
        "terminal_states_complete":unresolved==0,"financial_totals_complete":financial_complete,
        "complete":unresolved==0&&missing_details==0&&missing_financial==0,
        "total_fee_lamports":financial_complete.then_some(fees),"total_paid_tip_lamports":financial_complete.then_some(tip),
        "total_gross_wsol_delta_lamports":financial_complete.then_some(gross),"total_net_wsol_delta_after_all_fees_lamports":financial_complete.then_some(net),
        "known_fee_subtotal_lamports":fees,"known_paid_tip_subtotal_lamports":tip,"known_net_subtotal_lamports":net,
        "average_cu":(cu_count!=0).then(||total_cu/cu_count),"attempts":attempts}),
    )
}

pub async fn export(
    database: PathBuf,
    manifest: PathBuf,
    output: PathBuf,
    wait: Duration,
) -> Result<()> {
    if output == manifest
        || output == database
        || output.extension().and_then(|v| v.to_str()) != Some("json")
    {
        bail!("report output must be a separate JSON file");
    }
    let signatures = manifest_signatures(
        &tokio::fs::read(manifest)
            .await
            .context("cannot read broadcast manifest [path redacted]")?,
    )?;
    let deadline = Instant::now() + wait;
    let unknown_attempts:Vec<_>=signatures.iter().map(|signature|json!({"signature":signature,"terminal_state":"unresolved","record_unavailable":true})).collect();
    let mut latest = json!({"version":3,"collection_source":"monitor","attempted":signatures.len(),"successful":0,"reverted":0,"expired":0,"unresolved":signatures.len(),"complete":false,"terminal_states_complete":false,"financial_totals_complete":false,"missing_details":null,"missing_indexes":null,"total_fee_lamports":null,"total_paid_tip_lamports":null,"total_net_wsol_delta_after_all_fees_lamports":null,"attempts":unknown_attempts});
    loop {
        let (path, identities) = (database.clone(), signatures.clone());
        // Zero wait means one local snapshot, not skipping a potentially large read.
        let read_deadline = if wait.is_zero() {
            Instant::now() + Duration::from_secs(5)
        } else {
            deadline
        };
        let read_result = timeout_at(
            read_deadline,
            tokio::task::spawn_blocking(move || snapshot(&path, &identities)),
        )
        .await;
        if let Ok(Ok(Ok(report))) = read_result {
            latest = report;
        } else {
            latest["collection_error"] = json!("database-read-unavailable-or-deadline");
            tracing::warn!(
                error_class = "database-read",
                "Monitor report snapshot is unavailable"
            );
        }
        if latest["complete"] == true || Instant::now() >= deadline || wait.is_zero() {
            break;
        }
        tokio::time::sleep_until(deadline.min(Instant::now() + Duration::from_millis(250))).await;
    }
    latest["stop_reason"] = json!(if latest["complete"] == true {
        "collection-complete"
    } else {
        "collection-deadline"
    });
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(parent).await?;
    }
    let temporary = output.with_extension("tmp");
    tokio::fs::write(&temporary, serde_json::to_vec_pretty(&latest)?)
        .await
        .context("cannot write Monitor report [path redacted]")?;
    #[cfg(unix)]
    tokio::fs::set_permissions(
        &temporary,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .await?;
    tokio::fs::rename(temporary, output)
        .await
        .context("cannot publish Monitor report [path redacted]")?;
    println!("monitor_smoke_result attempted={} successful={} reverted={} expired={} unresolved={} missing_details={} missing_indexes={} financial_totals_complete={}",latest["attempted"],latest["successful"],latest["reverted"],latest["expired"],latest["unresolved"],latest["missing_details"],latest["missing_indexes"],latest["financial_totals_complete"]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_rejects_missing_duplicate_and_malformed_signatures() {
        let signature = solana_signature::Signature::from([1; 64]).to_string();
        assert_eq!(
            manifest_signatures(
                &serde_json::to_vec(&json!({"attempts":[{"signature":signature}]})).unwrap()
            )
            .unwrap()
            .len(),
            1
        );
        assert!(manifest_signatures(
            &serde_json::to_vec(
                &json!({"attempts":[{"signature":signature},{"signature":signature}]})
            )
            .unwrap()
        )
        .is_err());
        assert!(manifest_signatures(br#"{"attempts":[{"signature":"bad"}]}"#).is_err());
    }

    #[tokio::test]
    async fn missing_records_export_on_deadline_without_creating_database_or_zero_totals() {
        let root = std::env::temp_dir().join(format!(
            "arb-monitor-report-deadline-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        tokio::fs::create_dir(&root).await.unwrap();
        let manifest = root.join("broadcasts.json");
        let output = root.join("report.json");
        let database = root.join("missing.sqlite3");
        tokio::fs::write(&manifest,serde_json::to_vec(&json!({"attempts":[{"signature":solana_signature::Signature::from([15;64]).to_string()}]})).unwrap()).await.unwrap();
        let start = Instant::now();
        export(
            database.clone(),
            manifest.clone(),
            output.clone(),
            Duration::from_millis(100),
        )
        .await
        .unwrap();
        assert!(start.elapsed() < Duration::from_millis(500));
        assert!(!database.exists());
        let report: Value =
            serde_json::from_slice(&tokio::fs::read(&output).await.unwrap()).unwrap();
        assert_eq!(report["unresolved"], 1);
        assert_eq!(report["financial_totals_complete"], false);
        assert!(report["total_fee_lamports"].is_null());
        tokio::fs::remove_file(manifest).await.unwrap();
        tokio::fs::remove_file(output).await.unwrap();
        tokio::fs::remove_dir(root).await.unwrap();
    }
}

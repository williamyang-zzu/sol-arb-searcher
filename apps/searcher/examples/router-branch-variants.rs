//! Offline, unsigned V1 counterfactual fixtures; never a signing/sending interface.
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sol_arb_searcher::shred::wire;
use std::io::Write;
fn main() {
    if run().is_err() {
        eprintln!("local V1 fixture preparation failed [redacted]");
        std::process::exit(2);
    }
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 3,
        "usage: router-branch-variants AXIOM_BANK_JSON NEW_OUTPUT_JSON"
    );
    ensure!(
        std::fs::metadata(&args[1])?.len() <= 96 * 1024 * 1024,
        "bank budget"
    );
    let bank: Value = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let target = &bank["target"];
    let outer = target["instructions"].as_array().context("instructions")?;
    let calls: Vec<_> = outer
        .iter()
        .filter(|x| x["program"] == "FLASHX8DrLbgeR8FcfNV1F5krxYcYMUdBkrP1EPBtxB9")
        .collect();
    ensure!(calls.len() == 2, "two Axiom calls");
    let data = |ix: &Value| -> Result<Vec<u8>> {
        ix["data"]
            .as_array()
            .context("data")?
            .iter()
            .map(|x| u8::try_from(x.as_u64().context("byte")?).map_err(Into::into))
            .collect()
    };
    let setup = data(calls[0])?;
    let main = data(calls[1])?;
    ensure!(
        setup.len() == 10
            && setup[0] == 1
            && setup[9] == 254
            && main.len() == 23
            && main[0] == 0
            && main[17..] == [0, 2, 53, 0, 50, 0]
            && setup[1..9] == main[1..9],
        "original evidenced buy branch"
    );
    let raw = STANDARD.decode(
        target["transaction_base64"]
            .as_str()
            .context("transaction")?,
    )?;
    let original_amount = u64::from_le_bytes(main[1..9].try_into()?);
    let mut rows = vec![
        json!({"scenario":"original-input-and-reference","amount":original_amount,"transaction_base64":STANDARD.encode(&raw)}),
    ];
    for (scenario, amount) in [
        ("original-input-low-reference", original_amount),
        ("small-1sol-low-reference", 1_000_000_000),
        ("small-0.1sol-low-reference", 100_000_000),
    ] {
        let mut s = setup.clone();
        let mut m = main.clone();
        s[1..9].copy_from_slice(&amount.to_le_bytes());
        m[1..9].copy_from_slice(&amount.to_le_bytes());
        m[9..17].copy_from_slice(&1_u64.to_le_bytes());
        let modified = wire::fixture_v1_instruction_data(
            &raw,
            &[
                (
                    usize::try_from(calls[0]["index"].as_u64().context("setup index")?)?,
                    s,
                ),
                (
                    usize::try_from(calls[1]["index"].as_u64().context("main index")?)?,
                    m,
                ),
            ],
        )?;
        rows.push(json!({"scenario":scenario,"amount":amount,"transaction_base64":STANDARD.encode(modified)}));
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&args[2])?.write_all(&serde_json::to_vec_pretty(&json!({"local_only":true,"signature_verification_required_forbidden_on_live_send":true,"original_signatures_do_not_authenticate_counterfactuals":true,"rows":rows}))?)?;
    println!("prepared four unsigned local-only original-version cases");
    Ok(())
}

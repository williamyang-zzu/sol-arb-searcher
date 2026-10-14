//! Independent transaction outcome monitor entry point.

mod classifier;
mod collector;
mod config;
mod reporter;
mod server;
mod smoke_report;
mod store;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use sol_arb_executor_client::broadcaster::RpcTransport;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .compact()
        .init();
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref().unwrap_or("serve") {
        "serve" => serve().await,
        "smoke-report" => {
            let (manifest,output,wait)=smoke_report_arguments(&mut arguments)?;
            smoke_report::export(config::database_path(),manifest,output,wait).await
        }
        "summary" => reporter::summary(&config::database_path(), since(&mut arguments)?),
        "material-events" => {
            let (since_ms, limit) = material_event_query(&mut arguments)?;
            reporter::material_events(&config::database_path(), since_ms, limit)
        }
        "attempts" => reporter::attempts(&config::database_path(), since(&mut arguments)?, false),
        "bursts" => reporter::bursts(&config::database_path(), since(&mut arguments)?),
        "successful" => reporter::attempts(&config::database_path(), since(&mut arguments)?, true),
        "failures" => reporter::failures(&config::database_path(), since(&mut arguments)?),
        "show" => {
            let identity = arguments
                .next()
                .context("show requires a public signature, Trigger ID, or attempt key")?;
            reporter::show(&config::database_path(), &identity)
        }
        _ => bail!("unknown command; use serve, summary, material-events, bursts, attempts, successful, failures, or show"),
    }
}

fn smoke_report_arguments(
    arguments: &mut impl Iterator<Item = String>,
) -> Result<(std::path::PathBuf, std::path::PathBuf, Duration)> {
    let (mut manifest, mut output, mut wait) = (None, None, Duration::from_secs(90));
    while let Some(argument) = arguments.next() {
        let value = arguments
            .next()
            .context("smoke-report option requires a value")?;
        match argument.as_str() {
            "--manifest" => manifest = Some(std::path::PathBuf::from(value)),
            "--output" => output = Some(std::path::PathBuf::from(value)),
            "--wait-ms" => {
                let ms = value.parse::<u64>().context("invalid report wait")?;
                if ms > 600_000 {
                    bail!("report wait exceeds bounded limit");
                }
                wait = Duration::from_millis(ms);
            }
            _ => bail!("unknown smoke-report option"),
        }
    }
    Ok((
        manifest.context("--manifest is required")?,
        output.context("--output is required")?,
        wait,
    ))
}

async fn serve() -> Result<()> {
    let config = config::MonitorConfig::from_env()?;
    store::initialize(&config.database_path, config.retention_days)?;
    let writer = store::spawn_writer(config.database_path.clone(), config.queue_capacity)?;
    let transport = RpcTransport::new(config.rpc_url, config.rpc_timeout)?;
    let mut collector_task = tokio::spawn(collector::run(
        config.database_path.clone(),
        writer.clone(),
        transport,
        config.poll_interval,
        config.rpc_max_in_flight,
        config.rpc_requests_per_second,
        config.rpc_timeout,
    ));
    tracing::info!("Monitor is ready on a private local Unix socket");
    let result = tokio::select! {
        result = server::serve(config.socket_path.clone(), writer) => result,
        signal = tokio::signal::ctrl_c() => signal.context("failed to install Monitor shutdown signal"),
        _ = &mut collector_task => Err(anyhow::anyhow!("Monitor collector stopped; restart is required")),
    };
    collector_task.abort();
    server::cleanup(&config.socket_path);
    result
}

fn material_event_query(arguments: &mut impl Iterator<Item = String>) -> Result<(u64, usize)> {
    let mut duration = Duration::from_secs(12 * 60 * 60);
    let mut limit = 20_usize;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--since" => {
                let value = arguments.next().context("--since requires a duration")?;
                duration = parse_duration(&value)?;
            }
            "--limit" => {
                let value = arguments.next().context("--limit requires a number")?;
                limit = value.parse::<usize>().context("--limit is invalid")?;
                if !(1..=500).contains(&limit) {
                    bail!("--limit must be between 1 and 500");
                }
            }
            _ => bail!("only --since <duration> and --limit <count> are supported"),
        }
    }
    let since_ms = now_ms()?.saturating_sub(
        duration
            .as_millis()
            .try_into()
            .context("query duration exceeds u64")?,
    );
    Ok((since_ms, limit))
}

fn since(arguments: &mut impl Iterator<Item = String>) -> Result<u64> {
    let mut duration = Duration::from_secs(12 * 60 * 60);
    while let Some(argument) = arguments.next() {
        if argument != "--since" {
            bail!("only --since <duration> is supported");
        }
        let value = arguments.next().context("--since requires a duration")?;
        duration = parse_duration(&value)?;
    }
    Ok(now_ms()?.saturating_sub(
        duration
            .as_millis()
            .try_into()
            .context("query duration exceeds u64")?,
    ))
}

fn parse_duration(value: &str) -> Result<Duration> {
    let (number, multiplier) = match value.as_bytes().last().copied() {
        Some(b'm') => (&value[..value.len() - 1], 60),
        Some(b'h') => (&value[..value.len() - 1], 60 * 60),
        Some(b'd') => (&value[..value.len() - 1], 24 * 60 * 60),
        _ => bail!("duration must end in m, h, or d"),
    };
    let number = number
        .parse::<u64>()
        .context("duration number is invalid")?;
    if number == 0 {
        bail!("duration must be greater than zero");
    }
    number
        .checked_mul(multiplier)
        .map(Duration::from_secs)
        .context("duration overflowed")
}

fn now_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before Unix epoch")?
        .as_millis()
        .try_into()
        .context("Unix timestamp exceeds u64")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_material_event_query_options() {
        let mut arguments = vec![
            "--since".to_owned(),
            "2h".to_owned(),
            "--limit".to_owned(),
            "5".to_owned(),
        ]
        .into_iter();
        let (_, limit) = material_event_query(&mut arguments).unwrap();
        assert_eq!(limit, 5);
        let mut invalid = vec!["--limit".to_owned(), "0".to_owned()].into_iter();
        assert!(material_event_query(&mut invalid).is_err());
    }

    #[test]
    fn parses_bounded_human_query_durations() {
        assert_eq!(parse_duration("30m").unwrap(), Duration::from_secs(1_800));
        assert_eq!(parse_duration("12h").unwrap(), Duration::from_secs(43_200));
        assert_eq!(parse_duration("7d").unwrap(), Duration::from_secs(604_800));
        assert!(parse_duration("0h").is_err());
        assert!(parse_duration("12").is_err());
    }
}

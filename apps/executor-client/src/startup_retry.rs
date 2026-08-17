//! Bounded retry policy for read-only RPC calls required during process startup.

use std::{future::Future, time::Duration};

use anyhow::{anyhow, Context, Result};
use tokio::time::sleep;

const MAX_BACKOFF: Duration = Duration::from_secs(2);

/// Retries a startup operation with bounded exponential backoff.
///
/// # Errors
///
/// Returns the final operation error after `max_attempts` have been exhausted,
/// or an error immediately when the policy contains zero attempts.
pub async fn retry<T, F, Fut>(
    operation: &'static str,
    max_attempts: u32,
    initial_backoff: Duration,
    mut call: F,
) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    if max_attempts == 0 {
        return Err(anyhow!(
            "startup retry policy requires at least one attempt"
        ));
    }
    let mut delay = initial_backoff;
    for attempt in 1..=max_attempts {
        match call().await {
            Ok(value) => return Ok(value),
            Err(error) if attempt < max_attempts => {
                tracing::warn!(
                    operation,
                    attempt,
                    max_attempts,
                    retry_delay_ms = delay.as_millis(),
                    error = %error,
                    "startup RPC operation failed; retry scheduled"
                );
                sleep(delay).await;
                delay = delay.saturating_mul(2).min(MAX_BACKOFF);
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("{operation} failed after {max_attempts} attempts"));
            }
        }
    }
    unreachable!("non-zero bounded attempt loop must return")
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use super::*;

    #[tokio::test]
    async fn succeeds_after_transient_failures() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let observed = attempts.clone();
        let result = retry("test operation", 4, Duration::from_millis(1), move || {
            let observed = observed.clone();
            async move {
                let attempt = observed.fetch_add(1, Ordering::SeqCst) + 1;
                if attempt < 3 {
                    anyhow::bail!("transient failure");
                }
                Ok(7_u64)
            }
        })
        .await
        .unwrap();

        assert_eq!(result, 7);
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn stops_after_the_configured_attempt_limit() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let observed = attempts.clone();
        let error = retry::<(), _, _>("test operation", 3, Duration::from_millis(1), move || {
            let observed = observed.clone();
            async move {
                observed.fetch_add(1, Ordering::SeqCst);
                anyhow::bail!("persistent failure")
            }
        })
        .await
        .unwrap_err();

        assert_eq!(attempts.load(Ordering::SeqCst), 3);
        assert!(error.to_string().contains("failed after 3 attempts"));
    }
}

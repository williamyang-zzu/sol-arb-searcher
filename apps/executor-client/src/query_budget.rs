//! Bounded query-only RPC work. This budget never controls transaction sending.
use std::{
    future::{poll_fn, Future},
    sync::Arc,
    task::Poll,
    time::Duration,
};

use anyhow::{anyhow, Result};
use tokio::{
    sync::{Mutex, Semaphore},
    time::{timeout_at, Instant},
};

#[derive(Clone)]
pub struct QueryBudget {
    started: Arc<std::sync::atomic::AtomicU64>,
    permits: Arc<Semaphore>,
    next_start: Arc<Mutex<Instant>>,
    spacing: Duration,
    timeout: Duration,
}

impl QueryBudget {
    /// Creates a bounded, non-bursting query budget.
    /// # Errors
    /// Rejects zero concurrency, rate or request timeout.
    pub fn new(concurrency: usize, requests_per_second: u32, timeout: Duration) -> Result<Self> {
        if concurrency == 0 || requests_per_second == 0 || timeout.is_zero() {
            return Err(anyhow!("invalid query RPC budget"));
        }
        Self::with_spacing(
            concurrency,
            Duration::from_nanos(1_000_000_000_u64.div_ceil(u64::from(requests_per_second))),
            timeout,
        )
    }

    /// # Errors
    /// Rejects empty budgets. This controls queries, never transaction cadence.
    pub fn with_spacing(concurrency: usize, spacing: Duration, timeout: Duration) -> Result<Self> {
        if concurrency == 0 || spacing.is_zero() || timeout.is_zero() {
            return Err(anyhow!("invalid query RPC budget"));
        }
        Ok(Self {
            started: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            permits: Arc::new(Semaphore::new(concurrency)),
            next_start: Arc::new(Mutex::new(Instant::now())),
            spacing,
            timeout,
        })
    }

    #[must_use]
    pub fn started_requests(&self) -> u64 {
        self.started.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Rate-limits requests; an optional hard deadline includes queue/rate waits.
    /// # Errors
    /// Returns a sanitized timeout or the already-redacted transport error.
    pub async fn call<T>(
        &self,
        deadline: Option<Instant>,
        request: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        let work = async {
            let _permit = self
                .permits
                .acquire()
                .await
                .map_err(|_| anyhow!("query budget stopped"))?;
            let mut next = self.next_start.lock().await;
            tokio::time::sleep_until(*next).await;
            let request_deadline = deadline.map_or_else(
                || Instant::now() + self.timeout,
                |end| end.min(Instant::now() + self.timeout),
            );
            let mut request = std::pin::pin!(timeout_at(request_deadline, request));
            // Fence only initial polling, not the network RTT. Anchoring before
            // this poll lets setup/scheduling delay compress later RPC starts.
            self.started
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let initial = poll_fn(|cx| Poll::Ready(request.as_mut().poll(cx))).await;
            *next = Instant::now() + self.spacing;
            drop(next);
            match initial {
                Poll::Ready(result) => result,
                Poll::Pending => request.await,
            }
            .map_err(|_| anyhow!("query RPC timeout"))?
        };
        if let Some(end) = deadline {
            timeout_at(end, work)
                .await
                .map_err(|_| anyhow!("query deadline exceeded"))?
        } else {
            work.await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::task::JoinSet;

    #[tokio::test(start_paused = true)]
    async fn bounds_concurrency_and_request_start_rate() {
        let budget = QueryBudget::new(4, 20, Duration::from_secs(2)).unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let high = Arc::new(AtomicUsize::new(0));
        let starts = Arc::new(Mutex::new(Vec::new()));
        let mut tasks = JoinSet::new();
        for _ in 0..100 {
            let (budget, active, high, starts) =
                (budget.clone(), active.clone(), high.clone(), starts.clone());
            tasks.spawn(async move {
                budget
                    .call(None, async {
                        let n = active.fetch_add(1, Ordering::SeqCst) + 1;
                        high.fetch_max(n, Ordering::SeqCst);
                        starts.lock().await.push(Instant::now());
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        active.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    })
                    .await
                    .unwrap();
            });
        }
        while tasks.join_next().await.is_some() {}
        assert!(high.load(Ordering::SeqCst) <= 4);
        assert!(
            high.load(Ordering::SeqCst) > 1,
            "query RTTs must remain concurrent"
        );
        let starts = starts.lock().await;
        assert!(starts
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= Duration::from_millis(50)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn slow_initial_poll_cannot_compress_query_start_spacing() {
        let budget = QueryBudget::new(2, 20, Duration::from_secs(2)).unwrap();
        let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (entered_sender, entered_receiver) = tokio::sync::oneshot::channel();
        let first_budget = budget.clone();
        let first_starts = starts.clone();
        let first = tokio::spawn(async move {
            first_budget
                .call(None, async {
                    entered_sender.send(()).unwrap();
                    // Reproduce a scheduling/setup delay after admission but before RPC start.
                    std::thread::sleep(Duration::from_millis(40));
                    first_starts.lock().unwrap().push((1, Instant::now()));
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    Ok(())
                })
                .await
                .unwrap();
        });
        entered_receiver.await.unwrap();
        budget
            .call(None, async {
                starts.lock().unwrap().push((2, Instant::now()));
                Ok(())
            })
            .await
            .unwrap();
        first.await.unwrap();
        let starts = starts.lock().unwrap();
        let first = starts.iter().find(|(id, _)| *id == 1).unwrap().1;
        let second = starts.iter().find(|(id, _)| *id == 2).unwrap().1;
        let spacing = second.saturating_duration_since(first);
        assert!(
            spacing >= Duration::from_millis(50),
            "query starts compressed to {spacing:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn hard_deadline_covers_network_and_budget_wait() {
        let budget = QueryBudget::new(1, 1, Duration::from_secs(30)).unwrap();
        let start = Instant::now();
        assert!(budget
            .call(
                Some(start + Duration::from_millis(100)),
                std::future::pending::<Result<()>>()
            )
            .await
            .is_err());
        assert_eq!(start.elapsed(), Duration::from_millis(100));
        assert!(budget
            .call(Some(start + Duration::from_millis(200)), async { Ok(()) })
            .await
            .is_err());
        assert_eq!(start.elapsed(), Duration::from_millis(200));
    }
}

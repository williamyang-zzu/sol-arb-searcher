//! Bounded newest-value-preserving queue for short-lived execution events.

use std::{collections::VecDeque, sync::Arc};

use crate::wallet_preparer::{WalletLease, WalletReadiness};
use arb_contracts::{ExecutionTrigger, TriggerId};
use tokio::sync::{Mutex, Notify};

pub struct ReceivedTrigger {
    pub trigger: ExecutionTrigger,
    pub received: std::time::Instant,
    pub wallet_lease: Option<WalletLease>,
}
impl std::ops::Deref for ReceivedTrigger {
    type Target = ExecutionTrigger;
    fn deref(&self) -> &Self::Target {
        &self.trigger
    }
}

#[derive(Clone)]
pub struct TriggerQueue {
    inner: Arc<Inner>,
}

struct Inner {
    capacity: usize,
    values: Mutex<VecDeque<ReceivedTrigger>>,
    wallet: std::sync::RwLock<Option<WalletReadiness>>,
    revoked: Mutex<VecDeque<TriggerId>>,
    notify: Notify,
}

impl TriggerQueue {
    #[must_use]
    /// Creates a bounded freshness queue.
    ///
    /// # Panics
    ///
    /// Panics when `capacity` is zero. Runtime configuration rejects zero
    /// before constructing the queue.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "trigger queue capacity must be non-zero");
        Self {
            inner: Arc::new(Inner {
                capacity,
                values: Mutex::new(VecDeque::with_capacity(capacity)),
                wallet: std::sync::RwLock::new(None),
                revoked: Mutex::new(VecDeque::new()),
                notify: Notify::new(),
            }),
        }
    }

    /// # Panics
    /// A poisoned local attachment lock fails closed.
    pub fn set_wallet(&self, wallet: WalletReadiness) {
        *self
            .inner
            .wallet
            .write()
            .expect("trigger wallet attachment") = Some(wallet);
    }

    /// Inserts the newest event and returns whether the oldest event was evicted.
    pub async fn push(&self, trigger: ExecutionTrigger) -> bool {
        self.push_at(trigger, std::time::Instant::now()).await
    }

    /// # Panics
    /// A poisoned local attachment lock fails closed.
    pub async fn push_at(&self, trigger: ExecutionTrigger, received: std::time::Instant) -> bool {
        let wallet = self
            .inner
            .wallet
            .read()
            .expect("trigger wallet attachment")
            .clone();
        let wallet_lease = wallet.as_ref().and_then(|wallet| {
            match wallet.acquire_diagnosed(&trigger.candidate, received) {
                Ok(lease) => Some(lease),
                Err(reason) => {
                    tracing::info!(trigger_id = ?trigger.trigger_id,
                        target_mint = %trigger.candidate.key.target_mint,
                        needs_cashback = trigger.candidate.market.pump_is_cashback_coin,
                        reason = reason.label(),
                        "local wallet ingress not ready");
                    None
                }
            }
        });
        if self.is_revoked(trigger.trigger_id).await {
            return false;
        }
        let mut values = self.inner.values.lock().await;
        let evicted = if values.len() >= self.inner.capacity {
            values.pop_front();
            true
        } else {
            false
        };
        values.push_back(ReceivedTrigger {
            trigger,
            received,
            wallet_lease,
        });
        drop(values);
        self.inner.notify.notify_one();
        evicted
    }

    pub async fn pop(&self) -> ExecutionTrigger {
        self.pop_with_receipt().await.trigger
    }

    pub async fn pop_with_receipt(&self) -> ReceivedTrigger {
        loop {
            let notified = self.inner.notify.notified();
            if let Some(value) = self.inner.values.lock().await.pop_front() {
                return value;
            }
            notified.await;
        }
    }

    pub async fn clear(&self) -> usize {
        let mut values = self.inner.values.lock().await;
        let removed = values.len();
        values.clear();
        removed
    }

    /// Revocation concerns only this predicted target, never a token blacklist.
    pub async fn revoke(&self, id: TriggerId) {
        let mut revoked = self.inner.revoked.lock().await;
        if !revoked.contains(&id) {
            revoked.push_back(id);
        }
        while revoked.len() > 1024 {
            revoked.pop_front();
        }
        self.inner
            .values
            .lock()
            .await
            .retain(|t| t.trigger_id != id);
        self.inner.notify.notify_one();
    }

    pub async fn is_revoked(&self, id: TriggerId) -> bool {
        self.inner.revoked.lock().await.contains(&id)
    }

    pub async fn revocations(&self) -> Vec<TriggerId> {
        self.inner.revoked.lock().await.iter().copied().collect()
    }

    #[cfg(test)]
    async fn len(&self) -> usize {
        self.inner.values.lock().await.len()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use arb_contracts::{
        Address, CandidateKey, CandidateUpdate, ExecutionProfileId, MarketExecutionContext,
        SnapshotRef, TriggerId, TriggerVenue,
    };

    use super::*;

    pub(crate) fn trigger(byte: u8) -> ExecutionTrigger {
        let key = CandidateKey {
            target_mint: Address::new([byte; 32]),
            pump_pool: Address::new([2; 32]),
            meteora_pool: Address::new([3; 32]),
        };
        ExecutionTrigger {
            reason: arb_contracts::TriggerReason::PriceMovement,
            evidence: arb_contracts::TriggerEvidence::Executed,
            trigger_id: TriggerId([byte; 32]),
            execution_profile_id: ExecutionProfileId(1),
            trigger_venue: TriggerVenue::Pump,
            trigger_slot: 10,
            observed_at_unix_ms: 1,
            trigger_signature: format!("signature-{byte}"),
            trigger_trade_quote_lamports: 50_000_000,
            trigger_price_move_bps: Some(700),
            observed_route: None,
            valid_until_slot: 15,
            candidate: CandidateUpdate {
                candidate_id: key.id(),
                candidate_version: 1,
                execution_profile_id: ExecutionProfileId(1),
                key,
                snapshot: SnapshotRef {
                    source_slot: 10,
                    version: 1,
                    observed_at_unix_ms: 1,
                },
                valid_until_slot: 15,
                market: MarketExecutionContext {
                    target_token_program: Address::new([4; 32]),
                    pump_is_cashback_coin: false,
                    pump_global_config: Address::new([5; 32]),
                    pump_base_vault: Address::new([6; 32]),
                    pump_quote_vault: Address::new([7; 32]),
                    pump_protocol_fee_recipient: Address::new([8; 32]),
                    pump_buyback_fee_recipient: Address::new([9; 32]),
                    pump_coin_creator: Address::new([10; 32]),
                    meteora_bitmap_extension: None,
                    meteora_reserve_x: Address::new([11; 32]),
                    meteora_reserve_y: Address::new([12; 32]),
                    meteora_oracle: Address::new([13; 32]),
                    meteora_bin_arrays: vec![Address::new([14; 32])],
                },
            },
        }
    }

    #[tokio::test]
    async fn full_queue_evicts_oldest_and_keeps_newest() {
        let queue = TriggerQueue::new(2);
        assert!(!queue.push(trigger(1)).await);
        assert!(!queue.push(trigger(2)).await);
        assert!(queue.push(trigger(3)).await);
        assert_eq!(queue.len().await, 2);
        assert_eq!(queue.pop().await.trigger_id, TriggerId([2; 32]));
        assert_eq!(queue.pop().await.trigger_id, TriggerId([3; 32]));
    }

    #[tokio::test]
    async fn target_revocation_survives_preparation_and_does_not_blacklist_mint() {
        let queue = TriggerQueue::new(2);
        queue.push(trigger(1)).await;
        queue.push(trigger(2)).await;
        queue.revoke(TriggerId([1; 32])).await;
        assert!(queue.is_revoked(TriggerId([1; 32])).await);
        queue.push(trigger(1)).await;
        assert_eq!(queue.len().await, 1);
        assert_eq!(queue.pop().await.trigger_id, TriggerId([2; 32]));
        let mut next = trigger(1);
        next.trigger_id = TriggerId([3; 32]);
        queue.push(next).await;
        assert_eq!(queue.pop().await.trigger_id, TriggerId([3; 32]));
    }

    #[tokio::test]
    async fn twenty_distinct_events_keep_only_the_two_freshest() {
        let queue = TriggerQueue::new(2);
        for byte in 1..=20 {
            queue.push(trigger(byte)).await;
        }
        assert_eq!(queue.len().await, 2);
        assert_eq!(queue.pop().await.trigger_id, TriggerId([19; 32]));
        assert_eq!(queue.pop().await.trigger_id, TriggerId([20; 32]));
    }
}

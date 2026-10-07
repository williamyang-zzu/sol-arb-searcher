//! Bounded coalescing buffer for WSS updates received during RPC reconciliation.

use std::collections::BTreeMap;

use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;

/// A FIFO account-consumer acknowledgement, not the live slot clock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppliedReplayCursor {
    pub connection_id: u64,
    pub completed_slot: u64,
}

/// Ordinary transport reconnects may reuse only the preceding connection's
/// acknowledged state. A failed replay / overflow must not reuse that cursor.
#[must_use]
pub fn runtime_resume_request(
    cursor: Option<AppliedReplayCursor>,
    previous_connection: u64,
    overlap_slots: u64,
    max_replay_slots: u64,
) -> Option<crate::ingestion::ResumeRequest> {
    cursor
        .filter(|cursor| cursor.connection_id == previous_connection)
        .map(|cursor| crate::ingestion::ResumeRequest {
            checkpoint_slot: cursor.completed_slot,
            overlap_slots,
            max_replay_slots,
        })
}

pub struct RecoveryBuffer {
    capacity: usize,
    accounts: BTreeMap<Address, AccountSnapshot>,
    token_programs: BTreeMap<Address, Address>,
}

impl RecoveryBuffer {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            accounts: BTreeMap::new(),
            token_programs: BTreeMap::new(),
        }
    }

    /// Coalesces updates by account and returns false instead of growing past
    /// the configured recovery boundary.
    pub fn insert_account(&mut self, account: AccountSnapshot) -> bool {
        if !self.accounts.contains_key(&account.address)
            && self
                .accounts
                .len()
                .saturating_add(self.token_programs.len())
                >= self.capacity
        {
            return false;
        }
        let replace = self.accounts.get(&account.address).is_none_or(|current| {
            (account.slot, account.local_sequence) >= (current.slot, current.local_sequence)
        });
        if replace {
            self.accounts.insert(account.address, account);
        }
        true
    }

    pub fn insert_token_program(&mut self, mint: Address, program: Address) -> bool {
        if !self.token_programs.contains_key(&mint)
            && self
                .accounts
                .len()
                .saturating_add(self.token_programs.len())
                >= self.capacity
        {
            return false;
        }
        self.token_programs.insert(mint, program);
        true
    }

    pub fn clear(&mut self) {
        self.accounts.clear();
        self.token_programs.clear();
    }

    pub fn take(&mut self) -> (Vec<AccountSnapshot>, Vec<(Address, Address)>) {
        let accounts = std::mem::take(&mut self.accounts).into_values().collect();
        let token_programs = std::mem::take(&mut self.token_programs)
            .into_iter()
            .collect();
        (accounts, token_programs)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.accounts
            .len()
            .saturating_add(self.token_programs.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.accounts.is_empty() && self.token_programs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_resume_requires_a_consumer_ack_from_the_failed_connection() {
        let cursor = AppliedReplayCursor {
            connection_id: 7,
            completed_slot: 1_000,
        };
        let request = runtime_resume_request(Some(cursor), 7, 32, 4096).unwrap();
        assert_eq!(request.checkpoint_slot, 1_000);
        assert_eq!(request.overlap_slots, 32);
        assert_eq!(request.max_replay_slots, 4096);
        assert!(runtime_resume_request(None, 7, 32, 4096).is_none());
        // A failed replay on connection 8 cannot reuse connection 7's cursor.
        assert!(runtime_resume_request(Some(cursor), 8, 32, 4096).is_none());
    }

    #[tokio::test]
    async fn account_fifo_fence_cannot_overtake_application() {
        use crate::ingestion::ChainEvent;
        let (sender, mut receiver) = tokio::sync::mpsc::channel(3);
        sender
            .send(ChainEvent::Account(account(1, 100, 1, 5)))
            .await
            .unwrap();
        sender
            .send(ChainEvent::AppliedSlotFence {
                connection_id: 2,
                completed_slot: 100,
            })
            .await
            .unwrap();
        let mut applied = false;
        let mut cursor = None;
        while let Ok(event) = receiver.try_recv() {
            match event {
                ChainEvent::Account(_) => {
                    applied = true;
                    assert!(cursor.is_none());
                }
                ChainEvent::AppliedSlotFence {
                    connection_id,
                    completed_slot,
                } => {
                    assert!(applied);
                    cursor = Some(AppliedReplayCursor {
                        connection_id,
                        completed_slot,
                    });
                }
                _ => unreachable!(),
            }
        }
        assert_eq!(cursor.unwrap().completed_slot, 100);
    }

    fn account(address: u8, slot: u64, sequence: u64, marker: u8) -> AccountSnapshot {
        AccountSnapshot {
            address: Address::new([address; 32]),
            owner: Address::new([9; 32]),
            slot,
            local_sequence: sequence,
            data: vec![marker],
        }
    }

    #[test]
    fn coalesces_by_slot_and_sequence() {
        let mut buffer = RecoveryBuffer::new(2);
        assert!(buffer.insert_account(account(1, 10, 2, 2)));
        assert!(buffer.insert_account(account(1, 10, 1, 1)));
        assert_eq!(buffer.len(), 1);
        let (accounts, _) = buffer.take();
        assert_eq!(accounts[0].data, vec![2]);
    }

    #[test]
    fn fails_closed_at_unique_account_capacity() {
        let mut buffer = RecoveryBuffer::new(1);
        assert!(buffer.insert_account(account(1, 10, 1, 1)));
        assert!(!buffer.insert_account(account(2, 10, 2, 2)));
        assert_eq!(buffer.len(), 1);
    }
}

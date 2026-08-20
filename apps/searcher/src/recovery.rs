//! Bounded coalescing buffer for WSS updates received during RPC reconciliation.

use std::collections::BTreeMap;

use arb_contracts::Address;
use arb_protocol_adapters::AccountSnapshot;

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

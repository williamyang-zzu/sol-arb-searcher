//! Version-pinned public protocol decoding boundary.

pub mod impact;
pub mod impact_layout;
pub mod impact_math;
pub mod large_trade;
pub mod meteora;
pub mod pump;
pub mod router;
pub mod token;

use arb_contracts::Address;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountSnapshot {
    pub address: Address,
    pub owner: Address,
    pub slot: u64,
    pub local_sequence: u64,
    pub data: Vec<u8>,
}

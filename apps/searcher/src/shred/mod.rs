//! Optional Entry ingestion; predicted evidence is never an executed Swap.

pub mod config;
pub mod diagnostics;
mod lookup;
pub mod parity;
mod router_audit;
pub mod runtime;
pub mod transaction;
pub mod transport;
pub mod wire;

#[allow(clippy::all, clippy::pedantic)]
pub mod pb {
    tonic::include_proto!("shredstream");
}

pub mod view;

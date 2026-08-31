//! Bounded event stream for short-lived execution triggers.

pub mod convert;
pub mod server;

#[allow(clippy::all, clippy::pedantic)]
pub mod pb {
    tonic::include_proto!("arb.trigger.v1");
}

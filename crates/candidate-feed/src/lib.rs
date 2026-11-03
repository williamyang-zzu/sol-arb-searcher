//! Internal, versioned gRPC transport for the latest candidate state.

#[allow(clippy::all, clippy::pedantic)]
pub mod pb {
    tonic::include_proto!("arb.candidate.v1");
}

mod convert;
pub mod preparation;
pub mod server;

pub use convert::FeedConversionError;

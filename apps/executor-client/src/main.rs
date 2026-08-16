//! Latency-sensitive transaction-submission process entry point.

mod broadcaster;
mod intake;
mod scheduler;
mod signer;
mod transaction_builder;

fn main() {
    // Bootstrap only. Runtime wiring is intentionally deferred until review.
}

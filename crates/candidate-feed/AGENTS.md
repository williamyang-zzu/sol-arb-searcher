# Candidate feed instructions

## Scope

This crate transports the latest versioned candidate state between the searcher
and executor-client. It is an internal control-plane stream, not a blockchain
data source and not a durable transaction queue.

## Rules

- Preserve latest-value semantics: stale intermediate candidates may be
  coalesced, but the current Set/Clear state must be delivered on subscription.
- Keep private ranking inputs and secrets out of the protobuf schema.
- Require matching schema and execution-profile versions.
- Bind to loopback by default. Cross-host deployments require authenticated TLS.
- Do not add signing, RPC, persistence, or transaction construction here.
- Bound message sizes and reject malformed 32-byte addresses.

## Verification

Test schema mismatch, profile mismatch, reconnect full-state delivery,
Set/Clear replacement, malformed addresses, and stale sequence handling in the
consumer.

# Execution trigger feed instructions

## Scope

This crate transports short-lived, at-most-once execution triggers from the
Searcher to the Executor Client. It is intentionally separate from the
latest-state candidate feed: intermediate trigger events must never be
coalesced into a replacement value.

## Rules

- Carry only versioned types from `arb-contracts`.
- Keep the stream bounded, non-durable and fail closed on lag or disconnect.
- Never replay an expired trigger after reconnect.
- Require matching schema and execution-profile versions.
- Do not add signing, RPC, persistence, strategy thresholds or secrets.
- Bind with the existing loopback-only control plane by default.

## Verification

Test profile/schema mismatch, malformed addresses, lag signaling, event order,
and the absence of latest-value coalescing.

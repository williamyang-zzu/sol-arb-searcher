# Execution trigger feed instructions

## Scope

This crate transports short-lived burst activations from the Searcher to the
Executor Client. It is intentionally separate from the latest-state candidate
feed: distinct material events must not be silently coalesced by the transport.

## Rules

- Carry only versioned types from `arb-contracts`.
- Keep the stream bounded, non-durable and fail closed on lag or disconnect.
- Never replay an expired trigger after reconnect.
- Require matching schema and execution-profile versions.
- Trigger schema v3 carries executed/predicted evidence and exact-target failure
  notifications over the existing v2 service path. Upgrade both peers together;
  never interpret absent/unknown origin as successful execution. A revocation is
  not a new activation and must not blacklist a mint or undo submitted work.
- Do not add signing, RPC, persistence, strategy thresholds or secrets.
- Bind with the existing loopback-only control plane by default.

## Verification

Test profile/schema mismatch, malformed addresses, lag signaling, event order,
and the absence of latest-value coalescing.

- Trigger v4 adds explicit reason/valuation and nullable movement. Reject absent
  or unknown kinds; LargeTradeIntent is pre-execution evidence, never an executed
  observation. Preserve schema negotiation and exact-target unsent revocation.

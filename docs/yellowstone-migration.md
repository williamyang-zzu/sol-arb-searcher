# Yellowstone ingestion migration

This document records the implementation gates for replacing the Searcher's
primary WSS real-time feed with an external Yellowstone gRPC provider. It covers
public data-plane behavior only and intentionally excludes private candidate
ranking rules and execution strategy.

## Target boundary

- External Yellowstone gRPC is the primary real-time source for transaction,
  account, and slot updates.
- HTTP RPC remains the source for filtered directory snapshots, bounded
  enrichment/calibration reads, simulation/submission, and status queries.
- The Searcher-to-Executor candidate feed is an independent internal gRPC API.
- Signing, broadcasting, wallet access, and transaction monitoring remain
  outside Searcher ingestion.
- WSS is an explicit rollback transport during migration. It is never selected
  silently and is not run active-active in the first production version.

## Invariants

1. The stream reader may validate envelopes and normalize public data, but it
   must not perform RPC calls, disk I/O, candidate ranking, or signing.
2. Every queue is bounded. Overflow is a continuity failure, not permission to
   drop an arbitrary update and continue publishing.
3. Account state is ordered by `(slot, write_version)`. Transaction updates are
   activity/discovery evidence, not the authoritative pool snapshot.
4. Slot updates drive freshness and continuity. Dead slots and unexplained
   gaps invalidate publishable state until recovery completes.
5. Startup opens and buffers the stream before taking an RPC snapshot. The
   snapshot context must be at or above the recorded fence slot before buffered
   writes are replayed.
6. `from_slot` is an optimization gated by provider replay availability. It
   does not replace a full snapshot when the checkpoint is absent, incompatible,
   outside the replay range, or followed by a detected gap.
7. Provider endpoints and authorization tokens are runtime configuration and
   must be redacted from logs, reports, and test artifacts.

## Phase gates

### G0 — provider capability probe

Run the isolated `yellowstone_probe` binary against the explicitly selected
provider. Verify unary health/ping/version/slot behavior, replay information,
filtered account/transaction/slot delivery, dynamic subscription replacement,
and `from_slot` replay. The probe emits aggregate counters only.

Exit criterion: required streams open and produce valid envelopes; unsupported
optional capabilities are documented rather than assumed.

Capability evidence (2026-08-23): anonymous PublicNode access was correctly
rejected because a personal token is required. With an operator-supplied token,
the redacted probe observed filtered account, transaction, and slot updates,
dynamic subscription replacement, replay metadata, accepted `from_slot`, and
an event inside the requested historical slot interval. Unary ping, version,
and slot calls were supported. The standard gRPC health service was not
supported and is therefore treated as optional; data-plane readiness must use
the required unary/stream checks instead. No credential, endpoint, account
address, or transaction signature was stored in probe output or this document.

### G1 — normalized ingestion abstraction

Introduce a provider-neutral real-time source interface and a Yellowstone
implementation. Preserve the current normalized event boundary so pool decoding
and candidate publication do not depend on protobuf types. Keep WSS selectable
only through explicit configuration.

Exit criterion: deterministic tests prove normalization, source ordering,
reconnect classification, and bounded-queue fail-closed behavior.

Implementation evidence (2026-08-23): `RealtimeSource` now provides the
provider-neutral boundary. Yellowstone is the default selected transport and
WSS remains available only through `SEARCHER_INGESTION_TRANSPORT=wss`.
Yellowstone normalizes account `write_version` into the existing source-order
field, coalesces slot progress separately from the event queue, emits activity
directly from streamed transaction envelopes, uses keepalives, redacts provider
failures, and treats bounded-queue overflow as a gap requiring recovery.

The Searcher package passed strict clippy plus 23 library tests and 3 probe
tests. A bounded read-only run observed advancing slots and live account writes
entering the cold-start recovery buffer. The HTTP directory snapshot did not
finish inside that short observation window, so this evidence proves G1 stream
wiring only; it is not G4 end-to-end or production acceptance.

### G2 — authoritative state and incremental work

Use transaction filters for activity/discovery and targeted account filters for
pool/support state. Dynamic filter changes must be versioned and observable.
Move expensive work out of the stream task and avoid rescanning the full pool
directory for each event; only affected routes become dirty.

Exit criterion: replay fixtures demonstrate equivalent registry state for WSS
and Yellowstone inputs, and load tests show bounded memory under burst traffic.

Implementation evidence (2026-08-23): the stream now starts with broad,
discriminator-filtered Meteora support-account coverage while the fenced HTTP
snapshot builds the complete cross-protocol directory. After buffered writes
are replayed, the Searcher derives a canonical support-account set from the
rebuilt registry and atomically replaces the Yellowstone subscription with
chunked exact-address filters. Filter generations and aggregate account counts
are observable without logging addresses. If buffered state changes the
dependency set, or a later pool update would require an unsubscribed support
account, publication is cleared and subscription-first recovery runs again;
the process never continues with a partially covered route.

Candidate evaluation is now coalesced on a bounded interval. Ordinary pool
writes dirty only their target mint, and ranking replaces only those routes;
global state, slot freshness, diagnostics, and oversized dirty bursts trigger
a full rebuild. The dirty-target set is capped and collapses to a full rebuild
instead of growing without bound. Deterministic tests cover WSS/Yellowstone
account-envelope parity, replay-order registry convergence, exact-filter
canonicalization/chunking, unrelated-route preservation, stale-route removal,
queue overflow, and bounded dirty bursts. G2 is accepted; checkpoint/replay
recovery remains G3.

### G3 — checkpoint and recovery

Persist only the public continuity state needed to resume safely: normalized
protocol-account prefixes, token-program owners, the exact support dependency
set, and a committed slot. Validate the checkpoint schema/protocol versions,
compare it with provider replay range, and use `from_slot` only when the entire
missing interval is available. Otherwise perform subscription-first snapshot
reconciliation. Private ranking inputs and execution state never enter the
checkpoint.

Exit criterion: tests cover clean restart, stale checkpoint, replay unavailable,
dead slot, stream disconnect, queue overflow, and snapshot fence violation.

Implementation evidence (2026-08-23): Searcher now writes a versioned public-
state checkpoint from a dedicated bounded background task. Files are size-
bounded, atomically replaced, private-permission on Unix, and validated against
the pinned protocol-lock fingerprint, canonical account ordering, supported
token owners, recognized account layouts, and a self-consistent Meteora
dependency set. The writer is ineligible while recovery is active and commits
only after the registry crosses a synchronized boundary.

On a clean Yellowstone restart, the provider's current slot and first replayable
slot are checked before subscription. Replay starts with a configurable overlap
before the checkpoint slot and is accepted only when the complete bounded gap
is available. Candidate publication remains disabled until replay passes its
live-stream boundary. If the dependency set changed, the replay is discarded
and subscription-first full reconciliation rebuilds missing support accounts.
Absent, malformed, incompatible, future, stale, replay-unavailable, or replay-
rejected checkpoints all take the same safe snapshot fallback. Runtime dead
slots, disconnects, and queue overflow also clear publication and use full
reconciliation.

Deterministic tests cover checkpoint round-trip and background commit, schema
and protocol rejection, dependency inconsistency, bounded replay eligibility,
future/stale/unavailable replay, dead-slot/disconnect/overflow classification,
and explicit RPC context-fence rejection. G3 is accepted; provider/state parity
and operational observation remain G4.

### G4 — parity and operational acceptance

Run deterministic Rust tests, controlled mainnet-state/Surfpool fixtures, and a
read-only mainnet observation window. Compare decoded state, route readiness,
freshness, gaps, and candidate contract output without broadcasting a trade.

Exit criterion: no unexplained parity differences, no secret-bearing output,
and explicit operator evidence that the selected provider meets the measured
filter/replay limits. Any live send remains a separate, explicitly authorized
workflow.

## Probe command

The endpoint must be supplied explicitly. Do not place a real authorization
token in shell examples or captured logs.

```bash
SEARCHER_GRPC_URL=https://provider.example:443 \
  cargo run -p sol-arb-searcher --bin yellowstone_probe
```

`SEARCHER_GRPC_X_TOKEN` is optional and read only by the client when the chosen
provider requires it. The probe never prints it or the endpoint.

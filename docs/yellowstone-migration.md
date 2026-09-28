# Yellowstone ingestion migration

This document records the implementation gates for replacing the Searcher's
primary WSS real-time feed with an external Yellowstone gRPC provider. It covers
public data-plane behavior only and intentionally excludes private candidate
ranking rules and execution strategy.

## Target boundary

- External Yellowstone gRPC is the primary real-time source for account,
  successful-transaction, and slot updates. Transaction updates are normalized
  into their own bounded swap-observation lane; they never share the
  authoritative account-state queue.
- HTTP RPC remains the source for filtered directory snapshots, bounded
  enrichment/calibration reads, simulation/submission, and status queries.
- The Searcher-to-Executor candidate feed is an independent internal gRPC API.
- Signing, broadcasting, wallet access, and transaction monitoring remain
  outside Searcher ingestion.
- The legacy WSS account decoder remains available for isolated parity tests,
  but production candidate ranking fails closed unless transaction metadata
  containing Anchor self-CPI event instruction data is available.

## Invariants

1. The stream reader may validate envelopes and normalize public data, but it
   must not perform RPC calls, disk I/O, candidate ranking, or signing.
2. Every queue is bounded. Overflow is a continuity failure, not permission to
   drop an arbitrary update and continue publishing.
3. Account state is ordered by `(slot, write_version)` and is authoritative for
   the current pool snapshot. Successful-transaction discovery uses a separate,
   independently bounded Swap-observation lane.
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
8. Successful transaction observations provide activity and reserve-derived
   price samples only. Account updates remain authoritative for executable pool
   state, while price/profit quoting remains inside the on-chain executor.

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
field, coalesces slot progress separately from the event queue, uses keepalives,
redacts provider failures, and treats bounded-queue overflow as a gap requiring
recovery. Program-wide transaction delivery is not placed on the state queue.
At this G1 point the ranker still derived activity from pool-account writes;
ADR-034, ADR-037, and ADR-045 later introduced the separate bounded
successful-Swap lane and made it the default Material Event source. This
paragraph remains historical G1 evidence, not current runtime behavior.

The Searcher package passed strict clippy plus 23 library tests and 3 probe
tests. A bounded read-only run observed advancing slots and live account writes
entering the cold-start recovery buffer. The HTTP directory snapshot did not
finish inside that short observation window, so this evidence proves G1 stream
wiring only; it is not G4 end-to-end or production acceptance.

### G2 — authoritative state and incremental work

Use targeted account filters for pool/support state. The later transaction
discovery lane is route-aware, independently bounded, and observable.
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
state checkpoint from a dedicated bounded background task. Files are bounded
before and after decompression, zstd-compressed binary, atomically replaced,
private-permission on Unix, and validated against
the pinned protocol-lock fingerprint, canonical account ordering, supported
token owners, recognized account layouts, and a self-consistent Meteora
dependency set. The writer is ineligible while recovery is active and commits
only after the registry crosses a synchronized boundary.

On a clean Yellowstone restart, the provider's current slot and first replayable
slot are checked before subscription. Replay starts with a configurable overlap
before the checkpoint slot and is accepted only when the complete bounded gap
is available. Candidate publication remains disabled until replay passes its
live-stream boundary. The bounded replay uses discriminator-level account
filters because the selected provider accepts `from_slot` and large exact-
address filter sets separately but not as one combined request; synchronized
state switches immediately to exact support filters. If the dependency set changed, the replay is discarded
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

Implementation evidence (2026-08-23): G4 is accepted for the read-only data
plane. Strict Rust checks passed, and all four controlled Surfpool scenarios
completed with real PumpSwap/Meteora layouts at 172,281--216,098 CU, below the
300,000 CU ceiling. A historical fixture with no current DLMM BinArrays failed
closed and was replaced only with another previously validated public fixture;
Surfpool profitability remained a deterministic local mutation, not a mainnet
claim.

The selected Yellowstone provider reported replay metadata, accepted dynamic
filter replacement and `from_slot`, and returned an event inside the requested
historical interval. A full cold start reconciled 406--408 Pump/WSOL pools and
113,472 Meteora/WSOL pairs into 846 joined routes, 672 executable candidates,
102 fee-filtered candidates, and 570 fresh candidates with no continuity gap.
A checkpoint at slot 441144690 resumed from slot 441144658, replayed through
441145073 in about 3.5 seconds, switched to 3,648 exact support addresses, and
persisted the next synchronized checkpoint. WSS rollback produced the same
joined, executable, fee-filtered, and fresh counts; its larger raw Pump count
was explained by its broader non-WSOL program subscription.

Operational testing also fixed three bounded-pipeline defects before
acceptance: checkpoint state now uses a compressed binary format with bounded
decompression and non-blocking version snapshots; provider account
overdelivery is rejected at the pinned-discriminator boundary; and the default
event queue is 16,384 to absorb the measured registry-apply burst. The provider
supports replay and large exact filters separately, so bounded replay uses five
discriminator filters and switches to exact addresses after synchronization.
Snapshot HTTP enables negotiated HTTP/2 with HTTP/1 fallback and uses a five-
minute bounded timeout because filtered Meteora directory responses can exceed
ordinary point-read latency. Transport diagnostics expose only finite error
classes; endpoint, credential, header, and response-body data remain redacted.
A public RPC endpoint used for ordinary point reads was verified to accept
`getSlot` but reject the required filtered `getProgramAccounts` request with
HTTP 403; it is therefore not an eligible directory-snapshot source. Snapshot
provider capability remains an explicit startup requirement rather than a
silent fallback.

Cold-start directory reconciliation uses a bounded two-stage read. The first
Meteora `getProgramAccounts` pass requests only the prefix needed to validate
the pair discriminator and identify its two mints. After joining that public
directory with Pump/WSOL pools, only matched pair accounts are fetched at the
full pinned prefix length. Unmatched directory entries are neither applied to
the registry nor persisted in the checkpoint as part of directory
reconciliation; ordinary live-update handling is unchanged. This preserves the
context-slot fence and fail-closed relationship validation while bounding
response, registry-apply, and checkpoint work to execution-relevant markets.
No endpoint, credential, account address, transaction signature, wallet path,
or private ranking parameter was stored in this evidence.

After synchronization, an ordinary Meteora pair update that rotates the exact
BinArray/bitmap dependency set uses an incremental support refresh rather than
another directory reconciliation. Searcher installs a new canonical targeted
subscription generation, waits two observed slots as a subscription settle
fence, then reads only newly required support PDAs with `minContextSlot`.
Intervening account writes remain in the bounded recovery buffer and supersede
older point-read state through `(slot, write_version)` ordering. Publication
stays cleared until the exact dependency set is stable; repeated rotations are
coalesced into another incremental refresh. Removed support state is pruned.
Actual stream gaps, disconnects, and queue overflow continue to require the
full fail-closed recovery path.

### Post-G4 provider compatibility correction

Read-only revalidation on 2026-08-26 found that the selected provider no longer
kept the large post-synchronization exact-address subscription alive reliably.
The five pinned discriminator filters, keepalive behavior, replay, and the
1,576-byte account slice each remained stable in controlled probes. After cold
start joined 557 Meteora pairs and derived roughly 3,300 support addresses, the
exact-address replacement was repeatedly closed after about 18 seconds with a
non-specific gRPC `Unknown` status. No provider limit for the precise failing
dimension was available, so the old exact-filter acceptance evidence must not
be treated as a current production guarantee.

ADR-033 replaces dynamic wire-filter narrowing with a stable five-filter wire
subscription and a process-local exact support allow-list. The existing
generation, fail-closed recovery, slot fence, incremental RPC refresh, state
pruning, and checkpoint semantics remain in force; only the location of the
steady-state filtering boundary changes. Aggregate local-filter counters expose
ingress cost without logging market addresses. Acceptance now requires a
bounded read-only run that remains synchronized after the local filter becomes
targeted.

Implementation evidence (2026-08-26): a full cold start rebuilt 557 matched
Meteora pairs and installed a 3,342-address local support set, then remained
continuously synchronized for 183 seconds after the transition with no stream
gap or queue overflow. A subsequent bounded replay covering 943 slots admitted
only checkpoint-covered support writes, completed in about 12 seconds, and
remained synchronized for a further 88 seconds. The event loop now avoids
recomputing the complete dependency set for BinArray and bitmap-only writes;
only pool/pair updates that can change dependencies enter that path. These were
read-only observations: no Executor Client or transaction broadcast was used.

Implementation evidence (2026-08-28): the reconnect boundary now emits only
typed, redacted stage/reason/gRPC-code diagnostics plus aggregate queue
capacity. A bounded read-only observation reproduced the continuity reset in a
Meteora event delivered by Anchor self-CPI with the exact pinned payload length;
no gRPC status was present and both bounded downstream queues retained their
full capacity. This ruled out provider status, HTTP/2 keepalive, timeout, local
consumer pressure, log-frame confusion and wire-layout drift. The remaining
cause was local semantics: `Swap2Evt.amount_in` is already executed user input,
while `amount_left` is a separate unfilled request amount. The adapter now keeps
those quantities separate and continues to reject zero executed input or zero
output. A follow-up read-only observation remained connected beyond the prior
reproduction window while slots advanced and recovery buffered live updates;
the process was then stopped manually without starting Executor Client or
broadcasting a transaction.

### Post-G4 rolling-candidate update

The Searcher now consumes successful PumpSwap and Meteora transaction metadata
through a separate bounded Yellowstone lane. It decodes both ordinary Anchor
event logs and `emit_cpi!` inner-instruction payloads, rejects failed
transactions, and deduplicates activity by transaction signature and pool.
Pump event-emitted reserve samples maintain the rolling 60-second price envelope;
startup and every continuity reset require a fresh warm-up instead of inventing
pre-start history. Account snapshots continue to build the complete
Pump/WSOL-to-Meteora/WSOL universe and remain the only source of executable
account state.

Candidate work is event-driven after synchronization. A successful swap or a
relevant account change dirties only its target mint, a one-second expiration
tick removes samples that leave the rolling window, and a once-per-minute full
pass is retained only as reconciliation and aggregate diagnostics. The
published set remains bounded to ten unique target mints, with one executable
Meteora route per mint. This update does not introduce an off-chain quote,
profit estimate, signing action, or mainnet send.

### Post-G4 Pump directory compatibility and scale correction

Read-only revalidation on 2026-08-27 found that the earlier exact Pump pool
`dataSize` filter admitted only a legacy account-length subset. Pump pool
accounts retain a pinned compatible prefix while newer versions may append
fields, so ADR-035 removes the exact-size predicate, retains discriminator and
WSOL quote-mint filters, requests only the pinned prefix, and advances the
checkpoint schema to reject incomplete historical directories. A controlled
aggregate probe confirmed that successful Pump swap events decoded correctly
but none belonged to the obsolete 418-pool checkpoint set.

With prefix-compatible discovery, cold start observed 254,681 compatible Pump
WSOL pools, excluded 43,713 incompatible legacy prefixes, read 113,925 Meteora
WSOL directory entries, and joined 17,897 target mints across 38,774 pairs.
After synchronization and a genuine 60-second warm-up, the local candidate
feed published ten unique target mints with one Pump/Meteora route each. The
Yellowstone stream remained gap-free and no transaction was built, signed, or
broadcast.

This run also invalidated the assumption that every joined route can be made
execution-ready during cold start. Sequential support-account hydration took
about 854 seconds, requested 232,644 derived addresses, found 98,437 accounts,
and caused checkpoint persistence to fail its existing size bound. Until a
separately reviewed change splits the complete relationship directory from a
bounded active-route hydration set, full-scale cold-start/checkpoint acceptance
remains open. The failure is operational and fail-closed; it does not justify
truncating account coverage, silently dropping initialized BinArrays, or moving
the Program's quote/profit authority off-chain.

### Post-G4 bounded warm-route materialization

ADR-036 implements the reviewed scale correction. Cold start now stops after a
compact cross-DEX relationship join. Checkpoint schema 6 stores that directory,
including the target token's Meteora X/Y orientation and bin step,
Pump global state, and the committed slot; it omits mint owners, reserves,
complete pair state, `BinArray`/bitmap accounts, and rolling metrics. Yellowstone
observation proceeds independently while a bounded, concurrent materializer
prepares only warm routes. Stale generations are discarded and route failures
backfill within a hard bounded warm set.

For each warm Token, the materializer fetches complete state only for referenced
pools, reads both Meteora reserve token-account balances, filters an individual
pool only when both balances are zero, and continues evaluating the Token's
other pools. It then reuses ADR-032's full bidirectional drift-aware coverage
planner for the selected pool. No off-chain quote, direction, fill, or profit
decision was introduced.

Follow-up acceptance through 2026-08-31 completed bounded read-only Yellowstone
observations after compact cold start, exercised successful-Swap ingestion and
on-demand route materialization, and produced bounded Feed candidates without
restoring global execution-state hydration. Workspace tests, strict Clippy, the
controlled Surfpool matrix, and the Material Event simulation boundary passed.
The reopened local/read-only scale gate is therefore closed; first physical
systemd Linux deployment remains the active operational gate. No live-send
authority follows from this acceptance.

### Cursor-paginated directory snapshots

Large standard `getProgramAccounts` responses are not a portable cold-start
contract: one provider rejected the request at HTTP policy level and another
rejected the large response through JSON-RPC. Searcher therefore exposes an
explicit snapshot RPC mode. The default `helius-v2` mode uses the provider's
cursor-paginated `getProgramAccountsV2` method for both Pump and Meteora
directories; `standard` remains available for endpoints that can serve the
ordinary Solana method.

Every page keeps the pinned discriminator, WSOL-mint memcmp and prefix-only
`dataSlice`. It intentionally does not restore an exact `dataSize` filter,
because compatible pool accounts may append fields. Pagination terminates only
when the response omits its continuation key, not when a page contains fewer
than the configured limit. Page responses are context-fenced, merged by public
account address and bounded against repeated cursors and excessive page count.
A failed or malformed page invalidates the whole reconciliation; Searcher does
not publish a partially discovered universe. Yellowstone still subscribes
before the snapshot and its bounded recovery buffer remains responsible for
account writes observed while all pages are being collected.

A full paginated directory can take longer than one Yellowstone connection.
Completing all pages therefore installs an in-process directory baseline before
the recovery generation is accepted. If a stream discontinuity invalidates
that generation, the next recovery overlaps the baseline context by one slot,
uses `changedSinceSlot` to fetch only changed relationship accounts, merges by
address, and re-runs the complete Pump/Meteora join. The cached baseline never
becomes publishable state by itself; the current recovery generation must still
pass the ordinary buffer, source-readiness and continuity gates. A process
restart without an accepted checkpoint still performs a new full snapshot.

## Probe command

The endpoint must be supplied explicitly. Do not place a real authorization
token in shell examples or captured logs.

```bash
SEARCHER_GRPC_URL=https://provider.example:443 \
  cargo run -p sol-arb-searcher --bin yellowstone_probe
```

`SEARCHER_GRPC_X_TOKEN` is optional and read only by the client when the chosen
provider requires it. The probe never prints it or the endpoint.

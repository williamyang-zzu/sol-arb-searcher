# Development and testing handoff

## Purpose

This is the compact technical entry point for a fresh development or testing
session. It summarizes the currently accepted architecture without exposing
runtime credentials, wallet material, private thresholds, ranking weights, or
target-selection parameters.

Read it after the repository root `AGENTS.md`. Use the narrower `AGENTS.md` in
an app, crate, test, or operations directory before changing that subtree.
Durable rationale remains in `architecture-decisions.md`; this document does
not replace the ADR history.

For native compiler versions, optional test tools and target-host prerequisites,
read `build-environment.md` and `rust-toolchain.toml`. The selected Rust/Cargo
baseline is 1.89.0 (ADR-087); the manifest minimum 1.89 is not a toolchain selection.

## Current production-oriented path

ADR-096 now selects local predicted pool movement plus an inherited amount floor for Entry admission. See `shred-impact-admission.md`;it supersedes the ADR-094 amount-only policy and negative fallback veto described in historical sections. Predicted PriceMovement reuses the existing bps pending/preemption rules. Actual acceptance is separate in work-status.md.

Optional Yellowstone execution prewarm (ADR-080) is described in
`yellowstone-prewarm.md`. It is opt-in, preserves the primary stream, shares
Materializer checks and keeps true disconnect/READY boundaries independent.
Defaults retain ordinary RPC preparation. With prewarm enabled, executed-event
preparation is strictly local (ADR-085): current immutable checks can accept or
reject; unavailable state skips that event permanently while background repair
serves later independent events. Baselines acquired after receipt cannot rescue
it. Both positive and negative local results require current epoch/context proof.
Real-provider acceptance is recorded with exact limits in `work-status.md`.
Shred modes require this full-account plane and consume bounded immutable
pre-target views (ADR-088); see `shred-history-prewarm.md`. Prediction and
predicted materialization are local-only; missing state skips that event.
Real-provider acceptance remains separate from generated/loopback tests.

Executor wallet prewarm is a separate opt-in control plane (ADR-086), described
in `executor-account-prewarm.md`. Its preparation directory shares the existing
local Feed listener, not another external Yellowstone subscription. Strict
Trigger account admission uses finite local wallet proofs and original ingress;
cold events never wait for account RPC or creation. Independent create/close
permissions and durable budgets default off. Read-only/local-build acceptance
does not establish simulation success, real fund lifecycle or real Shred parity.

Optional Entry work (2026-10-25) is tracked in `work-status.md` and
`shred-integration.md`, ADR-077. `SEARCHER_SIGNAL_MODE` is independent of
`SEARCHER_INGESTION_TRANSPORT`: the latter remains Yellowstone in every supported
production mode. Default `yellowstone` retains the executed path below;
`shred-shadow` compares without predicted activation; opt-in `shred-early`
admits complete local pool-impact estimates with movement and amount checks
(ADR-096), including the supported fee-free single-hop router subset.
Unsupported/cold/below-threshold predictions retain executed movement fallback.
This is not a cross-pool profit engine and never replaces Program quotes. Trigger schema v4 requires coordinated Searcher/Executor upgrades;
Monitor schema v6 adds typed reason/valuation/correlation fields with nullable
historical evidence. See `shred-impact-admission.md` for the current boundary;
`shred-large-trade-intents.md` records the preceding amount-only design.
Old binaries must not be mixed. Real provider acceptance remains OPEN until the
remote gates in `shred-integration.md` are explicitly completed.

ADR-093 extends the existing direct single-Swap prediction subset to Solana
message v1 via a read-only normalized view. Official v1 wire types remain isolated;
the existing Legacy/v0 business SDK, trader v0 construction and Program ABI remain
unchanged. This does not add Pump instruction-v2, aggregator CPI or multi-Swap
prediction. Wire-version counters and downstream rejection stages are distinct.

```text
Yellowstone accounts + successful transactions + slots
                    |
                    v
subscription-first snapshot/replay reconciliation
                    |
                    v
compact Pump/WSOL intersection Meteora/WSOL universe
                    |
                    v
deduplicated successful Swap -> Material Event detector
                    |
                    v
event-anchored structural route scope (not a swap quote)
                    |
                    v
on-demand reserve preflight -> one route/account-coverage materialization
                    |
                    v
versioned non-durable Trigger Feed + latest-state context revisions
                    |
                    v
Executor readiness -> single active burst + one pending -> v0 + reusable ALT
                    |
                    v
simulate or explicitly authorized broadcast
                    |
                    v
on-chain quote/direction/full-fill/profit authority
                    |
                    v
independent Monitor pre-execution and terminal-state journal
```

Searcher never becomes the final profitability authority. It may decide that a
public market event is worth a bounded short burst and may prepare a conservative
account superset. The Program still uses execution-time state for every attempt to quote both
supported directions, choose an eligible direction, require complete fill and
coverage, execute both legs atomically, and enforce final WSOL profit.

Executor Client amount selection is an independent execution-envelope choice:
`fixed` remains the default and preserves the historical instruction bytes;
`dynamic` is opt-in, requires best-direction execution, and delegates a bounded
minimum/maximum range to the pinned Program. It does not change Material Event
admission, burst scheduling, route selection, or the Trigger/Candidate Feed.

## Runtime mode matrix

### `material-event` — accepted default

- Searcher and Executor must both select the Material Event scheduling mode.
- One deduplicated qualifying Swap may authorize at most one burst activation.
  Trigger activation remains bounded by both event age and snapshot validity.
- Material admission compares the Swap's original slot with the live ingestion
  head. Recovery/backfill events beyond the bounded ingest lag may update market
  state but cannot activate a burst. This check does not expire an already
  admitted event merely because route materialization is slow.
- Trigger Feed is FIFO, bounded, validity checked, and non-durable.
- Material admission keeps only bounded recent trade observations and per-pool,
  per-pool event baselines. It does not create the legacy minute-level activity
  or Opportunity windows and does not wait for their warm-up.
- A Pump-triggered event remains anchored to that Pump pool while comparing
  eligible Meteora pools. A Meteora-triggered event remains anchored to that
  Meteora pool while comparing eligible Pump pools.
- Cross-venue route admission does not require an opposite-venue trade, a fresh
  opposite-venue trade, comparable cross-venue notionals or an off-chain
  observed-gap estimate. Pump material detection reconstructs the current
  Swap's pre/post effective reserve prices from its emitted pre-swap reserves,
  side-specific raw quote-vault delta and virtual quote reserve. Meteora
  material detection measures the price range crossed inside the current Swap
  from its emitted start/end bin IDs and the Pair bin step. Neither venue needs
  a preceding trade, and the minimum amount remains a separate admission gate.
- When one Meteora invocation emits both legacy `Swap` and richer `Swap2Evt`,
  ingestion keeps `Swap2Evt` for that invocation. Distinct swaps in the same
  transaction remain distinct observations.
- A Pump-triggered event fixes its Pump pool and gives the bounded materializer
  the Token's compatible Meteora pool set. Pair and reserve accounts are read
  first, reserve-ineligible pools are excluded at pool scope, and only the selected
  pool proceeds to Pump/mint and BinArray/bitmap hydration. A Meteora-triggered
  event remains restricted to its exact triggering pair. Current account
  relationships, fee state and complete coverage must all pass before a Trigger
  can be published.
- Executor owns exactly one active burst and one short-lived pending activation.
  The first attempt is scheduled immediately. Later attempts use absolute
  intervals for ordinary RPC; Sender re-anchors to request-start minimum spacing
  under ADR-073. Neither waits for prior confirmation. A pending activation can
  preempt only when its price move clears the configured margin; V1 does not use
  amount ratios or a composite score for preemption.
- Trigger Feed remains the only source that may start or preempt a burst.
  Candidate Feed also carries bounded latest-state execution-context revisions
  for recently triggered routes. A newer revision for the active Token changes
  only future transaction builds; it does not restart the burst, reset its
  cadence/count, change its original preemption baseline, or affect an already
  built/submitted transaction. Stale and unrelated revisions are ignored.
- Searcher keeps only a bounded recent route lease, re-materializes those
  routes at the configured cadence, and stops publishing revisions when the
  lease expires. A Material Event for an already warm route is held until its
  context is fenced at or after the event slot.
- If active context expires or receives quote-incomplete feedback before a
  replacement is ready, Executor skips that send tick. It does not build with
  known-stale coverage or extend the original burst deadline. Quote-incomplete
  feedback permits one strictly newer execution-context retry for that burst;
  the same failure after that refresh ends the burst as an execution-context
  failure instead of paying repeatedly for structurally incomplete attempts.
  Feedback matching the same Trigger and execution-account shape remains
  relevant when confirmation arrives after a newer source version was already
  installed: that newer version is counted as the one retry, preventing
  continuous same-shape refresh from hiding every asynchronous failure.
- Trader-side account readiness is control-plane state. Within one Executor
  process, an ATA or cashback prerequisite that has been validated or created
  is reused from a bounded in-memory readiness cache. Persisted entries receive
  one live validation after restart. Missing ATA creation does not extend an
  event deadline: a stale first event is dropped and a later independent event
  benefits from the prepared account.
- Every attempt receives a distinct attempt identity, submission nonce, message
  and signature. Already submitted transactions are never cancelled by a
  preemption.
- Route preparation is on demand; the complete market universe is never fully
  hydrated into execution state.
- This is the path new production-oriented work should preserve and test first.

### `historical-spam` — compatibility mode

- Uses the retained rolling candidate/Warm Set and latest-state Candidate Feed.
- It alone maintains and validates the 10-second/60-second Pump activity,
  Opportunity episode, hold and Warm Set ranking policy.
- Sends at a configured cadence while the target remains eligible.
- Exists to reproduce earlier experiments and regression behavior.
- It is not the default and must not silently influence Material Event semantics.

### `simulate-only` — external read/simulation gate

- Builds the normal transaction and calls simulation without broadcasting.
- It still needs the selected RPC, current accounts, signer boundary, ALT, and
  account readiness.
- It is not equivalent to Surfpool: simulation uses the selected live RPC state,
  while Surfpool is an isolated controlled state clone.

### Amount-selection matrix

- `AMOUNT_SELECTION_MODE=fixed`: uses `WSOL_AMOUNT_IN` and supports either
  fixed-direction or best-direction execution.
- `AMOUNT_SELECTION_MODE=dynamic`: uses `WSOL_MIN_AMOUNT_IN` and
  `WSOL_MAX_AMOUNT_IN`, and is accepted only with
  `EXECUTION_MODE=best-direction`.
- `MIN_PROFIT_LAMPORTS`, CU limit/price, ALT, signer, transport and burst cadence
  retain their existing responsibilities in both modes.
- The Program caps dynamic maximum by the user's WSOL balance and complete
  account coverage. Searcher does not estimate or publish an amount.

### bounded smoke mode — explicit live-send gate

- Applies explicit runtime, broadcast-count, and new-target-ATA limits.
- The per-Smoke new-target ATA attempt ceiling is100; configuration remains
  explicit, with no default in Smoke mode. Zero permits reuse without new target
  attempts. This does not enlarge directory capacity, reset durable history, or
  override rolling24h creation/rent/maintenance budgets or account permissions.
- Requires the existing live-send acknowledgement and separate user authority.
- A deployment, read-only observation, or simulation request never authorizes
  smoke mode.
- Client count validation accepts explicitly configured Burst counts up to
  3,000 and Smoke totals up to 30,000; defaults and the independent duration,
  in-flight and ATA guards remain unchanged. ADR-078 supersedes only the Smoke
  count ceiling in ADR-071; these are accepted maxima, not automatic runtime
  settings or guaranteed transaction throughput.
- ADR-075: deadline/readiness-close races end normally; an early scheduling
  failure still exports the submitted-signature manifest and sending report,
  labels `execution-error`, and returns non-zero. ACK workers receive a bounded
  shutdown grace period; unknown acknowledgements never mean unlanded. Keep
  Monitor running until exact-manifest reporting finishes. A shell completion
  marker alone is not evidence of a successful run.

## State and materialization decisions

- Optional Sender SWQoS-only is an Executor envelope/submission choice. Default
  `rpc` preserves the old envelope; reads, simulations and ATA control sends
  stay on ordinary RPC. Atomic allowlisted tips and complete net cost reporting
  use Monitor schema 4 with additive SQLite migration. Upgrade binaries together;
  execution/Trigger/Candidate ABI is unchanged. See ADR-069 and
  `helius-sender.md` for configuration, security boundaries and gated testing.
  ADR-073 replaces bucket pacing with a process-owned minimum-spacing clock:
  start each admitted Sender request on the owner task, anchor the next wake
  after its initial poll, then await only ACK/completion concurrently. Late or
  preempted schedules cannot reset spacing or accumulate catch-up credit.
  Ordinary RPC/simulation, Burst lifetime/count and configured interval remain
  unchanged. Local start pacing does not guarantee remote quota compliance.

- Yellowstone gRPC is the primary real-time account/transaction/slot plane.
  HTTP RPC remains necessary for complete filtered snapshots, bounded account
  enrichment, simulation/submission, and status queries.
- Startup subscribes before snapshotting, buffers bounded updates, fences the
  snapshot context, replays ordered writes, and publishes only synchronized
  state. A checkpoint is used only when its schema, protocol pins, replay range,
  and continuity checks all pass.
- Snapshot application is not synchronization completion. Yellowstone must
  consume a Completed-slot fence through the account FIFO at or beyond the
  snapshot/dependency context, on the current ready connection. Only then may
  Searcher mark Synced, restart live metrics and publish. With a complete
  in-process directory baseline, that same consumer fence authorizes the runtime
  Replay cursor. See ADR-067.
- Live readiness is a second gate, not the Synced marker (ADR-074). Searcher
  probes ordinary `SEARCHER_RPC_URL` in a bounded background task and requires
  recent advancing FIFO consumer progress near that RPC head. Candidate Feed
  schema 4 carries periodic full-state source-health leases. Executor requires
  a locally unexpired ready lease plus fresh blockhash/head proximity before
  Material preparation/activation and every send; legacy sends are also gated.
  Source/IPC stalls pause new work, discard pending activation and preserve an
  active Burst's original deadline/count. No catch-up sends or automatic restart
  of an expired session. Rebuild and restart both binaries together. No Program
  upgrade, IDL/pin change or new transaction envelope is involved.
  Operational settings: `SOURCE_FRESHNESS_MAX_LAG_SLOTS` and
  `SOURCE_FRESHNESS_MAX_AGE_MS`; these do not replace the separate event-age,
  ingest-lag, route-TTL and blockhash-age guards. Diagnose readiness with
  `searcher source freshness changed` (`ready`, `reason`, consumer/RPC slots)
  and Monitor's `source-not-fresh*` expired/skipped records. Do not treat a
  snapshot's synchronized log alone as permission to start real trading.
- The pinned provider slicing implementation skips a slice whose end exceeds
  account length; it does not clamp it. A contiguous, layout-derived staircase
  preserves small directory/Pool prefixes and bounds large support payloads.
  Known labelled accounts with missing required data, ownership or discriminator
  fail continuity before their slot can be acknowledged.
- Large Pump/Meteora directory reads use the explicitly selected snapshot RPC
  mode. `helius-v2` follows the provider cursor until no pagination key remains;
  `standard` retains ordinary Solana GPA compatibility. A failed, malformed or
  cyclic page fails the entire reconciliation rather than publishing a partial
  universe.
- A completed Helius V2 directory is retained as an in-process recovery
  baseline even when a concurrent Yellowstone discontinuity invalidates that
  recovery generation. The next generation overlaps `changedSinceSlot`, merges
  only changed relationship accounts, and still remains unpublished until the
  new live-stream generation passes its continuity checks.
- Ordinary runtime Yellowstone transport disconnects prefer a bounded replay
  over that retained full directory. The cursor is acknowledged only after a
  completed-slot marker passes through the same FIFO as account application,
  while the registry is synchronized. The live slot watch is not a cursor.
  Replay support must cover the entire overlap range and catch up within
  `SEARCHER_RUNTIME_REPLAY_TIMEOUT_MS`; unsupported/expired replay, replay
  failure, overflow, and dead slots select snapshot recovery. A compact-only
  checkpoint restore has no full in-process baseline and cannot yet take this
  runtime fast path; it falls back once before subsequent reconnects can reuse
  the resulting complete baseline. Disk checkpoint semantics are unchanged.
- Replay is state repair only: no replayed Swap can activate a burst. New
  connection markers and account updates share a FIFO, while connection epoch
  checks prevent readiness-watch changes from authorizing old-generation work.
  Material publication remains disabled until the directory/dependency fence is
  synchronized. Recovery invalidates pending events and in-flight materialization
  generations; normal pending work also expires before preparation/publication
  using the shared `EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS`. Apply an override to
  both Searcher and Executor, not just the Executor command.
- The checkpoint stores compact public relationship/continuity state, not
  private ranking inputs or every route's execution accounts.
  ADR-068 aligns its admission domain with WSOL market eligibility: filter
  non-WSOL markets on incremental updates and baseline replacement, then again
  before the save-time intersection. Retain unmatched WSOL markets in memory
  for later discovery. Strict validation and atomic replacement remain required;
  this fix does not change the consumer-fenced runtime Replay cursor or make a
  compact checkpoint a complete runtime baseline. Regression commands are
  `cargo test --locked -p sol-arb-searcher checkpoint::tests` and
  `cargo test --locked -p sol-arb-searcher --test runtime_recovery`.
- The complete cross-DEX universe is cheap directory state. Expensive token
  owner, reserve, pair, bitmap, and BinArray state is loaded only for bounded
  currently relevant routes.
- Reserve eligibility is a Meteora pool-level exclusion, not a USD TVL or
  executable Bin-liquidity guarantee. Reserve preflight occurs only for
  the bounded event-relevant pool set, before expensive support-account
  hydration; it must not remove another viable pool for the same target mint or
  turn dynamic liquidity into cold-start universe state.
- Non-zero vault balances alone do not make a Pair executable. Before fee-based
  route selection, Searcher rejects a Pair whose current Program quote window is
  wholly covered by the default bitmap and contains no initialized BinArray;
  a Pump-anchored scope may then fall back to another compatible Pair. Coverage
  planning repeats the check after optional bitmap-extension hydration.
- ADR-076 adds an event-specific output-presence preflight before Material
  activation publication. Only on-demand preferred/fallback pools read full
  BinArrays; Pair and Bin contents share one small RPC response. Both bounded
  directions definitely empty rejects that event; one non-empty direction
  remains eligible without an amount/profit quote. Missing/malformed state is
  not classified as empty. Pump-anchored fallback retains the same mint/Pump;
  Meteora-triggered events retain their exact Pair. A later independent event
  receives a fresh check, with no mint cooldown/blacklist. Background context
  revisions, legacy compatibility and activated Burst lifecycle/feedback keep
  their existing behavior. An old cached route cannot authorize an unchecked
  new activation. See the loopback acceptance test:
  `cargo test --locked -p sol-arb-searcher --test materialization_liquidity`.
- Searcher plans BinArray **account coverage**, not an off-chain DLMM quote. It
  supplies a conservative bidirectional/drift-aware superset so the Program can
  use current execution-time state.
- Four BinArrays are the current V1 strategy/account-budget cap, not a Meteora
  protocol limit. A route that needs more fails before send; arrays must never
  be silently truncated.

## Process and crate ownership

- `apps/searcher`: ingestion, recovery, compact universe, normalized Swap
  observations, Material Event admission, bounded route preparation, feeds.
- `apps/executor-client`: trigger intake, account readiness, ATA control plane,
  instruction/transaction construction, signing, scheduling, simulation and
  broadcast.
- `apps/monitor`: independent pre-execution telemetry and signature status
  collection, SQLite journal, replay and redacted reporting.
- `crates/contracts`: versioned transport-neutral process contracts.
- `crates/protocol-adapters`: pinned PumpSwap, Meteora and Token decoding.
- `crates/executor-program-client`: pinned executor instruction and account
  construction.
- `crates/candidate-feed`: latest-state historical candidates and Material
  Event execution-context revisions; never a burst activation source.
- `crates/trigger-feed`: versioned Material Event burst-activation transport.
- `crates/monitor-client`: non-blocking best-effort producer boundary.
- `tests/surfpool-e2e` and `tests/surfpool`: isolated real-protocol acceptance.
- `ops`: Linux installation, systemd lifecycle and readiness checks only.

Do not move target selection into Executor Client, signing into Searcher,
transaction retry policy into Monitor, or Program quote/profit authority into an
off-chain adapter.

## Change-impact checklist

### Shared contract or feed change

- Version the contract deliberately.
- Update both producer and consumer.
- Cover malformed, old-version, duplicate, overflow, reconnect, and freshness
  behavior.
- Update the corresponding ADR when semantics—not merely implementation—change.

### Executor ABI change

- Update `executor-version.lock` and `idl/sol_arb_executor.json` together.
- Regenerate or re-verify `arb-executor-program-client` account and instruction
  shapes.
- Re-run fixed-forward, fixed-reverse, best-forward, and best-reverse controlled
  paths plus token/cashback/error branches.
- Never infer ABI changes from an unpinned sibling checkout.

### PumpSwap or Meteora schema change

- Update `protocol-versions.lock` and the matching vendored IDL together.
- Keep byte offsets/discriminators inside `arb-protocol-adapters`.
- Add prefix/extension, owner, direction, amount, fee, bitmap, negative-index,
  and coverage fixtures as applicable.

### Ingestion/recovery change

- Preserve bounded queues and fail-closed continuity.
- Test out-of-order writes, snapshot fence, replay eligibility, dead slots,
  disconnects, queue overflow, filter generations, and checkpoint rejection.
- Run a separately authorized read-only provider observation after deterministic
  tests.

### Material Event or candidate change

- Keep the default path direction-neutral and burst-bounded.
- Test deduplication, single-event Pump reserve reconstruction, current-swap
  Meteora bin movement, material size/move gates, route mapping, activation expiry, one-active/
  one-pending bounds, absolute cadence, preemption, and independent later events
  for the same mint.
- Do not turn admission into the final quote or expose private parameter values
  in fixtures, logs, documentation, or shared contracts.

### Transaction/sender change

- Preserve v0 + reusable ALT, compute-budget ordering, unique new-attempt
  identity, idempotent rebroadcast, absolute scheduling, and independent outcome
  monitoring.
- Test legacy SPL, supported Token-2022, cashback accounts, account readiness,
  one/both quote-incomplete directions, no profit, rollback, expiry and uncertain
  RPC acknowledgement.
- When amount selection changes, verify fixed instruction bytes remain pinned,
  reject dynamic plus fixed direction, check dynamic range validation, v0 packet
  size, and controlled dynamic forward/reverse CU below the configured ceiling.

### Monitor or operations change

- Monitor remains outside the transaction hot path and cannot select or retry a
  trade.
- ADR-070 separates terminal status, transaction metrics and slot-index work.
  All collection RPC work is bounded and rate-limited. Executor retains runtime
  status-only quote-incomplete feedback but delegates full Smoke metrics to
  Monitor when enabled. Exact-run reports use public-signature manifests;
  incomplete financial totals are null. Do not restore duplicate finalizers or
  couple terminal visibility to index availability.
- Material Event telemetry may retain public trigger and concrete pool identities,
  but must not persist runtime policy thresholds or private ranking inputs.
- Preserve bounded `try_send`, redacted events, idempotent SQLite writes, commit
  acknowledgement, and terminal-state replay.
- Operations preserve Monitor -> Searcher -> Executor startup order and reverse
  shutdown order. Follow `ops/AGENTS.md` and the offline orchestration test.

## Test ladder

### Gate 1 — deterministic local quality

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Ordinary workspace tests intentionally do not start ignored Surfpool scenarios.

When TypeScript parity/orchestration code changes:

```bash
npm ci
npm run typecheck
```

When operations code changes:

```bash
bash -n ops/scripts/deploy.sh \
  ops/scripts/manage.sh \
  ops/scripts/test-command-fixture.sh \
  ops/scripts/test-manage.sh
./ops/scripts/test-manage.sh
```

### Gate 2 — controlled real-protocol state

Use the explicitly gated Surfpool harness documented in
`tests/surfpool/README.md`. It requires an operator-prepared untracked
configuration and hash-matched executor artifact. Codex must not read those
values. Run all four fixed-amount route scenarios when ABI, account order,
coverage, token compatibility, cashback, or transaction construction changes.
When dynamic sizing changes, also run `best-dynamic-forward` and
`best-dynamic-reverse`.

### Gate 3 — read-only external data plane

Use the explicitly selected Yellowstone and snapshot providers. Verify cold
start/replay, continuity, mapped Swap flow, bounded queues, on-demand
materialization, Feed output and redacted diagnostics without signing or
broadcasting. Provider changes are not silent fallbacks.

For production-subscription slicing and Replay capability acceptance:

```bash
SEARCHER_GRPC_PROBE_PRODUCTION=true SEARCHER_GRPC_PROBE_SECS=60 \
  ./target/debug/yellowstone_probe
```

This probe uses the configured Yellowstone endpoint internally and reports only
aggregate counters/capabilities, not endpoint credentials. It does not start
Executor or use a wallet. Its Replay deadline in this mode follows
`SEARCHER_RUNTIME_REPLAY_TIMEOUT_MS`. Successful provider Replay is not proof
that the full Searcher runtime has synchronized; use the real-process loopback
test and `searcher consumer catch-up completed; synchronized` log for that gate:

```bash
cargo test --locked -p sol-arb-searcher --test runtime_recovery
```

During recovery, compare `baseline_slot`, `pending_sync_slot`,
`consumer_completed_slot`, `consumer_lag_slots` and runtime cursor connection.
Disconnect logs explain whether the cursor is absent, belongs to another
connection, or the failure stage disallows Replay. Eligibility logs distinguish
retention gaps, absent watermarks and exceeded replay ranges. None of these logs
claim to distinguish local VPN failure from provider transport failure without
additional evidence.

### Gate 4 — simulate-only

Requires separate user approval and operator-prepared runtime configuration.
Verify the Material Event -> Trigger Feed -> Executor build -> RPC simulation
path and Monitor lifecycle without broadcast.

### Gate 5 — bounded live smoke

Requires explicit authorization stating network, count, input amount, direction
mode, CU settings, signer public key and stop condition. Persist signatures and
terminal Monitor evidence. A smoke pass is not a security audit or profitability
guarantee.

## Accepted evidence and current milestone

- Deterministic Rust tests and strict Clippy cover the primary state machines,
  protocol boundaries, account coverage, sender, Monitor and feed semantics.
- Six controlled real-protocol Surfpool direction/mode combinations and the
  Material Event to simulation boundary have passed on the baseline route with
  the pinned executor artifact. Multi-pool pressure testing found that dynamic
  CU remains state-sensitive: the A13 route stays below 300,000 CU, while a
  denser DD3A route still exceeds the reviewed 350,000-CU ceiling after
  conservative Pump-boundary inversion. Treat the dynamic multi-pool CU release
  gate as open; fixed execution remains the compatibility path.
- Bounded read-only Yellowstone observations validated compact cold start,
  successful-Swap ingestion and on-demand route materialization without global
  execution-state hydration.
- Runtime recovery verification (2026-10-07): 274 workspace tests pass; the
  three externally orchestrated Surfpool tests remain explicitly ignored in
  this offline run. Controlled gRPC reconnect/fallback tests and strict Clippy
  pass. The configured provider reports replay capability and emits historical
  events plus completed-slot catch-up fences. A full production Searcher
  disconnect/recovery soak remains distinct and is the next read-only gate;
  this change does not authorize live trading or require a Program upgrade.
- Deployment scripts pass offline orchestration tests but not yet a physical
  systemd Linux acceptance.

The active milestone is the send-disabled physical-server acceptance described
in `remote-deployment-handoff.md`. Do not begin an unrelated architecture
rewrite merely because a new Codex session lacks conversation history.

## Explicitly deferred

- Unbounded or cross-pool/global dynamic optimal-size search beyond the pinned
  Program's bounded supplied-account range.
- Jito, direct TPU, durable nonce and multi-machine rebroadcast transports.
- Arbitrary DEX support and arbitrary Token-2022 extensions/hooks.
- A distributed Monitor backend or cross-host production transport.
- Any private ranking/threshold publication.

Introduce a deferred item only through a reviewed proposal, impact analysis,
tests and an ADR; do not silently fold it into deployment troubleshooting.

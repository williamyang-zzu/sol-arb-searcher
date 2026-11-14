# Router numerical attribution and client closeout — 2026-11-14

Base commit `724ad2dadb264f4cc3b970f698c461a2a9486556`, initially clean.
This follow-up preserves protocol arithmetic, Yellowstone admission, Trigger /
Executor behavior, ABI, dependency pins and all original readiness/freshness
checks. Only bounded opt-in evidence and verification fixtures/helpers were
added. No mainnet sends, ATA creation/closing, Program/ALT mutation, installation,
commit or push was performed.

## Five historical quote differences

Ten bounded historical block reads retain transaction ordering and actual Pump
events. Replays use existing Rust integer quote math and fee fields walked from
the pinned IDL. Every adjacent base/effective-quote reserve transition matches.
All five original prediction quotes and all five actual outputs are exactly
reproducible from the corresponding observed states and fee rates.

| Target slot / zero-based index | Predicted / actual quote, lamports | Numerical explanation |
| --- | --- | --- |
| 469172106 / 205 | 271798995 / 272935569 | One earlier same-pool Swap in the target slot changes reserves |
| 469173137 / 288 | 48127396 / 49660273 | Nine earlier same-pool Swaps; initial creator fee 55 bps versus target 50 bps |
| 469173451 / 188 | 35417308 / 35414122 | One earlier same-pool Swap; its prestate at the target sell fee reproduces the prediction |
| 469173665 / 22 | 738017518 / 737839609 | One same-pool Swap in slot 469173664; retained context was 469173663 |
| 469174611 / 19 | 542082368 / 538812927 | Three same-pool Swaps in slot 469174610; retained context was 469174609 |

For the second case, changing only initial fees to target fees gives 48151654:
24258 lamports of the difference is that fee counterfactual, and 1508619 is the
subsequent reserve counterfactual at the target fee. Together they equal the
1532877-lamport difference. This is not a transfer/input-decoding error. For
case three, the earlier trade's own fee is not used as the hypothetical sell
fee; buy/sell circumstances must not be conflated.

The original live account bytes from the earlier run remain unavailable. These
are exact, ordered numerical explanations, not a reconstruction of each
in-memory account write/configuration. That narrower forensic limit remains
explicit. A prior-slot estimate cannot guarantee the state at execution; never
remove the strict pre-target fence to manufacture execution parity.

All original signatures and compact ordered transitions are retained in
`crates/protocol-adapters/fixtures/router-quote-ordering.json` and
`router-quote-differences.json`. The final eight-test `shred_router_compat` suite
checks these replays, including actual emitted fees and reserve continuity. Fresh Axiom cohorts and
execution logs are also retained in `axiom-live-cohorts.json`; their original
predictions and actual-state quotes replay independently.

## New diagnostic evidence

`SEARCHER_SHRED_DIAGNOSTICS_ENABLED` additionally captures recognized new-router
lifecycle stages and exact successful pricing dependencies. No trader accounts
or private thresholds are captured. Fixed per-process/profile limits are 2048
records and 512 cohorts; queue 16, at most 32 accounts / 65536 raw bytes per
cohort. Export admission uses `try_reserve`; encoding/log I/O runs on the worker.
Queue/budget/oversize loss is counted. It adds no event RPC, subscription,
blocking export or eligibility change. The adjacent example comments and
ADR-098 follow-up record the semantics.

The checked-in `router_cohort_audit` example makes at most 96 explicitly selected
post-observation transaction reads per invocation, using `MONITOR_RPC_URL`
internally. It replays retained original accounts through production extraction
and impact math. `router_slot_audit` makes five fixed historical block reads per
invocation, with optional `--preceding`; `--offline` replays retained blocks
without loading configuration or querying RPC. These are supplemental evidence
tools, not event-path RPC or trading engines. Keep their outputs private.

## Real-data and simulation observation

Run directory:
`/root/mev/arb-runtime/runs/shred-router-closeout-10m-20261114T041452Z-50270a`.
Monitor → Searcher → simulate-only Executor. Production configuration was not
changed. Native preflight verifies simulate-only and independently disables
legacy ATA preparation, creation and closing. All three evidenced profiles are
allowed only in this no-fund test process. Entry gates are aligned with existing
executed policy without printing private values. Startup/replay, stable source/
history and wallet readiness are excluded from the effective window.

Effective window: **04:18:53.455–04:28:56.584 UTC**, 603.1 seconds (600-second
limit checked at five-second intervals). No window extension or replay of a
missed event was used. Exact Monitor identities: 488 estimates, 464 successful
counterparts, 24 known failed targets, zero unmatched in that observed set.
This is not exhaustive Entry-stream coverage. There are 109 executed Material
Events and two Trigger publications/receipts in the effective window; both use
executed evidence. No qualifying material prediction occurred in that window.

Across startup plus the effective window, one executed-fallback Burst produced
479 builds: 477 simulations reverted with NoProfitableDirection, while two
built attempts were skipped at sender-capacity admission. No successful
simulation or real broadcast occurred. The effective window contains only the
last 111 builds / 110 reverts of that already-started Burst; do not label it a
prediction-source activation or invent simulation results for skipped work.
The remaining three received Triggers were skipped for wallet readiness.
No ATA operation occurred.

### Real Axiom comparison

Three fresh actual Entry estimates retain original cohorts and confirmed
counterparts. Pool, side and input agree in all three. All three original-cohort
replays exactly reproduce the recorded quote. Two quotes and movements match
actual execution; the other quote differs with directly observed changes to
base reserve, quote reserve and virtual quote reserve, while input is identical.

| Signature | Slot | Predicted / executed quote, lamports | Evidence |
| --- | --- | --- | --- |
| `w8gfb987KRaDMBuQxTHVwvsjkQAkiKdGthn48rw8Y8Gi6KHWWBPTEj4XwX7EYDktobq5BbfZEt6nCzvaiJ51y3R` | 469190895 | 8429177149 / 8429177149 | Exact; startup sample, material |
| `5i7qVcPrDWpsndbzi1myYm2gDZryfAfpnPZToncSCoGkBPxgRXT5Q1snqAisztix6QT9Vs1irXySwYFC5gGvQTBK` | 469191911 | 6222345144 / 5844899374 | Original cohort replay exact; execution reserves changed |
| `3YfyBEuSP2mzagnUsN1VqLtwnNxnwpkAp31tUb3sPe5teqMKrgBxKMCK1KPQVChqPXof35hMJx9EmAhp1AMBK5B2` | 469193591 | 5549489501 / 5549489501 | Exact; non-material |

The supplemental 96-signature selection prioritizes all three Axiom captures:
81 Pump App, three Axiom, two compact Jupiter, ten Unknown audit results. It is
not an exhaustive or randomly sampled comparison. Original-cohort quote replay
is exact for all 86 resolved records. Actual quote equality is Pump App 32/81,
Axiom 2/3 and Jupiter 2/2; all 50 differing quotes have observed reserve-input
changes. Ten unresolved audits remain Unknown, not passed or assigned to a
specific cause. Actual-state quote differences are not silently converted into
exact matches. Three retained historical Axiom executions separately verify
outer amount, actual sell_v2 CPI and executed-reserve math.

### Remaining full-chain gate

The sole material prediction is the first Axiom sample, before the effective
window. Trace: Entry→estimate 1024 µs, pending admission 1127 µs, route work
1177 µs, **prediction-no-subscriber at 1989 µs**; executed observation arrives
82375 µs after Entry. This was a real supported/material estimate, but the
client had not subscribed yet. Its local comparison reports receipt/ready lead
separately; none is chain execution time.

The supervisor started the simulation client at 04:18:18.389 UTC, after stable
Searcher readiness. That material sample was at approximately 04:17:32.974 UTC.
No subsequent qualifying prediction appeared. Do not replay it as a new live
event, infer an IPC defect from no subscriber, or count the executed-fallback
Burst as closing this gate. **Predicted Trigger→client simulation remains
unpassed**, specifically due to absence of a qualified event with the client
ready in this bounded observation. A later independent window should prepare
and verify the no-fund client subscription/readiness before observing qualifying
new events; any absent wallet ATA still requires separate fund authority.

## Verification and artifacts

Native Rust/Cargo 1.89.0. Full locked/offline workspace: **564 pass, zero fail,
three external Surfpool cases ignored/unrun**. The final added ordered-attribution
and fresh-cohort cases are separately included in the eight-pass
same-transaction suite; those additions were not counted retroactively in the
full-workspace run. Two bounded
capture tests also pass. Strict workspace/all-target Clippy, formatting and all
three locked/offline Release builds pass. Initial sandbox loopback port denials
are retained separately; rerun with loopback access passes. Release hashes at
run start and final rebuild agree. No binaries were replaced during observation.

Supplemental helper and regression compilation overlap the observation, so its
CPU readings are not an isolated performance benchmark. Exact-window logs contain 290 parsed-intent queue rejections. Sampled warm
READY is 13–58; background baseline reads 964, minimum-slot failures 50, event
RPC fallback zero. No visible HTTP429, primary/prewarm reconnect or frame error
was found in that window. Diagnostic trace lock contention is 32309 and export
loss zero in the sampled counters. Counter and exact log boundaries/loss are
retained in `acceptance-summary.json`; none establishes zero Entry loss. The diagnostic/helper initial reactor
failure and subsequent Cargo-built resolution are retained separately.

Key artifacts in this run:

- `acceptance-summary.json`, `signature-traces.json`, `captured-router-cohorts.json`.
- `audit-final.json`, `audit-input-final.json`, `audit-initial.json`.
- `historical-slot-audit/` and `historical-preceding-slot-audit/`: ten bounded
  public block reads, raw blocks, original and offline-refined attribution.
- `monitor.sqlite3`, `searcher.log`, `executor.log`, `monitor.log`,
  `resources.jsonl`, `window-start.json`, `observation-ended.json`.
- `preparation.json`, `native-preflight.json`, deployment fences and
  `verification/`: configuration boundary, source/binary hashes and check logs.
- `stopped.json`: all three owned processes stopped in reverse order. The
  operator's native proxy is intentionally left running.

This task has not enabled production early rollout or authorized live trading.

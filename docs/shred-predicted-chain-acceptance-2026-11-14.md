# Predicted-source no-send client acceptance — 2026-11-14

**Bounded observation completed; predicted-source full client simulation remains
unpassed.** This round had no qualifying material prediction. It does not
establish a new Trigger/Executor defect or authorize live trading.

Base commit `e84ad225f8c8a8b1c655ddfa8bb6155038e5e8c5`, initially clean. The
only Rust change is a credential-free log after the actual Trigger Subscribe
response. Parsing, thresholds, readiness, scheduling, account operations, wire
schemas, dependencies, locks and Program ABI remain unchanged. No commit/push.

## Runtime and timing

Run: `/root/mev/arb-runtime/runs/shred-predicted-chain-10m-20261114T045423Z-a44f2b`.
Monitor → Searcher → simulate-only Executor. Unlike the preceding round, the
client starts when Feed listens, overlapping Searcher snapshot/replay and warm-up.
Actual Trigger subscription succeeds at **04:54:24.023 UTC**, before Searcher
synchronization. The effective window requires stable Synced/source/pool state,
prior-slot history, actual subscription and finite wallet readiness.

Effective window: **04:57:24.165631–05:07:24.169194 UTC**, **600.0 seconds**.
No automatic extension, threshold reduction, expired-event replay or late rescue.
`shred-early`, Yellowstone authoritative state and strict local-only route/wallet
admission remain enabled. Three new router profiles are permitted only in this
no-fund process; this does not change the production default allowlist.

Native preflight and actual client runtime independently confirm Simulate,
send false, ATA create false, ATA close false and wallet prewarm enabled. Legacy
ATA preparation is also disabled, with zero fund budgets. No real broadcast,
account/ALT/Program operation or installation occurred. Configuration and wallet
secrets were not inspected. RPC endpoints are loaded internally by the existing
applications; none is silently replaced.

## Exact effective-window results

| Evidence | Count |
| --- | ---: |
| Numeric prediction records (`shred-predicted`, including non-material) | 278 |
| Successful target execution counterparts | 257 |
| Known target failures | 21 |
| Unmatched within this recorded identity set | 0 |
| Executed Material Events | 124 |
| Executed route rejections | 103 |
| Searcher account/route readiness rejections | 18 |
| Trigger publications / client receipts | 3 / 3 |
| Qualified predicted publications | 0 |
| Burst / build / simulation | 0 / 0 / 0 |

Every published Trigger has `executed` evidence. All three are rejected by the
client with `wallet-prewarm-not-ready`; original ingress logs specifically say
`certificate-missing`. This is absence of a valid local certificate at ingress,
not proof that the ATA is absent. Global ready-target counts do not guarantee
readiness for every new target. No background repair is allowed to revive these
events, and creation/closing remains independently prohibited.

The 18 Searcher readiness rejections are 14 current-event cold skips, three
empty DLMM quote windows and one empty DLMM reserve. These are distinct from the
three client rejections. Join client stages by `trigger_id`: publication events
do not themselves populate the original signature columns.

Whole process lifetime, including cold startup: 298 predictions, 277 successful
counterparts, 21 failed targets, 134 executed Material Events, three executed
Trigger publications/receipts, no Burst/build/simulation. No material estimate
comparison or predicted publication occurs before the effective window either.

For the 257 matched effective-window identities, local Entry receipt lead over
Yellowstone is P50 **11.620 ms**, P95 **27.657 ms**; estimate-ready lead is P50
**10.504 ms**, P95 **26.706 ms**. The latter ranges from **−2.442** to **77.182 ms**.
These use local reception timestamps, not block time or precise chain execution
time. Matching here does not assert exact numerical future execution parity.
No new supplemental transaction/block audit was needed for a qualifying sample,
because none appeared. Earlier numerical acceptance retains its own scope.

## Coverage, losses and resources

Sampled lane counter span is 600.019 seconds and is separate from exact SQLite
and timestamp-filtered log boundaries: 23,164 Entry batches, 751,164 transactions
(246,171 Legacy / 247,865 v0 / 257,128 v1), 77,714 intents; zero sampled decode
rejects or skipped-v1. Sampled numeric non-material estimates 280, material 0,
Unknown state 2,386 and impact failures 26. These counters are not unique-trade
counts. Unknown must not be read as a non-material or failed prediction.

History dependency-miss reasons include unfinished baseline (868), outside
retained scope (545), prediction account budget (648), installation (132),
execution admission (69), pending plan (50) and historical coverage (2).
These are sampled reason counters, not mutually exclusive unique transactions.
Thus lack of a qualifying supported sample does not prove there were no large
market moves. Bounded coverage and currently unsupported inputs remain relevant.

Exact window logs record **85 parsed-intent queue rejections**. No raw Entry
queue-full, primary/prewarm/Entry disconnect, HTTP429 or compression/frame marker
was seen. Diagnostic lock contention increases by 30,277; sampled diagnostic
export drops are zero. Router evidence export reports zero queue/budget/oversize
rejection and retains 59 Pump App / zero Axiom / three compact-Jupiter cohorts
across the full process lifetime. None of these observations proves zero loss;
bounded diagnostics and the absence of Axiom estimates limit coverage claims.

Pool READY samples **19–55**, with no source-not-ready or unsubscribed sample.
Sampled event-path RPC fallbacks remain **zero**; 1,016 background baseline reads
include 114 minimum-slot failures and zero rate-limit counter increments.
Wallet background diagnostics end with 80 tracked / 53 READY targets, 674 query
admissions, zero RPC errors, three cold ingress skips and zero creates/closes.
This is not a claim that the system uses no RPC.

| Process | Peak RSS MiB | Mean CPU, percent of one core |
| --- | ---: | ---: |
| Searcher | 332.25 | 20.80 |
| Executor Client | 15.43 | 0.31 |
| Monitor | 10.04 | 1.20 |
| Operator proxy | 894.50 | 12.84 |

Five-second resource samples, no concurrent local build/test in this window;
these are not end-to-end landing benchmarks.

## Checks, shutdown and remaining gate

Actual project toolchain Rust/Cargo **1.89.0**. Two existing Trigger-intake
regressions pass; fmt, strict locked/offline workspace/all-target Clippy and all
three locked/offline Release builds pass. Full workspace tests were not repeated
for this one observational log. Earlier full results are historical, not a new
run. Release hashes agree before/after the observation; none was replaced live.
All seven fixed deployment pointer/slot fences match before and after; this
is not continuous upgrade surveillance or a fresh full bytecode audit.
SQLite `quick_check` returns `ok`. Release Monitor summary/material-events/bursts
exports all exit zero, explicitly using this run's database.

At **05:07:24.772 UTC**, all owned processes are confirmed stopped in reverse
order Executor → Searcher → Monitor. Operator proxy remains running.

The remaining gate is an independent, supported material prediction with a valid
original-ingress route and wallet proof, followed by predicted Trigger publication,
client receipt, Burst, construction and an actual Program simulation response.
A valid NoProfitableDirection simulation rollback can satisfy the execution-chain
check; profitability is not required. This round provides no such sample and
must not be marked passed. A later test must separately address any target-specific
wallet certificate problem; absent ATA evidence and fund authority cannot be
inferred from a readiness label. Do not solve sample absence by replaying old
transactions, lowering policy or silently extending observation.

Artifacts under the run directory:

- `acceptance-summary.json`, `supported-comparisons.json`, `signature-traces.json`,
  `captured-router-cohorts.json`, `wallet-ingress-rejections.json`.
- `monitor.sqlite3`, `searcher.log`, `executor.log`, `monitor.log`, `resources.jsonl`.
- `reports/` and `report-exports.json`: explicit-database Release exports.
- `preparation.json`, `native-preflight.json`, `client-started.json`,
  `window-start.json`, `observation-ended.json`, `stopped.json`.
- `deployment-before.json`, `deployment-after.json`, `verification/`: fixed
  deployment fences, build/test logs, source and reproduction helpers.

The runtime alignment file contains private policy and stays outside Git. Logs
and manifests remain potentially sensitive; share only selected redacted fields.

# Axiom buy branch acceptance — 2026-11-14

Base `49c2031e97bfe2e2867ec1e5835a0327cd3ebcff`, main, initially clean.
The task adds precisely attributable Entry input support, not a generic router
interpreter. No Executor, Yellowstone parsing, Trigger policy, Program, ABI,
dependency or toolchain upgrade is included. No live send, account creation or
closure, signing/wallet inspection, software installation, commit or push occurred.

## Original three targets and scope

| Original public signature | Slot | Evidence and disposition |
|---|---:|---|
| `4nV2vSCa8yMp94CJ2tRYXjGvGVALF7uQczUZFdFe8otJAG7VMrDXjREJgynw7DhRqA1hwcaSu6hrZTGbUY5xMKYe` |469203828|Pump App70-byte USDC→WSOL→Token; multiple DEX legs, unsupported|
| `2ZPhgAXExKwcYzcupGvonCPKJt72m6yznjyrz82FN3ArRCxtoaKABrPGYrmEvU5fR7Exk2zZszbkY4bWYkcM7w5v` |469203977|Pump App70-byte Token→WSOL→USDC; multiple DEX legs, unsupported|
| `2t4E9pBWg92fvd2JLYDhe9r2M6uMh5PdwreeLCDCBuXffPZhpaozeVhPi7hLjeZtBukhXuqp1BfuaS6Dihik6XQ8` |469204696|Precisely evidenced Axiom exact-quote Pump buy; new independent profile|

The first two are not missing a simple buy/sell discriminator. Their full outer
notional cannot be treated as the Pump leg's SOL amount. Supporting an isolated
leg would require a separately reviewed scope and causal input/state proof.
Both remain regression-tested rejections with executed fallback preserved.

`axiom-pump-buy` validates the exact two-call setup/main order, matching input,
parameter suffix, account counts, Program IDs, aliases and supported Token
programs. It projects only the evidenced single Pump buy into the existing
estimator. The compact executed CPI omits fee-state keys; the estimator still
requires the canonical complete immutable six-account pricing cohort.
Existing integer math and existing buy curve-quote normalization are reused.
Unknown variants, incomplete state and unsupported auxiliary instructions fail
closed. This estimate does not prove wrapper postconditions or transaction
success, and does not estimate cross-market profit.

The new `idl/axiom_pump_buy_supported.json` is explicitly **not an official IDL**.
It records bounded observed schema, fixed deployment and full code-capacity hash,
input/CPI and numerical evidence. Spec/fixture hashes are pinned atomically in
`protocol-versions.lock`. Existing protocol and executor ABI pins are unchanged.

`SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST` keeps its existing default-empty behavior.
`axiom-pump-sell` does not enable buy. The new name must be independently reviewed
and explicitly permitted for early activation. Shadow never activates predictions.
No actual configuration file was read or modified; the native application loads
its selected configuration internally. No new environment variable was introduced.

## Fixed-deployment controlled execution

Read-only capture via internally selected `MONITOR_RPC_URL` verifies all eight
pinned deployed images in each atomic bank. The Axiom bank context is469241187.
The existing separately authorized local `solders==0.29.0` engine executes:

| Same-bank case | Local result |
|---|---|
| Original9.9SOL input and output-reference |success; full numerical parity|
| Same input, lowered output-reference |success; full numerical parity|
| Matched setup/main1SOL input, low reference |success; full numerical parity|
| Matched setup/main0.1SOL input, low reference |success; full numerical parity|

All four preserve the same prestate and original V1 message version. Actual
quote, Token output, reserve values/delta and direction agree with existing
prediction and unchanged executed-event decoding. Missing any pricing dependency
rejects prediction. A fixture-only official-wire edit helper retains original
signatures that do not authenticate modified messages; these must never be sent.

Signature/blockhash verification is disabled only inside the isolated local
engine. The public payer is funded only in local memory. These are controlled
executions on a **current** atomic bank, not historical prestate replay or a
promise of future wrapper success. The two multi-hop Pump App messages are not
claimed to have passed complete local SBF execution.

## Completed real Shadow

Run directory:
`/root/mev/arb-runtime/runs/router-branch-compat-20261114T071157Z-410b90`.
Only Release Monitor and Searcher run. New early permissions are empty; no
Executor process, account operation or broadcast. Entry, source freshness,
full-account subscription and prior-slot history must be ready and stable before
the effective window begins. Cold start is excluded.

Effective window **07:44:43.954662–07:54:43.958893UTC,600.0seconds**. No extension.
Owned Searcher/Monitor stopped07:54:44.160997UTC; user-managed proxy retained.
All three Release hashes and seven deployment-header fences match before/after;
full eight-image hashes were checked in captured banks. Header fences are not a
continuous upgrade watch.

| Evidence | Result |
|---|---:|
| Recorded numeric predictions in effective window |636|
| Successful executed counterparts |564|
| Known failed targets |72|
| Unmatched among those recorded identities |0|
| New-buy recognized inputs by original ingress |63|
| New-buy prediction starts |44|
| New-buy successful original-cohort estimates/matches |27/27|
| New-buy state unavailable / unsupported impact |6/11|
| New-buy outside accepted intersection |19|
| Qualifying major new-buy predictions |0|
| Predicted Trigger / client simulation |not passed; not run in this Shadow|

These per-stage logs are bounded diagnostic evidence, not an exhaustive coverage
claim. Estimate records and identity joins use different boundaries from periodic
counters. Sampled counter deltas over600.025s:24974 Entry batches,802889
transactions (230376Legacy,292544v0,279948v1),83316 supported intents,
3011 unknown state,3379 unknown impact,656 non-material estimates,0 predicted
material. One rejected batch is excluded from version counts. Whole-run counters
also include startup and must not replace effective-window counts.

All27 new-buy inputs were read back with27 bounded successful transaction queries
through selected `MONITOR_RPC_URL`,500ms spacing, no event-time query. Original
V1 fields, raw input amount, pool, direction, mints, vaults and Token programs
agree with the actual single17-account Pump buy CPI. Each retained original
cohort replays exactly; no current/future account state substitutes for it.

**Curve-quote matches are27/27; complete Token output/reserve matches are17/27.**
The other10 execute against changed reserves: one differs in real reserves and
Token output, nine also differ in virtual quote reserves. Existing curve math at
the separately observed execution prestate reproduces those outputs. This is
forensic attribution, not proof that a prior-slot cohort predicts intervening
writes. An already fee-deducted quote used for curve-only replay does not imply
actual transaction fees were zero. Original cohorts remain unchanged.
Prediction/executed movement agrees25/27; the other two differ by1 basis point.
This comparison also does not establish a qualifying major sample.

Local Entry receipt lead over Yellowstone for these27: P50 **12.243ms**, P95
**41.907ms**, range3.496–101.983ms. Estimate-ready lead: P50 **11.432ms**, P95
**40.501ms**, range2.432–100.519ms. They measure local reception/processing,
not chain execution timestamps or guaranteed future same-slot landing.

## Loss, state, resources and limits

Exact-window transport logs show **99 decoded-intent queue rejects** and **one
Malformed batch**. Bad raw bytes were not retained; its cause remains Unknown.
No wire relaxation or zero trimming was added. No visible raw Entry queue-full,
429, stream disconnect or compression/frame marker was found; that is not a
zero-loss or universal compatibility result. Sampled diagnostic lock contention
36369 further limits completeness; diagnostic export drops0.

Sampled event RPC fallbacks0. Background baseline reads862, minimum-slot
failures65 and ALT work remain independent of the event path. Local history
misses mainly concern unsubscribed/missing dependencies; existing supported-pool
and arithmetic refusals remain visible. No failed-event rescue with late state,
coverage relaxation, subscription redesign or resource-budget change was added.
READY samples13–60, source-ready false samples0.

| Process | Peak sampled RSS MiB | Mean CPU, one core=100% |
|---|---:|---:|
| Searcher |333.61|25.12%|
| Monitor |10.81|1.34%|
| Proxy |888.50|13.85%|

## Verification and retained evidence

Actual project-selected Rust/Cargo1.89.0. Locked/offline full workspace regression
passed576, failed0, with3 external Surfpool cases explicitly ignored/unrun.
Subsequent retained-real-fixture regressions pass9 adapter compatibility tests and
13 same-transaction tests. Two new material-V1 loopbacks and the official-wire
fixture-edit test pass. Final format and strict workspace/all-target Clippy pass.
All three Release binaries and audit examples built with locked dependencies;
no binaries changed during observation. Full workspace was not repeated solely
for the later fixture additions; the applicable targeted tests and all-target
Clippy were repeated.

SQLite quick_check is ok. Release Monitor summary/material-events/bursts exports
use this run's explicit database and return0. The Monitor bursts query can list
material-event placeholders with zero start timestamps: these are **not activated
client Bursts**. No smoke broadcast manifest exists because no Executor ran.

Primary artifacts relative to the run directory:

- `axiom-bank/`, `axiom-variants.json`, `axiom-local-results.json`,
  `axiom-parity-fixture-verified.json`: same-bank controlled evidence.
- `original-cpi-inspection.json`, `banks/`: original three targets and image pins.
- `monitor.sqlite3`, `monitor.log`, `searcher.log`, `resources.jsonl`:
  full local observation evidence, retained privately outside Git.
- `shadow-summary.json`, `signature-traces.json`, `supported-comparisons.json`,
  `captured-router-cohorts.json`: bounded timing, stage and state evidence.
- `new-buy-audit-input.json`, `new-buy-audit-output.json`: all27 same-signature
  transaction/CPI and original-cohort replays, including10 state differences.
- `reports/`, `verification/`, `acceptance-summary.json`: Release exports,
  test/build/source provenance and concise gate status.
- `deployment-before.json`, `deployment-after.json`, `preparation.json`,
  `window-start.json`, `observation-ended.json`, `stopped.json`: boundaries.

Reproducible local commands are in `tests/router-branches/README.md`. Public
regression fixtures retain27 raw inputs/CPI and first/middle/last3 original
cohorts, plus the four controlled executions. Rust verifies official wire fields,
input attribution, original-cohort arithmetic and all evidence hashes.

## Remaining gates

This completes the narrow buy adapter and bounded read-only comparison, **not
predicted-source full client acceptance or authorization to send**. No qualifying
material prediction occurred; do not manufacture one by replaying an old event,
lowering thresholds or waiting indefinitely. A new qualified event still needs
original-ingress route/wallet readiness through Trigger and actual client
simulation. The separately diagnosed absent ATA requires an independent account
operation decision; merely adding a decoder cannot create its readiness proof.

Pump App multi-hop remains unsupported. Queue rejection, missing-state coverage
and the one unexplained rejected batch remain measured limits. Keep new early
permission disabled until the remaining rollout gates are reviewed.

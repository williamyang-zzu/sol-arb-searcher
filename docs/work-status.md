# Current work status

## Remote Yellowstone Smoke result — 2026-10-29

The operator manually started the prepared Executor at 13:18:19 UTC; it stopped
at 13:23:19 UTC with exit 0 and `duration-limit`. Exact manifest: 1,395 broadcasts,
all acknowledged, no ACK errors/unknowns; full-window observed rate 4.65/s, not
50 TPS. After the five-minute Monitor export deadline, the report remains
incomplete: 1,317 known landed/reverted attempts, all normalized
`instruction-2-no-profitable-direction`; no QuoteIncomplete in the known set.
Manifest sequences 1,318–1,395 (78 signatures) have no Monitor attempt record.
Their terminal states, costs and profits remain unknown. No records were
invented/imported and no transaction was resent. Export exit 0 does not imply
report completeness: `complete=false`, terminal/financial completeness false,
and full financial totals null. All 1,317 existing rows have complete details,
financial fields and indexes. Known fees total 6,723,285 lamports, known paid tips
and gross WSOL delta are zero, known net is -6,723,285 lamports. Known CU range
64,132–69,519, average 68,240. ATA rent was not independently collected and is
not included in these arbitrage fee subtotals.

Persisted trading-window lifecycle evidence: 27 detected Material Events,
6 published / 5 received Triggers, 2 Burst starts across 2 tokens. Persisted
skip records: 677 source-not-fresh, 1 sender-capacity and 1,418 context-wait
records; Executor logs contain 2,411 context-wait messages. These lifecycle/skip
counts are observed records, not a completeness claim. Monitor queries encountered
rate limits. Code inspection found detached Monitor producer delivery without an
Executor exit drain; loss of queued tail events is a plausible cause, not a
proven attribution. Keep this as a follow-up reliability issue; no business
source, runtime threshold, query concurrency or provider was changed.

Evidence is retained in the run directory named below: `smoke-report.json`
(submission only), `smoke-report.broadcasts.json`, `smoke-report.monitor.json`,
`run-analysis.json`, `missing-monitor-attempts.json`, three process logs and the
SQLite journal. Searcher then Monitor were stopped after report export; Executor
had already exited. All run processes are stopped, files preserved. No commit or
push performed. Read-only re-export cannot recover the missing 78 records by
itself: it only reads SQLite. Next smallest step is separately scoped reconciliation
of those exact manifest signatures against the already selected RPC and a tested
producer shutdown/drain fix; do not rerun live Smoke automatically. This run is
not a complete mainnet outcome acceptance or LocalShred acceptance.

## Remote Yellowstone Smoke preparation — 2026-10-29

Operator authorized preparation of a five-minute mainnet Yellowstone-only
Smoke; real Executor startup remains operator-manual. Checkout
`6a12787d1386f7db1ce4a987c98e446f366d932c` was clean at entry. Actual repository
Rust/Cargo 1.88.0 verified; all three Release binaries rebuilt with `--locked`
and `--jobs 1`. No dependency/protocol lock changed. No previous application
process, loaded production service or Feed-port conflict was found. Only `.env`
presence was checked; its contents and the wallet were not inspected. Operator
confirmed the remote wallet path and supplied public signer/fee metadata.

One run directory was created:
`/root/mev/arb-runtime/runs/ys-5m-20261029T130751Z-2edfa3`.
Shared checkpoint/ATA state uses `/root/mev/arb-runtime/state`; the specified
ATA cache did not exist at preflight. Monitor and Searcher run manually as root,
with per-run logs/database/socket and loopback Feed port 50171. An initial
preparation restart enabled info-level readiness evidence, preserving logs.
Cold-start snapshot requests encountered HTTP 429 retries, but progressed to
consumer-fenced synchronization. At 13:16:29 UTC, the observer recorded Synced
and 60 consecutive seconds of source freshness ready. Cold start is excluded
from the trading window. No Executor or transaction was started by Codex.

Run-local `run-executor.sh` is operator-only, single-use and checks current
readiness plus binary hashes. It retains the explicitly authorized runtime/count
and target-ATA limits, live-send/ATA acknowledgements, and original protection
mechanisms. `finish-report.sh` uses the Release Monitor, this run's database and
exact broadcast manifest with a five-minute export deadline; both process and
export exit codes are retained. These scripts were syntax checked, not executed
for sending. No systemd/deploy script, Program or business-source change occurred.
Next: operator manually starts the prepared Executor, then report actual chain
outcomes/completeness and stop only this run's processes after bounded collection.
Real LocalShred acceptance remains open.

## Linux native build acceptance — 2026-10-29

Validated checkout `6c0f820e239d3bcf5617cd4b8afeb70b660fbc9a` on Ubuntu
24.04.5 LTS x86_64 (2 vCPU, approximately 7.3 GiB RAM). With explicit operator
authorization, installed missing `build-essential`, `pkg-config`, rustup and
the pinned 1.88.0 minimal toolchain with rustfmt/Clippy. Rustup initially selected
the first installed toolchain as its default; this was immediately unset.
No global default remains; the repository toolchain file selects 1.88.0.
Shell startup files were not modified.

Actual versions: rustc 1.88.0 (`6b00bc388`), Cargo 1.88.0 (`873a06493`),
rustfmt 1.8.0-stable, Clippy 0.1.88, GCC 13.3.0, GNU ld 2.42, GNU Make 4.3,
and pkg-config 1.8.1. Workspace formatting and strict locked all-target Clippy
passed. `cargo test --locked --workspace --jobs 1` passed **371 tests**, with
**3 explicitly ignored external Surfpool scenarios unrun**, including passing
Entry loopback, runtime recovery and Monitor pressure regressions. The three
production binaries built together with `cargo build --release --locked
--jobs 1 -p sol-arb-monitor -p sol-arb-searcher -p sol-arb-executor-client`.
Dependency locks and executor/protocol pins were unchanged.

Local build evidence: `/tmp/sol-arb-linux-clippy.log`,
`/tmp/sol-arb-linux-tests.log`, `/tmp/sol-arb-linux-release.log`; these are
host-local artifacts, not committed fixtures. Release artifacts are under
`target/release/`. This is Linux native build/regression acceptance only.
No deploy script, production service, live provider, wallet, simulation,
transaction or Program change was involved. Real LocalShred compatibility,
prediction parity/lead time/resource acceptance and physical systemd deployment
remain open; next external gate requires separately authorized Monitor/Searcher
shadow observation and confirmation of the private Entry endpoint/proxy pin.

## Native build baseline task — 2026-10-29

Add `rust-toolchain.toml` selecting the already installed/validated native
Rust/Cargo 1.88.0 with rustfmt and Clippy, plus `docs/build-environment.md` and
developer/deployment discovery links (ADR-079). Existing minimum Rust, dependency
locks, Node/npm ranges, protocol pins, Program and runtime settings are unchanged.
Verification completed on Mac x86_64: rustup reports the repository file selecting
1.88.0, and actual rustc/Cargo both report 1.88.0. Workspace formatting and strict
all-target Clippy passed; `cargo test --locked --offline --workspace --jobs 4`
passed 371 tests with 3 explicitly ignored external Surfpool scenarios unrun.
The locked/offline native Debug build of all three production binaries passed;
diff/unchanged-lockfile checks passed. No Linux or Release acceptance is claimed.
No server installation, live provider, wallet access, production runtime startup,
mainnet action, commit or push was performed. Remote hosts must still build and
verify the pinned revision and separately accept systemd/LocalShred.

## Current count-bound task — 2026-10-27

The operator paused preparation of a separately authorized Yellowstone Smoke
run and requested a 30,000 total submission ceiling. The client validator and
boundary tests, `.env.example`, development handoff and ADR-078 are updated.
Verification passed: 95 Executor tests (82 library, 13 binary), strict all-target
Executor Clippy, workspace formatting, Smoke wrapper offline regression and
diff checks. All three latest local binaries were rebuilt. The default remains
unchanged, with no Program, cadence, amount, fee, ATA or schema change. The
run-specific temporary launcher explicitly selects the enlarged count before
read-only preparation resumes; actual sending remains operator-initiated.

Operator-initiated Yellowstone-only acceptance subsequently completed: ten-minute
time boundary, 1,084 submitted/acknowledged/landed signatures, all no-profitable-
direction rollbacks, zero incomplete-quote outcomes, zero expired/unresolved,
and complete transaction/financial/index coverage. Seven Trigger IDs reached the
client and four Bursts ran across three mints. No prediction-origin evidence or
wire mismatch was observed. Source freshness and Sender-capacity skips materially
limited actual throughput; this is not sustained-rate or 30,000-record load
acceptance, not profitable-mainnet-path evidence and not LocalShred acceptance.
Runtime artifacts remain local, not committed fixtures. All run processes stopped.

The earlier optional Entry implementation record below remains historical;
real LocalShred server acceptance is still open. Do not infer live Entry
acceptance from a Yellowstone-only Smoke run.

## Active task — 2026-10-25

Implement the approved optional LocalShred Lite Entry signal path while retaining
Yellowstone as the authoritative account/recovery plane and the default signal
source. Work is authorized for local development and testing only. No mainnet
transaction, wallet access, live provider probe, deployment, or Program change is
authorized by this task.

Baseline: `cb297b9560c4253b23c899fe5d73cd2c0537de1e` (verify Git before continuing).
The worktree was clean when this implementation started.

## Approved boundaries

- Mutually exclusive `yellowstone`, `shred-shadow`, `shred-early` signal modes.
- Consume a proxy's Entry gRPC; do not implement UDP/FEC recovery in Searcher.
- Local protocol-level, bounded single-swap impact estimation, not a local full
  validator/SVM and not a cross-market profit engine.
- Isolate predicted evidence and state from executed observations and accounts.
- Reuse eligibility, event-scoped route preparation, Trigger Feed, Burst,
  transaction construction, signing, Sender and on-chain profit enforcement.
- Relax target-slot preparation fences only for explicitly predicted evidence;
  retain state freshness, relationship, liquidity and coverage validation.
- Deduplicate corresponding executed/predicted invocations without coalescing
  unrelated swaps. Missing evidence is not success, failure, or zero.
- Never read `.env`, credentials, wallet files or process environments.

## Progress

1. Repository/interface inspection: complete; proxy/Entry wire pin recorded.
2. Entry transport and parsing: implemented and locally validated; byte/count
   limits, legacy/v0, ALT activation checks, bounded lookup cache and reconnect
   dedup. Non-target transactions are filtered before lookup RPCs.
3. Prediction state/adapters: complete for the documented V1 subset. Complete
   coherent RPC cohorts, bounded two-version cache, tracked dependency/swap
   invalidation, reset on source epoch change and loss-safe invalidation delivery.
   Pump and Meteora use integer single-swap impact, not cross-pool profit quotes.
4. Admission/publication/evidence: implemented. Shadow never publishes predicted
   activations; early uses real baseline evidence without waiting for target-slot
   state. Executed fallback, cross-source identity and exact-target failure
   revocation preserve existing Burst/Sender/Program semantics. Trigger v3 and
   additive Monitor v5 require coordinated binary upgrades. Program ABI unchanged.
5. Local acceptance: final serial workspace run passes **370 tests**; **3 existing
   explicitly gated Surfpool tests remain ignored/unrun**. Includes the real Entry
   gRPC/parser/state-worker -> MaterialSignal loopback, protocol rounding/coverage,
   source ordering/cancellation, actual SQLite evidence persistence, existing
   Monitor pressure and real-process Replay recovery. An earlier overlapping
   build/test run was not treated as acceptance; the clean serial rerun passed.
6. Configuration/handoff: `.env.example`, ADR-077, design, parent/module AGENTS
   and remote/development entry points updated. All new options have meaning,
   units, bounds/defaults and usage warnings.

Strict all-target workspace Clippy and formatting checks pass. Fresh local
Searcher, Executor Client and Monitor binaries build. No operator `.env`, wallet
or credentials were inspected; no live provider, service deployment, account
creation, transaction submission or on-chain Program change was performed.

## External acceptance — deferred

The operator currently has no local live Entry endpoint or server recording.
Use constructed, version-pinned Entry fixtures, loopback gRPC and controlled
protocol fixtures locally. Actual LocalShred wire compatibility, coverage,
end-to-end lead time, reconnect behavior and server CPU/RAM require a separately
authorized remote `shred-shadow` acceptance. Mock results cannot close that gate.

## Next action

Local implementation is ready for the separately authorized server gate, NOT a
claim of production latency/coverage/profitability. First transfer an explicit
reviewed commit (changes are currently uncommitted; no push was performed), then
rebuild all three Linux binaries. Read `shred-integration.md` for exact V1 limits
and acceptance sequence. Begin with send-disabled shadow observation; do not
start Executor or ATA preparation without the required operator confirmation.
Preserve unrelated changes. Do not commit or push without approval.

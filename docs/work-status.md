# Current work status

## Executed-event prewarm handoff repair — 2026-11-02

Operator requested cause localization, repair and another fixed ten-minute
mainnet-data observation without trading. The prior result is not evidence
that all local checks were mathematically wrong: only 11 of 260 effective-window
material detections survived the universe rejection, local failure logs were
deduplicated and lacked origin, and READY was a different scope-level fact.
Historical per-local-attempt attribution cannot be recovered from those logs.

Code inspection/tests established these repairable handoff problems (ADR-082):
initial-key-only recipes could enter a local check before execution readiness;
exact and Pump-anchored scopes could not reuse certified same-family bytes;
an otherwise complete READY cohort immediately fell back when the transaction
arrived before its account execution fence; metadata-only Pair-ref changes
discarded dependencies; recently pending scopes had no retention priority after
pins ended unless a Feed delivery produced a context lease.

Implemented READY-family projection (one mint/Pump family, at most 100 keys,
fresh request selection and unchanged checks), dependency-preserving metadata
updates, missing-state feedback only to bounded background repair, a maximum
500-ms asynchronous event-fence catchup for already complete cohorts, and recent
scope retention within the existing idle budget. No cold-state waiting, RPC
semaphore held during catchup, expiration extension or Shred prediction reuse.
Every preparation attempt now logs origin, success/failure class, trigger-check
presence and job latency; local reject and catchup counters are separated.
Unknown mint-owner reads now retain typed MissingDependencies.

Final Rust/Cargo 1.88.0, formatting, strict locked workspace/all-target Clippy,
and all three locked Release builds passed. Workspace: **399 passed, three
external Surfpool cases ignored/unrun, one previously reproduced unmodified
Monitor pressure failure explicitly excluded**; not an unqualified full pass.
New unit coverage proves READY versus initial keys, metadata versus membership,
cross-scope byte reuse, bounded catchup/timeout/authority loss and recent lease
release. Actual worker + loopback proves Pump-family warming then an exact
Meteora event at 101: full-account update/Processed fence advances to 101 while
RPC remains at 100, and the selected exact route validates without another RPC
read. Existing disconnect, primary recovery, new-pool and Shred regressions pass.

Read-only observation COMPLETE: **five real executed events successfully
prepared through the qualified local path without event-job RPC**.
`/root/mev/arb-runtime/runs/ys-prewarm-hotpath-20261102T034602Z-7340ee`.
Only Monitor/Searcher, Yellowstone/material-event and prewarm enabled, same
operational limits as the prior run. No Executor/Feed subscriber, wallet/.env
contents inspected, ATA operation, transaction, deployment, pin/ABI/dependency
change or commit/push.

Effective window: 03:50:08.027–04:00:08.689 UTC
(11:50:08.027–12:00:08.689 Asia/Shanghai), 600.662 seconds after READY
stabilization, zero supervisor-unqualified seconds. Both owned processes were
stopped by 04:00:11.728 UTC and verified absent. Final source/binary hashes match.

Evidence and limits:
- Five distinct checked Trigger IDs in `read_origin=prewarm` successful jobs
  also have successful `warm route materialized` acceptance records. SQLite
  confirms their original event slots; all five logged route contexts equal
  their respective event slots (no fence relaxation). Preparation job times,
  including catchup, were 62, <1, 147, 169 and 63 ms (integer log value zero is
  sub-millisecond resolution, not missing evidence). Four bounded catchup waits
  succeeded; zero timed out. No local validation rejected. Source code's local
  reader has no RPC handle; background baseline queries remain independent.
- The event-detection journal to successful materialization-log intervals were
  70.918, 44.365, 173.916, 177.840 and 101.422 ms. These are local software
  timestamps, not chain execution/broadcast latency. Five samples do not prove
  a general latency improvement.
- Exact-window preparation jobs: five local successes; 44 RPC jobs including
  three successes, 34 RpcMinContextSlot failures, four empty quote-window
  failures and three PumpAccount failures. These are attempts/retries, not
  distinct-opportunity hit rates. Existing cold/incomplete fallback remains.
- Exact-window Monitor: 221 material detections, 207 target-not-in-universe
  rejections, eight route selections, four route-account readiness failures and
  two trigger expirations. Zero execution attempts and started Bursts. Without
  a subscriber, Trigger delivery/client readiness is untested, not an IPC fault.
- Both streams had zero disconnects across the attempt; no observed HTTP 429,
  compression/frame error, account continuity rejection or overflow log. One
  initial connection invalidation is normal and outside the effective window.
  No comprehensive zero-loss claim or real injected-reconnect test. Prewarm used
  one Subscribe with 368 filter replacements (295 in-window), 20–276 keys;
  effective-window READY samples ranged 3–9 scopes.
- Last periodic process totals (including preparation): 1,046 baseline starts,
  68 minimum-slot failures, no baseline rate limit; 68 local misses and ordinary
  fallback selections, all classified as unavailable dependencies. There were
  211 resource rejections and 4,887 deferred ordinary hints within existing
  budgets. These counters are not global or exact-window RPC request counts.
- Sampled peak RSS: Searcher 291,284 KiB, Monitor 9,476 KiB. Peak five-second
  CPU samples: 25.91% and 2.00% of one core. Provider-observed cross-scope reuse
  count remained zero; that added capability is loopback-verified only.

`analysis.json` stores per-case event/context evidence without addresses,
precise window aggregates, origin/class diagnostics, resources and open gates;
`verification.json`, hashes, test/build logs, SQLite, both process logs, public
start configuration/scripts and stop records are retained in the run directory.
This establishes the qualified already-warmed executed-event local preparation
path on this provider, not all-event zero-RPC coverage or production/financial
readiness. Shred, client/Feed delivery, simulation, controlled real reconnect,
external Surfpool, the independent Monitor pressure failure and primary
recovery-fence review remain separate open gates. Any trading needs separate
explicit authorization; this run never started an Executor.

## Prewarm scheduling and execution-fence repair — 2026-11-02

Operator authorized the repair and read-only retest. Implemented ADR-081:
per-retained-key installation eligibility during unrelated plan replacement,
bounded ordinary-scope residence with pending/active priority, least-recently
attempted cohort dispatch and distinct state-repair counters. Two regression
tests reproduced the original baseline/eviction failures before the fix.

The first diagnostic retest resumed background baseline reads but exposed a
second defect: full account writes arrived after same-slot raw SlotCompleted,
both with and without an installed baseline. Agave defines SlotCompleted as
all shreds received, not execution completion. Only the prewarm stream now uses
generation-labelled SlotProcessed execution evidence; raw SlotCompleted cannot
install, compact or mark READY. Actual behind-execution-fence writes still
invalidate state. No main ingestion/recovery, strategy, Sender, amount, fee,
ABI, shared schema, dependency or lock change. Review of the primary stream's
existing raw Completed fence semantics is a separate unresolved item.

Final strict locked workspace/all-target Clippy, formatting and all three
locked Release builds passed. Final workspace tests: **394 passed, three
external Surfpool scenarios ignored/unrun, one previously reproduced unmodified
Monitor pressure failure explicitly excluded**. Full workspace remains NOT
green. Loopback now deliberately sends raw SlotCompleted before account writes
and SlotProcessed afterward; only the execution fence can advance readiness.
Continuous unrelated membership changes complete target preparation on one
Subscribe, and existing reconnect/new-pool/late-write regressions remain intact.

Stopped diagnostic attempt evidence:
`/root/mev/arb-runtime/runs/ys-prewarm-fix-observe-20261102T030457Z-bab208`.
`diagnosis.json` distinguishes actual HTTP errors from a naive substring match:
digits 429 inside a slot number were not an HTTP 429. It records the real
same-slot late-write repair evidence. No effective window completed there.

Final repaired read-only observation: **ten-minute stability window completed;
successful local event preparation remains NOT accepted**.
`/root/mev/arb-runtime/runs/ys-prewarm-fixed-20261102T031434Z-850eec`.
Only Monitor/Searcher, Yellowstone/material-event, prewarm enabled; no Feed
subscriber/Executor, wallet reads, ATA operation or send. Early samples show
READY scopes and baseline progress. Effective window was
03:17:39.876–03:27:40.004 UTC (11:17:39.876–11:27:40.004 Asia/Shanghai),
600.128 seconds after preparation and 60-second READY stabilization. No
unqualified seconds were recorded by the consumed-progress/periodic-readiness
supervisor. Searcher then Monitor stopped at 03:27:43 UTC; both owned PIDs were
verified absent. No commit/push or production-policy adjustment.

Final real-provider evidence:
- Prewarm opened one stream, with 345 full-filter replacements across the whole
  attempt (291 in the effective window); subscribed set ranged 15–256 keys.
  Window READY samples ranged 4–7 scopes. No prewarm disconnect, behind-fence
  write, conflicting version, version/byte overflow, observed HTTP 429 or
  compression/frame error. No matching queue-overflow log is not comprehensive
  proof of zero queue loss.
- Main stream had one startup disconnect at 03:14:35 UTC (`invalid_argument`,
  normalized reason unknown, no consumer cursor); snapshot recovery completed
  before the readiness window. There was no main disconnect in the window.
  Two startup invalidations (connection and primary authority gap) occurred;
  no state invalidation occurred in the effective window. No controlled
  real-provider disconnect was injected; recovery remains loopback-verified.
- Last periodic diagnostic: 1,079 background baseline starts, 57 failed minimum
  slot checks, zero baseline rate limits; three local views selected, three
  local checks rejected, **zero successful local checks**, 47 ordinary RPC
  fallback selections (39 dependency misses, eight coverage misses). These are
  process totals at the final periodic sample, including preparation; they are
  not exact-window/global RPC counts. No protection was bypassed for these
  retries. There were 124 budget rejections and 4,825 ordinary hints deferred
  by bounded admission; no unbounded waiting queue was created.
- Monitor's exact effective-window records: 260 material-event detections,
  249 target-not-in-universe rejections, six route selections, three trigger
  expirations and one account-readiness failure. Zero attempts and zero started
  Bursts. All six successful preparation logs used RPC (logged job-latency
  P50 48 ms/P95 52 ms); no successful local latency distribution exists.
  Logged failure classes included empty quote window, empty reserve, ordinary
  RpcMinContextSlot and LocalStateUnavailable. Existing failure logs do not
  identify local/RPC origin, so do not assign individual rejection causes to
  the three local attempts without further instrumentation.
- Sampled peak RSS: Searcher 311,972 KiB, Monitor 9,764 KiB; peak five-second
  CPU samples 21.40% and 2.00% of one core. These are samples, not sustained
  utilization or a long-run memory bound.

`analysis.json` contains exact-window SQLite/log aggregates, resource samples,
counter limits and open gates; `verification.json` and
`source-binary-hashes.json` identify the final validated code/binaries. Logs,
SQLite, public start scripts/configuration, periodic diagnostics and stop
records are retained alongside them. Final source/binary hashes still matched
after shutdown. Trigger delivery/client readiness was not exercised without a
subscriber; absent publication is not an IPC defect.

Next: inspect bounded coverage and local-check rejection evidence before
claiming a real zero-RPC event hot path or latency improvement. A further
external observation/simulation stage remains separately bounded; do not
extend this run to manufacture a hit. The independent Monitor pressure gate,
primary recovery-fence review, external Surfpool scenarios and real Shred are
still open. This read-only result does not authorize a live Smoke.

## Read-only Yellowstone prewarm observation — 2026-11-02

**BLOCKED before the effective window; not a ten-minute acceptance pass.**
Operator authorized Monitor + Searcher only, Yellowstone signal/ingestion,
material-event and prewarm enabled. No Executor/Feed subscriber, signing,
simulation, ATA operation or sending was started. No actual `.env`/wallet
contents were read, endpoint substituted, service deployed or Git commit/push
performed. Existing persistent checkpoint was reused. No production Rust or
runtime-policy change was made during this observation.

Preflight: branch main, HEAD `1da6657a16fa220e458aceacb1a9248ed673ac2c`, known
prewarm worktree sources matched the prior offline verification manifest;
actual Rust/Cargo 1.88.0 selected. All three Release binaries rebuilt together
with `--locked --jobs 1`; cached build passed. No conflicting application or
active production systemd unit, port conflict or NTP readiness issue was found.
Independent run paths override old runtime paths; no deploy.sh/systemd startup.

Preparation ran 02:39:03–02:44:47 UTC (10:39:03–10:44:47 Asia/Shanghai),
approximately 344 seconds including shutdown. Main ingestion synchronized and
source freshness became ready at 02:40:00.860 UTC, but periodic prewarm READY
scope count stayed zero. The required READY stabilization and 600-second
effective window never began. Assistant stopped this attempt after identifying
the preparation blocker; it was not a user-requested stop or a completed window.

Observed evidence:
- Primary and prewarm streams had zero logged disconnects; prewarm opened once.
  141 full-filter replacements used the existing prewarm stream, approximately
  every two seconds. No 429 or compression/protocol-response error was observed
  in the available logs. This short preparation run does not prove long-term
  provider capacity or reconnect recovery.
- Last periodic prewarm diagnostic (02:44:09 sample): 16 scopes, zero READY,
  zero baseline RPC starts/failures, zero local views/hits, 98 local misses and
  ordinary RPC fallback selections. Misses: dependencies 73, stale 17, coverage
  8. These are periodic counters, not an exact shutdown snapshot or global RPC
  request count. It also recorded 40 internal state repairs, 64 resource-budget
  rejections and two new-pool skips. Repair reasons are not differentiated by
  current telemetry and remain unestablished.
- Seven successful route-materialization log records all used RPC; none used
  prewarm. Logged materialization failure classes included one each of
  RpcMinContextSlot, AllMeteoraPoolsHaveEmptyReserve and PumpAccount. These log
  samples are not a complete count of all underlying RPC requests/errors.
- Monitor persisted 79 material-event detections, seven route selections,
  61 target-not-in-universe route rejections and eight trigger expirations.
  There were zero attempts and zero started Bursts. Without a Feed subscriber,
  absent Trigger publication is not evidence of IPC failure.
- Sampled peak RSS: Searcher 271,356 KiB, Monitor 9,584 KiB. Peak five-second CPU
  samples: Searcher 17.40%, Monitor 1.80% of one core. Stored-account byte count
  is not total RSS. No comprehensive queue-loss or global RPC-load claim is made.

Code inspection found a baseline scheduling starvation risk matching this run:
the worker invokes `maintain` before selecting baseline work. When recipes have
changed, `maintain` immediately replaces an acknowledged plan with the next
unacknowledged generation, then `installation_floor` rejects baseline work for
that generation. Continuous scope/membership churn can repeat this sequence
without a baseline ever starting. The run supports this diagnosis but does not
establish it as the unique cause without scheduling/repair-reason telemetry.

Evidence directory:
`/root/mev/arb-runtime/runs/ys-prewarm-observe-20261102T023748Z-c6e44d`.
`analysis.json` contains sanitized log/SQLite aggregates and limitations;
`observation-summary.json`, `prewarm-samples.jsonl`, `resources.jsonl`, public
configuration/start scripts, binary hashes, build log, both process logs and
`monitor.sqlite3` are retained. Supervisor's generic phase is `operator-stopped`;
`analysis.json` explicitly records assistant stop for the preparation blocker.
`stop-status.json` records Searcher SIGINT exit -2 and Monitor exit 0; both owned
processes were verified absent afterward. No unrelated process was stopped.

Next: address baseline scheduling fairness under continuous membership hints,
route retention during preparation and reason-classified state repairs, with
deterministic worker/loopback regressions, before rerunning separately tracked
ten-minute effective read-only acceptance. Local hot hits, latency improvement,
true-disconnect repair and real Shred remain unverified. The independent Monitor
pressure-test failure described below remains open; this no-Executor run does
not exercise or resolve that gate. No live Smoke is authorized by this result.

## Yellowstone prewarm reimplementation — 2026-11-01

Local implementation/testing milestone complete; real-provider acceptance OPEN.
Operator prioritized Yellowstone; Shred real-source testing remains deferred.
Entry checkout main 1da6657a16fa220e458aceacb1a9248ed673ac2c was clean.
Actual rustup-selected Rust/Cargo 1.88.0 verified. No installation, global
Rust change, dependency/lock/pin/IDL change, Program, amount, fee, Sender,
concurrency, shared schema or Monitor business-source change. No actual
configuration/wallet contents read; no production services, real Executor,
ATA operations or mainnet sending started. No commit/push.

Implemented opt-in `SEARCHER_PREWARM_ENABLED` (default false): a second stable
full-account/slot stream retaining its request sink, deduplicated/coalesced
full-filter replacements, generation-labelled installation evidence and
bounded true-disconnect backoff. Primary sliced ingestion and recovery cursor
remain unchanged. Complete single-bank confirmed RPC cohorts are acquired only
in bounded background work after installation, then merged with ordered full
account updates through the same consumed Completed FIFO. Account, byte,
version, queue and route bounds are explicit. Missing keys are Unknown, known
absent PDAs remain explicit, and actual account write slots are preserved.

Executed preparation and context refresh reuse the existing Materializer's
protocol/relationship/window/coverage checks through a local reader with no RPC
handle. A qualified view must cover the event and remain near the independent
main head; missing state retains ordinary bounded RPC fallback for mature pools.
Connection watch and consumer epochs must agree: a new healthy connection
cannot revive an old view before its FIFO connection marker. Primary gaps also
invalidate local proofs without reconnecting the second stream. Dependency
reads are traced so obsolete support keys can be released after successful
validation. No full-market hydrate or alternative cached-pool selection.

New live discoveries still enter the directory and warm, but creation/unprepared
events cannot activate or replay after warming. The snapshot/checkpoint pool
baseline is captured before live recovery writes. First readiness records a
bounded maturity boundary, allowing later independent events and ordinary
fallback on subsequent cache outages. Selected pools as well as the triggering
pool must qualify. Deletions remove prior eligibility. No permanent blacklist
or arbitrary age/cooldown. See ADR-080 and `yellowstone-prewarm.md`.

Verification on final sources:
- Format and strict locked workspace/all-target Clippy passed.
- Three `--release --locked --jobs 1` binaries built successfully together.
- **389 tests passed** in the final workspace run explicitly excluding the
  already reproduced Monitor pressure failure below. **Three external Surfpool
  scenarios were ignored/unrun**, not passed. Full workspace gate is NOT green.
- New deterministic/loopback coverage includes 30 account-set changes on one
  Subscribe, true-disconnect restoration, baseline/installation/READY separation,
  version and deletion handling, bounds, prior-event non-retroactivity, mature
  pool fallback, current main-head distance and connection-watch/FIFO epoch races.
- Actual worker plus loopback RPC/gRPC proves complete baselines, intact-state no
  polling RPC, full-account update consumption and common-context advancement:
  RPC stays at slot 100 while Bin state and FIFO advance to 101; local checks
  select the updated pool without another RPC read. Disconnect revokes the old
  epoch and a repaired cohort restores use. Local and RPC checks agree on the
  same complete fixture; missing dependencies do not mean empty liquidity.
- Existing real Searcher subprocess recovery, Shred loopback/ALT/dedup,
  Executor, protocol, Feed and remaining Monitor regressions passed. Initial
  sandbox loopback bind was denied; permission-enabled reruns passed.

Outstanding independent gate: unmodified
`collector::tests::four_thousand_attempts_at_ten_tps_drain_with_bounded_parallel_queries`
failed in both the original full workspace run and an isolated exact-name rerun,
at its existing bounded-drain completeness assertion. It uses only Mock RPC;
prewarm is not running in that test. All 4,000 terminal outcomes were recorded,
but details/indexes did not fully drain. Root cause is NOT established; no
Monitor fix or deadline/rate relaxation was made to manufacture a pass.

Evidence directory: `/root/mev/arb-runtime/runs/ys-prewarm-offline-20261101T145703Z`.
`verification.json` records versions, source/binary SHA-256, exact test exclusions
and absent external actions. Logs retain the original full-suite failure,
isolated Monitor failure, final remaining-workspace pass, Clippy and Release
build. The remaining-workspace pass must not be reported as an unqualified full
workspace pass. Test files and logs contain only generated/loopback data.

Next: diagnose the independent Monitor drain gate; then conduct separately
tracked send-disabled PublicNode two-stream/generation-label/full-payload and
10-minute effective hot-hit/resource/429/protocol-response acceptance. No real
hot-hit or latency improvement is established by fixtures. Simulation and any
live Smoke remain later gates with real sending and ATA controls separately
explicit. Shred's existing prior-target RPC cohorts remain; this compacting
execution cache is not a historical prediction bank.

## Remote thirty-minute Yellowstone Smoke result — 2026-10-29

Operator manually started the prepared Executor. Actual run was
15:26:53–15:56:53 UTC (1,800 seconds), ending normally at `duration-limit`.
Executor, tee, Release Monitor export and completeness checks all returned zero.
Exact manifest has 3,213 unique broadcasts, all acknowledged, with no ACK error
or unknown ACK. Final Monitor result: 3,146 reverted, 67 expired, zero success
or unresolved signature. All exact-manifest records, landed details, financial
metrics and block indexes are present; missing Monitor records/details/indexes
are zero. Final report completed within the existing five-minute collection
bound. This run does not resolve the earlier five-minute run's missing records
or establish general producer-shutdown delivery guarantees.

Revert distribution: 3,120 `instruction-2-no-profitable-direction`, 22
`instruction-2-best-direction-quote-incomplete`, four
`instruction-2-programfailedtocomplete`. All four latter transactions consumed
350,000 CU, suggesting budget exhaustion; full program logs were not separately
collected, so exact cause remains unverified. Expired signatures belong to the
first Burst; their cause was not established. No parameter or RPC-logic change
was made in response.

Chain-paid arbitrage transaction fees total 16,060,330 lamports; actual paid
tip and gross WSOL delta are zero; net after these fees/tips is -16,060,330
lamports. ATA creation count and rent/control costs were not independently
collected and are excluded from these transaction financials. New target ATA
creation cap was 50. Landed CU range 60,284–350,000, mean approximately 65,538.
Whole-window actual broadcast rate was 1.785/s, not sustained 50 TPS.

Persisted trading-window lifecycle: 511 detected Material Events, 10 published
and received Triggers, seven Burst starts across six participating tokens.
Burst broadcast counts in activation order: 813 / 317 / 443 / 476 / 22 / 538 /
604. Exact-manifest joins have complete send-event/elapsed evidence; each count
is at most 1,000 and each recorded send elapsed is below 20,000 ms. All seven
end reasons are timeout; available sending time can be shorter than 20 seconds
after activation. Skips: 1,198 source-not-fresh and 702 waiting for refreshed
execution context (matching Executor log count); no sender-capacity skip
recorded. These are observed counters, not universal telemetry completeness
proof. Original Sender, fees, amount envelope, protections and Program retained.

Evidence remains in
`/root/mev/arb-runtime/runs/ys-30m-20261029T151812Z-16e197`:
three logs, SQLite, exact `smoke-report.broadcasts.json`, submission report,
final `smoke-report.monitor.json`, `run-analysis.json`, `burst-analysis.json`,
`exception-review.json`, empty `missing-monitor-attempts.json` and
`stop-status.json`. Searcher then Monitor were stopped after collection at
15:58:43 UTC; Executor had already exited. All three processes are stopped,
Monitor socket removed, files and persistent caches retained. No commit/push.
Run-local `recheck-report.sh` can export a new timestamped SQLite-only report
with the Release binary; it does not send transactions or query RPC.

Next work is optional read-only diagnosis of expired transactions and the four
execution errors. Real LocalShred acceptance remains unverified. No additional
live run, account operation or strategy/Program change is authorized by this
completed run.

Post-run first-transaction latency analysis covers all seven activated Bursts
and the exact 3,213-signature manifest. Material Event detection to first
broadcast intervals, in activation order, are 2,541 / 8,282 / 3,016 / 169 /
5,493 / 8,524 / 3,074 ms (mean 4,442.7 ms, median 3,074 ms). Detection to
publication contributes 1,185 / 7,464 / 2,204 / 167 / 5,460 / 7,435 / 2,225 ms;
publication to first broadcast contributes 1,356 / 818 / 812 / 2 / 33 / 1,089 /
849 ms. Activation to first broadcast is 0–1 ms; first ACK latency is 7–11 ms.
This locates the largest local delays before publication but does not establish
their per-Trigger RPC/retry cause.

Unlike the ten-minute run, first broadcasts are not always earliest on chain.
First-broadcast landed-slot deltas from triggering transactions are
19 / 41 / 15 / 2 / 27 / 42 / 17; earliest chain-position deltas are
15 / 41 / 15 / 2 / 27 / 42 / 17. Earliest executed transactions have send
indices 9 / 1 / 2 / 6 / 1 / 1 / 2, respectively, verified using complete landed
slot and transaction-index evidence. Exact chain execution milliseconds remain
unknown; local origin is Material Event detection, not raw Yellowstone receipt
or target execution, and confirmation observation is not execution time.
Run-local `burst-first-transaction-latency.json` and `.csv` retain public
identities, timestamps, both ordering interpretations and stage differences;
the analysis script uses only read-only SQLite and the exact manifest. No RPC,
wallet access, process startup, sending or business-source change was involved.

## Remote thirty-minute Yellowstone Smoke preparation — 2026-10-29

Operator requested 1,800 seconds, 20-second Bursts capped at 1,000 attempts and
at most 50 new target ATAs. Other settings retain the ten-minute run envelope;
the total broadcast cap remains 30,000, so duration or count ends the run,
whichever comes first. Real Executor startup remains operator-manual.
RPC query ordering/counts, min-slot/retry behavior, strategy, fees, concurrency
and Program are unchanged.

Checkout `0a4ec038eeb3fefe4facc7c80a2e2eaaf782f221` was clean at entry and
contains only status-document changes since the ten-minute run. Actual
Rust/Cargo 1.88.0 verified and all three Release binaries rebuilt with
`--locked --jobs 1`; dependency and protocol pins unchanged. No old application,
production service or Feed-port conflict found. `.env` presence only was checked;
no secrets/wallet inspected. Persistent ATA cache's public trader matches the
operator-confirmed signer; shared checkpoint/cache retained.

Run directory:
`/root/mev/arb-runtime/runs/ys-30m-20261029T151812Z-16e197`.
Explicitly allowlisted public overrides were generated without copying private
configuration. Run-local launcher retains live tee output, independent exit
codes, current-readiness/binary-hash checks and exact-manifest Release Monitor
export with the existing five-minute collection bound. Shell syntax checks
passed; real Executor has not been started by Codex.

Monitor then Searcher started manually as root, without systemd/deploy scripts.
Cold-start HTTP 429 caused two full reconciliation retries before progress to
consumer-fenced synchronization. At 15:25:09 UTC, Synced and 60 consecutive
seconds of freshness ready were confirmed. Cold start is outside the future
trading window. Next: operator manually launches this run's `run-executor.sh`;
collect actual outcomes/completeness, then stop only this run's processes.
Prior telemetry-drain and RPC retry diagnosis remains open; no fixes or new
live tests are bundled or automatically started.

## Remote ten-minute Yellowstone Smoke result — 2026-10-29

Operator manually ran the prepared Executor from 13:59:36 to 14:09:36 UTC
(600 seconds). It exited normally at `duration-limit`. Executor, tee, Monitor
export and report-completeness checks all returned zero. Exact manifest contains
1,026 unique broadcasts, all acknowledged and landed/reverted; no ACK error,
unknown ACK, success, expiry or unresolved signature. Final error distribution:
885 `instruction-2-no-profitable-direction`, 141
`instruction-2-best-direction-quote-incomplete`. The exact signature set matches
Monitor records, with complete terminal, details, financial and block-index
coverage and no missing Monitor attempt. This closes this run's outcome
collection gate, not the earlier run's missing signatures or the general
producer shutdown reliability issue.

Chain-paid arbitrage transaction fees total 5,237,730 lamports; paid tip and
gross WSOL delta are zero; net after these fees/tips is -5,237,730 lamports.
ATA rent/control costs were not independently collected and are not included.
CU range 53,670–204,411, mean approximately 71,081. Full-window observed
broadcast rate is 1.71/s, not sustained 50 TPS.

Persisted trading-window lifecycle records: 107 detected Material Events,
8 published/received Triggers, 5 Burst starts across 4 participating tokens.
Skipped ticks: 6,358 waiting for execution-context refresh (matching Executor
log count), 1,130 source-not-fresh; no sender-capacity skip recorded. These
observed counters do not establish universal telemetry delivery guarantees.
Monitor encountered RPC rate limits but completed the exact-manifest report
within its existing five-minute collection bound. All original protection,
fee, sizing and submission settings were retained; no runtime retuning or
Program/business-source change was made.

Evidence remains in
`/root/mev/arb-runtime/runs/ys-10m-20261029T135334Z-382884`:
three logs, SQLite, exact manifest, submission and final Monitor reports,
statistics-only `run-analysis.json`, progress samples and an empty
`missing-monitor-attempts.json`. Run-local Bash launcher preserved live terminal
output and separate exit codes; its offline fake-process checks passed before
the run. Searcher then Monitor were stopped after collection; Executor had
already exited. All three run processes are stopped and files retained.
No commit/push performed. Real LocalShred acceptance remains open; any next
live run still requires its own operator authorization.

Post-run first-attempt latency analysis: all five first broadcasts are also the
earliest chain positions within their respective Bursts (slot plus transaction
index). Detection-to-first-broadcast intervals, in activation order, are
2,263 / 3,230 / 8,611 / 2,115 / 7,267 ms (mean 4,697.2 ms, median 3,230 ms).
Trigger-to-first-landed slot deltas are 11 / 16 / 42 / 9 / 35. The two longest
local intervals contain 8,610 and 6,436 ms before Searcher Trigger publication;
activation-to-first-broadcast is 0–1 ms at recorded timestamp precision. Local
origin is Material Event detection, not raw Yellowstone receipt or target
execution. Confirmation receipt is not execution time; no precise chain
execution milliseconds can be inferred from the retained data. No RPC, wallet,
service startup or transaction was involved. Detailed public identities,
timestamps and stage differences are in run-local
`burst-first-transaction-latency.json` and `.csv`. Follow-up diagnosis should
separate Searcher pre-publication waiting/materialization from client readiness;
this analysis does not attribute the pre-publication total solely to RPC work.

Deeper publication-delay inspection: accepted materialization tasks had a
cumulative maximum of 292 ms in diagnostic samples covering both slow Bursts;
that timer starts after the global permit and excludes discarded generations.
Failures were dominated by `RpcMinContextSlot` (110 cumulative by 14:01:36 UTC,
205 by 14:07:36 UTC). Ordinary per-scope failures impose a one-second retry
delay; rebuilt executed requests use the registry's current latest slot as
their RPC minimum, which can repeatedly move ahead of the selected RPC node.
This is the leading retry/wait hypothesis, not a measured per-Trigger retry
count. No source-health degradation was logged inside either slow interval.
A nearby empty-window rejection belongs to another token, not Burst 5.
Serial account-fetch dependencies and same-scope in-flight exclusion are
confirmed in code; new admission bypasses the periodic refresh due-time check
once in-flight/backoff guards clear. Exact permit, retry and per-RPC timing is
not logged. Run-local `burst-publication-delay-diagnosis.json` records these
facts and limitations. No runtime or business-source change was made.

## Remote ten-minute Yellowstone Smoke preparation — 2026-10-29

Operator explicitly requested a new run with only three run-limit changes from
the preceding five-minute configuration: 600 seconds, 30,000 broadcasts and
20 new target ATAs. The per-Burst duration/count, direction/amount envelope,
Sender, fee, concurrency and protection settings are retained. Real Executor
startup remains operator-manual; Codex has not started it.

Checkout `647f7130e87aa8d00f35e2db5fe647b483829988` was clean at entry and
differs from the preceding run's checkout only in this status document. Actual
repository Rust/Cargo 1.88.0 verified; all three Release binaries rebuilt using
`--locked --jobs 1`. No old application/service/port conflict found; only `.env`
presence checked. Persistent ATA cache's public trader matches the previously
operator-confirmed signer; shared cache/checkpoint are retained. Secrets and
wallet contents were not inspected. No dependency or protocol pin changed.

Run directory:
`/root/mev/arb-runtime/runs/ys-10m-20261029T135334Z-382884`.
Monitor then Searcher started as root without systemd. Yellowstone selected;
cold-start snapshot 429 retries progressed to synchronization. At 13:58:46 UTC
the run-local observer confirmed Synced plus 60 seconds of continuous freshness
ready. Cold start is outside the future 600-second trading window.

The manual Bash launcher follows the repository launcher's foreground execution
and post-exit export flow, with Linux/Release paths and this run's settings.
`tee` displays and saves Executor output; separate Executor, tee, export and
report-completeness exit statuses are retained. Only explicit confirmed run
limits and per-run paths differ from the previous run settings. Syntax and
three offline fake-process cases passed (Executor failure, incomplete report,
complete report); no real Executor was invoked by those checks. Exact-manifest
Release Monitor export retains the previous five-minute collection deadline.
Earlier missing-tail telemetry and RPC rate-limit issues remain unresolved and
may recur; no producer reliability or RPC-concurrency change is bundled here.
Next: operator manually launches `run-executor.sh`, then collect actual outcomes,
report completeness and stop only this run's processes after bounded collection.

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

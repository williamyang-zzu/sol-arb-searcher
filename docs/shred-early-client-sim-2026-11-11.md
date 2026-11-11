# Shred-early full-chain no-send observation — 2026-11-11

The user explicitly confirmed a ten-minute no-send acceptance before a proposed
live Smoke. Base HEAD `abb7d25d51b1c10eadb99bb17599af107f834575`; only the preceding
readiness note in `work-status.md` was modified at startup. No production code,
dependency, ABI, Program, protocol pin, account-operation permission or strategy
change was made. Pump instruction-v2 support remains deferred.

**Result: the observation completed, but the major Shred prediction → Trigger →
continuous wallet READY → production-client construction/simulation gate remains
OPEN.** Neither a major prediction nor a client simulation occurred. Ordinary
numeric comparisons and successful process startup do not close this gate.

## Runtime and evidence

Run directory:

```text
/root/mev/arb-runtime/runs/shred-early-client-sim-10m-20261111T101528Z-b24ace
```

Effective window: **18:19:40.862–18:29:41.090 Asia/Shanghai**, 600.2 seconds
(10:19:40.862–10:29:41.090 UTC). Startup snapshot, replay and stabilization were
excluded. Searcher was Synced, source freshness ready, the full-account stream
healthy and nonzero prewarm readiness stable before client/window startup.
All 121 sampled window states remained Synced/source-ready; no source-unready
transition was observed. Host timezone UTC and NTP synchronization were checked.

Actual project-selected Rust/Cargo **1.89.0**. All three native Release binaries
were rebuilt with `--release --locked --offline`; format and diff checks passed.
This round did not rerun the workspace tests or the ignored external Surfpool
scenarios. `preparation.json` records HEAD, binary hashes and public overrides.
The separate proxy checkout was clean at pinned commit
`40a789cc0dbcf27a22b29f8cb5fcf873a0e29c9b`.

Monitor started before Searcher; the normal production Executor Client started
only after readiness. Runtime logs confirmed `submission_mode=Simulate`, wallet
prewarm enabled and both account mutation permissions false. Applications loaded
their existing configuration internally; no operator .env contents or signing
key file were inspected by the diagnostic tools.

Public overrides preserved `shred-early` signals with authoritative Yellowstone
ingestion, material-event selection/scheduling and strict local-only preparation.
Envelope: best-direction/dynamic 5,000,000..250,000,000 input lamports, CU350,000,
CU price300 micro-lamports and configured tip5,000 lamports. Burst duration was
10,000ms, maximum500 attempts, interval20ms. The preceding Shred acceptance's
1,000ms activation-age gate was retained, not relaxed with the longer Burst.
The configured Sender transport did not turn RPC simulation into Sender traffic.

`EXECUTOR_SEND_ENABLED=false`, `EXECUTOR_SIMULATE_ONLY=true`, readiness bypass
false; legacy ATA preparation, creation and closure independently false. Mutation
acknowledgements were empty and new-operation budgets zero. Live-only Smoke mode
was false; a bounded observer owned the 600-second deadline. Thus the Smoke count
variables were inactive and no live Smoke manifest/report was fabricated.

The observer's diagnostic-age allowance follows the actual 60-second log cadence.
It was corrected before window/client startup; Monitor/Searcher were not restarted
and no application freshness protection changed. The observer only stopped its
own processes, in Executor → Searcher → Monitor order. Executor exited0; all
three were stopped by18:29:41.494. The user-started proxy was left running.

## Exact effective-window business results

| Observation | Count |
| --- | ---: |
| Material Events / unique triggering signatures | 75 / 75 |
| Route rejected: target outside current intersection | 58 |
| Searcher local-state event skips | 7 |
| Trigger published / received | 2 / 2 |
| Predicted Trigger / major predicted signal | 0 / 0 |
| Executor wallet-readiness skips | 2 |
| Burst / build / simulation | 0 / 0 / 0 |
| Broadcast / new ATA / closed ATA | 0 / 0 / 0 |

The two Triggers both carried `{"kind":"executed"}` and concerned the same
target mint. Both failed the original local wallet ingress with the typed reason
`certificate-missing`. Their target's earlier verification at18:19:55.008 already
reported `target-ata-missing`, before ingress at18:23:45.631/18:23:45.681. This is
current-run temporal evidence, not a retrospective inference from a later RPC
probe. With account creation explicitly disabled, the missing prerequisite could
not be repaired by spending. No stale event was rescued or retried after repair.
Public identities and correlated times remain in `client-analysis.json`.

The seven Searcher skips are separate from these two wallet skips. Eight detected
events have no separate terminal/published stage in the exact-window DB; those
rows alone do not establish an individual terminal cause. Do not silently assign
them to wallet failures, IPC loss or a known rejection category.

Wallet diagnostics sampled47 READY entries throughout the window, with50 catalog
entries. This does not certify the particular Trigger target. Final diagnostics:
34 required targets,22 admission-deferred targets,282 query admissions,0RPC
errors,0creations/closures. `capacity_deferred=50071` counts repeated admissions,
not distinct Tokens or RPC calls. The47 READY entries did not imply all current
requirements fit or that a missing ATA could receive a certificate.

The public management journal SHA256 was unchanged:
`25a3e2c82d4dc0ba41fa2a0d367627e1f90b0c9f432b0c3bafb8e6ce7eb55f36`.
Its existing rent/maintenance accounting is historical, not new spending in this
run. No simulated signature, transaction fee, paid tip, landed slot/index or
realized profit sample exists because no simulation/build/broadcast occurred.

## Wire, state and queue observations

Cumulative diagnostic counters are emitted every60 seconds. Their subtraction
window is **18:18:51.880–18:28:51.880**, exactly600 seconds but48.982 seconds
earlier than the effective business-window start. The following counter totals
must not be described as exact effective-window traffic:

| Counter delta | Value |
| --- | ---: |
| Accepted Entry batches | 19,260 |
| Accepted wire transactions, all known versions | 652,506 |
| Legacy / v0 / decoded-and-skipped v1 | 197,181 / 242,622 / 212,703 |
| Legacy/v0 business traversal / extracted intents | 439,803 / 86,426 |
| Batch decode rejection | 0 |
| Accepted padded batches | 2,225 |
| Unknown state / unsupported-or-failed impact | 792 / 2 |
| Non-material / material predictions | 34 / 0 |
| Intent aggregate queue rejection | 47 |
| Local state hits / misses | 13 / 792 |
| Background ALT jobs started / successful / failed | 538 / 538 / 0 |
| Searcher baseline reads / failures | 976 / 122 |
| Baseline minimum-slot errors / rate limits | 122 / 0 |
| Event-path RPC fallback | 0 |

The independent local state miss breakdown was780 missing historical dependencies,
11 diagnostic/history busy admissions and1 baseline-after-ingress case. No miss
was relabelled as an empty or valid cohort. The2 impact failures were PumpQuote
arithmetic failures; their aggregate counters do not identify a specific major
event. Background repair remains separate from event admission and cannot rescue
the current cold event. RPC was still used for baseline/ALT/control work; zero
event fallback does not mean zero system RPC.

Exact effective-window transport logs independently show **47 intent queue
rejections**,0observed raw Entry queue-full messages,0primary/full-account/Entry
disconnect messages,0recognized HTTP429 or frame/compression errors. Cold startup
had26additional intent rejects,73over the full process run. Monitor's queue
counter does not cover every raw transport loss; these observations do not prove
zero upstream loss.

Best-effort diagnostic contention increased37,441; diagnostic export drops were0.
Atomic state counters remain independent. A missing stage cannot be filled from
an aggregate counter or interpreted as proof of a per-signature drop. The bounded
observer log parser accumulated no sampled unread backlog.

75 exact-window major-event signature traces:51message-v1 skipped,11non-direct,
7outside intersection,2unsupported extraction,2local ALT unavailable,1history
dependency miss and1incomplete/Unknown trace. The last v0 trace ended at intent
enqueue before executed receipt, without exported prediction admission/terminal
evidence. Keep it Unknown; diagnostic contention prevents a causal claim. These
classes explain why counting every Material Event as a supported Shred candidate
would be incorrect; they do not establish the missing positive client path.

## Numeric and timing samples

The exact effective window contains **9 ordinary, non-material matched pairs
across5 pools**. All have numeric execution counterparts:7exact,2differ by1bps;
absolute error P50=0/P95=1bps. Prediction-ready lead relative to the corresponding
local executed receipt: P50=**80.341ms**, P95=**256.374ms**; all9positive.
This is a local receipt/estimate comparison, not chain execution time, profitable
opportunity coverage or Trigger readiness. Major prediction/Trigger/client stage
latencies remain **Unknown with no positive sample**.

The75major-event signatures, including unsupported/v1 cases, have raw Entry
receipt lead P50=122.824ms/P95=214.300ms. That raw transport distribution cannot
be promoted to business prediction lead. Counter-window comparison matches11
differ from the9 exact-window exported pairs because of the boundaries above.
Unmatched executions remain Unknown, not zero error or failed predictions.

Sampled Searcher execution READY count23..49; historical views1..2 with at most503
retained account versions under capacity512. Sampled RSS maxima: Searcher329.97MiB,
Executor14.91MiB, Monitor9.23MiB, proxy842.79MiB. Mean CPU in single-core units:
11.85%,0.27%,1.11%,10.70% respectively. These are sampled process resources, not
proof that all memory is covered by the configured payload budget.

## Artifacts and next boundary

All below are in the run directory:

- `monitor.log`, `searcher.log`, `executor.log`, `monitor.sqlite3`.
- `common.sh`, `run-monitor.sh`, `run-searcher.sh`, `run-executor-simulate.sh`.
- `preparation.json`, `window-start.json`, `observation-ended.json`,
  `resources.jsonl`, `stopped.json`, `executor-exit.json`.
- `pipeline-analysis.json`, `signature-traces.json`, `client-analysis.json`,
  `analyze.py`, `analyze-client.py`.
- `monitor-summary.txt`, `monitor-bursts.txt`, `monitor-attempts.txt`,
  `monitor-failures.txt`, generated with the Release Monitor and explicit run DB.

SQLite `quick_check=ok`. Simulate mode had no live Smoke manifest, hence no
`smoke-report` export was invoked on an invented/empty broadcast list. No provider
URL, signing-wallet path or credentials were exported to this report.

Continue only with a **new independently qualifying supported major event**;
keep the prior-slot cohort, source/epoch, local wallet and original-ingress
guards. Missing target ATA preparation requires separate spending authorization;
this no-send authorization explicitly forbids it. Do not replay these two events,
increase catalog capacity, relax thresholds or resume deferred protocol support
to manufacture acceptance. Real sending still requires a separately prepared,
reviewable bounded run and user manual Executor launch after the open gate is
addressed. This observation alone does not establish live Shred readiness.

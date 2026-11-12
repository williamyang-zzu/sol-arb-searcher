# Solana message-v1 Shred acceptance — 2026-11-12

User authorized extending the existing direct single-Swap prediction subset to v1, without upgrading the mainnet Program. Base `1109c9e1d85d4be7009335a41aa97510256b5e05`, initially clean. ADR-093; no commit/push.

## Implementation and offline verification

Official transaction4.3.0/message4.6.0/wincode0.6.2 remain isolated in wire.rs. V1 becomes a separate read-only transaction view preserving original signatures, ordered accounts/instructions, official validation/writability and inline budget/lifetime metadata. It is never re-encoded as Legacy/v0. Original Legacy/v0 parsing/ALT activation and prior-ingress checks remain. The estimator and predicted materializer use immutable local prior-slot views; no event-time RPC was introduced.

The same supported direct single-Swap protocol subset applies to all three message versions. CPI/aggregator, multi-Swap, unsupported protocol instructions/state/extensions and unprovable baselines remain Unknown/fallback. This change does not add Pump instruction-v2 support. No dependency/toolchain/Program/ABI/IDL/Trigger-v3/Monitor-v5 field change, sending/amount/fee/cadence change or new environment variable. Adjacent existing `.env.example` comments were updated.

Rust/Cargo1.89.0; final Searcher292tests and workspace521tests passed,0failed.3external Surfpool scenarios explicitly ignored/not run. The Monitor4000-attempt pressure test completed. Strict workspace/all-target Clippy, fmt/diff and all3locked/offline Release binaries/examples passed. Initial sandbox socket denial is not a provider failure; loopback tests ran with the required socket permission. Generated v1 worker prediction uses real loopback Entry/full-account workers, an immutable prior-slot fixture and no event-time RPC. Pump extraction, both Meteora directions/layouts, dependency writes, malformed headers/signature counts, multi-Swap and existing scheduling/dedup/failed-target behavior are covered.

Nine saved public Entry captures replay through the production decoder:40Legacy/97v0/52v1, all9accepted,3padded/57579padding bytes. All52v1 are non-direct targets. Legacy/v0 retain63supported intents/3ALT-unavailable/71non-direct. No historical account state or historical execution replay is claimed.

## Original six Burst targets

Six separate read-only `getTransaction(encoding=base64,maxSupportedTransactionVersion=1)` calls through internally loaded `MONITOR_RPC_URL` recovered the exact historical targets. Production decoding verifies signatures/slots and5v1/1v0. ALL6are `not-direct-target` after removing the version exclusion. Bursts1/3/4 invoke Jupiter at top level;2/6 another router;successfulBurst5 invokes `DF1ow4tspfHX9JwWJsAb9epbkA8hmpSEAtxXy1V27QBH`. Thus v1 compatibility alone cannot make those six targets eligible for the unchanged direct-only predictor. Their original first v1-skip diagnosis and the newly established call-scope exclusion are distinct. No historical-state estimate or replay was performed.

## Real read-only Shadow

Run `/root/mev/arb-runtime/runs/shred-v1-shadow-10m-20261112T041512Z-5c1a1d`. Effective **2026-11-12T12:22:24.980+08:00–2026-11-12T12:32:25.287+08:00** Asia/Shanghai, **600.307s**, after Synced/source-ready and warm health stabilized60s. Cold startup excluded; startup cap900s, effective window600s; no sample-driven extension. End reason `duration-complete`.

Monitor→Searcher only, latest Release, `shred-shadow`/Yellowstone/material-event/prewarm. Existing64scope/1024full-account/64MiB/4096historical-reference/32queue profile; original guards retained. No Executor/Feed subscriber, signing, simulation, broadcast or ATA create/close. Shadow intentionally suppresses predicted activation; absent Trigger delivery with no subscriber is not evidence of IPC failure. Existing proxy pin and private-access firewall guard were verified read-only; NTP synchronized. No secret configuration or wallet contents inspected.

Source-ready samples: 121/121; this is sampled, not a proof that no brief gap occurred. READY 25–59. Owned apps stopped Searcher→Monitor; operator proxy left running.

Periodic lane counters below use their own logged boundaries, not exact per-message effective-window traffic:

`[1794457340081, 1794457940082]` milliseconds since epoch. Effective window starts `1794457344980`; preserve this offset when comparing runs.

| Metric | Periodic delta |
| --- | ---: |
| Entry batches | 30071 |
| Traversed transactions, now including v1 | 945497 |
| Legacy | 214918 |
| v0 | 362898 |
| v1 | 367681 |
| Wire-skipped v1 | 0 |
| Decode rejected | 0 |
| Extracted intents before later gates | 109168 |
| Unknown state | 225 |
| Unknown impact | 3 |
| Non-material estimates | 204 |
| Material estimates | 0 |
| Aggregate lane drops | 35 |

Exact-window log classifications: `{'intent-rejected': 35}`. Absent keys in this scanned set have no observed matching log, not proof of zero upstream/raw loss. Monitor queue_dropped does not cover all raw drops. Diagnostic loss deltas: `{'diagnostic_busy': 51757, 'diagnostic_export_dropped': 0}`.

Exact-window Material Events 207,unique signatures 206; versions `{'v1': 152, 'v0': 48, 'legacy': 6}`. Final trace-stage distribution by version: `{'v1:not-direct-target': 150, 'v0:gate-outside-intersection': 6, 'v0:not-direct-target': 25, 'v0:extract-unsupported': 15, 'legacy:gate-outside-intersection': 5, 'v1:gate-outside-intersection': 1, 'v0:Unknown': 1, 'legacy:extract-unsupported': 1, 'v1:Unknown': 1, 'v0:lookup-local-unavailable': 1}`. Missing/evicted/incomplete evidence remains Unknown.

Numeric comparisons 146; major comparisons 0; absolute error P50/P95 0/0bps. Estimate-ready local lead P50/P95 10740/40424µs; positive/nonpositive 146/0. These are matched pairs, not all received transactions. Ordinary comparison exports do not carry a message-version field; absent a corresponding major trace, version attribution remains Unknown. Do not claim these ordinary pairs are v1. Unmatched numeric values/coverage and actionable v1 major lead remain Unknown. Local receipt/estimate lead is not an exact chain execution timestamp.

Background prewarm reconciler deltas `{'local_hits': 3, 'local_misses': 9, 'rpc_fallbacks': 0, 'baseline_reads': 721, 'baseline_failures': 183, 'baseline_rate_limited': 0, 'baseline_min_slot': 183}`; these are not physical HTTP counts. Local counter window `[1794457340081, 1794457940082]` and typed history/impact/ALT totals are in `v1-acceptance-analysis.json`. The6historical transaction-audit RPC reads are separate from production account-prewarm counters. No event-path RPC fallback was introduced.

Resources `{'monitor': {'peak_rss_mib': 9.61328125, 'mean_cpu_one_core_percent': 1.18772759226128}, 'searcher': {'peak_rss_mib': 344.8671875, 'mean_cpu_one_core_percent': 20.0397797123467}, 'proxy': {'peak_rss_mib': 913.45703125, 'mean_cpu_one_core_percent': 15.512088834694307}}`: peak RSS MiB and CPU as percent of one core, sampled over the window. These measurements include the actual server workload, not a controlled before/after benchmark.

## Evidence and limits

DB quick_check `ok`; source mismatches `[]`, binary mismatches `[]`. Runtime logs, SQLite, public settings, preparation hashes, window boundaries, resources and shutdown proof retained in the run. `verification/` contains actual Searcher/workspace/Clippy/Release logs; `signature-traces.json`, `v1-major-traces.json`, `supported-comparisons.json`, `pipeline-analysis.json`, `v1-acceptance-analysis.json`, `original-burst-targets-v1-audit.json` preserve the respective joins and limits.

Implementation/generated v1 prediction and real v1 wire acceptance do not establish an actual supported-v1 major prediction→Trigger→wallet→client path. No such claim or new live-send permission follows from this run. Covering the previous six Burst targets additionally requires a separately reviewed router/CPI support design, not removal of the current fail-closed guards.

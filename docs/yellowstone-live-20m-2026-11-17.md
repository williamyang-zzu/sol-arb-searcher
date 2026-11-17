# Yellowstone twenty-minute mainnet Smoke — 2026-11-17

Run directory: `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261117T102856Z-2cf2e6`.
Base main `6903815f3e83a28ea3c938bbb425267796c42a0f`; initially clean.
Operator manually launched the one-use Executor script. Native effective window
**18:35:41.252460–18:55:41.252460 Asia/Shanghai**, 1200 seconds,
`duration-limit`. Wallet startup about27 seconds excluded. No restart, extension
or lowered admission/protection gate. Final collection completed; owned apps
stopped18:55:44.402 Shanghai. No LocalShred proxy was needed or started.

## Runtime and verification

Explicit `yellowstone` signal and ingestion, material-event scheduling, strict
local pool and wallet prewarm. Entry predictions and router early permissions
are inactive; this is the normal executed path, not Shred fallback.
User separately confirmed Burst5seconds/max250attempts,20ms spacing;
activation1000ms retained. Total broadcasts30000, new-target ATA attempts100.
Official AMS HTTP SWQoS-only Sender, best-direction/dynamic0.005–0.25WSOL,
CU350000, price300micro-lamports/CU, configuredtip5000lamports.
Wallet catalog80, idle300s, create/guarded-close enabled; rent0.2SOL, rolling24h
100creations, cumulative maintenance budget0.2SOL. Durable histories/checkpoint
reused without deletion/reset; the new per-run epoch does not reset24h/fund
history. Existing accounts do not consume the new-target attempt allowance.
Signer `DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`.
Monitor→Searcher startup and native60second stable gate passed before manual
Executor launch; no actual `.env`, wallet or account-cache content inspected.
Only native applications/helpers load existing configuration internally.
Project Rust/Cargo1.89.0 confirmed. All three locked/offline Release builds
passed;13Executor binary tests and formatting passed. Full workspace tests
and strict Clippy not rerun for runtime-only preparation. No production source,
dependency, Program, ABI, actual private config, systemd or firewall change.
No software installation or commit/push.

## Final results

246Material Events,7published/receivedTriggers,4Bursts,3Burst Tokens.
All4Bursts use Yellowstone executed evidence. Three other Triggers reject
`wallet-prewarm-not-ready`; none is rescued by later background repair.
285unique broadcasts/allACK/alllanded rollback;0success/expired/unknown.
59QuoteIncomplete and226NoProfitableDirection, no other arbitrage errors.
Exact-manifest terminal, details, financial and transaction-index coverage
complete. Arbitrage fees1454925lamports(0.001454925SOL), actualpaidtip0,
grossWSOLdelta0, net−1454925lamports. Rolled-back tip0 does not alter configured
tip5000. ATA maintenance fees and refundable rent are separate and Unknown.
CU P50/P95:70783/190428; ACK integer-ms P50/P95:0/0,max2.
677ticks skip while waiting for refreshed execution context;capacity/blockhash
skip markers0. These are not broadcasts; configured50TPS is not sustained50TPS.
Searcher rejects202outside-universe routes;35readiness failures comprise
34current-event skipped and1Pump-account rejection. Three client wallet
rejections are counted separately. No Program16-bin/window/CU change follows
from the QuoteIncomplete name.

## Readiness, recovery and limits

239/240effective-window samples Synced/source-ready; all240selectYellowstone.
PoolREADY19–61. One primary disconnect18:51:48.276;sourcefalse18:51:48.279,
prewarm epoch invalidated18:51:48.280;Synced/source-ready18:51:49.318,
approximately1.042seconds after disconnect. Automatic recovery,not manual
restart. No observed HTTP429, compression/frame error or panic in exact window.
Nearest periodic counter delta:76local hits/32local misses/eventRPCfallback0;
background912baseline reads/114minimum-slot failures/0rate-limit. Counter and
exact event-window boundaries differ; these are not proof of zero overall RPC.
Missing local state skips its current event and repairs for later events.
Native last lifecycle diagnostics:29confirmed creations/22closures; this is
the last periodic snapshot, not an exact account-operation cash ledger.
Wallet38in-window samples READY0–65,8zero samples in one sampled episode.
Firstzero18:41:03.486,lastzero18:44:58.041,firstlaternonzero18:45:28.041.
Sampling does not prove uninterrupted zero readiness or one sole cause.
One of the3wallet misses precedes the firstzero sample; do not attribute all
three to a global zero condition. No wallet RPC error was recorded in native
periodic diagnostics. Wallet certificate continuity remains an observed issue.
Maintenance paidfees/rentpaid/rentreturned remain Unknown; no wallet, journal
or receipt file inspected. Reserved-or-paid lifetime counters are not run costs.
No Entry wire/lead-time/prediction acceptance is claimed by this Yellowstone run.
This market window is not a controlled causal comparison with previous runs.

## Burst pairs and local timing

Indices are confirmed getBlock/signatures positions, zero-based. First means
earliest broadcast submission in the exact manifest; all four firsts reverted.
Detection is local executed-event detection, not raw transport receipt or exact
chain execution time. Same-ms zeros do not establish zero physical latency.
ACK is reception, not inclusion. Local terminal observation is not execution.

| Burst | Target slot/index | First slot/index | Slot delta | Broadcasts | Tick skips | Detect→submit | Submit→ACK | Observed Burst span |
|---|---|---|---:|---:|---:|---:|---:|---:|
| 1 | 470502679/297 | 470502680/557 | 1 | 15 | 232 | 39ms | 1ms | 4962ms |
| 2 | 470502866/227 | 470502868/90 | 2 | 226 | 0 | 166ms | 1ms | 4836ms |
| 3 | 470507466/39 | 470507467/165 | 1 | 25 | 217 | 129ms | 1ms | 4872ms |
| 4 | 470507754/217 | 470507755/429 | 1 | 19 | 228 | 50ms | 1ms | 4952ms |

All four pairs are matched in `burst-pair-indexes.json`; the first transactions
also belong to `smoke-report.broadcasts.json`. Slot deltas are1/2/1/1, so none
of these first transactions landed in its target's slot. These slot differences
do not establish an exact elapsed millisecond duration.

### Burst 1

Target: `4nttaaQ8hvMQhTi259ESxmjqSppsoaaE49faSJ1GoULKSRkBp9qDCPK3ULSpXHwnJhZG8MMmH93TCT7MZqmUdobL`.
Target slot470502679, index297; sourceYellowstone.
First: `2JKqn3xYATSm1pMnZgBKHqtNWT6KpuLCg4G1wZFpbn91hWnE31BfbPnCpJRu5DsPb1w3wuo5A1sJ5TyMRndXtExk`.
First slot470502680, index557; slot delta1.
Local Asia/Shanghai detection 2026-11-17T18:36:59.479+08:00;
publication 2026-11-17T18:36:59.518+08:00; receipt/Burst 2026-11-17T18:36:59.518+08:00;
firstsubmit 2026-11-17T18:36:59.518+08:00; ACK 2026-11-17T18:36:59.519+08:00.
End reason `timeout`; errors: instruction-2-best-direction-quote-incomplete=15.

### Burst 2

Target: `5yJjmwxCqczfYH1SeEaat5ZYjXBp6Bif4hBirTAe8Sd62SGbNbjSJ1qMptGLR6bipLCgy4mP1CLVLAaJ36CJUUpu`.
Target slot470502866, index227; sourceYellowstone.
First: `3ssCN8aD8KyJPcDerFMFrCfvYoAcq44Jw23n6STLHMhJiyjhQuyCgEtBfXhxYvWwKy4yB6pMMs9aVCnReRUVD5RG`.
First slot470502868, index90; slot delta2.
Local Asia/Shanghai detection 2026-11-17T18:37:38.830+08:00;
publication 2026-11-17T18:37:38.996+08:00; receipt/Burst 2026-11-17T18:37:38.996+08:00;
firstsubmit 2026-11-17T18:37:38.996+08:00; ACK 2026-11-17T18:37:38.997+08:00.
End reason `timeout`; errors: instruction-2-no-profitable-direction=226.

### Burst 3

Target: `5Ms87ehScQDjCWrdEKzwuXpKd45ueceniNSHboksEj9r3EBGqvnXjzc5k9RPVdjumn1zh6NpEJ3xTdzwr8d7xugn`.
Target slot470507466, index39; sourceYellowstone.
First: `4jscmmprD4VH8Ecmc6mdrytZ69GvSLL8bUzk8BUPQA9vQN7jDE6dwaLFRXrxG7d2RwSd5GMQTjGdkQM8rqMdnQLq`.
First slot470507467, index165; slot delta1.
Local Asia/Shanghai detection 2026-11-17T18:54:04.666+08:00;
publication 2026-11-17T18:54:04.795+08:00; receipt/Burst 2026-11-17T18:54:04.795+08:00;
firstsubmit 2026-11-17T18:54:04.795+08:00; ACK 2026-11-17T18:54:04.796+08:00.
End reason `timeout`; errors: instruction-2-best-direction-quote-incomplete=25.

### Burst 4

Target: `5YFVtfts6mGbqZgyokiDXVZ8KaguPUeq1ig7akVMGSbgE3K1iJvh3G1vjqRs8b7tDCG6FSVtsFyArPgyCYudTXfc`.
Target slot470507754, index217; sourceYellowstone.
First: `5bVSAacS8HjZmMz2ojLis4qFV3iTXW9cPg8S4VA2KFULWeWYGBaguE4raGzd8JHiUhZ9e2wWwXrAUQQT6cJkPsY1`.
First slot470507755, index429; slot delta1.
Local Asia/Shanghai detection 2026-11-17T18:55:06.889+08:00;
publication 2026-11-17T18:55:06.939+08:00; receipt/Burst 2026-11-17T18:55:06.939+08:00;
firstsubmit 2026-11-17T18:55:06.939+08:00; ACK 2026-11-17T18:55:06.940+08:00.
End reason `timeout`; errors: instruction-2-best-direction-quote-incomplete=19.

## Integrity and follow-up

SQLitequick_checkOK; producer internal sequence gaps0. Source and three Release
binary hashes unchanged; Executor/tee/export/completeness exitsall0. Four target/
first pairs match confirmed block indexes. Five relevant protocol/token headers
unchanged at postcheckslot470507922; not a full code-image/ABI check or continuous
upgrade watch. Owned Monitor/Searcher/Executor/observer host PIDs verified exited.
Legacy observer field `manual_proxy_left_running=true` is inherited compatibility
metadata, not proof of a proxy process; `process-final-check.json` independently
confirms no proxy and no proxy requirement for this run. Original evidence kept.
Peak RSS MiB Searcher352.91/Monitor15.63/Executor16.50; mean one-core CPU
8.35/1.59/0.35percent. No arbitrage terminal/details/fee/index backfill pending.
Follow-up:wallet READY/certificate continuity affecting3Triggers,context-refresh
677tick skips following incomplete quotes,and separate maintenance cash accounting.
These observations authorize no automatic code change or further live run.
No security audit or profitability guarantee is implied.

Evidence under run directory: `smoke-report.monitor.json`(final),
`smoke-report.broadcasts.json`(exact manifest),`smoke-report.json`(client pending
placeholders),`monitor.sqlite3`,`monitor.log`,`searcher.log`,`executor.log`,
`final-analysis.json`,`operational-analysis.json`,`wallet-readiness-timeline.json`,
`trigger-outcomes.json`,`source-recovery-timeline.json`,`latency-report.json`,
`burst-pair-indexes.json`,`process-final-check.json`,`deployment-before.json`,
`deployment-after.json`,`build-proof.json`,`offline-checks.json`,`stopped.json`.

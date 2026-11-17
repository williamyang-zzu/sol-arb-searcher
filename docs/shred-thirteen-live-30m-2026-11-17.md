# Thirty-minute exploratory Shred Smoke — 2026-11-17

Run directory: `/root/mev/arb-runtime/runs/shred-thirteen-live-30m-20261117T090942Z-a76d8a`.
Base main `a3733872be3dccbb6b82f9653704b5727199974f`. User manually launched Executor.
Effective window **17:20:24.917628–17:50:24.917628 Asia/Shanghai**,1800seconds,
native duration-limit. Startup excluded; no restart or extension. Final collection
completed and owned apps stopped17:50:29.825Shanghai; operator proxy retained.

## Build and runtime boundary

Project-selected Rust/Cargo1.89.0. All three locked/offline Linux Release apps
rebuilt. Scoped Executor regression149passed; strict workspace/all-target Clippy
and fmt passed. Full workspace tests not rerun for this configuration boundary
change; historical673passed/3ignored is prior evidence. Zsh wrapper not run
(zsh unavailable); actual Bash/Python scripts checked. No installation.
Only production change: Smoke new-target ATA validation ceiling60→100,with
boundary tests,error text and adjacent example comment. Defaults unchanged.
No dependency,Program,ABI,fee,strategy or actual private configuration change.
No commit/push. Previous uncommitted20minute documentation restored separately
from retained native evidence; no old production code restored.

Same13early permissions,shred-early/material-event,strict local pool/wallet
prewarm,executed fallback. Official AMS HTTP SWQoS-only; best-direction/dynamic
0.005–0.25WSOL,CU350000,price300micro-lamports/CU,configuredtip5000lamports.
Burst1s/max50attempts,20ms interval,activation1000ms,total broadcasts30000.
New-target ATA attempts100,existing excluded; catalog80,idle300s,create/guarded-
close enabled,rent0.2SOL,rolling24h100creations,cumulative maintenance0.2SOL.
Fresh per-run attempt epoch does not reset durable24h/rent/fee histories.
Signer `DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`.

## Final outcomes

305 executed Material Events; 8 published/received Triggers and 8 Bursts,
covering 6 Burst Tokens.
3predicted-source Bursts(1,3,8),5Yellowstone executed fallbacks.
268unique broadcasts/allACK/alllanded rollback;0success/expired/unknown.
135QuoteIncomplete,133NoProfitableDirection;no other arbitrage errors.
Exact manifest terminal/details/financial/index records complete.
Arbitrage fee1368140lamports(0.001368140SOL),actual paidtip0,grossWSOLdelta0,
net−1368140lamports. Paidtip0 reflects rolled-back transactions; configured
tip remains5000. ATA rent and maintenance fees are separate and Unknown.
CU P50/P95: 98484/192960; ACK integer-ms P50/P95: 0/1, max 2. ACK is reception,
not chain inclusion. 80ticks skipped awaiting refreshed execution context;
capacity/blockhash log skips0,no observed source-freshness skip. Tick skips
are not broadcasts; a50TPS configuration does not establish sustained50TPS.

Searcher readiness rejections40:28current-event skipped,7empty reserves,
3empty quote windows,2Pump account checks. Client wallet rejection0.
Four major predictions match successful target execution:three activate,one
rejects an empty Meteora quote window. Source readiness360/360samples;
pool READY25–63,eventRPCfallback0. Periodic background2198baseline reads,
516minimum-slot failures,0rate-limit. Background recovery remains RPC-based.
Native lifecycle27confirmed ATA creations/28closures;58in-window wallet samples
READY0–64,7zero samples over3sampled episodes. Samples do not establish
uninterrupted zero readiness or a sole cause. No client admission miss occurred.
Exact maintenance paidfees/rentpaid/rentreturned remain Unknown; wallet/journal/
receipt files were not inspected. Reserved-or-paid history is not run cash cost.

## Shred coverage and remaining limitations

Nearest periodic counter window:62724decoded batches,2000757transactions,
189078intents,0decode rejects;1726unknown state,78unknown impact,4128nonmaterial,
4predicted material. These counter bounds differ from the exact1800s journal.
4098positive amount estimates→4086successful counterparts/12known failed/
0unmatched;all4098strictly-prior version proofs.3995rounded movements equal,
91differ;quote residuals remain without individual causal attribution.
Broader4165supported comparisons:4073exact rounded movements. Local Entry
receipt lead P50/P9511.357/31.223ms;estimate-ready10.232/29.681ms,negative
leads retained. This distribution is not universal end-to-end latency.
Exact-window intent drops317;no observed raw-full/reconnect/HTTP429/frame
warning. Best-effort diagnostic contention69961;Monitor counters do not prove
zero raw loss. Missing per-signature traces remain Unknown.
Two predicted Bursts rollback QuoteIncomplete,third NoProfitableDirection;
activation/send evidence does not establish complete quotes/profit/all-profile
acceptance. No Program/bin/CU change is inferred from QuoteIncomplete.

## Burst pairs and local timing

Indices below are zero-based,confirmed getBlock/signatures. First means earliest
broadcast-submitted in the exact manifest,not first successful transaction.
Source→submit starts at local prediction/executed detection,not target chain
execution or raw Entry receipt. Same-ms zero does not mean zero physical time.

| Burst | Source | Target slot/index | First slot/index | Broadcasts | Source→submit | Submit→ACK |
|---|---|---|---|---:|---:|---:|
| 1 | Shred | 470481842/135 | 470481843/147 | 29 | 2ms | 1ms |
| 2 | Yellowstone | 470481850/59 | 470481851/124 | 21 | 170ms | 0ms |
| 3 | Shred | 470481875/73 | 470481876/350 | 35 | 3ms | 0ms |
| 4 | Yellowstone | 470482485/170 | 470482487/44 | 44 | 70ms | 1ms |
| 5 | Yellowstone | 470484107/122 | 470484108/167 | 42 | 92ms | 0ms |
| 6 | Yellowstone | 470485075/67 | 470485076/261 | 20 | 203ms | 0ms |
| 7 | Yellowstone | 470486850/43 | 470486851/109 | 30 | 193ms | 1ms |
| 8 | Shred | 470489090/18 | 470489091/310 | 47 | 2ms | 1ms |

### Burst 1

Target: `2GHRjbj8iAaV1rRrqLWDbfQ9jrWpdeDny9JoTTYpeWGBmbX4iuG97AUV1S65oLZDDGSbbNBsS14q1tvAtdpgpN7M`.
First: `EsXgnUShpWNPEeZMGevd3yExdTMDqSWvU7bLNNfrmy3DcXmU8Hf7SKWUJWfbM76gRQ7MUtRZPqcDjmw4VWprH3b`.
Local Asia/Shanghai source 2026-11-17T17:22:27.389+08:00;publication 2026-11-17T17:22:27.391+08:00;
client receipt 2026-11-17T17:22:27.391+08:00;Burst 2026-11-17T17:22:27.391+08:00;
submit 2026-11-17T17:22:27.391+08:00;ACK 2026-11-17T17:22:27.392+08:00.
Retrospective production attribution: `pump-sell-v2`;real predicted-source activation.

### Burst 2

Target: `5YZey72ghHjRKmaTSUPJDMneoQJnkhckJsDo5ma5Rk3ZzmdDDH6G4vuSSYxBPvKF1g8Z1h2LvdC7WB8xbv3YJyEW`.
First: `3Y1JtNAH3ci2fDjWWM2DHdZaTv7HaEw2GcYGftfioZgCGXprDmzrvb4Xt3oWR8bKn4JeGbHeJKFffRMHiKW37oLF`.
Local Asia/Shanghai source 2026-11-17T17:22:28.886+08:00;publication 2026-11-17T17:22:29.055+08:00;
client receipt 2026-11-17T17:22:29.056+08:00;Burst 2026-11-17T17:22:29.056+08:00;
submit 2026-11-17T17:22:29.056+08:00;ACK 2026-11-17T17:22:29.056+08:00.
Live fallback trace: `route-instruction-unsupported`;readonly retrospective extractor also rejects. No metadata-derived realtime input substituted.

### Burst 3

Target: `oQW6ZFd4hjL5r5ATXUAxa7ZswP2DdsqZD88ASpf5Jom7ECZvA1wqRxbfQxHwrhe9pHdLWzW9bcKPKj7kdJjJRdW`.
First: `fvaPuaMmsYDVpsZMLkMSQVbx35a45QxPxL4vRzkuEdcfqkLbbHUbU7FkYaUzYUVqZR77i3TGrUNWtxxmAUUYdB6`.
Local Asia/Shanghai source 2026-11-17T17:22:34.256+08:00;publication 2026-11-17T17:22:34.258+08:00;
client receipt 2026-11-17T17:22:34.258+08:00;Burst 2026-11-17T17:22:34.258+08:00;
submit 2026-11-17T17:22:34.259+08:00;ACK 2026-11-17T17:22:34.259+08:00.
Retrospective production attribution: `pump-app-sell`;real predicted-source activation.

### Burst 4

Target: `5YPrEFni5XEFbPJPPK8SBRq8RgbTpDFK3Yx8YvQntS9jVMmBRGrmgxYQSRVjcHiDGPcXQkj82gnXPX2DFHLBxQjk`.
First: `2WP9eX1erW8qEdwAT9ss1dUuyMwhL4E4Ady2v3fyXHYe3QmXQu4z6KG66xhB8bzpXTv7uSwDnhZrNGrtfcV267PR`.
Local Asia/Shanghai source 2026-11-17T17:24:45.360+08:00;publication 2026-11-17T17:24:45.429+08:00;
client receipt 2026-11-17T17:24:45.430+08:00;Burst 2026-11-17T17:24:45.430+08:00;
submit 2026-11-17T17:24:45.430+08:00;ACK 2026-11-17T17:24:45.431+08:00.
Live fallback trace: `route-instruction-unsupported`;readonly retrospective extractor also rejects. No metadata-derived realtime input substituted.

### Burst 5

Target: `2zMf8f69ts9gCpD7MdamKV2Vh6kPvyU4Qu1SE7HuB6nqKxRQz92L1vTuAS55zS3RV2g5JBGThV1i2Nxh2K2SNgh2`.
First: `2X43xaWbTCNNRduJrfkKzrBzCnXweWoKqRDQ1GcRRSooGmWr3ikR22kmbqYXk11jRWSa18ZS1xrayX8Ziudz8Ar6`.
Local Asia/Shanghai source 2026-11-17T17:30:33.865+08:00;publication 2026-11-17T17:30:33.956+08:00;
client receipt 2026-11-17T17:30:33.956+08:00;Burst 2026-11-17T17:30:33.956+08:00;
submit 2026-11-17T17:30:33.957+08:00;ACK 2026-11-17T17:30:33.957+08:00.
Live fallback trace: `route-dependency-unsupported`;readonly retrospective extractor also rejects. No metadata-derived realtime input substituted.

### Burst 6

Target: `3mrWubn4FfyN7iK66VtzSt7SWn6NncKk6DsM6cKTU5JVCkP5NHewA6etWrcA6qgaUXFeJq5G1rcMdneqptx3R8W2`.
First: `3u5GwqzuqSQqHuvBt4rLcVyH4GuvLsgHCjeMmAj1xHnNmaEAP4t7CYkcZq3KwJkS1ZHDwMGMypBdvQzRo6kCjWjD`.
Local Asia/Shanghai source 2026-11-17T17:34:02.894+08:00;publication 2026-11-17T17:34:03.095+08:00;
client receipt 2026-11-17T17:34:03.096+08:00;Burst 2026-11-17T17:34:03.096+08:00;
submit 2026-11-17T17:34:03.097+08:00;ACK 2026-11-17T17:34:03.097+08:00.
Live fallback trace: `route-dependency-unsupported`;readonly retrospective extractor also rejects. No metadata-derived realtime input substituted.

### Burst 7

Target: `31kdrDdSReruv4uLCTWQT8y6yFWgeFcQ5HP7C67Q4qDr3yGYrUe5w856rfUWnnBiuQxy3SRkxov2ZLCAWYWV2nwx`.
First: `4zWDWrn9Ye4CYKoYnpumN7whFh7yb3vGAKiR329CjMyB3BwgJ2qnes83Y1B2t95jNWybfVmjbicuqJgGdYdU9UcY`.
Local Asia/Shanghai source 2026-11-17T17:40:24.687+08:00;publication 2026-11-17T17:40:24.879+08:00;
client receipt 2026-11-17T17:40:24.879+08:00;Burst 2026-11-17T17:40:24.879+08:00;
submit 2026-11-17T17:40:24.880+08:00;ACK 2026-11-17T17:40:24.881+08:00.
Live fallback trace: `route-dependency-unsupported`;readonly retrospective extractor also rejects. No metadata-derived realtime input substituted.

### Burst 8

Target: `41ewJGTeGsYFb1jsHeEGVw7Bigj5ZZHWHJVCCknnzCKnVm67V6wUzGwaiQ71kabq6sUGCAJzzsrjGNs8eTKUmYfy`.
First: `FPZ4WZ88cGhm4JvM8ESWjpLgzHq62VcjVLjZH6AZ5p6HWHW25Yn6msaAEx9JmwTNMmG6dZushV8vQVabHxDxqoj`.
Local Asia/Shanghai source 2026-11-17T17:48:25.611+08:00;publication 2026-11-17T17:48:25.612+08:00;
client receipt 2026-11-17T17:48:25.613+08:00;Burst 2026-11-17T17:48:25.613+08:00;
submit 2026-11-17T17:48:25.613+08:00;ACK 2026-11-17T17:48:25.614+08:00.
Retrospective production attribution: `pump-app-sell`;real predicted-source activation.

## Integrity and retained evidence

SQLite quick_checkOK,all producer internal sequence gaps0;source/binary hashes
unchanged. Executor/tee/export/completeness exitsall0. Final15deployment headers
match reviewed preflight atslot470489666;not continuous upgrade monitoring or
a fresh full code-image verification. Historical pins remain unchanged.
Peak RSS MiB Searcher343.18/Monitor14.97/Executor16.43/proxy877.73;
mean one-core CPU26.66/1.87/0.34/9.16percent.
No arbitrage terminal/detail/fee/index backfill remains. Maintenance cash
accounting,numeric residual attribution,unsupported router branches and wallet
certificate continuity remain scoped follow-up work; no automatic new live run.
No security audit or future profitability guarantee is implied.

Evidence under run directory: `smoke-report.monitor.json`(final),
`smoke-report.broadcasts.json`(exact manifest),`smoke-report.json`(client pending
placeholders),`monitor.sqlite3`,`monitor.log`,`searcher.log`,`executor.log`,
`final-analysis.json`,`impact-acceptance-analysis.json`,`latency-report.json`,
`trigger-outcomes.json`,`burst-pair-indexes.json`,`activated-target-attribution.json`,
`burst-and-eligible-traces.json`,`wallet-readiness-timeline.json`,
`deployment-after.json`,`stopped.json`,`build-proof.json`,`offline-checks.json`.

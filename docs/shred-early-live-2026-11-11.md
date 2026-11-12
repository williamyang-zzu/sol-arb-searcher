# Shred-early exploratory mainnet Smoke — 2026-11-11/12

The operator explicitly authorized a ten-minute real trial despite the remaining predicted-major/client acceptance gap, then authorized up to30new target ATAs excluding existing accounts. Executor was started manually by the operator. This report records a completed run, not a proposed launch or a passed prediction-to-send gate.

**1169broadcasts:1169ACKs,1successful execution,1168reverts,0expired,0unresolved. All terminal states,details,financial fields and block indexes are complete. Arbitrage net after transaction fees and actual tips:−0.003063394SOL. All17received Triggers carried executed evidence. One major Shred prediction matched execution but did not produce a predicted Trigger.**

## Runtime and authorization

Base HEAD `4507f7186d89b303179e83689f5ce8e214a8279c`, initially clean before preparation. The reviewed uncommitted change permits explicit wallet directory capacity80 while preserving default50;one boundary regression and adjacent `.env.example` comment were added(ADR-092). Managed/Legacy ownership provenance and budget histories were preserved;safe replacement of unreferenced External descriptors retains its existing behavior. No Program,ABI,protocol pin,dependency,strategy,amount,fee or cadence change.

Evidence directory:

```text
/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702
```

Actual trading window **2026-11-11 23:56:57.395–2026-11-12 00:06:57.395 Asia/Shanghai**,600seconds (2026-11-11 15:56:57.395–16:06:57.395UTC). The wrapper launched the client at23:56:38;wallet startup took19.166seconds and reported51READY targets before the trading timer began. Snapshot/replay and the earlier84.3-second source/prewarm stability check were excluded. The original observer manual-start and collection-end records are retained;`analysis-window-start/end.json` derive the business window from the Executor startup marker and its successful duration-limit stop.

| Setting | This run |
| --- | --- |
| Signal / authoritative ingestion | `shred-early` / Yellowstone |
| Selection / scheduling | material-event / material-event |
| Submission / direction | Helius SWQoS-only / best-direction |
| Amount selection | dynamic5,000,000..250,000,000lamports |
| CU limit / price / configured tip |350000 /300micro-lamports /5000lamports |
| Trading duration / total broadcast limit |600s /30000 |
| Per-Burst limits / interval |10s /500attempts /20ms |
| Activation max age |1000ms,unchanged across Searcher/client |
| New target ATA allowance / catalog |30excluding existing /80including retained descriptors |
| Rent / rolling24h creation / maintenance fee bounds |0.2SOL /100 /0.2SOL |
| ATA create / close |true /false |
| Searcher prewarm |64scopes,1024account keys,64MiB |
| Shred history reference capacity |4096,temporary prior-survey profile;code default unchanged |

Signer public key:`DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`. Applications loaded existing private configuration internally;tools did not inspect .env or signing-wallet contents. Ordinary reads/control and Monitor queries kept their configured RPCs;no public fallback or new provider was selected. The six post-run target-index reads used only configured `MONITOR_RPC_URL`.

Rust/Cargo1.89.0;39wallet regressions and13Executor binary tests,strict workspace all-target Clippy,fmt/diff and all three Release locked/offline builds passed. The attempted full workspace run was deliberately interrupted at the unrelated long Monitor4000-attempt pressure test and is **incomplete**,not passed. No ignored Surfpool scenario was run. A startup wrapper/observer identity race was corrected before any Executor launch;first-attempt preparation evidence is archived under `startup-attempt-1`.

## Business funnel and actual execution

| Exact trading-window stage | Count |
| --- | ---: |
| Material Events / distinct original signatures |264 /260|
| Trigger published / received |17 /17|
| Predicted Trigger / executed Trigger |0 /17|
| Burst / participating tokens |6 /3|
| Build / broadcast / ACK |1169 /1169 /1169|
| Successful / reverted / expired / unresolved |1 /1168 /0 /0|
| NoProfitableDirection |921|
| QuoteIncomplete |245|
| ProgramFailedToComplete |2|

Per-event-ID route funnel:193outside the mint intersection,21Searcher local current-event skips,1local Pump-account rejection,17published,32without a separate terminal/published stage. Those32remain Unknown;do not manufacture a cause from aggregate counters. Of the received Triggers,11have wallet `certificate-missing` ingress skips and6start Bursts. The one additional `searcher-pending-age-expired` stage is a Searcher-side event and must not be counted as another received Trigger failure.

Four Bursts ended `execution-context-failure`,two by timeout. The367tick skips all correlate with client logs saying it was waiting for a refreshed execution context;they are neither broadcasts nor evidenced Sender-capacity/freshness skips. No explicit Sender-capacity or source-not-fresh tick skip was recorded. Program rollback/coverage feedback remained enabled. Configured50TPS is not achieved sustained throughput:1169/600≈1.95broadcasts/s over the whole trading window. Minimum observed local submission-event spacing was20ms;those millisecond timestamps are not network-owner poll measurements or a remote arrival guarantee.

The two `ProgramFailedToComplete` attempts each consumed the full350000CU allowance. That is evidence of budget pressure,but no transaction-log query was performed to prove the exact runtime cause. No CU increase or Program modification was made. `QuoteIncomplete` does not alone establish a MissingBinArray fault or justify expanding the pinned quote window.

## Fees, profit and separate account maintenance

| Item | SOL |
| --- | ---: |
| Gross WSOL arbitrage delta |+0.002909351|
| Arbitrage transaction fees |0.005967745|
| Actual paid Sender tips |0.000005000|
| Arbitrage net after transaction fees and tips |**−0.003063394**|
| Separate ATA maintenance fees |0.000085000|
| Arbitrage net less maintenance fees,excluding rent |**−0.003148394**|
| Additional ATA rent locked,separate from fees |0.025735280|

All1169transaction fees are known,5105lamports each. The successful transaction paid the only5000-lamport tip;reverted transactions paid0tip according to their chain metadata. The configured5000tip is not multiplied by every broadcast.

The successful transaction is `4x8a8xHmWVKXt2xaSVgQnh4rWfsCubyDmXAAFsQ1cEMUrJoZg89PWVSh8ZBFL3krpJcnzVTNXuPus2pbcUDWG62y`,slot468184099,zero-based index271;Burst5,send index48. It consumed330328CU,gross+2909351lamports,fee5105,tip5000,net+2899246lamports (**+0.002899246SOL**). This is one historical execution,not a profitability guarantee.

The account manager consumed20run creation reservations,with17verified successful Create receipts,0Close receipts and no pending operation at shutdown. Reservation count is not broadcast/account-success count;do not invent three failed transactions from the difference. Successful receipts account for25735280lamports of rent and85000lamports of maintenance fees. Both are separate from the1169-arbitrage manifest. Capacity stayed80;final catalog80,45Managed/15LegacyUnverified/20External. Wallet READY was51at trading startup and66in the final diagnostic. Final diagnostics:608query admissions,0RPCerrors,0capacity-deferred admissions;11cold-ingress skips still occurred because a particular target needed a continuous local certificate before its original ingress. No event was rescued after preparation.

## First-transaction latency and positions

All six activated Bursts used executed evidence. Local timestamps are original producer event times. A recorded0ms means measurement resolution,not zero work. ACK is Sender response processing,not chain execution. Monitor terminal observation can lag execution and is not a millisecond landing timestamp.

| Burst | Broadcasts | Detect→publish ms | Receive→Burst ms | Detect→first submit ms | Submit→ACK ms | Target slot/index | First tx slot/index | Slot gap |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- | ---: |
|1|65|187|1|188|17|468182311/151|468182312/340|1|
|2|459|189|1|190|11|468183749/34|468183750/162|1|
|3|65|127|0|128|13|468183816/243|468183817/206|1|
|4|464|63|0|64|14|468183957/325|468183958/249|1|
|5|73|211|1|213|15|468184084/142|468184086/326|2|
|6|43|211|0|212|12|468184102/11|468184103/185|1|

Publication→reception was0..1ms;Burst start→first submission0..1ms. Aggregate ACK latency P50=12ms/P95=17ms across1169known ACKs. First-transaction terminal observations lagged submission939..30919ms;these are Monitor confirmation/query observations,not actual chain execution delays. Raw original-transaction receipt timestamps and precise chain execution times remain Unknown. Slot gaps are positions,not a conversion to fixed milliseconds.

## Actual major prediction and remaining coverage

Post-run same-signature audit distinguishes the successful arbitrage's original
target from the separate major prediction below. Saved `signature-traces.json`
records the following for the original target of each activated Burst:

| Burst | Original target slot | Solana message version | Entry disposition | Entry lead over executed ingress |
| --- | ---: | --- | --- | ---: |
|1|468182311|v1|`v1-skipped`|11.943ms|
|2|468183749|v1|`v1-skipped`|11.410ms|
|3|468183816|v1|`v1-skipped`|27.464ms|
|4|468183957|v0|`not-direct-target`|9.640ms|
|5|468184084|v1|`v1-skipped`|13.132ms|
|6|468184102|v1|`v1-skipped`|10.052ms|

Burst5 contains the successful arbitrage. Its original target signature is
`5HYYzQFtvLGmQMrELpXkH3NDcV3Cco9c1Fv4W5EfgZFU2FpUqD8bvqXcK4b8S5rEZNPKMhJWdLSLzEKh4MZyw9a2`.
Its trace is Entry receipt0us,`v1-skipped`377us,executed-material13132us;
there is no cohort or estimate stage. Thus its missing predicted Trigger is
explained by the deliberate Solana message-v1 business exclusion,not a failed
impact estimate. This message version is distinct from Pump instruction versions.
All six Burst targets were outside the current prediction extraction scope;
these six are not examples of supported predictions losing a publication race.

During ADR-093 verification on2026-11-12, six separate read-only
`getTransaction(encoding=base64,maxSupportedTransactionVersion=1)` calls through
the existing internally loaded `MONITOR_RPC_URL` recovered these exact original
transactions. The production Entry decoder confirms5v1/1v0 and all six original
identities/slots; all six are `not-direct-target` after the v1 skip is removed.
Bursts1/3/4 have top-level Jupiter calls;Bursts2/6 use
`proVF4pMXVaYqmy4NjniPh4pqKNfMmsihgd4wdkCX3u`;Burst5 uses
`DF1ow4tspfHX9JwWJsAb9epbkA8hmpSEAtxXy1V27QBH`. None directly invokes Pump or
Meteora at the top level. Thus version-v1 support alone cannot make these six
targets eligible under the unchanged direct single-Swap policy. The original
first observed v1 skip remains accurate; an additional call-scope exclusion is
now established,not inferred from version or error names. No historical account
state was fetched and no prediction/replay/execution was performed by this audit.
Evidence is `original-burst-targets-v1-audit.json` in the ADR-093 Shadow run linked
from work-status.md; the original live-run artifacts remain unchanged.

One real Legacy major prediction has an executed counterpart:

```text
db5f55xBmjMCiYsUgqd7YCe8BABFTgEj518Jq1qyJop4ZBbUWLqL2QHyr9dDkHSoP9Hv5LvL1Raww8Yqqke1f39
```

Target slot468182550;immutable cohort slot468182549,version1845,instruction4. Prediction1096bps versus executed1092bps,error4bps. From original Entry receipt:history ready322µs,estimate starts327µs,material estimate357µs,main-loop observation378µs,executed receipt10926µs. Thus raw Entry lead10.926ms and usable main-loop prediction lead**10.548ms**;Monitor rounded lead10ms is a different precision.

This prediction did **not** publish or deliver a predicted Trigger. The same signature later generated an executed Material Event and a `prewarm-current-event-skipped` record332ms after detection. These are separate identities/evidence paths. Logs do not preserve the original predicted route-selection/new-pool-admission decision;do not assert which condition prevented enqueue/publication. No fabricated late state or replay was used. The full predicted-major→Trigger→wallet→broadcast path remains unverified despite the completed exploratory live run.

Exact-window supported numeric comparison exports:363pairs,including that1major pair;absolute errorP50=0/P95=1bps. Estimate-ready leadP50=12.579ms/P95=36.713ms,361positive/2nonpositive. Exact-window unmatched cohort count/coverage cannot be derived from differently bounded periodic counters;unmatched values remain Unknown. Raw Entry lead over259major-event traces(including excluded transactions)P50=13.199ms/P95=40.128ms,is not predicted Trigger lead.

## Data-plane counters and resource limits

Periodic lane window **23:56:02.188–next day00:06:02.187**,599.999seconds,starts55.207seconds before the actual trading window. Counters below are not exact business-window traffic.

| Periodic delta | Value |
| --- | ---: |
| Entry batches / decoded batches |43728 /43728|
| Wire transactions all versions |1472812|
| Legacy /v0 /decoded-and-skipped v1 |304980 /551094 /616738|
| Legacy/v0 traversal /intents |856074 /134069|
| Decode rejection |0|
| Padded batches |4939|
| Unknown state /unsupported-or-failed impact |1062 /2659|
| Non-material /material prediction |447 /1|
| Queue rejection |34|

Exact trading-window logs independently show34intent queue rejections. Whole current-process count236includes202before the trading window. No observed raw Entry queue-full,disconnect,HTTP429 or frame/compression error;these local counts do not prove zero upstream/raw loss. Diagnostic busy admissions60480/export drops0in the periodic diagnostic window;missing per-signature stages remain Unknown.

Unique major-event traces:189v1skipped,23not-direct,20outside intersection,13unsupported extraction,8localALT unavailable,1prediction observed,5incomplete traces,1without exported trace. Do not infer every unsupported instruction is the repaired24-byte layout.

Periodic execution-prewarm counters:719baseline reads,177minimum-slot failures,0classified rate-limit failures;eventRPCfallback0. Background ALT jobs761started/761OK/0failed. Atomic state hits2999/misses1062;history misses960dependencies/83busy/19membership. Impact details1297PumpPool state and1362PumpQuote arithmetic failures;the shared arithmetic class includes quote/slippage guards and does not identify overflow. Four historical views retained at most2890account references. These overlapping counters do not establish a complete total RPC count.

All119sampled trading-window source states were ready;execution READY sampled16..58. Sampled peak RSS:Searcher350.53MiB,Executor16.98MiB,Monitor21.67MiB,proxy979.28MiB;one-core mean CPU24.48%,0.51%,2.38%,20.03%. These are samples,not total memory-budget proofs.

## Completion, artifacts and follow-up

Executor stopped normally byduration-limit. Executor/tee/report-export/completeness/latency-export exits all0. `smoke-report.json` is the client monitor-pending placeholder;the authoritative exact-manifest result is **`smoke-report.monitor.json`**.1169manifest signatures exactly match persisted submission identities. All producer internal sequence ranges have0missing sequences;that does not prove upstream Entry coverage. SQLite quick_check=`ok`.

Owned applications stopped in Executor→Searcher→Monitor order by **2026-11-12 00:07:02.940 Asia/Shanghai**. The manual proxy was left running at that point. On resuming the interrupted reporting turn,all four processes were absent;the agent did not restart them. No new send/account operation was performed during report recovery.

Absolute artifact paths:

- Logs:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/monitor.log`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/searcher.log`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/executor.log`.
- Database:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/monitor.sqlite3`.
- Exact manifest:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/smoke-report.broadcasts.json`.
- Final chain report:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/smoke-report.monitor.json`.
- Wallet receipts:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/account-control-receipts/`.
- Timing/identities:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/latency-report.json`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/burst-pair-comparison.json`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/target-index-supplement.json`.
- Analyses:`/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/final-analysis.json`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/pipeline-analysis.json`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/signature-traces.json`, `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702/final-checks.json`.
- Public launch/config/hash/build evidence and raw/derived window files remain beside these artifacts. Release Monitor text exports use this explicit database and a7day query window;exact600second totals come from the SQLite analysis,not those whole-run text summaries.

Post-run original-target index supplementation completed six bounded read-only getBlock/signatures requests to configured MONITOR_RPC_URL,all six matched. Its initial build accidentally selected a stale Rust1.88serde_json rlib;no requests ran on that failure. The helper was rebuilt from Cargo-reported current1.89artifacts without cleaning caches,upgrading dependencies or changing the tested binaries.

No landed transaction or financial field remains missing in the exact manifest. Primary follow-up evidence is the major prediction that did not become a Trigger,the2full-CU runtime failures,and cold wallet/route timing. No such business fixes are included in this reporting task;noautomatic new run,CU/fee increase,Program change,commit or push.

## Public signature pairs

Indices above are zero-based;slots are not RPCblockHeight. Full pairs are retained for reproducible comparison:

### Burst 1

Target mint:`6mXFCoZ515w37YfmwXGJMPfQfiK5tr9WkihW3oN9pump`. Trigger ID:`7jg6qiuQUHDToTigPnDdr3ozm41Q2VKrvdFCJ2R8jt9y`. End reason:`execution-context-failure`.

Original target,slot468182311,index151:

```text
ke58ibwBmS4toutbPYFmpMKQBcrX5eJtrTLKYrqkhzbzkw79UxhHPYxEEmHvgwaMCeV6qARrqbhDzoY3rhxGR3j
```

First actual submitted transaction,slot468182312,index340:

```text
3rkjUazjhEdXT2BKyYoi5QYmufLJgj77zoyn26yUSzyfMc32MizrLPUaAVqv6UGh3qqbX36ForfxJqGHohQwHYib
```

### Burst 2

Target mint:`DESLa3aGXJqguzTW6QUFGv1k64hSjQHPkrfdT1fypump`. Trigger ID:`91UMe7TrynfyrzTicFSdTZNa7pTRqTjzoSzzqTQHe8LM`. End reason:`timeout`.

Original target,slot468183749,index34:

```text
2vKonLGcvgBJfsUmS7nNQ3kaWG2Q3D8efhRWyG7HrytreVeiXnZ9rkQWXi987SimEWQfdWcs7may6jL9BCdn1aZM
```

First actual submitted transaction,slot468183750,index162:

```text
3VNSMEh4gRGuF7491yRhXKbvUY4nkcaukuLLbyfXkyVM7meoTSTwo6LiMLvZm1aqMVdj1MzyrF5Zxk4XparnuxTM
```

### Burst 3

Target mint:`BLVpn8ofkjnAzpWGaVpspZ5bHTeXDbXFgX4vn3fkpump`. Trigger ID:`DRt53Vp5zDTt61ZGjQvbeB25eWW91bP291gAsa2hc54k`. End reason:`execution-context-failure`.

Original target,slot468183816,index243:

```text
5ckv5SrXs2AipmjUW5EefuytsSxLqcrFQDc6WCf9iMJ683FTi4jXMtByBGhNSByguqMwrRtP6hBhDBBazrvfPHJy
```

First actual submitted transaction,slot468183817,index206:

```text
5dJe4s3i4hmp2qAk9nmFrSBhRtKAQPTLH59HiURQodnuhwByKBCKsKp54BKWN9RSkmqTFyWGiQ64qxnYf97Bbgba
```

### Burst 4

Target mint:`DESLa3aGXJqguzTW6QUFGv1k64hSjQHPkrfdT1fypump`. Trigger ID:`281urgHtP9h6tSBYy13fiEUz8nhxzWgGhmM5jsdNoNAL`. End reason:`timeout`.

Original target,slot468183957,index325:

```text
5K4rgQwwmRmEetRsrUzw6FU6j4BG8uciPVUmCKkxhZmcRCdXsyL5BctXaijXGVu3uiMtTqsNYdoKoSHo3Vmk5ANq
```

First actual submitted transaction,slot468183958,index249:

```text
3gRqayuGBaXWWQB1PTUSwWntaNAvhfS4W9Cx6y1JyhK4hsZVHtjSCViB7YEYHgSAkqyLWGM3iFJCRxyu3yAXcVvW
```

### Burst 5

Target mint:`DESLa3aGXJqguzTW6QUFGv1k64hSjQHPkrfdT1fypump`. Trigger ID:`23TavvnQRnS6SeXkWypLiCsAqVoWBNwUCiu5KAH1Dyw4`. End reason:`execution-context-failure`.

Original target,slot468184084,index142:

```text
5HYYzQFtvLGmQMrELpXkH3NDcV3Cco9c1Fv4W5EfgZFU2FpUqD8bvqXcK4b8S5rEZNPKMhJWdLSLzEKh4MZyw9a2
```

First actual submitted transaction,slot468184086,index326:

```text
3ETAfXeQmKFveuWDJmuXKZYWo7vDthufxRFWgSS2cM6uhHAr7PYLu1kxs1qs3CrTLJcvRVgG7hPuqLaNZAAqs2my
```

### Burst 6

Target mint:`DESLa3aGXJqguzTW6QUFGv1k64hSjQHPkrfdT1fypump`. Trigger ID:`7yQ2xFooa1D6gSBsUQBGW5VR4Yn9WiW1WgmV7SawCF8T`. End reason:`execution-context-failure`.

Original target,slot468184102,index11:

```text
3dNuL6MzESdHsJ4m59N9o37m9VBFJnJrZx5ahsxm1NkDum3D1SxkgPFWeey9xTXGpYkF6gMK3DdP7ycNRWjXsivP
```

First actual submitted transaction,slot468184103,index185:

```text
2h1fSSo8NW5Ec9mqJC5LDQY4XkvaQHV8Sj5oN5mRb21CxDc81GPLchN1zamYLzTq7MVGNG6W9EV2eUVFe2p8crzm
```


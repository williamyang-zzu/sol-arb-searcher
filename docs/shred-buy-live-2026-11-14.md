# New-buy-enabled twenty-minute Smoke — 2026-11-14

Status: trading and arbitrage-result collection completed; separate read-only
account evidence resolves one chain outcome whose native journal recovery remains
pending. This is an explicitly authorized exploratory live test, not a security
audit, profitability guarantee or completed predicted-source acceptance.

## Authorization and actual configuration

Base `909aba8e7c84adaca9dd4596efce069040b320d2`, main, initially clean. User
renewed the prior20-minute real-send/create/guarded-close boundaries, separately
approved new `axiom-pump-buy` early activation after controlled/Shadow comparison,
configured it privately and manually launched Executor. The preceding qualified
prediction→Trigger→client gate was unpassed; live authority did not relabel it.

`shred-early` / material-event, Yellowstone authority and executed fallback,
strict local Searcher and wallet prewarm, AMS regional HTTP SWQoS-only Sender.
Explicit native permissions: `pump-app-sell,axiom-pump-sell,axiom-pump-buy`.
Jupiter early activation is not enabled; diagnostic estimates for it are not
permission to publish predictions. No default or production policy is changed.

Best-direction, dynamic0.005–0.25WSOL; CU350000, price300micro-lamports,
configured tip5000lamports; signer
`DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`. Stop1200seconds or30000
broadcasts; Burst1000ms/50attempts,20ms interval,activation age1000ms.
At most60 NEW target ATA attempts, directory80, idle300s, rent cap0.2SOL,
rolling24h100creations and cumulative maintenance fee cap0.2SOL. Existing
ownership, references, balance, expiry and finality protections remain binding.

No actual .env/signing-wallet inspection, config edit by tooling, source/ABI/
dependency/toolchain change, Program/ALT operation, threshold relaxation,
automatic live restart/window extension, commit or push occurred. Only native
applications internally load their selected configuration. Public wallet-manager
journal metadata is distinct from the private signing wallet.

## Window and exact results

Monitor/Searcher start08:29:01.868UTC. Source/Entry/history/prewarm readiness
passes08:32:24.365UTC after82.4stable seconds. Operator launch is08:33:56UTC
(launcher file has second resolution). Native wallet-ready trading marker is
**08:34:14.437518UTC**, with the1200s deadline **08:54:14.437518UTC**.
Native stop reason is `duration-limit`; cold wallet/source startup is excluded.
Owned apps finish stopping08:54:18.199UTC; user-managed proxy remains running.

| Measure | Exact effective-window result |
|---|---:|
| Material Events |193|
| Outside accepted mint universe |177|
| Searcher strict-local current-event skips |9|
| Trigger published / received |7/7|
| Wallet certificate-missing skips |5, all one Token|
| Burst / participating Tokens |2/2|
| Broadcast / ACK |73/73|
| Success / rollback / expired / unknown |0/73/0/0|
| NoProfitableDirection / QuoteIncomplete / other |43/30/0|

All seven Triggers and both actual Bursts use **executed Yellowstone fallback**.
Seventy-three broadcasts are exact unique signatures from
`smoke-report.broadcasts.json`, not ticks, planned rate or monitor-pending
placeholders. Per-Burst counts43 and30 stay below50. Thirteen ticks skip while
waiting for refreshed execution context after quote failure; no observed Sender
capacity/blockhash skip marker. Nothing establishes sustained50TPS.

All73 have terminal state, decoded details, financial fields and block index.
Unresolved/missing details/missing all-fee metrics/missing indexes are all0.
CU mean80244,P50=58203,P95/max111842,min58201. Native ACK milliseconds
P50=0,P95=1,max2;0 means sub-millisecond or same-resolution timing, not zero
physical RTT. ACK confirms receipt, not chain execution.

Arbitrage transaction fees **0.000372665SOL**, actual chain-paid tip **0SOL**,
gross WSOL delta0 and net after transaction fees/tip **−0.000372665SOL**.
Configured tip is not actual paid tip: these atomic failed transactions roll
back the tip transfer. No positive-profit trade exists in this sample.

## First-transaction timing and identity

Times below are UTC local event emission/Monitor observations, with millisecond
resolution. Same-ms stage differences are below recorded resolution. No exact
chain execution timestamp is available; local terminal observation includes
Monitor collection latency and cannot be called chain-execution latency.

| Burst | Source detection→publish | Receive→first submit | Submit→ACK | Target slot/index → first slot/index |
|---|---:|---:|---:|---|
|1|99ms|0ms|1ms|469266205/127 → 469266206/114|
|2|99ms|1ms|0ms|469266872/82 → 469266873/87|

Block indexes are zero-based, independently matched using selected
`MONITOR_RPC_URL` getBlock/signatures after the run (four unique slots). Both
first transactions land one slot after their target; a slot difference alone is
not a millisecond timestamp. All raw stage values are retained in latency-report
and final-analysis; target/own signature pairs are:

Burst1:
- Target: `2cWCdTneNbGY6Qwok3fCtMsem92tho5vzEUBfG4YEryjBYbpozvL7MS94889kGN8op9t1mWjo6JmuuymQ9f77erq`.
- First: `58B24rXYyFHCR1y8TBXRYrWiWK3uhv1NyqUSuVF6E8AVdkFhiPzskqdEQCPuSpTqYrwpzhyPtTmu81PubRd2xCs4`.
- Detected 2026-11-14T08:47:31.985+00:00; published/received/Burst 2026-11-14T08:47:32.084+00:00; first submit 2026-11-14T08:47:32.084+00:00; ACK 2026-11-14T08:47:32.085+00:00.
- Source observation→submit 99ms; submit→first local terminal observation 956ms, not exact execution time.
- Entry trace version `v0`; Entry→executed-material 5.469ms. Last extraction disposition: `no-supported-target-program`. Both entries were seen; no numeric Shred prediction/Trigger exists for these targets.

Burst2:
- Target: `2XLPKLf9Ei6EAbUd6YX9mBqEyBgFbeBZ85EXA3SE3DTWmkQ1aZxYaT13XN1RfQ9eWNj8AqUGikQc4EAmcY5FTR9a`.
- First: `kfzPigWpbLPSyJuFHNXt1GREoKJJo4eeumA2gouvV9JYqoKRRSB1pYjKaDb1VPfkPwUyhX4smsTSo1B9znWWafP`.
- Detected 2026-11-14T08:49:55.766+00:00; published/received/Burst 2026-11-14T08:49:55.865+00:00; first submit 2026-11-14T08:49:55.866+00:00; ACK 2026-11-14T08:49:55.866+00:00.
- Source observation→submit 100ms; submit→first local terminal observation 906ms, not exact execution time.
- Entry trace version `v1`; Entry→executed-material 11.272ms. Last extraction disposition: `extract-unsupported`. Both entries were seen; no numeric Shred prediction/Trigger exists for these targets.

### Post-run original-input attribution

Two bounded read-only SEARCHER_RPC_URL getTransaction queries were replayed with
the freshly built repository `shred-event-audit`, using current production
Legacy/v0/v1 wire/extraction. No current account/cohort query, wallet access,
send, new adapter or policy change. Original signature/slot/loaded keys validate.

- Burst1 outer instruction is pinned Jupiter `route_v2`,49bytes/53accounts.
  Its plan does not pass the current supported-plan prefilter; no prediction
  cohort is read. Complete user-provided original input, decoded against the
  hash-matched pinned Jupiter IDL, establishes5WSOL nominal input,10bps platform
  fee and two parallel0→2 route steps:PumpSwapBuyV4 9419bps and
  MeteoraDlmmSwapV2 581bps. Current code requires zero platform fee and exactly
  one route step,so adding jupiter-pump-v2 to an allowlist alone cannot admit it.
  The full input proves split routing,not a serial multi-hop chain. Entry→wire decode0.542ms,
  prefilter reject0.782ms, executed-material record5.469ms after Entry ingress.
- Burst2 contains a direct24-byte Pump instruction that individually decodes and
  matches the observed pool, plus a preceding7-byte instruction to
  `Stbot61LkCD5HE4p1TDtYRt9bzkjX81pKrshZz4Awny`. This extra program is outside
  the current benign/attributed set, so whole-transaction extraction rejects.
  Full original executed metadata shows this particular Stbot instruction only
  creates a165-byte temporary WSOL account with seed and initializes it through
  the legacy Token program. Pump `sell` is a separate outer call,index3; it is
  not nested inside Stbot. Its24-byte direct input is supported,22788614240775
  raw base units,minimum quote2393553212lamports. Actual observed seller output
  is4634576070WSOL-lamports. Later Token close returns the temporary account's
  funds. This specific post-execution behavior does not prove all Stbot branches
  safe before execution; no blanket benign permission follows from it.
  Its effect cannot be ignored merely because the Pump instruction is supported.
  V1 wire decoding succeeds; the V1 leave-one-out mutation probe is unrun.
  Entry→wire decode0.187ms, keys ready0.347ms, extraction reject0.362ms,
  executed-material record11.272ms after Entry ingress.

Neither is an `axiom-pump-buy` input. These two original inputs stop before
impact estimation; their new-profile allowlist cannot supply missing route or
auxiliary-program semantics. Exact evidence is retained in
`two-burst-input-audit-requests.json`, `two-burst-input-audit.jsonl`, and
`two-burst-input-audit.log`. Execution loaded keys are retrospective diagnostic
evidence only, never proof of the original local ALT/cache or pre-Entry state.

## Shred estimates, loss and source evidence

Exact recorded numeric predictions1282:1103successful counterparts,179known
failed targets,0unmatched within this retained identity set. All1282 evidence
cohorts are strictly prior-slot/versioned. No prediction passes the existing
combined movement/amount policy. Among1103matches, movement agrees1092, with
predicted-minus-executed difference range−2..+4bps. Missing broader diagnostic
evidence is Unknown, not an unsuccessful or zero-valued transaction.

Local receipt lead P50/P95=10.403/28.146ms, range−9.434..101.724ms;
estimate-ready9.384/26.979ms, range−10.495..100.606ms. Negative values mean
the local Entry/estimate arrived later than its executed counterpart. These are
reception comparisons, not precise chain-execution times or guaranteed lead.

New `axiom-pump-buy` bounded trace:14recognized,11outside intersection,
3prediction starts,2history-unavailable,1numeric estimate. That one matches
successful execution; predicted/executed movement both0bps, receipt lead20.704ms
and estimate-ready18.981ms. No qualifying new-buy major event, predicted Trigger
or client activation. New-buy real activation gate therefore remains OPEN.

Periodic counter window differs from exact event bounds:39104Entry batches,
1255095transactions (385660Legacy/468040v0/401395v1),132778supported intents,
5658unknown state,8unknown impact,1339non-material estimates,0predicted material.
No decode-rejected batch in that sampled interval. Exact effective-window logs
contain86intent queue rejects; whole lifecycle101 includes startup. No visible
raw Entry queue-full,429,reconnect or compression/frame marker is not a
zero-loss guarantee. Diagnostic contention51107,export drops0, and per-profile
capture budgets make detailed stage coverage bounded.

Sampled event RPC fallbacks0; background baseline reads1405 with301minimum-slot
failures remain distinct. All240source-ready samples true; Searcher READY29–63.
Wallet READY transiently reaches0 during maintenance and later recovers; native
last diagnostic59, while older sampler field58 has a different timestamp. Five
cold ingress skips retain certificate-missing; aggregate READY does not prove
those exact five target certificates. No target-specific defect/root cause is
inferred solely from that count.

| Process | Peak sampled RSS MiB | Mean CPU, one core=100% |
|---|---:|---:|
|monitor|14.05|1.32%|
|searcher|330.98|24.32%|
|executor-client|16.20|0.30%|
|proxy|888.64|11.25%|

## Account operations: receipts and pending recovery

Native durable receipts contain24successful creates and17successful closes,
fees205000lamports. Shutdown preserves one pending Create instead of declaring
it failed or blindly resending. Read-only post-run `EXECUTOR_RPC_URL` status/
getTransaction evidence independently proves it finalized successfully:

`TH6sDtS8oYWW4jkXej8Q16RuKt9Vyq1TDrBW2PanPXk7WBuqd1N4McC4QFi6dCN6oFz3h58UsCb81tvM6ecqdgS`
(slot469268058),fee5000lamports,ATA pre/post balance0→1513840.

Combined identified chain evidence: **25creates,17closes**, maintenance fees
**0.000210000SOL**, rent paid **0.037820600SOL**, rent returned
**0.025709880SOL**, net additional rent locked **0.012110720SOL**. Rent is a
refundable account deposit, not arbitrage transaction fee or profit. Combined
known non-rent transaction fees, including arbitrage and maintenance, are
**0.000582665SOL**. Do not add the pending operation twice.

The native journal still has that pending record; its hash is unchanged by the
read-only query. No manual deletion, ownership promotion, receipt fabrication,
fee reservation release or Executor restart was performed. Its native27creation
reservations are attempts/budget charges, not27successful ATA creates. Journal
recovery remains for the ordinary guarded recovery path; chain outcome is known
while native receipt/journal persistence is incomplete. `final-analysis.json`
preserves that native state; `account-chain-reconciliation.json` adds independent
chain evidence without rewriting it.

For another bounded read-only check, reuse the archived current-Release-linked
`verification/pending-account-query` with the same public
`pending-account-operation-input.json` and a **new** output file. It internally
loads only selected EXECUTOR_RPC_URL,issues two read calls,never opens a signer,
sends,or changes the journal. A later live/account run needs fresh authorization.

Only if a fresh read-only result is needed:

```bash
bash /root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/recheck-pending-account.sh
```


## Verification and artifacts

Actual Rust/Cargo1.89.0; all three latest Linux Release builds pass locked/offline.
Four isolated Bash launcher scenarios and shell syntax pass. No Rust production
code changed, so full workspace regression was not repeated for this run; prior
576pass/3ignored plus final9adapter/13same-transaction tests belong to preceding
branch acceptance, not a newly run suite. The zsh fixture remains unrun because
zsh is unavailable; no installation attempted. One temporary pending-query
helper first failed to link a cached duplicate Pubkey type; final helper uses
client-inferred types and builds/runs. That is not a production build failure.

Client,tee,Release report export,report completeness and latency export exits0.
SQLite quick_check ok; no internal Monitor producer-sequence gaps. Source and
all three Release fingerprints agree; seven pinned deployment header fences
match before/after. Header checks are not continuous upgrade monitoring. Owned
Executor/Searcher/Monitor and finite report observer have exited; proxy retained.
Runtime data are outside Git. Only this report,work-status and the integration
pointer are updated; no commit or push.

Run directory: `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2`.

| Artifact | Relative path |
|---|---|
| Final combined summary |`final-summary.json`|
| Exact submitted signatures |`smoke-report.broadcasts.json`|
| Native client / final Monitor result |`smoke-report.json`, `smoke-report.monitor.json`|
| Database |`monitor.sqlite3`|
| Logs |`executor.log`, `searcher.log`, `monitor.log`|
| Exact-window operational analysis |`final-analysis.json`, `impact-acceptance-analysis.json`|
| Burst identities, positions and timings |`burst-pair-indexes.json`, `latency-report.json`|
| Profile/trace and rejected client targets |`router-profile-analysis.json`, `wallet-ingress-rejections.json`|
| Account receipts plus final chain supplement |`account-chain-reconciliation.json`, `pending-account-chain.json`|
| Setup,exit,fences,build/helpers |`preparation.json`, `stopped.json`, `deployment-before.json`, `deployment-after.json`, `verification/`|

Absolute primary paths:

- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/executor.log`.
- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/searcher.log`.
- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/monitor.log`.
- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/monitor.sqlite3`.
- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/smoke-report.broadcasts.json`.
- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/smoke-report.monitor.json`.
- `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2/final-summary.json`.

Remaining: predicted-source real activation is unverified; unknown input/state
coverage and queue rejection remain; five target certificate misses are retained
for read-only diagnosis. QuoteIncomplete is an observed on-chain result, not
permission to enlarge Bin windows or change Program behavior. This exact live
authorization has ended and does not authorize another run.

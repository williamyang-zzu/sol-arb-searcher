# Entry impact-admission acceptance — 2026-11-13

ADR-096 replaces amount-only Entry admission with a complete local single-pool
movement estimate and an inherited amount floor. Yellowstone executed admission,
Program/ABI, fees and scheduling limits remain unchanged. This record covers
local/loopback checks and bounded real-provider no-send verification; it is not
a live trading result or a profitability/security guarantee.

## Revision and offline evidence

Base HEAD `48ad70de574a153a8995a86c9b9e8ff1a76f6c54` was clean before the approved
changes. Tests use the working source changes, not an old HEAD-only binary.
Each real run pins Rust/proto/manifest/lock/IDL/example configuration source
hashes and the SHA256 of all three newly built Linux Release binaries in
`verified-hashes.json`. No dependency, toolchain, lock, IDL or Program change.
Project-selected Rust/Cargo1.89.0,547workspace tests passed,0failed;3external
Surfpool scenarios remain explicitly ignored/not run. Strict locked/offline
workspace/all-target Clippy,format check and all three locked/offline Release
builds passed. The existing Monitor4000-attempt stress regression completed.
Initial sandbox socket denials were failures,then resolved by the authorized
loopback-enabled rerun;they are not silently counted as passes.

Regression coverage includes direct/known-router protocol arithmetic,router
output limits and unsupported output fees,zero movement,amount and movement
admission,sub-old-floor strong movement,cold/stale/same-slot/late acquisition,
Legacy/v0/v1 normalization,no event-time RPC,executed fallback after a rejected
prediction,existing bps preemption,and cross-source dedup. No arbitrary CPI,
protocol-v2,full local SVM or cross-market quote engine is added.

## Runtime boundary

The operator started the separately pinned native LocalShred proxy. Its checkout,
binary,Entry loopback reachability,existing access guard and NTP were verified.
No proxy key or application .env content was read by tooling. A native helper
uses application configuration loading internally,without opening the signing
wallet or querying RPC,and emits only the public policy/permission boundary.
Both Entry thresholds are explicitly aligned to the native executed policy for
these runs;the actual private .env is not modified. Private legacy explicit
Entry overrides still require operator migration before a future deployment.

Monitor/Searcher start in that order. Shadow has no Executor. Early uses only
Simulate with `EXECUTOR_SEND_ENABLED=false`,ATA preparation/create/close all
independently false and zero operation budgets. The deadline observer starts
its effective window after source/route/history stability,and additionally
requires a verified Simulate boundary and at least one local wallet READY
snapshot for Early. Cold startup is excluded. No threshold is lowered and no
window is extended to obtain samples. Owned processes stop in reverse order;
the manually managed proxy is left running.

## Shadow — completed

Run:
`/root/mev/arb-runtime/runs/shred-impact-shadow-10m-20261113T074924Z-7de816`.
Effective window15:52:30.093–16:02:31.180 Asia/Shanghai,601.1seconds including
one bounded observer sampling interval.121/121samples Synced/source-ready,
READY scopes11–53. Monitor/Searcher stopped at16:02:31.382;no Executor started.

| Exact journal window | Count |
| --- | ---: |
| Positive-amount complete predictions |135|
| Zero-movement observations |22|
| Both admission checks pass |1|
| Amount passes but movement fails |101|
| Matched successful target executions |132|
| Known failed targets |3|
| Unmatched/Unknown target outcomes |0|
| Strictly prior-slot version proofs |135|
| Exact movement matches |122/132|

The other10matched movements differ by−8…+1bps. All132known matches agree on
pass/fail classification under this run's policy. Estimated output amount can
differ from executed output when intervening state changes;the signed amount
residual is retained in the runtime JSON,not relabelled nominal or forced to0.
The one admitted estimate matches executed movement and amount exactly. It is
observed in Shadow without predicted Trigger activation. Estimates span Pump
buy/sell42/82 and DLMM buy/sell6/5;this is not a per-router/version acceptance
claim. The qualifying sample is Legacy,target signature
`uAPEDSoy6gRPjBgcmNg9yxgKhxQXq1xQP13EydVmiTiV2V5tC7ujWR655kUQrQr3GLx2WfH7pZ6QHibwdXZvkz4`,
target slot468849585,baseline slot468849584/version483. The bounded trace has
Entry receipt0,decode246µs,history-ready612µs,estimate-start626µs,
impact-estimated670µs,Shadow-only decision773µs and executed receipt7594µs.
Predicted/executed movement is2077bps;receipt/estimate-ready lead7.594/6.927ms.
Chain transaction index and exact execution timestamp were not queried.

For132journal matches,local Entry receipt lead P50/P95 is13.120/29.439ms;
estimate-ready lead12.151/28.696ms. Minimum leads−0.222/−1.022ms show that Entry
is not universally earlier. An independent broader diagnostic ledger has137
comparisons/127exact movements;its window/coverage is separate and not added to
the journal denominator. Neither measurement is an exact chain execution time.

The separately recorded periodic counter interval is about600seconds:
22683Entry batches,759932transactions(211249Legacy/238743v0/309940v1),89011
supported intents,24routed intents,0decode rejection,325unknown state,
411unknown impact,141non-material and1material estimate. These totals are
not the exact journal-window counts. Of411impact failures,401are PumpQuote
arithmetic/slippage guards,8PumpPool state guards,1MeteoraQuote arithmetic and
1unsupported Evidence;no amount-only rescue occurs.

Event RPC fallbacks0;instrumented background baseline-read admissions1013,
including112minimum-slot failures;ALT background starts/completions684/684.
These classes are not a total of every RPC request(source head/recovery etc.).
No explicit429,frame error,Entry/primary/prewarm disconnect or raw-Entry-full
log appears in the exact window.192intent queue-drop logs and38131diagnostic
try-lock misses prevent any zero-loss/complete-trace claim. A zero Monitor or
raw-queue counter alone is not evidence of losslessness.

Searcher peak sampled RSS338.8MiB,mean19.0%of one CPU core;Monitor9.7MiB/1.1%,
proxy873.8MiB/11.8%. These process measurements are not allocator/payload caps
or a controlled benchmark against the preceding strategy.

SQLite quick_check is ok,source and all3binary hashes match,0broadcast events.
Evidence:`monitor.sqlite3`,`searcher.log`,`monitor.log`,`resources.jsonl`,
`native-config-preflight.json`,`entry-policy.sh`,`preparation.json`,
`window-start.json`,`observation-ended.json`,`stopped.json`,
`impact-acceptance-analysis.json`,`impact-observations.json`,
`impact-correlations.json`,`eligible-impacts.json`,`supported-comparisons.json`,
and `verification/` beneath this run directory. The runtime analyzer's initial
JSON encoding error on public binary journal IDs was fixed and export rerun;
application ingestion and the fixed observation deadline were unaffected.

## Early simulation — delivery verified, complete client path not passed

Run:
`/root/mev/arb-runtime/runs/shred-impact-early-sim-10m-20261113T075225Z-61050e`.
Monitor/Searcher started16:03:00.819 Asia/Shanghai;the disabled client started
16:05:06.042. Effective window16:05:41.055–16:15:41.310,600.3seconds after source/
route/history stability and finite wallet READY.121/121samples Synced/source-ready,
READY scopes18–60. All3owned processes stopped16:15:41.712,client exit0.

151positive-amount predictions:147successful-target matches,4known failed targets,
0unmatched Unknown,151strictly-prior proofs.133/147movements match exactly;the
other14differ by−10…+2bps. All147known matches agree on admission classification.
12zero movements remain valid observations.111amount-floor passes fail movement;
one of these also exceeds the old5SOLamount gate,providing a real weak-impact
rejection sample.1estimate passes both checks. Journal receipt lead P50/P95
11.628/29.816ms;estimate-ready lead10.720/28.814ms. Broader diagnostic comparisons
148/133exact are a separate population,not added to journal totals.

14Triggers publish and arrive(1predicted movement/13executed fallback);0Bursts,
0builds,0simulations,0broadcasts. All14client ingress misses are the typed
`entry-not-admitted`,with14wallet-prewarm-not-ready journal records. One additional
Searcher pending event expires before publication;it is not a client RPC failure.

The admitted prediction is a sell of
`BYeDusCxeuzfZeBy8n6EVeH9yhYcVCn8xMfiGMakpump` in Pump pool
`ESo43bvaH5JJcFh2RhvCB1MaRhVotcRFNzoyTmZwrWGy`,target signature
`bhKErPQzQms4D23UJkubq8zYSpX1b7qmwY2go2U96K19i3HML67igfUJbZMV14zjFsBbTLCQaDAhcUWHGZUxWkp`,
slot468854959,baseline468854958/version2452. Predicted and executed movement
both1224bps;quote amount both3568516823lamports,below the old5SOLgate.
Receipt lead10.599ms,estimate-ready lead9.807ms. No exact absolute Entry receipt
wall time or chain execution timestamp is inferred from these monotonic leads.

| Journal emission,Asia/Shanghai | Time |
| --- | --- |
| Prediction observed |16:11:52.608|
| Local route selected / Trigger published |16:11:52.609|
| Client received / wallet readiness rejected |16:11:52.610|
| Executed comparison emitted |16:11:52.618|
| First build / simulation / chain inclusion |Unknown/not performed|

Journal emission is distinct from raw transport receipt. The bounded signature
trace for this target was unavailable;do not fabricate the missing decode/cohort
stage timestamps. Runtime `qualified_predicted_chains` retains the exact join.
After predicted publication,the later executed evidence did not publish a second
Trigger for this target. No current event was rescued by background account work.

### Actual client blocker and public follow-up

The wallet directory is full at the existing hard80limit:62Managed,
15LegacyUnverified and3External records. Last diagnostic has42required targets,
20not admitted,80current certificates. READY80is not proof that the triggering
target belongs to those80. Capacity-deferred42419counts repeated admission
attempts,not RPC calls or distinct targets. Managed/unknown-ownership descriptors
cannot simply be deleted to make room. No capacity/budget/admission change is
included in this Shred upgrade.

A separately built existing `wallet-public-audit` Release example performed6
read-only calls through configured EXECUTOR_RPC_URL,using the public signer
previously supplied by the operator;no signing-wallet/journal file was loaded.
Atcontext468856897,the target mint is supported,shared WSOL is valid,the target
ATA is absent and cashback is not required. This is a current public-account
check,not a retroactive proof of historical wallet readiness. Evidence under
`wallet-public-audit/`:public input/provenance,current prerequisites,RPC responses,
redacted log and exit/hash record. Fee/rent estimates in that report are unsigned
read-only estimates,not spending or account-operation authorization.

Consequently,complete predicted Trigger→wallet READY→build→simulation acceptance
remains OPEN. This does not invalidate the now-observed impact admission/local
materialization/IPC delivery. A future round must resolve bounded wallet catalog
capacity and independently authorized account preparation,or obtain a qualified
independent event with already-ready existing accounts. Do not replay this old
event,raise capacity implicitly,delete ownership records,enable creation/closing,
or declare a successful simulation that never occurred.

### Operational bounds

The separate~600second lane counter interval records21457Entry batches,
737965transactions(214215Legacy/226359v0/297426v1),78194supported intents,
12routed intents,0decode rejection,326unknown state,3unknown impact,
146non-material/1material estimate. Exact-window intent-drop logs156versus
periodic queue_dropped delta110 reflect different logged intervals;neither is
zero. Diagnostic try-lock misses32491 also limit trace coverage. No explicit
429,frame/compression error,raw-Entry-full or transport reconnect is observed
inside the exact window;this does not prove zero network/diagnostic loss.

Event RPC fallbacks0;background baseline admissions981/minimum-slot failures121,
ALT starts/completions726/726. Wallet total query admissions463/0RPCerrors,
0creations/0closures/no pending operation. Existing cumulative maintenance
310000lamports and retained rent116514880are historical catalog figures,not
this run's spending. Searcher peak sampled RSS166.1MiB/mean19.4%one core;
client15.4MiB/0.3%,Monitor9.9MiB/1.1%,proxy864.8MiB/11.0%.

SQLite quick_check ok,all3binary/source fingerprints match at analysis capture,
verified client permission boundary and0broadcast events. Same evidence filenames
as Shadow;additionally `executor.log`,`executor-exit.json`,
`client-started.json`,`wallet-public-audit/`. No ATA/account/SOL action or live
Smoke is authorized or performed by this round.

## Final evidence and remaining scope

All measured Rust/proto/manifest/lock/IDL source and Release fingerprints remain
unchanged. After both runs,the public .env.example receives comment-only wording
clarifications for the new impact policy;its active assignments are unchanged.
The measured example is archived as `verification/env-example-tested.txt` and
`post-acceptance-documentation.json` records before/after hashes and unchanged
Release hashes. No actual .env is edited. Existing runtime launchers retain their
original fingerprints and must not be silently reused as new run authorization.

The local supported-router/Legacy/v0/v1 regressions passed;the real qualifying
Shadow sample is Legacy. Do not infer real routed/v1 qualified activation or
all-protocol/mode coverage from the wire counters. Nonzero router output fees,
unsupported CPI/protocol-v2/multi-Swap targets remain Unknown/executed fallback.
The3external Surfpool scenarios and actual new-policy broadcast/landing/profit
remain unrun. Raw queue/diagnostic loss and the wallet blocker are explicit.
There is no threshold reduction,extra observation restart,Program upgrade or
commit/push. Implementation is complete;whole-client simulation remains unpassed.

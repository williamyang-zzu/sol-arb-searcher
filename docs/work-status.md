# Current work status

## Atomic arbitrage research backlog recorded — complete 2026-11-23

User requested an English reference for three possible future directions:
cross-quote triangular arbitrage, LST protocol conversion versus DEX arbitrage,
and order-book taker versus AMM arbitrage. Recorded concepts, illustrative loops,
integration boundaries, unresolved questions and staged acceptance requirements
in [the research backlog](atomic-arbitrage-research-backlog.md), linked from
README. These are deferred research ideas, not accepted architecture changes,
verified profitable strategies or implementation/deployment authorization.
Current pinned two-leg execution cannot enable them through configuration.
Documentation only; no runtime/code/config/ABI/dependency change, service start,
RPC query, wallet access, transaction, account operation or commit/push.

## November22 profitable sample retained in Executor milestones — complete 2026-11-22

User explicitly requested recording the current successful arbitrage in sibling
Executor. Base54e6ec2f5d4e020dd8bd8c08127a06f9b8659cb5, initially clean. Only its
docs/mainnet-milestones.md and existing mainnet-execution-milestones.json changed:
14success samples now; original13/rollback/top-level metadata preserved. Two
native read-only MONITOR_RPC_URL queries (finalized transaction and block
signatures) confirm3HwUUZj6…Ko2iyquD, slot472484050/index198,241346CU,actual
input33432734,expected output33464451,gross31717/fee5105/paidtip5000/net21612.
DynamicAmountSelected: Meteora→Pump,visitedBins2/boundaryCandidates1/interior0/
earlyStopfalse, non-upper-bound selection. Trader targetToken0→0; native payer
debit10105 equals fee+tip. No full historical prestate; not bank replay.

Auxiliary offline14sample arithmetic+10dynamic-event layout checks and diff check
pass. Original npm TypeScript suite NOT RUN: Node22/npm10/node_modules absent;
no installation. Milestone distinguishes this individual net21612 from the
whole-run arbitrage net−4690303 and excludes unknown ATA maintenance cashflows.
Only public execution facts; no trigger/impact/private strategy copied. No
Program/ABI/dependency/config/wallet/sign/send/account action or commit/push.
Evidence: run/ys-wallet-live-20m-20261122T083838Z-93cd5a/
executor-milestone-20261122/{provenance,offline-validation}.json.
[Executor milestone](../../sol-arb-executor/docs/mainnet-milestones.md).

## Yellowstone twenty-minute Smoke — complete 2026-11-22

Operator manually launched the authorized1200second Yellowstone run. Base main
e96d0c2bd9d71cb6e736b04e65c4d2c297e25af9; only the known earlier no-trade
preparation record modified initially, retained. Production source unchanged.
Actual Rust/Cargo1.89.0, three locked/offline Release rebuilds,13Executor binary
tests,fmt and runtime-script syntax pass; full workspace/strict Clippy/Surfpool
NOT RERUN. Same policy fingerprint/envelope as November21: strict local pool/
wallet prewarm,AMS HTTP SWQoS-only,best-direction/dynamic0.005–0.25WSOL,
CU350000/price300micro-lamports/tip5000,Burst5s/250attempts/20ms,activation1000ms,
total30000,NEW ATAattempt100,catalog80,idle300s,create/guarded-close,rent0.2SOL,
rolling24h100/cumulative maintenance0.2SOL. Existing state/fund history retained.

Monitor/Searcher started16:39:26Asia/Shanghai. First manual preflight16:43:38
rejected after a primary disconnect16:43:09.940735, recovery16:43:10.791073
reset stability to12.4seconds; no Executor or spending on that failed attempt.
Recovered stability73.5seconds verified16:44:39. Operator launched16:45:52;
wallet startup24102ms excluded. Native effective16:46:16.268419–17:06:16.268419,
exact1200seconds,duration-limit,no extension/retry. No Shred dependency/acceptance.

414Material Events,33Triggers,5Bursts,3Tokens; all normal Yellowstone executed.
23Triggers rejectwallet-prewarm-not-ready,5same-target Active handling (native
3context-refresh/2ignore logs, no restart/extension; two same-ms logs not uniquely
mapped).924broadcasts/unique signatures/allACK:1success,923rollback
(889NoProfitableDirection/34QuoteIncomplete),0expired/unknown. All terminal,
details,financial,index complete. Gross31717/fee4717020/paidtip5000/net
-4690303lamports = -0.004690303SOL. ATA maintenance actual cashfees/rent Unknown
and excluded. Success: Burst5broadcast189,3HwUUZj6…Ko2iyquD,
slot472484050/index198,CU241346,individual net21612lamports. Not whole-run profit.

202context-wait tick skips,allBurst3;capacity/blockhash0. Detect→firstsubmit
288/285/219/367/66ms,submit→ACK0/0/0/1/1ms,slotdelta2/2/1/2/1. Local event
milliseconds are not exact execution times or physical zero latency.
Wallet40samples READY55–57,nozero;40sampled control_pending=true,confirmed
create/close0/0,maintenance lifecycle NOT positively accepted. Global nonzero
READY does not cover each target. PoolREADY40–60;sampled eventRPCfallback0,
background838baseline reads/180minslot/0rate-limit. Source240/240ready samples,
no effective-window disconnect/HTTP429/frame/panic observed; pre-run disconnect
recorded separately. Counters are sampled,not exact whole-window RPC totals.

Six reviewed deployment headers matchpre/manual/post (postcontext472484432),
including Pump471854493/Fee471854409. Fresh current Executor code-prefix hash
matches locked artifact plus zero suffix. Prior62Pump/Fee controls NOT RERUN;
headers are not whole-ABI or continuous-upgrade proof. ReleaseMonitor exact
manifest complete,4wrapper exitcodes0,SQLiteOK,producer sequence gaps0,
source/Release hashes unchanged. Owned apps reverse-stopped17:06:17.112142,
hostPIDs confirmed dead17:06:59;no proxy/systemd/Program/source/config/lock change,
install,commit/push or siblingExecutor edit. Logs/DB/manifests all retained.
No pending arbitrage result backfill. Follow-up: wallet maintenance pending and
23missing target proofs,quote-failure context waits,maintenance cash receipts,
detection→publication substages. No guard or policy changed to force coverage.
Run:/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a.
[Parameters,five signature/slot/index pairs,timing,success,costs and evidence](yellowstone-live-20m-2026-11-22.md).

## Yellowstone twenty-minute Smoke — preparation expired, no trading 2026-11-22

User requested the same envelope as November21. Base main
e96d0c2bd9d71cb6e736b04e65c4d2c297e25af9, initially clean; production sources
unchanged from the prior run. New isolated run:
`/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T042137Z-ebe306`.
Native Rust/Cargo1.89.0 verified; all three Release binaries rebuilt using
`--locked --offline`. Executor binary13tests and formatting pass. Full workspace,
strict Clippy and external Surfpool NOT RERUN; no production code changed.

Explicit Yellowstone/material-event, strict local pool/wallet prewarm, official
AMS HTTP SWQoS-only, best-direction/dynamic0.005–0.25WSOL, CU350000/price300
micro-lamports/tip5000. Effective trading1200seconds; Burst5s/250attempts/20ms,
activation1000ms, total30000, NEW target ATA attempts100. Catalog80/idle300s,
create/guarded-close authorized only in operator-launched Executor; rent0.2SOL,
rolling24h100 creations/cumulative maintenance0.2SOL. Existing state and fund
history retained; configuration policy fingerprint equals November21.

No conflicting apps/50171 listener at startup; systemd units inactive and clock
synchronized. Only configuration file existence/type/permissions checked by the
agent; native helpers internally parse configuration without printing secrets.
Six current deployment headers match November21 reviewed versions, including
Pump471854493/Fee471854409. Fresh Executor code prefix matches the locked
artifact with zero remainder. These are bounded read-only probes, not continuous
upgrade monitoring, a fresh Pump execution comparison or full ABI proof.

Monitor socket/database ready, then Searcher started12:24:53Asia/Shanghai.
At12:27:54.580775Asia/Shanghai: Synced/source ready, pool READY27/healthy,
stable61.2seconds with recent progress. Real Executor NOT STARTED; no transaction
or account operation performed during preparation. Manual launcher uses current
Release binaries, live tee logs, repeated fail-closed checks, one-use marker,
exact native broadcast manifest, Release Monitor export with300second deadline,
and owned-process reverse shutdown. No LocalShred dependency in this run.

Evidence: `build-proof.json`, `offline-checks.json`, `native-preflight.json`,
`policy-comparison.json`, `deployment-before.json`,
`executor-artifact-verification.json`, `apps-started.json`, `readiness.json` in
the run directory. Trading results remain NOT RUN until operator launch.
Prior wallet READY continuity, context-refresh tick skips and unknown maintenance
cash ledger remain follow-up items; no guards or strategy changed to pass them.
Operator did not launch Executor before the observer's900second startup wait
expired. At12:39:53.470046Asia/Shanghai the observer ended with
`startup-readiness-timeout`; this is the manual-launch wait limit, not a source
readiness failure (last sample Synced/source ready/pool READY59). Monitor and
Searcher stopped by12:39:53.871333. At16:36:36Asia/Shanghai a host PID check
confirmed both apps and observer dead, no Executor PID or launch marker.
Trading window never started; no send/create/close occurred. Evidence:
`observation-ended.json` and `stopped.json`. Retain this run; its old readiness
is no longer valid. Next requires fresh preparation/readiness before a manual
Executor launch. No automatic extension/retry, commit/push or systemd use.

## November21 profitable sample retained in Executor milestones — complete 2026-11-21

User explicitly requested recording current5pqaVzMk…XX3JDkD in sibling Executor.
Executor base02f3c038c514c5ca00fb57faf9b9662c55f36bf7,initially clean. Only
its docs/mainnet-milestones.md and existing mainnet-execution-milestones.json
changed:13success samples now,old12/rollback unchanged. Saved finalized original
and full block reused,0newRPC. Program/event/public balances/tip/index checked:
slot472099275/index263,332567CU,250000000input,2411939gross/5105fee/5000tip/
2401834net;targetToken0→0,WSOL266246747→268658686,nativepayerdebit10105.
DynamicAmountSelected7visitedBins/5boundaryCandidates/0interior/earlyStopfalse;
no full historical prestate,not deterministic bank replay or whole-run profit.
Execution-only milestone omits trigger signatures/private strategy;detailed
source/impact attribution stays in Searcher report. Auxiliary offline13sample
arithmetic+9event checks and diff check pass. Existing npm TypeScript suite NOT
RUN:Node22/npm10/node_modules unavailable;no installation or false pass claim.
No Program/ABI/dependency/config/wallet/send/account action,commit/push.
Evidence:run/ys-wallet-live-20m-20261121T094829Z-135c76/
executor-milestone-20261121/{provenance,offline-validation}.json.
[Executor milestone](../../sol-arb-executor/docs/mainnet-milestones.md).

## Yellowstone twenty-minute Smoke — complete 2026-11-21

Operator manually launched the authorized1200second Yellowstone run. Base main
b365f356484b0f9d69775688576cd3a96bc58560,initially clean. Prior envelope retained:
strict local pool/wallet prewarm,AMSHTTP SWQoS-only,best-direction/dynamic
0.005–0.25WSOL,CU350000/price300micro-lamports/tip5000,Burst5s/250attempts/20ms,
activation1000ms,total30000,newATAattempt100,catalog80,idle300s,create/guarded-close,
rent0.2SOL/rolling24h100/cumulative maintenance0.2SOL. Effective18:02:35.952007–
18:22:35.952007Asia/Shanghai,exact1200seconds,duration-limit,startup excluded,
no extension/restart. Trigger strategy fingerprint equals prior run.

257Material Events,10Triggers,3Bursts,3Tokens;all normal Yellowstone executed,
noEntry/Shred acceptance.5Triggers rejectwallet-prewarm-not-ready;2same-target
Triggers refresh firstActive context without restart/extension.470broadcasts/
unique signatures/allACK:1success,469rollback(443NoProfitableDirection,
26QuoteIncomplete),0expired/unknown. Terminal/details/financial/index complete.
Gross2411939/fee2399350/paidtip5000/net7589lamports=0.000007589SOL.
ATA maintenance actual cashfees/rent remainUnknown and excluded,so not overall
funded-run profitability proof. SuccessfulBurst1attempt62:5pqaVzMk…XX3JDkD,
slot472099275/index263,CU332567,individual net2401834lamports.
217context-refresh tick skips(allBurst3),capacity/blockhash0;configured50TPS
is not achieved-throughput proof. Three detect→firstsubmit436/105/114ms,
firstsubmit→ACK1/1/1ms,slotdelta2/2/1;not exact chain millisecond latency.

Wallet37diagnostic samples READY0–74,15zero in2sampled intervals;lastperiodic
29creates/31closes,not a complete cash ledger. PoolREADY51–63,eventRPCfallback0;
background sampled486reads/117minslot/0rate-limit. Source239/240ready samples,
1primary disconnect and0.958883second logged recovery;noobserved429/frame/panic.
WalletREADYcontinuity/contextwaits/maintenance cash receipts/Burst1publication
substage attribution remain follow-up,no in-run strategy/guard modifications.

Preflight detects Pump471854493+Fee471854409 newdeployments. Full public images
captured natively; BOTH images substituted into saved-state offline controls:
62cases,38complete buys/24expected whole-message failures,6sell component events;
exercised outcomes/events/success postaccounts equal previous controls. Hybrid
counterfactuals,not atomic current-bank/historical/all-mode proof. Original pins
unchanged. Current Executor code prefix matches locked artifact plus zero suffix.
Sixheaders matchpre/manual/post;no continuous upgrade watch/full postimage claim.
Rust/Cargo1.89.0,three locked/offline Release builds,13Executor binary tests,fmt
pass;fullworkspace/strictClippy notrerun(unchangedproduction code),Surfpoolnotrun.

ReleaseMonitor exact-manifest complete,all4wrapper exitcodes0,SQLiteOK,
sequencegaps0,source/Release hashesunchanged. Ownedapps stopped18:22:39.278881
Shanghai,hostPIDs verifieddead;no proxy required/started. Allruntime files kept;
no arbitragebackfill pending. Only projectresultdocs changed,no source/config/
lock/Program/install/systemd/commit/push. SiblingExecutor milestones untouched.
Run:/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76.
[Configuration,three signature/slot/index pairs,timing,success and evidence](yellowstone-live-20m-2026-11-21.md).
User-requested local impact attribution adds4readonly nativeRPCreads:3finalized
transactions+full281transaction block472099275. d1zGPJ2…index260 then5nQaEu9…261,
profit263;Pump vault post/pre continuity exact,262 touches neither pair/vaults.
Fixed actual0.25SOL Meteora leg plus production Rust Pump sell arithmetic:
afterd1z returns249472675lamports(still−527325 before networkfee/tip),after5nQa
252411939(exact actual,+2411939 gross). Both cumulative;5nQa final observed push
crosses profitability for that actual leg. Uniform observed sellfees/virtual
reserves,not full historical-bank/dynamic-amount counterfactual proof;smaller
amount profitability immediately afterd1z remains Unknown. Full signatures,fee qualification,price changes and public evidence in report and
run/success-impact-attribution/. No source/config/wallet/send/account action.


## Yellowstone twenty-minute Smoke — complete 2026-11-17

Operator manually launched user-authorized mainnet1200seconds. Base main
6903815f3e83a28ea3c938bbb425267796c42a0f,initially clean. Explicit Yellowstone/
material-event,strict local pool/wallet prewarm,AMSHTTP SWQoS-only. User confirmed
Burst5s/250attempts/20ms;activation1000ms,total30000,newATAattempt100 and all
prior fund/fee/direction guards retained. Dynamic0.005–0.25WSOL,CU350000,
price300micro-lamports,tip5000;catalog80,idle300s,create/guarded-close,rent0.2SOL,
rolling24h100,cumulative maintenance0.2SOL. Native effective18:35:41.252460–
18:55:41.252460Asia/Shanghai,duration-limit,startup~27s excluded,no extension.

246Material Events,7Triggers,4Bursts,3Tokens;all4normal executed Yellowstone,
not Shred fallback.3otherTriggers rejectwallet-prewarm-not-ready.285broadcasts/
allACK/allrollback:59QuoteIncomplete,226NoProfitableDirection;0success/expired/
unknown. Terminal/details/financial/index complete. Arbitragefee1454925lamports,
paidtip0,gross0,net−1454925;maintenance fees/rent Unknown and excluded.
677context-refresh tick skips,capacity/blockhash markers0. Native lastperiodic
wallet29creates/22closes;38READYsamples0–65,8zero samples;onewalletmissprecedes
firstzero,so no sole-cause/continuous-zero claim.239/240source-readysamples,
1primary disconnect thenSynced/source-ready~1.042s later;noobserved429/frame/panic.
PoolREADY19–61,eventRPCfallback0,periodicbackground912reads/114minslot/0ratelimit.

Actual projectRust/Cargo1.89.0;three locked/offline Release builds,13Executor
binary tests,fmt pass. Fullworkspace/strictClippy notrerun(runtime-only changes).
No production source/dependency/Program/privateconfig change,installation,
systemd/firewall change,commit/push. Exactmanifest ReleaseMonitorcomplete;
all4exitcodes0,SQLiteOK,sequencegaps0,hashesunchanged. Fiveprotocol/token headers
matchpostcheck470507922;notfullimage/ABIorcontinuouswatch. Ownedappsstopped
18:55:44.402Shanghai,hostPIDsverifieddead,noproxyrequired/started. Oldobserver
proxycompatibilityfieldisnotprocessproof;separateprocess-final-checkretained.
Noarbitragerecordbackfillpending. Walletcertificatecontinuity,contextwaitticks,
andmaintenancecashaccountingremainfollow-up;nonewfundedauthorityimplied.
Run:/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261117T102856Z-2cf2e6.
[Full configuration,four public signature/slot/index pairs,timings and evidence](yellowstone-live-20m-2026-11-17.md).
Operator-requested four-pair analysis retained in that report:allYellowstone,
full target/first signatures,confirmed zero-based indexes and slot deltas1/2/1/1.
Allfirsts reverted;slot differences do not establish exact elapsed milliseconds.

## Thirty-minute exploratory Smoke — complete 2026-11-17

User-authorized1800second/newATAattempt100 run,operator-launched Executor.
Base main a3733872be3dccbb6b82f9653704b5727199974f. Native effective window
17:20:24.917628–17:50:24.917628Asia/Shanghai,duration-limit,startup excluded,
no restart/extension. Same13profiles,strict local prewarm,executed fallback,
AMSHTTP SWQoS-only,Burst1s/50attempts/20ms,all other prior guards unchanged.
Only production change:Smoke ATA ceiling60→100,default unchanged. Executor
149tests,strict workspace/all-target Clippy,fmt,and three locked/offline Release
builds pass under project Rust/Cargo1.89.0. Full workspace not rerun;Zsh wrapper
not run(zsh absent),actual Bash/Python scripts checked. No installation/Program/
ABI/dependency/private config change,commit/push.

305Material Events,8Triggers/8Bursts/6Tokens:3real Shred activations(Bursts1,3,8),
5executed fallbacks.268broadcasts/allACK/allrollback:135QuoteIncomplete,
133NoProfitableDirection,0success/expired/unknown. Terminal/details/fees/index
complete. Arbitragefee1368140lamports,actualpaidtip0,gross0,net−1368140;
accountmaintenance fees/rent Unknown and excluded. Native lifecycle27creates/
28closes,clientwalletrejections0;7zeroREADYsamples/58samples,not continuous
zero-proof. Source360/360ready,eventRPCfallback0,background2198baseline reads/
516minslot failures/0rate-limit.80context-refresh tick skips,0capacity/blockhash
skip markers.317intent drops,no observed429/frame/reconnect;best-effort trace
loss prevents claiming zero raw loss.4098estimates→4086successful targets/
12known failed;4major predictions,3activate,1rejects empty Meteora quote window.
3995rounded movement matches/91differences;individual residual causes remain
unattributed. Receipt lead broader P50/P9511.357/31.223ms,not universal latency.
Shred1/3/8prediction→firstsubmit2/3/2ms,allfirsts targetslot+1. This proves
those predicted activations/send,not profitability or all-profile acceptance.

Exact-manifest ReleaseMonitor finalcollection complete;Executor/tee/export/
completeness all0,SQLiteOK,sequencegaps0,hashes unchanged. Reviewed15deployment
headers unchanged postrun470489666,no continuous upgrade watch. Owned apps
stopped17:50:29.825Shanghai,operator proxy retained. No chain backfill pending;
maintenance cashcosts,residuals,unsupported branches,wallet certificate continuity
remain follow-up. No further live authority inferred.
Run:/root/mev/arb-runtime/runs/shred-thirteen-live-30m-20261117T090942Z-a76d8a.
[Full envelope,all eight signature/slot/index pairs,timing,evidence and limitations](shred-thirteen-live-30m-2026-11-17.md).

## Previous20minute Smoke evidence restored — complete 2026-11-17

Previous uncommitted report absent from current clean checkout;runtime evidence
is retained and independently checked. Restored concise record from native
final reports,not conversation assumptions. Effective16:29:34.268975–
16:49:34.268975Asia/Shanghai,1200seconds.228Material Events/4Triggers/1Burst/
1Burst Token (3Trigger Tokens).1predicted+1executed Trigger fail wallet
certificates,1executed starts Burst,1same-target context refresh,no restart.
40broadcasts/allACK/allNoProfitableDirection rollback,0success/unknown;
terminal/details/financial/index complete. Arbitrage fee204200lamports,
paidtip0,gross0,net−204200;native wallet lifecycle22creates/25closes,
exact maintenance fees/rent Unknown. Four major predictions,only1Trigger,
no predicted-source real Burst. Owned apps stopped,manual proxy retained.
569intent drops,0observed429/frame/reconnect,eventRPCfallback0. No new funded
authority follows from that completed trial. Full source signatures,timing,
deployment controls and limitations in [restored report](shred-thirteen-live-2026-11-17.md).
Evidence:/root/mev/arb-runtime/runs/shred-thirteen-live-20m-20261117T081149Z-5c2992.

## Latest profitable Smoke sample retained in Executor milestones — complete 2026-11-16

User requested the latest successful sample, not the latest zero-success run.
November15 transaction `628AscPAfwxP7G9wGDDweYoxXgtCpCE3i3BBGdvSyBzTiEick3igwbMjgoCGJx6twf3g12pDoecZwVrnMrXtaa9u`
is slot469745866/index343,236407CU,gross8728198/fee5105/paidtip5000/net8718093
lamports. One native MONITOR_RPC_URL getTransaction read confirms Program success,
public amount-selection event,250000000input,WSOL balances and unchanged target
balance; index is cross-checked against the saved Monitor block-index evidence.
Yellowstone executed fallback origin is retained, not a Shred-prediction success.
Only sibling docs/mainnet-milestones.md and existing JSON success fixture changed;
12samples and8dynamic-event arithmetic checks pass with original11unchanged.
Existing npm offline suite NOT RUN:project Node22/npm/dependencies unavailable;
no software install,Program/source/config change,send,account operation,commit/push.
Public evidence remains under the November15 run's executor-milestone-20261116
directory. Historical full prestate remains unavailable; maintenance cash costs
remain Unknown. See [Executor milestone](../../sol-arb-executor/docs/mainnet-milestones.md).

## OKX outer plan / predecessor extension — partial implementation, upstream gate OPEN 2026-11-16

User confirmed outer-plan parsing -> explicit amount dependencies -> supported
upstream output -> existing Pump/Meteora predictors; historical inner data is
validation only. Base main98cbe0cb9eae82dd1a2f13f264f775aa114473b8,initially clean.
ADR-108 implements bounded generated Rust syntax from the unchanged pinned OKX
IDL:153Dex/20DynamicCandidate variants,4096bytes/16per-vector/128total elements.
The original v1/Burst3 plan is decoded without metadata; supported83role binding
and declared/share/remainder dependencies are explicit. Old171byte split-sell
path preserved. New branch emits no TargetIntent/early permission; it reports
route-upstream-quote-unavailable while existing executed fallback remains.
No event RPC/new stream/trader hydration,Yellowstone/Trigger/Executor/Program,
Cargo.lock/toolchain,real configuration or policy change.

Three authorized native MONITOR_RPC_URL reads captured original+atomic current
bank470096575/66accounts/nine fixed images. Reused existing local solders0.29.0,
no installation.10offline original-v1/unsigned local controls:7complete successes,
3upstream failures. All7allocations/Pump numeric fields/DLMM input+Bin movements
match existing estimators exactly using independent SBF upstream outputs only
as OFFLINE oracle inputs. Current funded local bank is not historical prestate
or qualified pre-Entry state. All banks unchanged after simulation.

**New necessary upstream proof:**4selection quotes differ from actual output by
about0.02%;Forced Kipseli with same declared input/CPI bytes also differs from
original. Do not infer a universal discount or use quote-as-execution output.
Forced ZeroFi and Auto after empty Kipseli vault fail custom5;clock+100slots
rejects6100/no viable candidate. New Kipseli/ZeroFi production execution-output
math/full context/cohort is NOT implemented/accepted. No real Shadow/client/send
claim. Native SBF controls establish conditional downstream composition only.
Separate evidence/fixture hashes added; old profile/deployment pins retained.
User selected pure Rust protocol quoting; incomplete upstream adapters retain
Yellowstone executed fallback. Production SBF/runtime dependencies are excluded
from this extension. The existing local SBF engine remains an offline oracle
only; no new profile/configuration is needed for this decision.

Verification:targeted protocol10/old OKX wire6/new wire3pass. Final workspace
673passed/0failed/3external Surfpool cases ignored/not run. First workspace
attempt failed two loopback socket binds under sandbox OperationNotPermitted;
permission-allowed local regression passes,including Monitor pressure227.01s.
Strict workspace/all-target Clippy,fmt/diff and three explicit locked/offline
Release applications pass. Actual project-selected Rust/Cargo1.89.0 unchanged.
No service startup,send/ATA action,private config/wallet inspection,commit/push.
[Exact evidence and open gates](okx-predecessor-2026-11-16.md).
Evidence:/root/mev/arb-runtime/runs/okx-predecessor-repair-20261116T102306Z-f31f22.
Next:establish version-specific pure Rust upstream schemas/math/context with
controlled parity before any new predicted Trigger/Shadow/client acceptance.
Until then,retain the explicit unavailable classification and executed fallback.

## Thirteen-profile exploratory mainnet Smoke — complete 2026-11-16

User authorized13permissions including new limit/extended/direct-compact branches,
then manually launched Executor. Base main d89a6b95e36201b8a7d17c796b86170f9b86fcf8;
clean before preparation. Actual Rust/Cargo1.89.0; three locked/offline Linux
Release apps rebuilt. 1200s effective08:53:43.913–09:13:43.913UTC/
16:53:43.913–17:13:43.913Asia/Shanghai; wallet startup22.098s excluded.
Original envelope retained:1s/50attempts,Burst spacing20ms,total30000,newATA60;
existing wallet creation/guarded-close/fund limits and protections retained.

144Material Events/7Triggers/3Bursts/2Tokens.136unique broadcasts,136ACK,
136NoProfitableDirection rollbacks;0successful/QuoteIncomplete/expired/unknown.
All terminal/details/financial/index complete; fee694280lamports,paid tip0,
arbitrage gross0/net-694280lamports. CU P50/P9571133/72327;integer-ms ACK0/1.
All7Triggers and3Bursts executed fallback.3wallet-not-ready skips;one further
same-target Trigger refreshes Burst3context without restarting. Local
detection→first-submit75/18/29ms;first transactions land1/2/2slots after targets.
Live fallback traces:ALT unavailable;unknown outer target;unsupported OKX route.
Retrospective loaded-ALT extraction still rejects all3,not an early-time proof.

Exactly1major prediction has successful counterpart but is skipped by local
route readiness;later executed local validation finds empty Meteora quote windows.
7397ordinary+material prediction observations→6536successful counterparts/
861known failed/0unmatched;not7397major signals. Receipt lead P50/P95133.116/
249.314ms. New direct compact profile622recognized/80estimated;78unique successful
counterparts,77exact quote/76rounded movement matches,2Unknown. Limit/extended
no recorded identities;new qualified Trigger/client gates remain OPEN.

Source240/240ready;SearcherREADY59–62,eventRPCfallback0. Background1356reads/
373minimum-slot failures/0rate-limit. Exact-window354intent drops;no observed
raw-full/reconnect/429/frame warning;diagnostic contention62853 means not lossless.
Wallet lifecycle27creates/23closes;8diagnostic samples READY0 then recovery.
Exact maintenance paid-fee/rent totals Unknown;not included in arbitrage fees.
All four exits0,SQLiteOK,sequence gaps0,source/binary hashes unchanged.
Owned apps stopped09:13:47.573UTC;manual proxy retained. No repeat/extension.

Pre-handoff Kipseli upgrade469687506→470068239 reviewed in atomic bank470070325:
5same-bank code controls identical,4Pump components numerically exact;original
fails pre-Pump,0Kipseli invocation/whole-route success. Only run-local operational
fence updated;historical specs/locks untouched.15reviewed headers match before/
after. This narrow evidence does not certify all profiles/new live gates.
No production source/SDK/ABI/Program/config change,install,commit/push.
[Complete result and public samples](shred-thirteen-live-2026-11-16.md).
Evidence:/root/mev/arb-runtime/runs/shred-thirteen-live-20m-20261116T083529Z-8558c0.
Next:scoped wallet READY/ALT/router-boundary work;no incomplete chain results.

## Burst7 standalone compact buy repair — complete, live profile gates OPEN 2026-11-16

User authorized minimal direct buy_exact_quote_in_v2 repair. Base main
eba5da68ad56278fff6dc39f7ac391598bf37cfa; existing uncommitted work preserved.
ADR-107 adds independently default-off pump-buy-exact-quote-v2 after old direct
decoder. Exact17accounts/24bytes,input/minimum preserved; canonical roles,
actual signer,readonly shared mints,complete auxiliary pricing isolation and
single Pump call. Reuses existing integer predictor/compact-buy normalization.
No event RPC,new stream,trader hydration,schema,Yellowstone/Executor/Program or
amount/fee/scheduling change. Audit14slots retain all old indices/budgets;
allowlist bound256bytes unchanged. Actual .env untouched; new permission off.

Four native authorized MONITOR_RPC_URL reads capture original Legacy and atomic
current bank470051663/29accounts/5full pinned images,including new Pump469811067.
Older profile pins remain unchanged; global all-profile fence cannot certify
different historical deployment pins. Six same-bank complete SBF successes,
including unchanged original input/minimum,match all predictor/executed numeric
fields exactly. Simulated fees not paid; no historical prestate/all-mode claim.
Protocol3/integration6 and Legacy/v1 permission off/on/prior-slot/dedup/disconnect/
zero-event-RPC worker loopback pass. Full workspace664passed/0failed/3external
Surfpool cases ignored/not run; strict all-target Clippy/fmt/diff and three
locked/offline Release apps plus four audit tools pass. Scoped four upgradeable
deployment headers match after controls; immutable ATA full image included in
the five-image bank. Older profiles remain unaccepted by this new scope.
No live proxy/Shadow/client/send/
ATA operation,install,private config/wallet inspection,commit/push. New live
profile/Trigger/client gates remain OPEN. [Detailed evidence](pump-direct-buy-compat-2026-11-16.md).
Evidence:/root/mev/arb-runtime/runs/pump-direct-buy-repair-20261116T075033Z-88758d.

## Burst7 direct compact Pump buy — precise coverage gap confirmed 2026-11-16

User asked why original4Lp57RSR…K2ivsC9/slot469744944 hit extract-unsupported.
Two native authorized MONITOR_RPC_URL reads capture original Legacy JSON/wire.
Production official-wire/key decode passes; production extraction reproduces
unsupported-target at direct buy_exact_quote_in_v2:outer6,17accounts,24bytes,
declared19166000000lamports. Direct decoder only accepts legacy buy/exact-quote/
sell; compatibility dispatch adds direct sell_v2 but not direct compact buy.
Supported router-contained compact buys do not imply standalone support.
Round trace rejects Entry+649us before cohort/prediction; executed material at
+67374us. This gap predates later Pump deployment469811067, not a new-upgrade
regression. Root cause is now confirmed rather than the earlier generic Unknown.
No production repair/configuration/service/send/account action in this diagnosis.
User-supplied parsed original matches signature/slot/static keys and exact Pump
account order/data of the queried original; native wire extraction still rejects.
Evidence under shred-ten-live-20m-20261115T125643Z-a3e60b/
burst7-direct-buy-v2-audit-20261116; [sample details](shred-ten-live-2026-11-15.md).

## Pump new deployment read-only review — narrow controls passed 2026-11-16

User requested actual changes and impact of retaining current Shred logic.
New deployment469811067 block time2026-11-15T17:20:20UTC/
2026-11-16T01:20:20Asia/Shanghai. One additional authorized native
MONITOR_RPC_URL account read captures full finalized code at context469986506:
code-capacity SHA256b66918d6b1300c8698acd1b92ad1d76ddc2832c7cd2ca3231f450f7f203ab5f1,
different from old6a7ad345…d24d8ff7; authority metadata/capacity unchanged.
Current official AMM IDL is byte-identical to pinned Entry v2; latest public AMM
IDL path commit2026-10-07. No corresponding November15release changelog found;
do not attribute older v2/holder/multihop announcements to this deployment.

Offline replace only Pump code/ProgramData with saved account state and messages
fixed; hybrid banks explicitly NONatomic/counterfactual. Reused local engine:
legacy48controls retain32success/16expected failures,successful post-accounts and
events equal; Axiom extended6complete successes/post-accounts/events equal and
existing Rust predictor exact; limit sell8retain6identical component events/
2pretarget rejects,whole routes still fail as before. CU rises473..873 across
these exercised cases. No generic formula/layout change proven by this metric.
Current production extraction/prediction can remain unchanged for tested subsets;
not full all-profile/pool-mode acceptance. Old deployment fence still fails;
pins unchanged,full current-state controls/real profile gates still outstanding.
No service/send/mainnet simulation/ATA action/software install/private config
inspection or production source change. [Detailed review](pump-deployment-review-2026-11-16.md).
Evidence:/root/mev/arb-runtime/runs/pump-deployment-review-20261116T035410Z-a57439.

## Axiom extended buy repair — implementation complete, real gates OPEN 2026-11-16

User authorized Burst8 input repair/no-fund tests. Base main eba5da68ad56278fff6dc39f7ac391598bf37cfa;
previous uncommitted work preserved. ADR-106 adds independent default-off
axiom-pump-extended-buy:setup255/buy-tail60/Token2022/fixed SOL destinations.
Old Axiom buy/sell,Yellowstone,prediction math,admission,Trigger,Executor and Program
remain unchanged. Actual wallet signer,canonical volume/event/global/fee roles,
readonly pricing mints and complete pricing-write isolation required;13finite
profile slots preserve old indices. No event RPC/new stream/trader hydration.

Four native configured MONITOR_RPC_URL reads capture original v1 and atomic bank
469779675;8full images match. Same-bank fixed SBF:6complete successes with exact
input/base/curve-quote/reserve comparisons. Separate flag controls:setup254 fails
before Pump;tail0/61changes SOL distribution,therefore remain decoder-unsupported.
No generic ABI/fee/seed inference or historical prestate claim. Spec/fixtures/lock
updated together. Release tools reproduce original-version variants/flag controls
and compact outputs. Existing local engine reused;no installation/dependency change.

Rust/Cargo1.89.0;new protocol2/wire-evidence4 and prior-slot default-off/on/
disconnect/zero-event-RPC loopback pass. Three locked/offline Release bins pass.
Initial workspace failed existing Monitor fixed600ms timing assertion; isolated
rerun passed. Only its mock test now gates recovery on actual terminal/other-detail
persistence; no production Monitor change. Final regression results follow below.
Final workspace653passed/0failed/3external Surfpool cases ignored/not run;
final mock-fault condition rerun passes. Strict all-target Clippy/fmt/diff pass.

Effective Shadow15:45:54.925–15:55:54.929UTC on2026-11-15
(23:45:54.925–23:55:54.929Asia/Shanghai),600s after stable readiness; source121/121
ready,execution READY14–47. **New profile0identities/0cohorts:real parity/major
Trigger/client gates OPEN/Unknown.** Empty early allowlist; no Executor,attempts0.
All-profile92positive estimates->90successful counterparts/2known failures/
0unmatched;71rounded movements/47quotes equal,other differences not all attributed.
Separate91diagnostic comparisons/3material:receipt leadP50/P9514.624/185.053ms,
ready13.658/183.306ms. Aggregates do not accept the new profile.
Nearest native samples30828batches/1003367tx/81286intents/0decode rejects.
Exact-window58intent queue rejection logs/1prewarm disconnect; no observed
raw-full/primary-or-Entry disconnect/429/frame warning in that window. Startup
inclusive4raw-full/128intent rejections:NOTzero-loss proof. Final prewarm healthy.
Latest cumulative diagnostic contention39214/export drops0 are not window totals.
Sampled eventRPCfallback0;background907reads/120min-slot failures/0rate-limit.
Peak RSSSearcher337.90/Monitor9.97/proxy892.03MiB; mean one-core CPU21.77/1.30/16.96%.
Initial workspace/Monitor pressure regression overlapped part of observation;
these resource/queue measurements are not an isolated performance benchmark.
SQLite quick_checkOK,sequence gaps0,runtime hashes unchanged through stop. Owned
Searcher/Monitor stopped by15:55:55.330UTC; manual proxy retained then; later
closeout scan finds none of these processes. No restart or window extension.

**New deployment blocker:** pre-observation7upgradeable headers match plus fixed
immutable ATA image (8full images). Delayed2026-11-16T03:33:59UTC/11:33:59Asia/Shanghai
read-only check fails:Pump deployment469811067 versus captured458921517. Not an
immediate end fence/continuous watch; no complete new image/hash collected and
remaining headers not certified after first mismatch. Old fixed-bank results
remain version-specific; do not claim new-version compatibility or refresh pins
without controlled revalidation. New permission remains disabled. Next required:
new Pump image review and same-bank controls with consistent affected pins, real
supported counterpart,then separately authorized禁发/禁账户 client acceptance.

No actual private config/wallet/journal/receipt inspection,send/ATA operation,
Program/SDK/Cargo.lock change,installation,commit/push or sibling edit.
Details:[extended-buy evidence](axiom-extended-buy-compat-2026-11-15.md).
Evidence:/root/mev/arb-runtime/runs/axiom-extended-shadow-10m-20261115T154014Z-ea4e61.

## Pump App limit-order component repair — offline passed, Shadow complete 2026-11-15

User authorized minimal Burst9 fix/no-fund acceptance. Base main eba5da68ad56278fff6dc39f7ac391598bf37cfa;
existing OKX/evidence/Smoke documentation changes preserved. ADR-105 adds default-off
pump-app-limit-sell for the exact74byte/86role ExecuteLimitOrder envelope with an
embedded typed RouteV2 and isolated first Pump sell. Old Pump App/Jupiter permissions,
Yellowstone,prediction math,Trigger,Executor,Program/ABI and policy unchanged.
No event RPC/new stream/order-balance hydration. Canonical PDA/ATA/keeper,readonly
shared-mint and complete pricing-isolation guards;12bounded audit slots preserve
old indices. Nonofficial supported spec/fixtures and protocol lock updated together.

Native read-only collector's internal dotenv load explicitly authorized after initial
automatic rejection; MONITOR_RPC_URL only, no printed endpoint/credentials/wallet.
Atomic current bank469763585,9full images,original v1/public creation retained.
Fixed Program locally recreates the closed order;6exact Pump component comparisons,
2insufficient escrow pretarget rejections. All6whole routes later fail ZeroFi custom5;
NOT historical prestate/full-order success. Checked-in local driver and Release
variant/oracle tools reproduce exact logs/CU/errors/state hashes/compact outputs.
Additional fee check corrected an ATA assumption: fixed USDC destination is NOT
canonical ATA; evidence/test now assert exact identity,without relaxing production.

Rust/Cargo1.89.0; full workspace645passed/0failed/3external ignored. Targeted protocol28/
router-wire23/OKX6/new-limit5 and zero-event-RPC prior-slot default-off/on/disconnect
loopback pass. New-limit5 and ordinary-Jupiter rejection control rerun after evidence
refinement. Strict all-target Clippy/fmt/diff and3locked/offline Release bins pass.

Monitor/Searcher-only effective Shadow15:00:55.789–15:10:55.792UTC,600s after stable
readiness. Source121/121ready,execution READY14–46; no client,attempts0. **New limit
profile0observed identities/cohorts:real parity/major Trigger/client gates remain OPEN.**
All-profile80positive estimates->79successful counterparts/1known failure/0unmatched;
75rounded movements/29quotes equal,other differences not all attributed.78diagnostic
comparisons,0material,receive leadP50/P95132.089/259.294ms,ready131.591/258.632ms.
These old-profile aggregate observations do not accept the new limit profile.
Nearest native samples29814batches/990576tx/98144intents/0decode rejects. Exact-window
205intent queue rejection logs; no observed raw-full/disconnect/429/frame warning,
NOTzero-loss proof. Pipeline contention45906/export drops0 are latest cumulative,
not exact-window totals. EventRPCfallback sampled0;background853reads/41min-slot
failures/0rate-limit. Peak RSSSearcher342.89/Monitor10.17/proxy887.90MiB; mean one-core
CPU21.92/1.32/16.07%. Scoped8upgradeable headers match before/after plus captured
immutable image; no whole-ZeroFi/all-protocol acceptance claim.

SQLite quick_checkOK,producer gaps0,runtime hashes unchanged through stop. Owned
Searcher/Monitor stopped by15:10:55.994UTC;manual proxy retained. Private configuration
untouched; no wallet/journal/receipt inspection,send/ATA operation,installation,
SDK/Cargo.lock/Program change,commit/push or sibling edit. New permission stays off.
Final post-observation rebuild hashes differ after evidence/comment refinement;
recorded separately,not a second live pass. Final Release oracle reproduces6exact
components/2pretarget rejects. No runtime production logic changed during Shadow.
Next:real supported counterpart and separately authorized禁发/禁账户 client acceptance;
no new mainnet authorization inferred. Details:[limit-order evidence](pump-app-limit-compat-2026-11-15.md).

Evidence:/root/mev/arb-runtime/runs/pump-limit-shadow-10m-20261115T145551Z-a09f31.

## Ten-profile20-minute exploratory Smoke — completed 2026-11-15

Operator manually launched; actual1200s trading window13:07:52.915–13:27:52.915UTC
(21:07:52–21:27:52Asia/Shanghai),duration-limit stop. Exact manifest369unique
broadcasts/all369ACK,1success/368NoProfitableDirection reversions,0QuoteIncomplete/
expiry/unknown. Terminal/details/financial/block indexes complete. Arbitrage fees
1883745lamports,actual tip5000,gross8728198,net after all369fees+tip6839453lamports.
ATA rent/refunds/actual maintenance fees remain Unknown and separate.
264Material Events,16published/received Triggers,9Bursts/4mints:3predicted Shred,
6executed Yellowstone.5wallet certificate rejects (3missing,2expired),1same-target
context refresh and1same-target ignored activation account for7non-Burst Triggers.
Separate1trigger-expired event;0tick-skip/Sender-capacity/context-wait markers.

Successful trade628AscPA…rXtaa9u is Burst9's15th submission (verified1-based),
slot469745866/index343,executed fallback origin. Net per successful trade8718093
lamports;all-run net6839453. Its original2JP7pSn…JQA8D is slot469745863;first
4Sz7qPG…2iXkwGQ is slot469745865/index152. Full identities saved in the detailed
[run report](shred-ten-live-2026-11-15.md). Prediction-origin Bursts4/5/6 use prior
versions and exact rounded movement counterparts;prediction-event->submit2/3/2ms,
Entry receipt leads172.973/168.418/83.305ms. Burst5first lands in same slot469744766
as target;original index/exact execution milliseconds unqueried/Unknown.
Follow-up same-signature audit:all6fallback originals were Entry-seen/decoded.
Burst1no-supported-target-program;2/3lookup-local-unavailable;7extract-unsupported;
8/9route-instruction-unsupported. All stop before prediction,not below-impact or
wallet rejection. Exact ALT subreason/unknown platform/route guard unproven;noRPC.
Supplied Burst9 original later narrows its rejection to Pump App74byte
ExecuteLimitOrder wrapper (86roles),not top-level Jupiter. Exact54byte RouteV2
is embedded at offset20;existing syntax decodes73/27PumpSell/DLMM split followed
by ZeroFi,49bpsfee. Current26byte app_sell rejects before inner parsing. Offline
native input check reproduces;wrapper/downstream semantics remain unaccepted,
no code/config/RPC/send change. See refined original analysis in run report.
No retrospective attribution to the new parallel profile: its retained evidence
only has cold-start recognized/not-synced input,0successful cohort. Major/client
gate for new parallel and real OKX profile activation remain OPEN.

1805positive estimates reconcile to1601successful counterparts/204known failures/
0unmatched;1538rounded movements equal,remaining quote/movement differences not
individually all attributed.4qualified predictions/3published;unpublished fourth
later target-failed,exact prepublication stop Unknown (not assigned unrelated
empty-window rejection). Receive leadP50/P95125.623/239.722ms,ready124.467/238.497ms.
Exact-window326intent rejection warnings,1prewarm-stream disconnect/recovery;
no observed raw-full/primary/Entry disconnect/429/frame warning,NOTzero-loss proof.
Sampled lane1140.022s:40604batches/1343152tx/137656intents/0decode rejects;
queue_dropped282distinct from exact log count. Diagnostic contention52179,
router budget rejections2138/export drops2. Freshness ready240/240,pool READY1–63;
sampled eventRPCfallback0,background1512reads/216min-slot failures/0rate-limit.
Wallet38unique periodic samples include8READY0;no continuous-availability claim,
maintenance causality unproven. Native19creates/20closes incl.startup,0query errors;
actual maintenance cash totals remain Unknown. Resource/latency details in report.

All14deployment headers match before/after. Client/tee/export/completeness exits0,
SQLite quick_checkOK,producer sequence gaps0,source/binary hashes unchanged. Owned
Executor/Searcher/Monitor stopped by13:27:54.383UTC,manual proxy retained;postrun
analysis completed13:27:57.661UTC. No replay/restart/extension/postrun funds,
wallet/journal/receipt read,Program/SDK/Cargo.lock change,commit/push or sibling edit.
Preparation below records new component-only evidence/tests and canceled native
private-config precheck honestly. Evidence:/root/mev/arb-runtime/runs/shred-ten-live-20m-20261115T125643Z-a3e60b.
Next scopes are explicit remaining gates/readiness/loss/numerical attribution;
this completed funded authorization does not authorize another live run.

## Ten-profile Smoke preparation evidence — 2026-11-15

Operator explicitly retained OKX, added jupiter-pump-parallel-buy, updated private
configuration and authorized a fresh20minute mainnet Smoke. Base main eba5da68ad56278fff6dc39f7ac391598bf37cfa,
initially clean. Manual Executor only; no client or fund operation started during
preparation. Bounds retained:1200s/30000broadcasts,Burst1s/50attempts/20ms,
activation1000ms,best-direction/dynamic0.005–0.25WSOL,CU350000/price300micro-lamports,
tip5000lamports,official AMS HTTP SWQoS-only;60NEW target ATA attempts,catalog80,
create+guarded-close/idle300s,rent0.2SOL,rolling24h100creations,cumulative
maintenance0.2SOL. Existing state reused; no wallet/journal/receipt inspection.

Read-only deployment fence caught the already-known Kipseli change469615968->
469687506. Three configured MONITOR_RPC_URL reads captured atomic bank469737516;
canonical OKX IDL and other8images unchanged. Five same-bank local SBF old/new
code controls have identical full logs/errors/CU and unchanged state. Pump
component comparisons pass; all whole messages fail later, Kipseli is never
invoked. This renews ONLY selected Pump-component evidence and isolation scope,
NOT Kipseli/full-route compatibility. Older fixtures retained; new separately
hashed revalidated469687506fixture, current scope spec/lock updated together.
6wire/evidence and4adapter tests pass. New parallel major prediction/client gate
remains unpassed-exploratory-live; no guard or policy change. Strict workspace/all-target Clippy,fmt/diff,three locked/offline Release binaries
and the deployment helper pass; all-profile deployment fence passes after this
component-only evidence renewal. No full-workspace rerun claimed. Four isolated
Bash-wrapper cases pass, including live tee output, exit preservation and duplicate
start rejection. Optional native config precheck was NOT RUN after automatic
approval rejection for its internal dotenv load; replacement checks only explicit
public launch overrides, without private-config/wallet/RPC access. Actual endpoint
configuration is left to existing application startup. No claim of endpoint native
precheck. Monitor/Searcher/observer started13:02:52UTC; no Executor. Readiness accepted
at13:06:34.878UTC (21:06:34Beijing): Synced/source/Entry/history healthy, execution
READY19,stable101.8seconds,recent progress and both owned processes alive.
All-profile deployment headers match14Programs. Startup intent queue rejections
were observed (17by13:05:58UTC); this is not a zero-loss claim or a trading-window
statistic. Manual launcher rechecks readiness/hash/public overrides and rejects
duplicate starts. Run/collection outer deadlines and reverse cleanup remain.
Operator manually started Executor13:07:29UTC. Native wallet-startup-complete
marker starts the actual1200s trading window13:07:52.915UTC (21:07:52Beijing),
planned deadline13:27:52.915UTC; maximum300s result collection afterwards.
Early logs confirm Send/create/guarded-close and the authorized signer/bounds;
no automatic restart/extension. At13:08:43UTC all4processes alive,source ready,
pool READY34,wallet READY58,2diagnostic creations/0closures/0query errors.
No broadcast yet at that checkpoint; this is interim, not a final outcome.
An independent bounded local postrun analyzer is running for interruption-safe
cleanup/reporting; it never sends or reads wallet/config files. Runtime/binary proofs are saved in the run directory.

Run:/root/mev/arb-runtime/runs/shred-ten-live-20m-20261115T125643Z-a3e60b.
No automatic real Executor start, retry, window extension or commit/push.

## Unified Jupiter RouteV2 phase — offline/Shadow complete, broader coverage OPEN 2026-11-15

User authorized development/no-fund verification and explicitly selected Shadow
only: no Executor/client simulation in this round. Base main d09c8e940125112e8aec411bd4a9137c9bbf9eb9,
initially clean. Actual Rust/Cargo1.89.0; no installation/global/default/SDK/
Cargo.lock/Program/ABI/policy changes or commit/push. See ADR-104 and
[jupiter-route-v2 compatibility evidence](jupiter-route-v2-compat-2026-11-15.md).

Delivered bounded typed211-variant syntax, logical DAG/minimal dependency closure,
known PumpV4/DLMMV2 cursor binding, strict two-marker old split compatibility and
independent default-off jupiter-pump-parallel-buy. Originals3/5 now pass actual
whole-message extraction;1/2decode but dependencies/bindings remain unsupported
before ALT repair;4is not Jupiter. No serial impact propagation/unknown wrapper
acceptance, generic account scan, new stream/event RPC or cold-event rescue.
Old estimator/Yellowstone/Trigger/Executor/dedup/admission paths retained.

Four read-only configured MONITOR_RPC_URL calls capture atomic current banks
469691105/469691117 and verify8full fixed images. Both unchanged original V1
messages and6unsigned amount/funding/minimum controls execute completely offline;
all8forwarded-input/base/quote/reserve/virtual-reserve comparisons exact. Last
branch uses net minus preceding floors (1–2lamport difference from naive floor).
Compact evidence+fixtures hash-pinned together. Prior-slot worker loopback covers
permission default-off/on, epoch/disconnect invalidation and zero event RPC.
Full workspace635passed/0failed/3external Surfpool ignored, followed by added real
original/cohort/forensic regression and23/23router wire tests. Final strict
all-target Clippy/fmt/diff and3locked/offline Release bins pass. No broad repeat
of unchanged tests after that evidence/test-only addition.

Effective Shadow10:37:33.747–10:47:33.752UTC (18:37–18:47Beijing),600s after stable
readiness; source121/121ready,execution READY10–52. Nearest counters22499batches/
716096transactions/73307intents/0decode rejects,2694unknown state/1034unknown
impact/89nonmaterial/0material. Exact SQL85positive estimates:82successful
counterparts/3known failures/0unmatched;77equal movement/35equal quote, differences
not all attributed.86diagnostic comparisons,0material. New parallel profile has
ONEreal **two-branch Pump-last** sample:4xRiSxdx…cPXEpZ,slot469698732,baseline
469698730/version472. Pool/side/forwarded input169635512exact; original cohort
replays. Quote167872846and rounded movement match; Entry receipt/estimate-ready
lead232.169/230.935ms. Base output44955254842vs45760245944differs with executed
pre-reserves; separate executed-slot numerical control reproduces actual output.
No substitution into original history; exact causal writes remain Unknown.
Three-branch acceptance remains the fixed-SBF original, not this live sample.

Exact-window45intent rejection warnings/sample queue_dropped45; no observed
raw-full/429/frame/disconnect warning,NOTzero-loss proof. Diagnostic contention
28514/export drops0. EventRPCfallback sampled0; background728reads/61minimum-slot
failures,0rate-limit. Peak RSSSearcher330.93/Monitor9.60/proxy871.62MiB;mean CPU
20.04/1.20/12.72one-core percent.8local-readiness skips,2selected routes; no Feed
subscriber means absent Trigger publication/delivery alone is not an IPC defect.
New profile remains default-off; no major predicted Trigger/client gate pass.

All-profile preflight separately FAILS at Kipseli469615968->469687506; old pin not
renewed. Explicit jupiter-route-v2 scope passes its8dependencies before/after
(7upgradeable headers; legacy image verified in captured bank). This read-only
scope does not accept OKX's changed dependency; default full fence stays closed.
Owned Searcher/Monitor stopped by10:47:34.155UTC;manual proxy retained. No sends,
wallet/.env/journal/receipt inspection or account operations. One post-window
getTransaction audit uses retained original Entry cohort, not new account state.

Evidence:/root/mev/arb-runtime/runs/jupiter-route-shadow-10m-20261115T103102Z-86ff65
contains SQLite/logs/analysis/original native cohort/input audit/deployment fences/
cleanup and preserved offline-controlled banks/SBF results (not only/tmp). Final
workspace log retained there; observation binary hashes recorded. After adding
live evidence/tests, final3Release rebuild is separate; production Rust sources
match observation, updated profile evidence/lock are recorded separately.

Next: serial target-prefix/downstream isolation and Token/Token predecessor
propagation need separate exact evidence;DRSw wrapper remains unknown. Major
new-profile predicted Trigger/client simulation is unrun per operator scope.
Kipseli requires separate reacceptance before an all-profile live run. No automatic
activation, private-config edit or renewed funded Smoke follows this checkpoint.

## Nine-profile20-minute exploratory Smoke — completed 2026-11-15

Operator manually launched funded client07:36:57UTC after stable readiness;
actual1200s window07:37:20.428–07:57:20.428UTC (15:37:20–15:57:20Beijing),
duration-limit stop. Exact manifest167unique broadcasts/all167ACK/all167reverted:
149NoProfitableDirection,18QuoteIncomplete,0success/expiry/unknown. Terminal,
detail,financial and block-index records complete; fees852535lamports,paid tip0,
net−852535lamports for arbitrage ONLY. ATA rent/maintenance costs remain Unknown.
168Material Events,12published/11received Triggers,5Bursts/3Tokens; all sources
executed Yellowstone fallback.1pending eviction;2wallet certificate misses,
2same-target context refreshes,2same-target activations without restart account
for remaining non-Bursts.30context-refresh tick skips,0Sender-capacity markers.
Five detect-to-first-submit latencies217/30/200/43/396ms;first ACK deltas0/0/1/1/1ms
at integer-ms resolution,not exact landing times. Full original/first signatures,
slots/indexes and traces retained in the detailed report.

Entry same-signature traces:4no-supported-target-program,1route-account-layout
for the activated originals.887positive estimates reconcile to880successful
counterparts/7known target failures; movement823exact,nominal quotes408exact.
Differences not individually attributed; no all-parity pass.1material prediction
with prior-slot cohort reaches local route check but all Meteora windows empty;
no predicted Trigger or Burst. Thus predicted-source full-chain gate still OPEN.
Receive lead P50/P95118.631/220.174ms,estimate-ready116.953/219.265ms.
306intent-rejection warnings; no observed raw-full/429/frame/disconnect warning,
not zero-loss proof. Diagnostic contention65228. Source ready240/240samples,
pool READY41–63,eventRPCfallback0sampled; background1392reads/143minimum-slot
failures,0rate-limit. Client lifecycle diagnostics20creates/15closes (incl.startup),
query errors0.5wallet READY0samples07:42:42–07:44:57UTC,positive52at07:45:27UTC;
coincides with maintenance,root cause not established. Do not weaken expiry.

User authorized9profiles and existing fund bounds:1200s/30000broadcasts,
Burst1s/50attempts/20ms,activation1000ms,best-direction/dynamic0.005–0.25WSOL,
CU350000/price300micro-lamports,tip5000lamports,official AMS HTTP SWQoS-only;
60NEW ATA attempts,catalog80/create+guarded-close/idle300s,rent0.2SOL,
rolling24h100creations,cumulative maintenance0.2SOL. DFlow remains unsupported.
Base218f803 plus known uncommitted OKX evidence/lock/test renewal. Preflight
caught Kipseli deployment469507336->469615968;user chose recheck before9profiles.
Atomic bank469645117:5exact selected Pump comparisons,all whole messages fail
later and never invoke Kipseli. Same-bank old/new image controls have identical
logs/error/CU,not candidate execution acceptance. Historical fixture retained;
new fixture/current evidence+lock updated together. Production hot path unchanged.
5wire/evidence+4adapter tests,fmt,strict all-target Clippy,4offline Bash-wrapper
cases,3fresh Release bins/deployment example pass under Rust/Cargo1.89.0.
Full workspace not rerun for evidence-only change;previous620/3ignored historical;
zsh fixture not run (unavailable). No install/dependency/Program change.

Client/tee/export/completeness exits0;Release exact-manifest collection complete,
SQLite/source/binary/deployment-before+after fences pass. Owned apps stopped by
07:57:23.035UTC,manual proxy retained;read-only final analysis07:57:26UTC.
No actual.env/wallet/journal/receipt inspection,commit/push,automatic live retry,
window extension or postrun fund operation. Earlier preparation expired without
Executor/trading and remains separate. Current funded authority has ended.
Evidence: `/root/mev/arb-runtime/runs/shred-nine-resume-live-20m-20261115T072300Z-43b815`.
[Full run report and five signature pairs](shred-nine-live-2026-11-15.md).
Next: separately scope wallet certificate-refresh/maintenance availability issue,
retained unsupported-input/layout traces,and remaining prediction parity/gates;
no automatic further funded test or wallet receipt lookup.

## DFlow amount boundary — bounded verification complete; predictive compatibility NOT accepted 2026-11-15

User authorized bounded DFlow compatibility/no-fund verification. Preserve prior
ADR-101/102 uncommitted work; base eb4d2de unchanged. Three MONITOR_RPC_URL reads
captured original2KGb4eu…5vmGXo (slot469570374), canonical IDL and atomic70-account
bank at469576662. Current IDL includes actual Action82 PumpFunAmmBuyV2. Eight
fixed-SBF balance/flag controls prove declared budget can be clamped;5additional
ample-balance isolated components succeed. Original current-bank whole-message
run fails upstream15999, not a historical replay pass. Old exact-quote projection
also differs in base-output rounding; existing arithmetic unchanged.

Deliver finite envelope recognition + route-balance-dependent-input, NOT an
accurate DFlow prediction adapter. No early permission or new env variable,
trader hydration, event RPC, wire/ABI/Program/Executor/Monitor change. Exact-input
proof and BuyV2 projection remain unaccepted; DFlow Trigger/client gate OPEN.
Three new adapter+3wire/evidence tests pass; workspace620pass/0fail/3external
Surfpool ignored; strict all-target Clippy/fmt/diff and3Release+examples pass,
Rust/Cargo1.89.0,locked/offline. No install/dependency update/commit/push.

Monitor+Searcher-only Shadow completed03:43:03.785368–03:53:03.788220UTC,600s
AFTER stable readiness; applications stopped by03:53:04.190024,manual proxy left.
Native no-fund config,empty early permissions,unchanged policy; actual.env,
wallet and journal untouched. Sampled26382batches/864933transactions/92349intents;
519unknown state/7unsupported impact/254nonmaterial/0material estimates.
255ordinary counterpart matches,not material or DFlow samples;163equal nominal
quotes/92different, latter not individually attributed. No new qualifying DFlow
sample or client simulation.133effective intent rejects/1prewarm disconnect,
recovered; no observed429/frame/raw-Entry warning,not zero-loss proof.
Source-ready throughout,READY2–59;sampled eventRPCfallback0,background933reads/
78minimum-slot failures,0rate-limit. Diagnostic contention34818/export drops0.
Sources/binaries/deployment headers/SQLite fences pass. Resources overlap some
offline testing and are not an isolated benchmark. No sending/create/close.
Evidence: `/root/mev/arb-runtime/runs/shred-dflow-compat-20261115T033611Z-fd9856`.
Next: separately review intermediate-input proof/complete dependencies before
predictive support; keep this original branch Unknown/executed fallback.
[DFlow detailed evidence and limits](dflow-shred-compat-2026-11-15.md), ADR-103.

## OKX attributed Pump split sell — implemented; bounded verification complete, new-profile gate OPEN 2026-11-15

User authorized bounded OKX adapter, offline fixed-deployment comparison and
read-only Shadow/no-send validation; no sending/account operations or Program
change. Preserve prior uncommitted ADR-101 work. Base remains eb4d2de27a1a9efad16f3a96b1baff42825d7f18.
Current on-chain OKX IDL exists and is captured separately from the old public
source which declares another Program address. Three read-only MONITOR_RPC_URL
calls captured original target, discovery/IDL and atomic current73-account bank
at469561296. Local original+4counterfactual whole-message runs reach Pump but
subsequently revert at another DLMM branch with6036; they are NOT whole-route
success. All5successful Pump components match unchanged prediction/executed decoder in
full amounts/reserve deltas; all5whole messages still fail later (not passed).
4adapter+4integration tests and full workspace614pass/3externalignored; strict
all-target Clippy/fmt and3Release bins pass. Initial sandbox2loopback permission
failures pass unchanged on host. Shadow02:40:37–02:50:37UTC completed600effective
seconds with source/fixed-deployment/SQLite fences true,425positive observations
(421successful counterparts/4known failed), no recorded OKX sample,147intent
queue rejects and no observed429/frame/reconnect/raw-entry warning. Effective
READY11–53,eventRPCfallback0sampled; background1026reads/97minimum-slot failures.
No real send/account operation. Early simulate-only02:53:23–03:03:23UTC completed600effective seconds:
247Material Events,7Triggers (6executed/1predicted),6certificate-missing wallet
skips,1executed-fallback Burst/49builds/49NoProfitableDirection simulations,
0real broadcasts/create/close. The lone predicted target is previously supported/
direct and ultimately failed,classified via1public getTransaction,not account
or wallet queries. No recorded new OKX sample or completed new-profile chain.
246positive observations/242successful counterpart/4known failed targets;
159intent rejects/25733diagnostic contention misses,no observed429/frame/
reconnect/raw-entry warning. Source-ready throughout,READY14–52,wallet51–55;
eventRPCfallback0sampled,background1058reads/84failures (80minimum-slot,0rate-limit),
wallet query errors0. Historical journal costs are not current spending; no journal
or receipt inspection. Sources/binaries/deployment headers/SQLite pass. Owned
apps stopped by03:03:23.716344UTC,manual proxy retained. Actual.env untouched;
new profile default-off,no account operations,real send,commit or push.
New-profile real parity/Trigger/client gates remain OPEN. See
[OKX evidence and limits](okx-shred-compat-2026-11-15.md).

## Five-fallback Shred compatibility — implemented; bounded verification complete, client gate OPEN 2026-11-14

Base `eb4d2de27a1a9efad16f3a96b1baff42825d7f18`; staged input-adapter work only.
Four original messages (Bursts1/2/4/6) now extract direct Pump sell_v2, the
evidenced Jupiter single-hop output-fee sell, or an isolated explicit Pump buy.
Three independent default-off profiles;
Yellowstone/impact math/Trigger/Executor/Program unchanged. No event RPC added.
The official instruction-v2 schema is pinned separately, not substituted for
the existing pool-state/Executor schema. Offline evidence/regressions and bounded
real observations are complete below;new-profile live activation is not certified.

Three current atomic banks and fixed deployed SBF were captured read-only.
11offline execution cases:9successful controlled cases match the unchanged
executed decoder exactly in full Pump amounts/reserve deltas;2original messages
fail their original minimum in the current bank and are excluded, not passed.
One original message succeeds unchanged. Current banks plus explicit local
payer/token funding are not historical pre-Entry state or ALT readiness proof.
Jupiter output fee is measured after Swap with exact1/85/9999bps floor rounding.
Burst4's explicit Pump leg has3same-bank successful component executions, all
numerically exact; entire multi-Swap execution remains Unknown. Full original
message isolation, signer and globally writable dependency-alias negatives pass.
Burst5 DynamicV2 output feeds the Pump input and cannot be inferred from outer
input; original-message rejection is retained. No claim that all5fallbacks are
repaired or that historical targets would have predictively triggered.

Rust/Cargo1.89.0:workspace605pass/0fail/3external Surfpool ignored;fmt,strict
workspace/all-target Clippy and three explicit Release targets pass. Final
conservative guard rechecks:62adapter+26Entry/loopback+7fixed-bank/wire tests pass,
plus1forensic v0 loaded-address test. Full605workspace run predates the final
additional v0 wire test;the7test recheck and strict all-target Clippy cover it.
The existing Monitor4000attempt pressure test passes in193.70s;no Monitor fix.
Monitor+Searcher-only Shadow completed15:44:09.888576–15:54:09.891578UTC,600.0s
after60s stable Synced/source/local-history readiness;apps stopped normally,
new early permissions empty. Sampled35363batches/1216124transactions,
exact-window2834ordinary+material positive observations,2777successful matches/
57known failed;25material estimates across all inputs,not new-profile admission.
New-profile captured effective matches3sell_v2+7output-fee sells;none material.
13distinct original targets+1v0 forensic re-read establish exact pool/side/input
for12successful samples (8identical quotes,4changed pricing prestates);1known
failed target. All12original cohorts reproduce recorded quotes. No isolated-buy
live sample;post-execution loaded addresses never count as prior ALT proof.
110intent rejection logs/43216diagnostic contention misses;no observed raw-Entry,
decode,429,frame or reconnect warning,not zero-loss proof. Per-profile evidence
budgets truncate later records. Executed-event RPC fallbacks0sampled;
background1056reads/93failures (87minimum-slot),not event RPC waits. Source-ready
throughout;READY10–49. Source/binary fence andSQLite check pass.

Independent Early simulate-only round completed16:03:24.199418–16:13:24.204390UTC,
600.0s after source/history/prewarm readiness60s stable. Only the3new profiles
enabled in this scoped override,actual.env unchanged. Native parser and startup
log verify Simulate/no live Smoke,legacy ATA preparer disabled,create/close
separately false,fund budgets0and empty acknowledgements. 150Material Events,
16published/received executed-fallback Triggers:13certificate-missing skips,
1Burst,1same-target context refresh and1same-target activation ignored without
restart/extension.42builds/42simulation reverts,all NoProfitableDirection,
0QuoteIncomplete/RPC simulation errors;CU62511–66440,P50/P95 66053. Simulated
signatures are not broadcast/landed identities. Triggered original signature
and simulation identity remain in early-summary.json;no own chain index exists.
The13misses cover2targets;chronological native validation logs report target ATA
missing before each miss. This uses existing logs,not new wallet/account reads;
creation was deliberately disabled. READY49–55,wallet RPC errors0,creations/closures0;historical rent/fee counters
are not this run's spending. 841observations/795successful counterparts/46known
failed targets,not841major events. No new-profile qualifying full client chain;
no isolated-buy live sample. 42intent rejection warnings,no observed429/frame/
reconnect/raw-entry warning. Sources/binaries/SQLite checks pass. All3owned apps
stopped by16:13:24.606751UTC;manual proxy retained. No threshold reduction,event
replay,window extension or funded rescue. Previous wallet journal/receipts were
not inspected by tooling. No real send,account creation/closure,wallet/config inspection,
dependency update, package install, commit or push. Prior run state is retained.
Evidence run: `/root/mev/arb-runtime/runs/shred-phase1-compat-20261114T145450Z-be1bed`.
`verification/offline-verification.json` and copied logs/tools retain exact
offline evidence; `shadow/` and `early-sim/` retain observations/deadlines/stops.
Next gate remains a fresh qualifying NEW-profile prediction through local Trigger
materialization,wallet admission,build and simulation;sample absence is not pass.
Keep these3early permissions default-off. If the qualifying target lacks account
readiness,any create/close/spending needs separate authorization. DynamicV2 input
remains deliberately unsupported rather than assigned a guessed amount.
[Scope and original samples](shred-fallback-compat-2026-11-14.md),ADR-101.

## Five-profile20-minute Smoke retry — completed 2026-11-14

Base `7bb8a61b0343657dfa81858265046212b1f963d0`, main, clean at entry;
contains pending-operation descriptor protection. Locked/offline three explicit
Release bins rebuilt with Rust/Cargo1.89.0,135Executor library+13binary tests and
four offline Bash wrapper cases pass. Source/config-only bounds and nine pinned
deployments checked. User manually launched the sole real Executor; no automatic
retry, source/ABI/policy/Program/dependency change, wallet/config inspection,
state deletion, systemd/deploy, commit or push.

Effective native window13:38:41.856514–13:58:41.856514UTC,1200s,duration-limit;
27147ms wallet startup excluded. Same20minute/count/amount/fees/ATA/guarded-close
budgets; five early profiles remain exploratory where independently unverified.
171Material Events,8published/received Triggers,6Bursts on4Tokens:5executed
fallback+1predicted.254manifest broadcasts/254ACK/254landed reverts;
0success/expired/unknown;all NoProfitableDirection,0QuoteIncomplete/other errors.
Terminal/details/financial/index evidence complete;all native/export/completeness
exit0;SQLite quick-check ok;producer sequence gaps0. Fees1296670lamports,actual
tip0,gross WSOL delta0,net after transaction fee+tip -1296670lamports,excluding
account maintenance/rent. AverageCU74384;ACK P50/P95 recorded0ms,max2ms with
integer resolution. No explicit freshness/context/Sender-capacity tick skips;
43/39/47/37/43/45broadcasts per1s Burst do not establish50TPS.

Predicted Burst3 target+first trade bothslot469348775 (our index193);local
estimate observation→submit3ms,submit→ACK1ms,Entry receipt lead6.468ms,
estimate-ready lead5.617ms;matched impact exact. Original target block index and
relative same-slot order were not independently queried. One of two other
Triggers was skipped on expired wallet proof;one merged into the existing
same-target Burst without restart/extension. Full paired signatures and six
latency samples retained in the linked report.

The pending-record panic did not recur. Latest wallet diagnostics69entries,
55READY,20Create/29Close reconciliations,0capacity deferrals/0wallet RPC errors.
These include possible pre-run recovery,not an exact new-operation ledger;
maintenance fees and rent Unknown,never mixed into arbitrage totals. Remaining
issue:10/38wallet diagnostic samples show READY0 (max71),one expired-proof client
skip. Renewal/control scheduling needs separate analysis;no stable-wallet claim.
Searcher source-ready240/240samples,READY25–62,event RPC fallbacks0sampled;
background baseline1724reads/293failures (290minimum-slot),not event RPC waits.
No observed429/frame/stream reconnect;this does not imply no transport loss:
sampled442intent drops/exact-window443intent-drop logs and5raw trace enqueue
misses;diagnostic busy67275. Selected305estimates:301successful-target matches,
4known failed,292/301movement exact,9deviations (-5..+4bps) still need attribution;
no selected match crosses the admission pass/fail classification. New split/
Stbot profiles are not individually certified by overall Smoke completion.

Same-run follow-up attributes all5executed fallbacks:Bursts1/6 are unsupported
Pump sell_v2(17accounts/24bytes);Burst2 is Jupiter single-hop PumpSellV4 with85bps
platform fee;Burst4 has Raydium+DLMM+Pump+DLMM outer swaps;Burst5 is Jupiter
DynamicV2/3steps/50bps/86accounts. Six bounded public transaction reads plus
same-head original-byte extraction replay support these findings. All5Entry
wire receipts are witnessed;Burst5's post-wire live stage remains Unknown.
The predicted v1 sample is pump-app-sell. No allowlist,queue,cohort,Program,
source,account or sending change. See report and `fallback-attribution.json`.

Owned apps stopped by13:58:44.215581UTC;user proxy left running;after-deployment
fence matched. All files retained,all254arbitrage records complete;no additional
RPC/account/send work started. Next:analyze wallet renewal/control interaction,
queue loss and residual numerical deviations before claiming broad acceptance.

Run `/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a`.
Native reports/manifest,logs/SQLite,`final-analysis.json`,
`impact-acceptance-analysis.json`,`latency-report.json`,`postrun-review.json`
are retained. [Detailed result, six signature pairs, timing and read-only
re-export](shred-split-retry-smoke-2026-11-14.md).

## Five-profile Smoke — startup aborted; wallet pending recovery fix 2026-11-14

Base `769db49031d16f6eac4e4df5829d5595efec6aa3`, main, initially clean.
User renewed1200s/30000total,1s/50attempt Burst,20ms pacing,60NEW ATA and existing
create/guarded-close/fund caps, then manually launched at13:16:50UTC. The new
split/Stbot permissions remain exploratory; no new-profile Shadow/client gate
is implied by this attempted run.

Startup passed Entry/source/Synced readiness with45READY Searcher scopes, but
wallet worker panicked at `worker.rs`'s `expect("pending record")`. Wallet startup
then timed out; native trading-window marker, Smoke report and exact broadcast
manifest were never created. This was NOT a completed20-minute Smoke. Monitor
has0attempts and0Executor events; Searcher-created rows in the `bursts` table
are not proof of actual Burst activation. Startup account-maintenance costs
remain Unknown, not zero. Owned Executor exited1; observer stopped Searcher then
Monitor by13:17:53UTC and left the manually managed proxy running. Export1 and
completeness2 reflect missing native reports; postrun analysis also exited1
because it expected a trading-window marker.

Source and two initially failing synthetic regressions identify the lifecycle
bug: before reconciliation, full-catalog directory rotation could evict an
unreferenced External descriptor whose submitted Create was still pending.
Successful chain evidence then accessed the missing record. Minimal fix pins
any pending operation's record against descriptor eviction and replaces the
panic with a fail-closed invariant error before RPC; reservations are retained.
No journal reset, ownership inference, retry creation or budget relaxation.
Four new cases cover active/reloaded pending Create rotation, inconsistent
record failure with retained funds, and ordinary unreserved descriptor eviction.
Only generated test journals/receipts were used. Rust/Cargo1.89.0:44wallet
subset tests,135Executor library plus13binary tests pass; fmt and strict locked/
offline workspace/all-target Clippy pass. All three explicit Release binaries
rebuilt successfully. Full workspace tests were not rerun for this narrow fix.
Real pending-state recovery has NOT run; runtime journal/receipts were neither
inspected nor changed by tooling. Evidence: `aborted-start-summary.json` and
`verification/wallet-pending-fix-verification.json`, tests/Clippy/build logs in
this run. Old launcher pins were deliberately not refreshed.

Initial application startup also exposed stale Release bins: combined `--example`
selection built tools only. Corrected with three explicit `--bin` targets and a
separate deployment-tool build before corrected startup13:09:37UTC. See
`verification/release-build-correction.json`; no stale binary was used by the
reported13:16 launch. Build documentation now requires separate selection.

No actual.env or signing-wallet read/edit, package install, policy/ABI/Program/
ALT change, commit/push, or automatic funded restart. Automatic approval rejected
an optional wallet-manager-state read as a sensitive-wallet-path inspection;
that check was cancelled, not retried indirectly. Analysis uses only current-run
logs/SQLite/manifest existence. A fresh manual run needs updated source/binary
pins and a new run directory; do not reuse this consumed launcher or delete its
marker. No claim of successful live recovery follows from offline tests.

Run `/root/mev/arb-runtime/runs/shred-split-live-20m-20261114T130401Z-8e1dec`.

## Jupiter parallel leg / Stbot preparation — offline acceptance completed 2026-11-14

Base `2089d420002f93c1d1840f8eaf062928a0d6718f`, main, clean at entry.
User requested narrow repairs against the two original Smoke targets. New
independent default-off profiles: `jupiter-pump-split-buy`, `stbot-pump-sell`.
The first attributes only the evidenced parallel plan's Pump input after its
known input fee, with canonical WSOL fee-ATA proof; no sibling estimate or
whole-route success is inferred. The second accepts only the exact seed-derived
WSOL setup/direct-sell/close sequence, not arbitrary Stbot calls. Old decoding,
Yellowstone, Trigger/Monitor wire, Executor/Program/ABI and policy remain intact.
No event RPC, new stream, dependency/toolchain or actual configuration change.

Both original v0/v1 messages now extract the correct profile/pool/input and
preserve original signatures. Same-state fixed deployed SBF verifies3successful
Jupiter Pump components plus2complete isolated Stbot sells, all5exact in full
Pump base/quote/reserve output. Each target's first controlled case retains its
entire original message unchanged. Current pricing banks are not historical
prestate: original Jupiter whole-plan execution rolls back at moved sibling DLMM
coverage; initial Stbot execution lacks seller tokens, then explicitly local
input funding permits complete original-message sell. No original pre-Entry
cohort or historical ALT readiness proof was retained/substituted.

Final native Rust/Cargo1.89.0: locked/offline workspace591pass/0fail/3external
Surfpool ignored; fmt and strict workspace/all-target Clippy and evidence-tool
builds pass. Correction discovered in subsequent live preparation: the combined
`--example` build did not rebuild the three application binaries. The old
three-Release-build acceptance claim is invalid; explicit `--bin` rebuild and
startup checks are recorded in the new run. New profile loopbacks verify material
permission-off/on, prior-slot/original-ingress/epoch checks, reconnect dedup,
disconnect invalidation and0event RPC. Malformed/fee/weight/account alias/opcode/
writable guards and fixed-spec/fixture hashes are covered. Nine deployment
headers match after tests; six capture reads plus one final fence use internally
selected MONITOR_RPC_URL, no retry/redirect/fallback. Existing user proxy retained;
no app startup, wallet/config inspection, installation, funds action, commit/push.

Real new-profile Shadow parity, qualified predicted Trigger/client readiness/
simulation and live landing remain unrun/open. No new send/ATA authority follows.
[Full evidence, exact targets and limits](split-prep-compat-2026-11-14.md), ADR-100.
Evidence `/root/mev/arb-runtime/runs/split-prep-compat-20261114-2089d42`.

## New-buy-enabled20-minute Smoke — completed 2026-11-14

Base `909aba8e7c84adaca9dd4596efce069040b320d2`, main, initially clean.
User renewed prior1200s/30000broadcast/1s-50attempt Burst boundaries with60newATA,
create/guarded-close,idle300s and existing fund caps; explicitly enabled
axiom-pump-buy alongside axiom-pump-sell/pump-app-sell,then manually launched.
No Jupiter early permission,policy/default/ABI/source/dependency change.

Native trading08:34:14.437518–08:54:14.437518UTC,1200s,duration-limit.193Material
Events:177outside universe,9strict local skips,7Triggers published/received.
Five client certificate-missing skips concern one Token;2actual Bursts use
executed fallback on2Tokens,43+30broadcasts. All73ACK/landed/reverted;43NoProfit,
30QuoteIncomplete,0success/expiry/unknown. Complete terminal/details/financial/
index records. Arbitrage fees372665lamports,paid tip0,gross0,net−372665.
13context-refresh tick skips,0visiblecapacity/blockhash skip marker. First source
observation→submit99/100ms,submit→ACK1/0ms;both first transactions land target+1
slot. Millisecond0is resolution,ACK/local terminal observation is not execution.

1282numeric recorded predictions reconcile1103success/179known failed/0unmatched
within retained set;0combined-policy major predictions or predicted activation.
New buy bounded trace14recognized,11outside intersection,2history misses,
1successful estimate/match with0bps movement and20.704ms receipt lead;new-profile
real activation gate OPEN. Two post-run original-input reads reproduce the live
rejections: Burst1Jupiter route_v2 49byte/53account plan fails prefilter. Full
original input confirms two parallel route steps(Pump94.19%/DLMM5.81%) and10bps
platform fee;current supported scope is fee-free single-step,so allowlist alone
cannot admit it. Burst2
has supported direct Pump sell plus unadmitted Stbot auxiliary program. Full
executed metadata shows that Stbot call prepares a temporary WSOL account;Pump
sell is a separate outer instruction. No generic Stbot permission is inferred. Both
entries were received early;v0/v1 decode succeeded,no impact cohort used. No
adapter/policy change or live restart. Queue rejects86effective-window/101lifecycle,diagnostic
contention51107,export drops0. No observed429/reconnect/frame/decode marker is
not zero-loss proof. Sampled event RPC0;background1405baseline reads/301min-slot
failures. Source ready240/240;Searcher READY29–63;wallet transient0,later59.

Native receipts24creates/17closes plus1exit-pending Create independently proved
finalized by two read-only EXECUTOR_RPC_URL calls:25known successful creates,
17closes;maintenance fees210000lamports,rent paid37820600,returned25709880.
Net extra rent locked12110720is a deposit,not arbitrage fee/profit. Native journal
still pending,unchanged by audit;do not clear it manually or double-charge the
chain supplement. Ordinary guarded journal recovery remains outstanding.

Rust/Cargo1.89.0,three latest locked/offline Release builds,nativepreflight and
four isolated Bash cases pass;no full Rust suite repeated for this runtime-only
run. Exact-manifest ReleaseMonitor/latency exports exit0,SQLitequick_check ok,
sequencegaps0,source/Release hashes and seven before/after deployment fences
match. Owned apps stopped08:54:18.199UTC;proxy retained. No restart,extra account
operation,Program/ALT change,config inspection,commit or push. Authority expired.

[Full results,signatures,timings,account recovery and artifact paths](shred-buy-live-2026-11-14.md).
Run `/root/mev/arb-runtime/runs/shred-buy-live-20m-20261114T082725Z-f765d2`.

## Axiom buy / Pump App branch compatibility — completed partial acceptance 2026-11-14

Base `49c2031e97bfe2e2867ec1e5835a0327cd3ebcff`, main, initially clean.
Independent default-off `axiom-pump-buy` implemented with strict setup/main
identity, parameter/account guards and canonical immutable six-account cohort.
Existing prediction math and curve-quote normalization reused; old profiles,
Yellowstone, Trigger, Executor, Program and ABI unchanged. New spec is explicitly
nonofficial evidence, pinned with original inputs, deployed code hashes and lock.

Two Pump App70-byte targets are actual USDC/WSOL/Token multi-hop; remain
unsupported under accepted single-Swap scope. Four fixed-deployment local SBF
cases preserve the same atomic current prestate and match complete quote/base/
reserve outputs; this is not historical prestate replay. No wallet/signing read.

Real Shadow:07:44:43.955–07:54:43.959UTC,600 effective seconds after readiness;
Monitor/Searcher only, new early allowlist empty.636 recorded predictions have
564 successful counterparts/72 known failures,0 unmatched within that recorded
set.27 new-buy original cohorts all have successful counterparts: input/CPI,
pool,side,curve quote and original-cohort replay agree27/27. Full base/reserve
values agree17/27;10 have changed execution prestate, reproduced with existing
curve math. Movement agrees25/27; the other two differ by1 basis point. Receipt lead P50/P95=12.243/41.907ms; estimate-ready11.432/40.501ms.
No qualifying major prediction, predicted Trigger or client simulation; gate OPEN.

Exact-window99 intent queue rejects and1 Malformed batch remain. Raw bad bytes
not retained, so cause Unknown; no decoder relaxation. No visible raw queue-full,
429,disconnect or frame marker does not prove zero loss. Sampled event RPC0;
background862 baseline reads/65 minimum-slot failures are separate. Diagnostic
contention36369 prevents an exhaustive event ledger. READY13–60; source-ready
samples stable. Owned Searcher/Monitor stopped07:54:44.161UTC; user proxy retained.

Actual Rust/Cargo1.89.0; locked/offline full workspace576 pass/3 external Surfpool
ignored, all three Release builds pass. Subsequent real fixtures:9 adapter and13
same-transaction tests pass;2 new material-v1 loopbacks and wire edit regression
pass. Final fmt and strict workspace/all-target Clippy pass. Explicit-database
Release Monitor exports pass; SQLite quick_check ok; seven deployment fences
and three Release hashes agree before/after. No install, real send, ATA operation,
production config/dependency/toolchain/ABI change, commit or push.

[Detailed evidence, commands and remaining gates](axiom-buy-compat-2026-11-14.md).
Run `/root/mev/arb-runtime/runs/router-branch-compat-20261114T071157Z-410b90`.
Next gate is a new qualified predicted event through real client simulation with
valid original-ingress route/wallet evidence; account operations require separate
authority. Adding this adapter alone does not repair missing wallet ATA evidence.

## Wallet and missed-Material diagnosis — completed 2026-11-14

Base `387e755d96a928bf011dc618d84e2f31efa6a3ed`, main, initially clean.
All three received Triggers concern one admitted Token-2022 mint. Historical
04:56:33.309UTC background target-ata-missing precedes all3 ingress certificate-
missing results. A fresh six-call public-key-only EXECUTOR_RPC_URL audit confirms
current canonical ATA absent, mint/shared prerequisites valid. Creation was
independently prohibited, so no proof is expected; no catalog/RPC-error cause
or production wallet defect is established. Unsigned one-ATA proposal:
rent1513840lamports/base-fee estimate5000; no account operation authorized/performed.

All124 original material identities classified:96 input/extraction/structure
unsupported,17 outside intersection,2 local ALT missing,2 OutsideRetained cohort
misses,7 original diagnostic Unknown.62 bounded SEARCHER_RPC_URL transaction
reads all pass (48v1/10v0/4Legacy). The three actual Triggers reproduce unsupported
input:two Pump App70-byte variants/one Axiom nonmatching sell encoding. Adding
an ATA alone cannot make these supported Shred inputs. The two cohort misses
lack four unsubscribed dependencies each; no late-state substitution or cap change.

Minimal repair only to diagnostic shred-event-audit: reuse official production
wire projection for Legacy/v0/v1, detailed extraction stage, strict identity/key/
raw-padding checks, no redirects; v1 mutation probe explicitly unrun. Three
helper tests and40 wallet-preparer tests pass, including new missing-ATA/no-create/
no-cold-rescue actor regression. Actual1.89.0,locked/offline Release audit tools,
fmt and strict workspace/all-target Clippy pass. No production parser/prediction/
Trigger/Executor/Program/ABI/wire/config/threshold change, installation, live
observation, fund action, commit or push. Full workspace and unchanged application
Release binaries not repeated for this diagnostic/test change.

[Full audit and next gates](shred-readiness-gap-audit-2026-11-14.md).
Evidence `/root/mev/arb-runtime/runs/shred-readiness-audit-20261114T052533Z-fefdd8`.
Predicted-source real client simulation remains unpassed; new branches require
separate schema/execution evidence, missing ATA requires explicit fund authority.

## Predicted-source client acceptance — observation completed 2026-11-14

Base HEAD `e84ad225f8c8a8b1c655ddfa8bb6155038e5e8c5`, initially clean.
Only Rust change is a credential-free actual Trigger Subscribe success log;
no parsing/scheduling/account/policy/wire/ABI/dependency change. Two existing
Trigger-intake tests, fmt, strict locked/offline all-target workspace Clippy and
all three Release builds pass with actual Rust/Cargo1.89.0. Full workspace not
repeated for this log. No installation, fund operation, commit or push.

Run `/root/mev/arb-runtime/runs/shred-predicted-chain-10m-20261114T045423Z-a44f2b`:
client actual subscription04:54:24.023UTC precedes Synced; source/pool/history/
wallet readiness then gates effective04:57:24.166–05:07:24.169UTC,600.0s.
Simulate/send=false/create=false/close=false independently verified. No replay,
threshold relaxation, production config inspection/change or window extension.

**Predicted-source full client simulation remains unpassed.** Exact window:
278 numeric predictions,257 successful counterparts,21 known target failures,
zero unmatched within that observed identity set; no qualifying material
prediction or predicted publication. Three executed Trigger publications reach
the client; all fail wallet ingress with certificate-missing. No Burst, build,
simulation, broadcast or ATA operation. Missing certificate does not prove a
missing ATA. Whole lifetime also has no material comparison or predicted Trigger.

Local matched receipt lead P50/P95=11.620/27.657ms; estimate-ready lead
10.504/26.706ms. These are reception evidence, not chain execution timestamps.
READY19–55, sampled event RPC fallback zero. Background baseline reads1016 /
minimum-slot failures114 remain distinct from event RPC. Exact logs85intent
queue rejects; sampled diagnostic contention30277/export drops0. No visible
429/reconnect/frame marker; no zero-loss or exhaustive coverage claim. Unknown
state2386, impact failures26 show limits beyond non-material supported estimates.

Owned Executor→Searcher→Monitor stopped05:07:24.772UTC; user proxy retained.
SQLite quick_check ok; explicit-database Release exports pass; all seven fixed
deployment fences and three Release hashes agree before/after. Full report,
resource counts, coverage limits, exact errors and retained evidence:
[predicted-source acceptance](shred-predicted-chain-acceptance-2026-11-14.md).
Next gate remains a new qualified predicted event with original-ingress route/
wallet proof through actual client simulation; no new live-send/account authority.

## Router evidence closeout — partial acceptance completed 2026-11-14

Operator requests five quote attributions, fresh real Axiom comparison and
qualifying prediction→Trigger/client simulation. Base HEAD `724ad2dadb264f4cc3b970f698c461a2a9486556`
was clean. No funds/account/Program/ALT/install operations, commit or push.

All five historical quote differences now have exact ordered numerical
explanations using ten bounded block reads, unchanged Rust math and actual
emitted reserve/fee fields. Cases1/3: one preceding same-slot Swap each; case2:
nine same-slot Swaps plus creator fee55→50bps; cases4/5: one/three Swaps in the
intervening slot while retained contexts lag by two. Every adjacent base and
effective-quote transition agrees. Original old cohort bytes still do not exist;
this does not reconstruct every in-memory historical write/configuration.
No quote formula/threshold/prior-slot safety change was needed.

Opt-in finite new-router lifecycle/cohort capture now preserves original pricing
accounts for future replay without event RPC or another stream. Worker encoding/
I/O, nonblocking admission and per-profile record/account/byte/queue bounds have
regressions and exact adjacent .env.example comments. No Executor/Yellowstone
behavior, shared wire, dependency/ABI/pin change. Three historical real Axiom
transactions additionally verify input/CPI/executed math. Helpers are checked-in
Rust examples; raw public blocks/accounts stay in private runtime evidence.

Run `/root/mev/arb-runtime/runs/shred-router-closeout-10m-20261114T041452Z-50270a`:
effective04:18:53.455–04:28:56.584UTC,603.1s from a600s/five-second-poll limit.
Native preflight forces Simulate, send/create/close false; production .env is
not inspected/changed. Three profile permissions apply only to this no-fund test.
488 predictions/464 confirmed counterparts/24 target failures, zero unmatched
within that observed set. Fresh Axiom3: pool/side/input agree, all original
cohort quote replays exact; actual quote/movement2/3 exact, other case has
observed reserve changes. A96-signature supplemental selection retains86
resolved exact original-cohort replays and10Unknown audits; actual quote equality
is lower when execution reserves change. Do not call that exact future parity.

**Predicted full client simulation still unpassed.** Only material prediction
was an Axiom startup sample before client subscription, traced explicitly to
prediction-no-subscriber. No qualifying prediction in the effective window.
Do not replay it, lower gates or extend observation. Whole-run one executed
fallback Burst:479builds,477NoProfitableDirection simulations,2capacity skips;
zero real broadcasts, successes or ATA operations. It is not a predicted pass.
Three other received Triggers failed wallet readiness. A later independent
no-fund window needs the client subscribed/ready before eligible new events.

Native1.89.0; full locked/offline workspace564pass/3externalSurfpoolignored.
Latest added ordering/fresh-cohort cases separately included in8same-transaction passes;
2capture budget/immutability tests pass. Final strict all-target Clippy,fmt,
three locked/offline Release builds pass. Initial sandbox port-denied loopbacks
and helper reactor failure are retained, with passing corrected runs. All owned
processes stopped; user proxy remains running. Release hashes unchanged during
observation/final rebuild; overlapping local regression/helper compilation means
resource numbers are not an isolated latency benchmark. Full details/artifacts:
[closeout report](shred-router-closeout-2026-11-14.md).

## Shred router compatibility — implementation/Shadow complete 2026-11-14

Operator approves the revised plan with three constraints: preserve existing
Yellowstone/prediction/Trigger/Executor behavior; reject ambiguous attribution;
compare new paths against execution before enabling their early activation.
Base HEAD `6ecab6f54ab0278a323095a8882b92a5a5d04705` is clean at start.
Actual project-selected Rust/Cargo 1.89.0 verified. Scope: minimal Pump App and
Axiom input adapters plus the specifically evidenced Jupiter rejection, using
the existing typed intent/prediction boundary. First establish pinned schema
and deployment evidence; no guessed pool/amount/fee mapping. Six historical
targets are parser fixtures, not historical prestate replay. New early paths
remain disabled pending independent acceptance. No real send, ATA creation or
closing is authorized in this task.

Implemented narrow Pump App sell, Axiom setup+sell and compact Jupiter buy
input profiles. No official Pump App/Axiom IDL was found at their standard
addresses and the operator has no additional source; the new hash-pinned specs
explicitly are evidence profiles, not official ABIs. Six original v1 messages
now pass production extraction with preserved identity. Twelve successful
controlled local SBF cases (original-sized/small input, local-only funding and
lowered output/reference limit) match the unchanged Yellowstone event decoder
and existing estimator in base/quote/effective-reserve fields. They use atomic
current banks, not historical prestate. Axiom quote movement includes virtual
reserve changes. Only the new Jupiter buy profile normalizes its fee-inclusive
input to the executed curve quote; old outputs/math remain unchanged.

Locked/offline workspace regression: 558 passed, 3 external Surfpool cases
explicitly ignored/unrun. Latest same-transaction four-test suite separately
passed after adding retained execution logs. Strict all-target workspace Clippy,
formatting, and all three locked/offline Release builds passed. Cargo.lock,
toolchain, shared wire, Yellowstone parser, Executor and Program are unchanged.
No commit/push. New profile activation defaults off via the precisely documented
SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST; loopback verifies blocked/explicitly admitted
paths keep original ingress and issue no event-time RPC.

Remote phase: bounded 10-effective-minute Shadow, Monitor+Searcher only,
run `/root/mev/arb-runtime/runs/shred-router-shadow-10m-20261114T030222Z-1ba92b`.
All seven upgradeable deployment pointers/slots match the fixed capture before
startup and after observation. Existing native proxy is operator-started. Send/create/close remain
disabled and no Executor is started. Cold snapshot/replay and 60-second source
and prewarm stability are excluded. Effective window 03:10:05.753–03:20:06.013 UTC,
600.3s. Sampled wire counters: 29,969 batches/1,004,628 transactions, zero decode
rejects; the pipeline sample starts 41.889s before the effective window. Exact
Monitor: 307 estimates, 289 executed counterparts, 18 target failures, zero
unmatched in that observation identity set; all estimates are below material
admission. All 289 counterparts were fetched in bounded batches: 59 Pump App,
one new compact Jupiter, 226 existing paths, three Unknown audit results. Pump
App pool/side/movement and input/CPI identities match 59/59; quote matches 54/59.
The five quote differences are retained and not declared solved without the
original live cohort. Jupiter's one sample matches pool/side/quote/movement.
Axiom has no matched estimate; real parity remains Unknown. New-profile material
Trigger and full client simulation remain unrun, not passed. Counterfactual
fixtures do not prove all six historical targets would activate.

Full banks/helper source/original evidence are retained in `evidence/`, final
test/build logs and hashes in `verification/`. The retained 59-input/CPI test
raises the protocol suite to 50 pass; the latest same-transaction suite has four
pass. The preceding full workspace's 558 pass/3 ignored result was not repeated
solely for this added fixture/test. Final fmt/strict Clippy and all three Release
builds pass. Details: [router acceptance](shred-router-compat-2026-11-14.md).

Exact-window logs record 358 parsed-intent rejections and one Yellowstone
disconnect; sampled aggregate queue_dropped is 334 with different boundaries.
No visible raw Entry queue-full, HTTP429 or compression/frame error was found;
diagnostic contention is 38,680, so this is not a zero-loss claim. Warm READY
samples 0–59; background baseline reads 991, minimum-slot failures 121, event
RPC fallback zero. Searcher peak RSS 368.43MiB/mean 25.28% of one core. New
activation allowlist remains empty. All owned Monitor/Searcher processes are
stopped, no Executor started, operator proxy left running. The sampler's cold
startup false-exit incident and correction are in `observer-attempt-1/`.
No live send/account operation is authorized by this acceptance result.

## Impact-policy 20-minute live Smoke — completed 2026-11-13

Base HEAD `b5ac81b114f69a884a01d7bea3d34066d8c978da` was initially clean.
The operator renewed real-send and ATA create/close authorization. ADR-097
minimally raises only the Smoke new-target-attempt ceiling from 50 to 60,
with precise example comments and a boundary regression: 61 rejects and old
lower values remain valid. No dependencies, locks, ABI, Program, private `.env`,
fees or concurrency changed. No commit/push was performed. Actual Rust/Cargo
1.89.0, 143 Executor tests, strict locked/offline workspace/all-target Clippy,
formatting, all three latest locked/offline Release builds and four isolated
Bash launcher cases passed. The preceding 547-workspace-pass/3-external-ignored
result was not rerun for this parser boundary; the zsh fixture was not run
because zsh is absent.

Run: `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924`.
Profile: 1200 seconds/30000 broadcasts; 1-second/50-attempt Bursts, 20 ms spacing,
1000 ms activation age; new ATA cap 60, directory 80, rent 0.2 SOL, rolling
24-hour creations 100, cumulative maintenance 0.2 SOL. The operator separately
approved 300-second idle grace for this run; code default 3600 remains unchanged.
Native configuration preflight explicitly aligns Entry movement/amount policy
with actual executed policy; private thresholds are not reproduced here.
AMS HTTP SWQoS-only, dynamic 0.005–0.25 WSOL, best-direction, CU 350000,
price 300 micro-lamports and tip 5000 lamports are retained.

The operator manually launched Executor at 17:28:35 Asia/Shanghai. Native
Send/create=true/close=true matches authorization. Actual trading window:
17:28:58.820097–17:48:58.820097, excluding 23094 ms of wallet startup.
654 executed Material Events; 15 Triggers all received; six Bursts/two Tokens.
All activation sources are executed Yellowstone fallback, with zero predicted
Triggers. 221 unique broadcasts all ACK and revert: 164 NoProfitableDirection,
57 QuoteIncomplete; zero success/expired/unknown. Terminal, details, financial
and index records are complete. Release Monitor exact-manifest export, client,
tee, completeness and latency-export exit codes are all zero. Fees 1128205
lamports, actual tip/gross WSOL zero, net −1128205. Average CU 87327; ACK P50/P95
recorded 0 ms (sub-ms counter resolution), max 2 ms. There are 33 context-refresh
skipped ticks and no explicit sender-capacity/stale-blockhash skip markers.
All Bursts time out without extension. First detect→submit: 57/77/41/71/229/172 ms;
first ACK: 0–1 ms; all first transactions land in target slot +1. Original/first
signatures, slots, zero-based indexes and local stage timestamps are saved.

59 confirmed immutable account receipts: 14 creates/45 closes, no pending
operation. Rent paid 21168360, returned 68072000 and maintenance fees 295000
lamports are separate from arbitrage fees. Directory 80→56, Managed 62→31,
LegacyUnverified 15 unchanged; last diagnostics: 52 READY, 39 required, zero
deferred. The new-attempt cap is not a required creation count. Safe reclamation
and later admission are demonstrated, but stable wallet readiness is **not
passed**: 17 of 38 native diagnostic samples show zero READY. Nine client
misses: six entry-not-admitted, one certificate-missing, two certificate-expired.
Shared bounded query budget and awaited actor control work provide a concrete
renewal contention path; per-operation causal attribution remains unmeasured.
Last wallet diagnostics show 1134 RPC admissions/zero errors. Cumulative fee
value 605000 lamports must not be assigned entirely to this run.

264 persisted Entry predictions: 256 successful-target matches/eight known
failed targets/zero unmatched; all have strictly-prior version proofs.
244 movement matches are exact; residuals span −19…+79 bps. Zero predictions
qualify both conditions; 229 amount-passing weak-impact observations are
filtered. Matched receipt lead P50/P95: 13.108/39.718 ms; estimate-ready:
11.880/38.831 ms. Actual new-policy predicted Burst/landing/profit remains
unverified. All 240 source samples are ready; Searcher READY 52–63; event RPC
fallback delta zero. A separate periodic interval reports 1184 background
baseline reads/358 minimum-slot failures/zero rate-limit counters. No explicit
429/frame/disconnect/raw-Entry-full logs, but 600 intent drops and 72481
best-effort diagnostic try-lock misses preclude zero-loss claims. DB quick_check
is ok; source/all three binary hashes match. Owned apps/observer stopped by
17:49:03.845; the original manual proxy is retained and host identity verified.
All files are preserved; no rerun occurred.

Same-signature follow-up now establishes why those six Burst targets did not
use Entry: all six arrive first and decode as v1, but five unadapted wrappers
(`6Vo324…GuTAB` twice, `FLASHX8…PtxB9` three times) fail target prefilter;
one Jupiter route_v2 passes plan prefilter/lookup then fails full router
extraction. All stop before cohort/impact checks, distinct from the 264 numeric
predictions. Six bounded post-window configured-Monitor-RPC transaction reads
confirm inner Pump calls for the wrappers; exact Jupiter account rejection
predicate remains untyped. Evidence: `six-burst-shred-rejections.json` and
`six-target-attribution.json` in the same run. No code change or trading restart.

Next priority: wallet certificate renewal continuity during create/close,
retaining safety and budgets, with separate validation of any fix. One detected
route's unrecorded downstream disposition remains Unknown, not a missing chain
result. Full report, six Burst references and evidence:
[shred-impact-live-2026-11-13.md](shred-impact-live-2026-11-13.md).

## Entry predicted movement admission — implemented; full client simulation OPEN

2026-11-13,ADR-096,base48ad70de574a153a8995a86c9b9e8ff1a76f6c54(initially clean).
User approved complete local single-pool impact plus an inherited amount floor.
New Entry overrides inherit actual executed policy when unset;old explicit
amount overrides remain effective and need private operator migration. No
actual .env edit,dependency/toolchain/lock/IDL/Program/fee/cadence change or
commit/push. Pure Yellowstone unchanged;low/unknown predictions cannot veto its
executed fallback,published-event dedup and bps preemption retained. Full local
cohorts and checked fee-free single-hop projections implemented;unknown output
fees,CPI,protocol-v2 and unsupported state remain fail closed.

Rust/Cargo1.89.0:547workspace tests passed/0failed,3external Surfpool explicitly
ignored/not run. Existing Monitor4000-attempt stress test completed. Strict
locked/offline workspace/all-target Clippy,fmt,all3locked/offline Release builds
passed. Initial sandbox socket failures were not passes;authorized loopback
rerun resolved them. Detailed code boundary:[shred-impact-admission.md](shred-impact-admission.md).

Real Shadow15:52:30–16:02:31Asia/Shanghai,601.1seconds:135predictions,
132successful-execution matches/3failed targets/0unmatched,122exact movements,
other residuals−8…+1bps.1both-gate sample exactly matches executed amount/movement;
receipt/estimate-ready leads7.594/6.927ms. All135strictly-prior proofs. No Executor.
Run `/root/mev/arb-runtime/runs/shred-impact-shadow-10m-20261113T074924Z-7de816`.

Early simulation16:05:41–16:15:41Asia/Shanghai,600.3seconds after stable source/
route/history and local wallet readiness:151predictions,147execution matches/
4failed targets/0unmatched;133exact movements,other residuals−10…+2bps.1qualifying
prediction(3.568516823SOL,1224bps)matches exactly and publishes/delivers a Trigger,
estimate-ready9.807ms before Yellowstone.14Triggers(1predicted/13executed),but
0Bursts/builds/simulations. All14client ingress misses:entry-not-admitted.
Wallet catalog80full(62Managed/15Legacy/3External),20current requirements deferred;
existing guards prohibit simply forgetting managed/unknown records.6bounded
public-key-only EXECUTOR_RPC_URL audit calls show this target's ATA currently
absent,mint/sharedWSOL valid;this is not historical ingress proof. No wallet file
loaded by audit. Client Simulate and ATA preparation/create/close independently
disabled;0broadcasts/0account operations,client exit0. Allowned apps stopped,
manual proxy left running. Run:
`/root/mev/arb-runtime/runs/shred-impact-early-sim-10m-20261113T075225Z-61050e`.

Both121/121source-ready samples,eventRPCfallback0,no explicit429/frame/reconnect
in exact windows.192/156intent-drop logs and38131/32491diagnostic try-lock misses
preclude zero-loss claims;separate periodic intervals/counts are documented.
SQLite checks/source+binary hashes match at capture. Final public example comment
clarification preserves active assignments and binaries,with measured example
snapshot and before/after evidence;actual .env untouched. Full report and paths:
[shred-impact-acceptance-2026-11-13.md](shred-impact-acceptance-2026-11-13.md).

**Not passed:**complete predicted Trigger→wallet READY→build→simulation;no actual
new-policy send/landing/profit or real qualified routed/v1 activation acceptance.
Next resolve bounded wallet catalog/account preparation under separate scope and
spending authorization,or observe a fresh independent event for existing ready
accounts. Do not replay cold/expired events,relax gates,expand capacity,delete
ownership records or enable account operations implicitly. No further run started.

## AMS HTTP 10-minute live Smoke — completed 2026-11-13

User renewed the preceding 10-minute mainnet Smoke authorization after privately
configuring official AMS HTTP; prior explicit plaintext-transport consent remains
applicable. Pinned HEAD `2f14c5bdacbf86a0030ae33ea49fde1172ae86d3` was clean.
Project-selected Rust/Cargo1.89.0 and all3 `--release --locked --offline` builds
passed. No production-code, dependency, Program or private configuration changes.
Native application configuration preflight confirms actual official AMS HTTP
and the authorized boundary without printing endpoints, opening the signing
wallet, querying RPC or sending. Four isolated Bash launcher cases passed,
including console tee, exit-code precedence and duplicate-launch rejection;
the repository zsh fixture was not run because zsh is absent.

Run: `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb`.
Monitor then Searcher started11:20:20Asia/Shanghai. At11:23:20Asia/Shanghai,
the explicit readiness check accepted Synced/source-ready,Entry/history ready,
9READY scopes and60.2seconds continuous route/source stability. The operator separately restarted the pinned
LocalShred proxy; binary/checkout and existing access guard match. The operator
manually started Executor at11:24:51; its authorized signer and Send/create=true/
close=false boundary match. Wallet startup completed at11:25:14.963699; the actual
600-second trading window ended11:35:14.963699. Profile retained
600seconds/30000broadcasts,10second/500attempt Bursts,independent newATA cap30,
durable rent/rolling-creation/maintenance budgets and close=false. Application
trading-window start excludes cold preparation; result collection is bounded
at300seconds. Final754unique broadcasts/allACK/allreverts,0success/expired/unknown;
467NoProfitableDirection/287QuoteIncomplete.406executed Material Events,
7eligible Entry amounts,6Triggers/6Bursts/1Token;all6activation sources are
Entry amount,directLegacy,not executed fallback or real routed/v1 acceptance.
First submit after nominal observation2–10ms;5of6first transactions land in the
target slot at a later index,1next-slot. Native ACK P50/P95<1ms(recorded0),max1ms,
versus preceding globalHTTPS10/18ms;different live runs do not isolate causality
or establish exact chain execution time. All754details/financial/index records
complete;all4exit checks0,DBquick_check ok,source/binary hashes match.
Fees3849170lamports,actualtip0,grossWSOL0,net−3849170lamports.2newATA/0close,
maintenance10000/rent3027680 separately,no pending operation.120/120source-ready,
READY15–57;eventRPCfallback0,background908baseline reads/162minimum-slot failures.
21intent-drop logs and35110diagnostictry-lockmisses preclude lossless claims;
no explicit429/frame/raw-full/disconnect observed inside the trading window.
1125ticks wait for refreshed execution context;5Bursts stop on context-failure
feedback,1times out. Allowned3processes stopped11:35:16,proxy left running.
This establishes actual authenticated AMS HTTP ACK/chain closure and additional
direct Entry amount activation samples;amount-origin complete quote/profit and
real routed/v1 activation remain open. Only operational docs changed,no commit/
push or additional trading restart. Details and evidence:
[`ams-http-live-2026-11-13.md`](ams-http-live-2026-11-13.md).

Six-Burst timing follow-up uses existing logs/SQLite only,no new RPC or startup.
Original Entry wall receipt anchors are estimated from ready-log timestamp minus
candidate_age_ms,checked across467/52/68/56/50/61samples. Approximate receipt→
first submit is10/3/9/3/4/12ms;the earlier9/3/8/3/2/10ms starts at the main-loop
valuation record. Recorded Entry-vs-Yellowstone receipt leads are
11.681/15.384/12.030/8.091/4.998/17.246ms. Yellowstone absolute receipt estimates
remain distinct from the later comparison-event timestamps. First native ACK
durations are<1/<1/<1/<1/<1/1ms;Monitor event deltas1/0/0/0/0/1ms use independent
wall-clock millisecond boundaries. Absolute receipt estimates are not persisted
microsecond wall timestamps. Per-Burst identities,stage tables and methods are
in the report;runtime `burst-timing-analysis.json` and `burst-timing-summary.csv`
retain the calculations. Only documentation/analysis artifacts changed.

## Sender HTTP variable rename — 2026-11-13, verified

Operator narrowed this task to configuration naming/comments only. Runtime
now reads `HELIUS_SENDER_ALLOW_REGIONAL_HTTP`;the former
`HELIUS_SENDER_ALLOW_AMS_HTTP` name is no longer consumed,no alias is added.
Default-off/strict bool and current AMS-only HTTP allowlist are unchanged;
FRA/EWR/other HTTP are not enabled by renaming. Private configuration is left
for the operator to rename. Only the config key/error/test expectation and
matching .env.example/operations/ADR notes change. No Sender transport logic,
actual .env/wallet,services,sending,account operations,dependencies or Program
changes. Base `be49ead1e280686dc1d433b3073bed33cefb67f7`,initially clean;
only5intended files changed and sender.rs itself is unchanged. Targeted config
tests11passed/0failed,strict workspace/all-target Clippy,fmt/diff and all3
locked/offline Release builds passed on project Rust1.89.0. Evidence:
`/tmp/regional-http-rename-tests.log`, `/tmp/regional-http-rename-clippy.log`,
`/tmp/regional-http-rename-release.log`, `/tmp/regional-http-rename-fmt.log`.
The older541-test record below belongs to the preceding AMS implementation;
full workspace/provider/live tests were not repeated for this name-only change.

## Official AMS Sender HTTP opt-in — implemented/offline verification passed

User explicitly accepted plaintext API-key/signed-transaction transport to the
official AMS endpoint and requested minimal compatibility development only.
Base `e2a5a42436ce894545bda92744094842af686c4b`,initially clean. ADR-095 adds
default-off `HELIUS_SENDER_ALLOW_AMS_HTTP`,restricted to official AMS HTTP port80;
the existing HTTPS parser/default and all auth/routing/fee/cadence checks remain.
No actual .env/wallet access,runtime configuration edit,production process start,
real broadcast,ATA operation,Program/dependency/schema change or commit/push.

New tests cover explicit opt-in,strict bool,origin/path/port/query rejection,
redacted errors,HTTPS compatibility and actual loopback redirect non-forwarding.
Initial restricted-sandbox lib run had118passed/10socket-permission failures;
it is NOT a passing regression. The loopback-enabled full workspace rerun then
passed541tests/0failed,with3external Surfpool scenarios explicitly ignored/not
run. The existing Monitor4000-attempt pressure regression completed successfully.
Ten separate native ExecutorConfig process cases with cleared environments and
synthetic non-secret settings verify default/explicit AMS,HTTPS,malformed bool,
FRA/nondefault-port rejection and ordinary-RPC ignore semantics;no dotenv/wallet/
RPC/send was used. Strict workspace/all-target Clippy,fmt/diff and all3
`--release --locked --offline` builds passed on project Rust/Cargo1.89.0.
Existing persistent client,credential-free5s warmer,no redirects,retries,cadence,
tip/envelope and send/account permissions are retained.

Evidence: `/tmp/ams-http-workspace-tests.log`, `/tmp/ams-http-clippy.log`,
`/tmp/ams-http-release.log`, `/tmp/ams-http-fmt.log`,
`/tmp/ams-http-native-config-results.json` and `/tmp/ams-http-verification.json`.
Only6intended files changed:Sender/config,.env.example and threehandoff/ADR/docs;
no lock,toolchain,ABI/schema,Program,private runtime configuration or user changes
were overwritten. Authenticated AMS `/fast`,regional quota,live ACK/landing
comparison and any new mainnet trial remain unverified and unauthorised.

## Typed Entry amount exploratory live Smoke — completed 2026-11-12

User explicitly renewed the bounded live/account authorization after the completed
Shadow/no-send stages. Code HEAD `5ca20bde62795dfadb2f229da414a01ef29921b4`
was clean at preparation. All3 Release binaries were rebuilt with project-selected
Rust/Cargo1.89.0 and `--locked --offline`; their SHA256 values still match the
measured no-send release. No production-code, dependency, Program or threshold
change is part of this preparation.

Run directory:
`/root/mev/arb-runtime/runs/shred-amount-live-10m-20261112T094037Z-aae0ce`.
Monitor then Searcher started at17:41:48Asia/Shanghai. At17:44:50Asia/Shanghai,
the explicit readiness check accepted Synced/source-ready,Entry/history ready,
24READY scopes and60.9seconds continuous route/source stability. The operator
manually started this run's Executor script at17:46:07; the production trading
window began17:46:30Asia/Shanghai after wallet startup. Actual startup confirms
Send/mainnet,authorized signer,600s/30000,Burst10s/500,SWQoS and independent ATA
create=true/close=false. The first amount-origin Burst was observed,including
52ACK/52QuoteIncomplete reverts and protected context-failure termination. This
is a real activation sample,not proof of complete amount-origin quotes. Two
executed-fallback Bursts subsequently appeared,including one successful trade.
Final600s window17:46:30.705–17:56:30.705Asia/Shanghai:982unique broadcasts/all
ACK,1success/978reverts/3expired/0unknown. All979landed details,financial metrics
and indexes complete;Executor/tee/export/completeness exits0.3Triggers/3Bursts/
3Tokens:1directLegacy amount(52QuoteIncomplete),2executed fallback(466/464).
The second eligible amount was locally rejected for an empty quote window.
Amount sample target468480417,prior468480416/version1316,first own468480418;
receipt/valuation-ready lead9.853/9.269ms,observation→submit4ms,submit→ACK17ms.
Sole success is fallbackBurst2's108thbroadcast,not amount-origin profitability.
Fees4997795,actualtip5000,grossWSOL618565,net−4384230lamports.15newATA/0close,
maintenance75000/rent22707600 separately;no pending account operation.
120/120source-ready,READY31–62;42intentdrops,0observeddecode/HTTP429/frame/
disconnect errors,42204diagnostictry-lockmisses. Background604baseline reads/
185minimum-slot failures,eventRPCfallback0. All owned3processes stopped17:56:34.
Real direct-Legacy amount→Trigger→wallet→build→Sender→chain closure demonstrated;
complete amount-origin quote/fill,real v1/router activation and lossless coverage
remain OPEN. No restart,threshold/fee/Program change,commit or push.
Existing manual proxy is retained. Its pin/hash,existing Entry access guard and
NTP synchronization were checked.
Exact authorized envelope and test limitations are recorded in
[shred-amount-live-2026-11-12.md](shred-amount-live-2026-11-12.md).

Native production configuration parsing passed without signer/RPC/send; Bash
syntax and four isolated wrapper exit/tee/duplicate-launch fixtures passed.
The repository's separate old zsh wrapper fixture could not run because zsh is
absent; no software was installed. This is not counted as a passing check.
Current complete-quote and real v1/router activation gaps remain explicitly OPEN;
the user accepted an exploratory live trial with all existing guards retained.

## Shred typed large-trade intents and bounded router support — implemented; quote gate OPEN

User approved implementation after review: Entry amount admission, preserved
Yellowstone movement fallback, local nominal sell valuation, same-event known
below-threshold suppression in Early only, and no amount/cross-kind preemption.
Base c82ce49a9c037a4674cb80cc211b39d93160e271; initially clean. Router support
requires pinned schemas and exact single-hop amount/account attribution. Unknown
custom programs remain unsupported. Trigger/Monitor upgrades must be coordinated;
the on-chain Program/ABI and transaction envelope policy remain unchanged.

Implementation now includes typed LargeTradeIntent with absent movement,
minimal prior-slot nominal valuation, current Jupiter route_v2 attribution,
Early-only negative admission and no amount/cross-kind preemption. Old impact
arithmetic remains tested but is not the amount trigger gate. Trigger4/Monitor6
are coordinated, with additive nullable persistence and public receive-vs-ready
lead fields. No event-time RPC, new external subscription or Program change.
ADR-094 and shred-large-trade-intents.md describe the precise support boundary.

Offline production decoder replay of original6: only Burst3's fee-free Jupiter
route is attributable now; Burst1/4 have nonzero platform fees,2/5/6 custom ABIs
remain unknown (Burst2 execution contains multiple AMM Swaps). No historical
cohort/valuation/activation proof follows from extraction. Current router IDL
comes from public on-chain Anchor metadata at468439910; it is not executable
identity evidence. Existing Pump/Meteora/Executor pins are unchanged.

Final full workspace536passed/0failed;3external Surfpool scenarios explicitly
ignored/not run. Monitor4000-attempt pressure regression completed. Includes the
v1 Jupiter→actual loopback Entry/state workers→sealed prior nominal valuation
with no event RPC, and both reasons through Feed/wallet/Burst/build/simulation.
Strict workspace/all-target Clippy,fmt/diff,IDL hashes and all3locked/offline
Release builds passed. Rust/Cargo1.89.0 remain project-selected;no SDK/dependency/
toolchain change. After real windows only one test file was extended;production
source and all3Release hashes are identical to both measured runs. See each
final-verification.json. Initial socket denial/stale impact-counter assertions
were explicitly fixed/retested,not counted as passing evidence.

Partial Shadow at `shred-amount-shadow-10m-20261112T075149Z-1f6d65` was stopped
by the agent after145.1effective seconds to correct an observability gap: ordinary
below-threshold known values were not entering amount/executed correlation. Its
artifacts remain, and it is NOT a completed600s acceptance. No trigger threshold
or strategy guard was changed. Correlation now journals every qualified positive
nominal observation independently from amount admission. A new regression proves
this does not activate work or suppress Shadow executed fallback; Searcher binary
20tests, strict Clippy, fmt/diff and all3Release rebuild passed afterward.

Corrected Shadow completed16:05:10.670–16:15:11.072Asia/Shanghai,600.4s:
`/root/mev/arb-runtime/runs/shred-amount-shadow-10m-20261112T080301Z-7e91f2`.
121/121source-ready samples,READY19–61,strict prior/version proof for all11674
positive nominal observations.276successful-execution correspondences,11398
explicitly known target failures,0unmatched in this positive-valued cohort;
parser/state-miss cohorts remain separately Unknown.7above-threshold observations,
all7matched successful execution. Seven bounded post-window readonly getTransaction
calls verify these7are direct Legacy transactions,not v1/router samples. No
historical state replay. Entry receipt leadP50/P95130.529/249.105ms;nominal-ready
lead129.452/248.698ms;receipt-through-valuation0.724/1.730ms (276matched samples).
Declared input is a nominal budget;Token marks are not realized-output forecasts.

Separate600.001s periodic lane window:23510batches/740265traversedtx,
242793v1,103633intents/77routed,11968valued/7amount-pass,485state misses,
0decode/0post-cohort valuation rejects. Exact effective-window16intentdrops;
no observed raw-full/429/frame/disconnect;47309diagnostictry-lockmisses mean
lossy trace evidence.707background baselines/173minimum-slot failures,696ALTjobs
allok,eventRPCfallback0. Searcherpeak170.24MiB/mean18.20%onecore,Monitor11.53MiB,
proxy867.08MiB;not a controlled comparative benchmark. DBquick_checkok,source/
all3binary hashes match,ownedSearcher/Monitor stopped;manualproxy retained.

Early production-client no-send completed16:21:38.842–16:31:39.142Asia/Shanghai,
600.3s,121/121source-ready samples,READY15–60:
`/root/mev/arb-runtime/runs/shred-amount-early-sim-10m-20261112T081929Z-979e4f`.
3794positive nominal observations:131success counterparts/3663known target
failures/0unmatched in that cohort.13amount-pass:10success counterparts/3failed.
12published/12received Triggers (8amount/4executed movement),1actual amount Burst,
4built/4simulated,ALL4QuoteIncomplete;249context-wait skips,then protected
execution-context-failure end. This proves no-send chain closure,NOT complete
quotes or profitability.11clientwallet-readiness rejects remain;do not infer all
are newly missing ATAs. Wallet68READY/80catalog,519queries/0RPCerrors/0mutations;
15946capacity-deferred retries are not distinct targets or RPC calls.
Exact39intentdrops;no observedraw-full/429/frame/disconnect. Background889baselines/
159minimum-slotfailures,590ALTjobs allok,eventRPCfallback0. Receipt-through-value
P50/P950.720/1.596ms;ready-lead13.814/29.584ms (131matched,129positive). This
window's source receipt lead differs from Shadow;not an extra serial-RPC proof.

Full report and exact sample/timeline/limitations:
[shred-large-trade-acceptance-2026-11-12.md](shred-large-trade-acceptance-2026-11-12.md).
Actual activated target is direct Legacy,not real v1/CPI. Whole source/binary
closure hashes and database checks passed;clientexit0,all owned3processes stopped,
manualproxy retained. No realbroadcast/ACK/accountoperation/Programchange or
commit/push. Complete quote/fill,real v1/CPI activation,all fault/recovery coverage,
ALTindependent hit rate and complete per-Entry stage traces remain unverified.

That implementation/acceptance task authorized only its offline/Shadow/no-send
stages. The subsequently renewed live authorization/results are recorded in the
newer completed Smoke checkpoint above; they do not authorize another run.

## Solana message-v1 Shred business adapter — 2026-11-12 (implemented; real major gate OPEN)

User authorized extending the existing direct single-Swap prediction subset to
messagev1 without a Program upgrade, plus bounded downstream publication diagnosis.
Base1109c9e1d85d4be7009335a41aa97510256b5e05, initially clean. ADR-093 supersedes
only the prior message-v1 business skip; Pump instruction-v2/CPI/multi-Swap support
remains deferred. Official4.3.0/4.6.0/wincode0.6.2 decoder and Rust/Cargo1.89.0
unchanged. New read-only view retains original identity, ordered accounts and
instructions, official writability/validation and inline budget/lifetime fields.
No legacy/v0 envelope fabrication or new event-time RPC. Existing prior-slot
history, local route/wallet checks, deduplication and executed fallback retained.
Monitorv5/Triggerv3 field shapes unchanged; historical skipped-v1 counter remains
readable but current wire skips are0; traversed transactions now includev1.

Final Searcher292tests and full workspace521tests passed,0failed;3external
Surfpool scenarios explicitly ignored/not run. Includes v1 loopback worker estimate
from immutable prior-slot history without event-time RPC, both Meteora directions
and both supported exact-in layouts, permission/invalid-header/multi-Swap guards.
The Monitor4000-attempt pressure regression completed,not interrupted.
Strict workspace/all-target Clippy, fmt/diff and locked/offline rebuild of all3
Release binaries/examples passed after cleanup. The first socket test attempt
was denied by the sandbox; authorized loopback execution passed, not an external
provider result. Offline production-parser replay accepts all9saved Entry files:
40Legacy/97v0/52v1,3padded/57579padding bytes,0wire-v1 skips. All52v1 in those
saved batches are non-direct targets; there is no historical prediction proof
without historical account state. Original Legacy/v0 results remain63supported
intents/3ALT-unavailable/71non-direct.

Six additional readonly getTransaction(base64,maxSupportedTransactionVersion1)
calls via internally loaded MONITOR_RPC_URL recover the original6Burst targets.
Production decoding confirms5v1/1v0 and matching signatures/slots;ALL6remain
not-direct-target after removing the v1 exclusion. Top-level Jupiter for1/3/4,
other router programs for2/5/6. The successfulBurst5 original target is also an
indirect call. V1 support alone cannot activate these historical targets under
the unchanged direct-Swap policy. No historical account-state replay or execution.

Completed no-Executor Shadow run:
`/root/mev/arb-runtime/runs/shred-v1-shadow-10m-20261112T041512Z-5c1a1d`.
[Full v1 acceptance report](shred-v1-acceptance-2026-11-12.md).
Effective12:22:24.980–12:32:25.287Asia/Shanghai,600.307s after Synced/source-ready
and warm-health stabilization60s.121/121source-readysamples,READY25–59;NTPsync
and existing private Entry access guard verified. Source/all3binary hashes match,
DBquick_checkok;ownedSearcher/Monitor stopped12:32:25.489,manualproxy left running.
Same existing1024full-account/4096history-reference/64scope/64MiB/32queue profile.

Periodic600.001s lane sample starts4.899s before effective window:30071batches,
945497traversedtransactions (214918Legacy/362898v0/367681v1),0decode/0wire-v1skip,
109168extractedintents,225stateMiss/3impactfail(PumpQuote arithmetic),204nonmaterial/
0material. Exactwindow35intentqueue rejects;no observed rawfull,429,frameerror or
disconnect. Diagnostic51757try-lockmisses remain lossy evidence,not zero loss.
Background721baseline reconciler reads/183minimum-slotfailures,541ALTjobs allok;
eventRPCfallback0. Resource peaksSearcher344.87MiB/Monitor9.61MiB/proxy913.46MiB;
Searchermean20.04%ofonecore,not a controlled comparative benchmark.

Exact207MaterialEvents/206signatures:152v1/48v0/6Legacy. Of152v1,150not-direct,
1successfullyextractedintent outside targetintersection,1incompleteUnknown. The
real v1 intent atslot468391259 is retained in v1-major-traces.json;version-aware
recognition is observed,but not an eligible major estimate.146ordinary numeric
pairs,errorP50/P950/0bps,readyLeadP50/P9510.740/40.424ms;ordinary exports lack a
message-version field,so do not label those146asv1.0major pairs;real supported-v1
majorprediction→Trigger→client remainsunverified. Shadow intentionally suppresses
predicted activation;noExecutor/Feedsubscriber was started. No automatic window
extension to seek a sample. No funds/accountoperation/Program/ABI/IDL/lock/
dependency change,commit or push. Future coverage of the old6targets requires
separately reviewed router/CPI support,not merely v1 envelope compatibility.

## Successful execution archived in Executor milestones — 2026-11-12

User requested the completed live run's successful transaction be retained in
the sibling Executor milestone/test corpus. Executor base50266bc7d39b650586d8003965b21fcf9a161266,
initially clean;no root/nestedAGENTS.md found there. One readonly getTransaction
through the existing internally loaded MONITOR_RPC_URL verifies slot468184099,
index271,330328CU,fee5105,tip5000,gross2909351/net2899246lamports,unchanged trader
target-token balances. Public DynamicAmountSelected selects Meteora→Pump,
actual27020682/output29930033,largestComplete27020682,visitedBins16,boundaries6.
Raw capture/event evidence saved in the existing live run directory.

Updated only sibling docs/mainnet-milestones.md,existing JSON success fixture,
README milestone summary and integration README count.11success samples;old10
and rollback unchanged. Offline JSON/event/amount/fee/balance consistency and
gitdiff checks passed. Node/npm/node_modules absent;the npm offline/typecheck/
archive suites were not run,no software installed. No Program/ABI/dependency
change,send,account action,commit or push. This is historical transaction/event
evidence,not complete historical prestate or deterministic replay.

## Operator-authorized Shred live trial — 2026-11-11/12 (complete; prediction activation unverified)

User explicitly requested10-minute real shred-early Smoke without waiting for a
positive predicted-major sample,and authorized up to30NEW target ATAs excluding
existing accounts. This supersedes the prior test-stage sequencing for this trial;
the predicted-major acceptance gate remains unverified,not silently passed.
Runtime protections and manual operator Executor launch remain mandatory.
Base4507f7186d89b303179e83689f5ce8e214a8279c,initially clean.
Run `/root/mev/arb-runtime/runs/shred-early-live-10m-20261111T154458Z-be0702`.
[Detailed results and six signature/latency pairs](shred-early-live-2026-11-11.md).

The existing public management journal has50records;ADR-092 minimally permits
explicit max80(default50 unchanged) so30additional targets can be admitted.
This is directory capacity,not creation permission. Preserve ownership/history
and all rent/fee/24h/per-run guards;no account closing. Update adjacent env comment
and add80/81/0 boundary regression. No Program/ABI/strategy/send cadence change.
Actual envelope600s/30000broadcast limit,Burst10s/500attempts/20ms,dynamic0.005..0.25
WSOL,CU350000,price300micro-lamports,tip5000lamports,newATA30,rent0.2SOL,
rolling24h100creations,cumulative maintenancefee0.2SOL,closefalse.
Rust/Cargo1.89.0;39wallet regressions+13Executor binary tests passed,strict workspace
all-targetClippy,fmt/diff and all3Release locked/offline builds passed. A new full
workspace attempt was intentionally interrupted at the unrelated long-running
Monitor4000-attempt pressure test;that attempt is incomplete,not passed. Prior
baseline workspace evidence remains separately recorded. Logs retained in run.
Current native configuration-only preflight passes600s/30000,Burst10s/500,newATA30,
catalog80,closefalse;no signer/RPC/send performed by that helper.

Startup wrapper/observer identity race was corrected before any Executor launch;
first preparation logs/DB retained in `startup-attempt-1`. Monitor→Searcher then
started with confirmed application process identity. At23:55:26.511Asia/Shanghai,
readiness accepted:Synced/source-ready,full-accounthealthy,READY8,stable84.3s,
Entry traffic/history ready and dependencies alive. User manually launched real
Executor at23:56:38;wallet startup19.166s,51READY. Actual trading window2026-11-11
23:56:57.395–2026-11-12 00:06:57.395Asia/Shanghai. Duration-limit stop,0exitcodes
forExecutor/tee/report/completeness/latency;ownedapps stopped00:07:02.940,manual
proxy left running then. On interrupted-report recovery,no app/proxy was running;
none restarted. All artifacts retained;no extra send/account action on recovery.

Exact600s:264MaterialEvents/260unique signatures,193outsideintersection,21local
prewarm skips,1Pump-accountrejection,17published/received,32without terminalstage
(Unknown). All17Triggers executed;11walletcertificate-missing skips,6Bursts/3tokens.
1169builds/broadcasts/ACKs:1success,1168reverts(921NoProfitableDirection,
245QuoteIncomplete,2ProgramFailedToComplete each350000CU),0expired/unresolved.
All1169terminal/details/financial/index records complete,DBquick_check=ok,manifest
identities exact. Gross+2909351lamports,fees5967745,actualtip5000,
arbitrage net−3063394lamports. The success(Burst5)nets+2899246lamports individually.
367tick skips correlate with context-refresh waiting,not Sender capacity;4Bursts
endcontextfailure/2timeout. Actualwhole-windowrate1.95TPS,not sustained50TPS.

20run creation reservations/17verified successful newATA,0closures/no pending;
rent25735280lamports and maintenancefees85000separate from arbitrage costs.
Finalcatalog80,READY66,capacitydeferred0;no ownership record cleanup. Netincluding
maintenancefees−3148394lamports,excluding separately locked rent.

One supportedLegacy major prediction:slot468182550,cohort468182549/version1845,
prediction1096bps/executed1092bps,Entry→mainloop378us,rawreceiptlead10.926ms,
prediction-ready lead10.548ms. It generated no predictedTrigger;original selection/
new-pool admission outcome was not recorded,do not guess a causal gate. Same
signature executed fallback later cold-skipped.363numeric pairs total,errorP50=0/
P95=1bps,readyLeadP50=12.579ms/P95=36.713ms;full predicted→send remains unverified.

Post-run same-signature audit explains all6actualBurst prediction exclusions:
Bursts1/2/3/5/6 original targets are Solana messagev1 (`v1-skipped`);Burst4 isv0
`not-direct-target`. SuccessfulBurst5 originaltargetslot468184084 reachedEntry
13.132ms before executed ingress,but was deliberately skipped at377us without
cohort/estimate. It is a different transaction/token from the10.548msLegacy
prediction. This is a supported-scope limitation,not evidence of an impact-math
bug;the separateLegacy prediction's downstream nonpublication gate remainsUnknown.

Periodic counterwindow23:56:02.188–00:06:02.187starts55.207s before actualtrading:
43728batches/1472812wiretx,0decode reject,1062stateMiss/2659impactfail,
447nonmaterial/1material. Exactwindow34intentrejects;no observed rawfull,
disconnect/429/frameerror. Background719baselinereads/177minimum-slotfailures,
eventRPCfallback0.119/119source-readysamples. SixreadonlypostrungetBlock queries
matched all originaltargetindexes;full signatures/slots/indexes/latencies saved.
Detect→firstsubmit forBursts1..6:188/190/128/64/213/212ms;ACK adds17/11/13/14/15/12ms.
Precise chain execution milliseconds remainUnknown. No commit/push or new trial.

## Post-24-byte early no-send observation — 2026-11-11 (complete; predicted gate OPEN)

Base02901f2dff11461cdf739ca11b35c4315231643c,initially clean. User restarted proxy
and continued the authorized600-second禁发client acceptance;ATA create/close also
independently false. [Detailed report](shred24-client-sim-2026-11-11.md).
Run `/root/mev/arb-runtime/runs/shred24-client-sim-10m-20261111T151737Z-26b431`.
Effective23:21:00.753–23:31:01.086Asia/Shanghai,600.3s after readiness stabilization.
Rust/Cargo1.89.0;all3Release locked/offline builds,fmt/diff passed. No new full
workspace/Clippy/Surfpool run. Temporary1024subscription/4096history-reference
profile from prior survey;64scopes/64MiB,code defaults and all event guards unchanged.

102MaterialEvents/94unique signatures:77outsideintersection,13Searchercoldskips,
1emptyreserve,1emptyquotewindow,10published/receivedTriggers. All10executed:
8wallet entry-not-admitted skips,1Burst,1same-target contextrefresh without restart.
477builds;16capacity skips before simulation,461actualProgramsimulation rollbacks
(460NoProfitableDirection,1QuoteIncomplete),all461knownCU,median63941. This closes
an executed-fallback production-client sample,NOT predicted-major/client gate.
Concrete first sample timing/signatures retained in report;simulation identity
was never broadcast. Wallet47READY/50catalog,last24admissiondeferred;0creations/
closures/RPCerrors,managementjournal hashunchanged.0broadcasts,fees/tips/rent spent.

198ordinary numeric pairs,errorP50=0/P95=1bps,estimate-ready leadP50=11.778ms/
P95=46.632ms,195positive/3nonpositive,0materialpairs. Unique major traces69v1skip,
9notdirect,5outsideintersection,6ALTcold,1extractunsupported,4Unknown. Periodic
lane counterwindow starts4.818s before effective:37763batches/1242336wiretx,
0decode rejection,318stateMiss/885impactfail(PumpQuote arithmetic),283nonmaterial/
0material. Exactwindow76intentrejects(full166,90startup),no observed rawfull,
disconnect/429/frame errors. Best-effort diagnostic contention remains;nozero-loss
or per-signature cause claim. Background630baseline reads/50minimum-slotfailures,
eventRPCfallback0. Four historicalviews,max3116references;sampledSearcherRSS347.38MiB.
121/121source-readysamples. Executor exited0,allownedapps stopped23:31:01.690,
operatorproxy left running. ReleaseMonitor exports passed,DBquick_check=ok.
No productioncode/ABI/dependency/fundpermission change,commit/push. Next remains
new supported majorprediction→Trigger→continuouswalletREADY→normalclientsimulation;
do not treat this executed fallback success as Shred live-Smoke acceptance.

## Fixed Pump deployment24/25-byte execution and repair — 2026-11-11 (complete)

Base62c19dcd4dbaddf9b2d348d880a83022d4b98846,initially clean. User authorized fixed
deployment/same-bank local execution then minimal repair;separately approved only
the isolated hash-checked solders0.29.0 engine plus2fixed dependencies. No global
install/workspace dependency change. [Detailed result](pump-legacy24-svm-2026-11-11.md).
Evidence `/root/mev/arb-runtime/runs/pump24-svm-20261111T145210Z-a843a7/attempt-3`.

One confirmed bank468164149,52accounts,5actual deployed program images. Pump
deployment slot458921517,code-capacitySHA256
`6a7ad34596d83b4c435b32f458a56e718e9f82eb4ad38e4316616d15d24d8ff7`.
8readonlyRPC calls across3capture attempts;first2stopped at collector loader/byte
assumptions,then successful atomiccapture. No provider fallback/retry,mainnet
simulate/send,operatorwalletread/accountoperation or productionservice startup.
Proxy remains operator-paused. Actual loader metadata,Clock/Rent are frozen;
local public payer funding floor50SOL applies identically and only insideSVM.

48offline nativeSVM simulations:4savedtemplates×2amountscenarios×6wirevariants.
32expected successes,16expected custom102 failures(invalidbool/truncated). All8
24-vs-false pairs match full post-account bytes,event bytes and simulated fees.
True event differs atbyte360(0→1);poststate matches in this specific ordinary
legacyToken pool. No activevolume/allpoolmode or historicalreplay claim. Every
simulation preserves the common prestate hash.26extra-zero bytes execute here,
but remain unsupported by Searcher. No actual fee,rent,tip or profit was paid.

ADR-091 adds ONLY oldbuy_exact_quote_in24-byte omission;existing25-bytebool0/1,
otherinstructions,extensions/cohorts/pricing/freshness/dedup and local-only event
path unchanged. No padding/byte insertion or guessed pricing value. No Program,
Executor ABI,IDL/pin,shared schema,amount/fee/TPS or newenvvar change. Legacy/v0
Entry regression preserves multiSwap rejection;malformed/unrelated shapes remain
closed. Rust/Cargo1.89.0;full locked/offline workspace515passed,0failed,3external
Surfpool ignored. StrictworkspacealltargetClippy,fmt and all3Release apps/examples
passed. Runtime source-data observation/majorprediction→normalclient simulation
gate remainsOPEN;this targeted controlled gate is passed. No commit/push.

## PumpSwap legacy24-byte verification — 2026-11-11 (audit complete; semantics OPEN)

Base27d04dffb01e935aa69689aebf3a1592d48c847e,initially clean. User paused proxy;
no services started. [Detailed audit](pump-legacy24-compat-2026-11-11.md),evidence
`/root/mev/arb-runtime/runs/pump24-compat-20261111T143736Z-76765e`.
Reused4saved successful Legacy oldbuy_exact_quote_in transactions;0newRPC/simulation/
accountoperations/send. OfflineRust diagnostic exercises existing SDK/resolver/
protocoldecoder/transactionextractor. All4×6expectedparseroutcomes verified:
original24rejects;25ending0/1passesbothdecode+extract;23,invalidbool2,26reject.
This isolates the immediate wire guard,not omitted-field semantics or laterREADY.

PinnedIDL6b5c7e… and currentupstreamb7d8c5… both declaretwo u64+OptionBool(bool).
OfficialREADME-linkedRustclient0.4.1 checksum verified;IDL-generatedtypes/explicit
legacyBuyflag provide no deployed omission/default contract. Officialrepoissue57
has a similar third-party report,not maintainer confirmation. Missingflagvalue,
volumeeffects and versionboundary remainUnknown. No productionparser/IDL/pin/
dependency/toolchain/default/Executor/Programchange;no newenvvars.

Rust/Cargo1.89.0;newdiagnosticRelease,strictworkspacealltargetClippy,fmt/diff,
12impacttests passed. Fullworkspace/Surfpool notrerun. Next:version-backedsource
or controlled fixed-deployment/same-prestate execution comparison before accepting
24bytes;never guessfalse/strip/pad. Proxy remains operator-paused;majorclientgateOPEN.

## Shred cohort/wallet repair — 2026-11-11 (repair/survey complete; major gate OPEN)

Basef4ce7f56ca4681fdabfcd7eba5f9e617f55f46ff. User authorized one complete repair,
controlled regression and bounded read-only follow-up;no new fund permission.
[Detailed evidence and one-ATA proposal](shred-cohort-wallet-repair-2026-11-11.md).
Run `/root/mev/arb-runtime/runs/shred-cohort-wallet-repair-20261111T105328Z-2c6020`.
Fixed extra pricing-cohort admission to preserve existing retained priority after
execution-first allocation. Original-guard bounded missing-key evidence and joint
subscription/history budget counters added;no eventRPC/retry/age relaxation.
No Program/ABI/IDL/dependency/toolchain/default/strategy threshold change.

Rust/Cargo1.89.0;full locked/offline workspace512passed,0failed,3externalSurfpool
ignored. New controlled realFeed→wallet lease→Burst→v0+ALT build/sign→loopback
RPC simulation regression passed;not actual provider/Program/main-loop acceptance.
Subsequent diagnostic-expiry refinement:55prewarm tests,strict all-targetClippy,
fmt and all3Release apps/examples rebuilt and passed. Final artifacts in run.

Historical supportedv0 miss requires6pricing keys;original missing membership
unavailable,exact causeUnknown. Current nx target pool parser rejects
InvalidVirtualReserves:exclude from spending proposal,do not infer old state.
Current7cin route passes same-bank production materialization/fee-input/coverage/
output checks,but targetATA missing. Public11-call wallet audit quotes oneATA
rent1513840+fee5000lamports;0.00151884SOL estimated,not spent or authorized.
Ownership catalog remains50(28managed/15legacy/7external);no deletion/expansion.

User restarted proxy after prior session interruption. At22:09Shanghai started
Monitor→Searcher only for a180s effective resource survey after60s readiness;
startup deadline900s. Temporary1024subscription/4096history-reference profile,
64scopes/64MiB;code defaults unchanged. NoExecutor/account operations/send.
Effective22:12:41.870–22:15:41.958Shanghai,180.1s;bothownedapps stopped22:15:42.160,
manualproxy left running. READY13..30;sampledhistory4views/630..1414references;
combined375..489/subscribed404..496keys,pricingplandeferred0. This short sample
does not establish that1024subscriptions are necessary or everyrouteREADY.
One simultaneous primary/full-stream transport/internal disconnect;source recovers
in1.639s,prewarm rebuilds history. No continuous-stability claim. Fullstream2opens
(startup+actualrecovery),not membershipchurn. Exactwindow16intentrejects,0observed
rawfull/Entrydisconnect/429/frame. Diagnostics remain best effort.

Exactwindow34MaterialEvents:23outsideintersection,8Searchercoldskips,3localempty
windowrejections;0Trigger/majorprediction/client.11intersectiontraces:4v1skip,
2notdirect,4extractunsupported,1ALTcold. Extra4readonlyhistoricalqueries confirm
all4unsupported are successfully executed Legacy OLD buy_exact_quote_in with24
bytes;parserrequires25. NotPumpv2 discriminator;trailing-fieldsemantics unproven,
no guessing/adapterchange. Focused old-instructioncompatibility remainsnecessary.

Counterwindow22:12:40.931–22:15:40.962differsfromeffective:10511batches/336603wiretx,
24021intents,76stateMiss(73dependencies+3busy),29impactfailures,42nonmaterial/0material;
315backgroundbaselines/12minslotFailures,185ALTjobsOK,eventRPCfallback0. Dependency
misses53outside retention,13planpending,3executionunadmitted,2installation,2baseline,
0accountbudget.31ordinarypairs/9pools:28exact,2off1bps,1off2bps;readyLeadP50=30.967ms,
P95=254.191ms,allpositive,not major/clientproof. SearcherRSSmax364.43MiB;proxy906.40MiB.
Journalhashunchanged,0fundactions,commit/push. Next:version-backed24-byteoldinstruction
check;oneATAproposal separatelyreviewable;realmajor→normalclientno-sendgate stillOPEN.

## Shred-early production-client no-send observation — 2026-11-11 (complete; positive gate OPEN)

User explicitly confirmed 10-minute no-send acceptance, with independent ATA
create/close disabled. Base `abb7d25d51b1c10eadb99bb17599af107f834575`; only the
preceding readiness note was modified. [Detailed report](shred-early-client-sim-2026-11-11.md).
Run `/root/mev/arb-runtime/runs/shred-early-client-sim-10m-20261111T101528Z-b24ace`.
Effective18:19:40.862–18:29:41.090 Asia/Shanghai,600.2s after synchronization and
readiness stabilization. Burst10s/500attempts,20ms;prior1000ms activation gate
and other guards preserved. Rust/Cargo1.89.0;all3Release locked/offline builds,
fmt/diff checks passed. No new full-workspace/Surfpool run or production change.

Exact window75MaterialEvents,58outside intersection,7Searcher local cold skips;
2executed Triggers published/received,0predicted Triggers/Bursts/builds/simulations.
Both Triggers concern one mint and have typed `certificate-missing`; the same-run
earlier target verification already showed `target-ata-missing`. Wallet47READY
samples do not cover that target. No ATA operations,send or journal hash change.
No old event rescue; eight other detections lack a separate exact-window terminal
cause and stay unassigned. Production-client full predicted path remainsOPEN.

9ordinary numeric pairs across5pools:7exact,2off1bps;absolute errorP95=1bps;
estimate-ready leadP50=80.341ms/P95=256.374ms,not major/client/chain timing.
Exact logs47intent rejects,0observed raw-entry-full/disconnect/429/frame errors;
cold startup adds26rejects. Best-effort diagnostics retain contention/Unknown.
Counter-window18:18:51.880–18:28:51.880 differs from effective window:19260batches,
652506wire transactions(includes212703skippedv1),86426intents,792state misses,
2impact failures,34nonmaterial/0material;976background baselines/122minimum-slot
failures,538successful backgroundALT jobs,event RPCfallback0. Not zero systemRPC.
SearcherREADY23..49;wallet RPCerrors0. All3owned apps stopped;Executor exit0;
manual proxy left running. No commit/push. New supported major sample and local
wallet prerequisites remain necessary before liveSmoke;account spending is not
authorized by this no-send test. Pumpv2/negative-reserve scope stays deferred.

## Shred-early live-Smoke readiness recheck — 2026-11-11 (not started)

User requested a conditional 10-minute real Smoke, with 10-second Bursts and 20ms
ticks. Base `abb7d25d51b1c10eadb99bb17599af107f834575`, initially clean. Actual
project-selected Rust/Cargo 1.89.0 verified; all three Release applications rebuilt
with `--release --locked --offline`, pass. No relevant application/proxy process
or TCP 50052/50171 listener was present at this check; the private .env exists but
was not read. The supported-major-prediction → Trigger → continuous wallet READY
→ production-client simulation gate remains OPEN; standalone unsigned route
simulations do not close it. No runtime processes, real Executor, account
operations or sends started. Asked user to confirm a bounded 10-minute no-send,
independently-no-create/no-close full-chain acceptance before the live test.

## Current-route fee/coverage and no-fund simulation — 2026-11-11 (sample quote gate exercised)

Basec8d87b71e81ec50b84a118fd9337791e333a9421,initially clean;user committed prior
wallet repair. [Detailed report](candidate-route-simulation-2026-11-11.md),run
`/root/mev/arb-runtime/runs/candidate-route-sim-20261111T093307Z-311ec9`.
Only diagnostics/docs changed;no production parser/wallet/strategy,Program,pins,
IDL/schema,actual runtime settings,new envvars,operator-key read or live send.

One existing-ATA ordinary route:3bounded current preflights,each using13known
cohort keys(12exist/1unneeded bitmap PDA absent). Same-confirmed-bank production
Materializer passes output-window+coverage with2BinArrays. Signed/unsigned effective
reserve agrees;selected Pump fees2/93/30bps;new-mode flags false. These are RPC
bank checks,NOT Yellowstone continuity/prior-Entry/READY evidence or a new event.

2fresh unsigned mainnet RPC simulations viaEXECUTOR_RPC_URL;independent SEND=false,
SIMULATE_ONLY=true,ATA preparation/create/close=false,no readiness bypass,no signer
or actor instantiated. Production ALT loading and pinned RouteRequest instruction,
v0+one placeholder signature/sigVerify=false. Fixed0.005WSOL/300kCU then previously
used dynamic0.005..0.25/350kCU;price300,tip5000,minprofit10000 unchanged.
Both enter deployed Program and returnNoProfitableDirection6017. CU53938/64708,
RPC34/45ms;contexts468076047/468076644. Dynamic logs both minimum-input quotes
complete,outputs4781728/4847930<5000000. No actualSwapCPIs/full-fill/profit or
production signer/Memo/Feed/Burst/wallet-certificate path was tested. Simulation
fee5090/5105is not paid expenditure;no actual signature/landedslot/index exists.

One later38-key metadata batch failed transport-or-timeout at configured3s;
0observed429,provider causeUnknown. Retained separately from simulation outcome.
New metadata-only attempt splits8keys/1s,6RPC calls/0new simulations;36/38entries
exist. Empty creator-vault authority andpool_v2PDAs have correct derived keys;
unchecked-account presence alone is not proof they must be created or CPI-safe.
Downstream successfulCPI remainsunrun;no account mutation or substitution.

Rust/Cargo1.89.0.4existing diagnostic tests+1new unsigned safety test,strict
workspace all-targetClippy,fmt,all3Release apps+diagnostic builds pass. Prior508
workspace tests/3ignored externalSurfpool not rerun this diagnostic-only round.
No processes started,commit/push. Full supported majorShred prediction→Trigger→
continuouswalletREADY→productionclient simulation remainsOPEN;no prior Trigger
rescue,threshold relaxation or new liveSmoke authorization. Pumpv2 stays deferred.

## Pool scope and wallet miss follow-up — 2026-11-11 (diagnosed; no fund actions)

Base9f190374289a4e976a25ed62250ebf7c61434b15,initially clean. User committed prior
audit. [Detailed report](pool-wallet-readiness-audit-2026-11-11.md),evidence
`/root/mev/arb-runtime/runs/pool-wallet-readiness-audit-20261111T090659Z-c7ed43`.
Pumpv2 implementation remains deferred;no Program/pin/IDL/schema/strategy/funds
or admission-rule change. No service,startup signer load,simulation,ATA ops/send.

Prior current31Pump samples:1ordinary zero-VQR/no-pending-fee first candidate,
14ordinary nonnegative/pending-fee candidates requiring quote parity,1cashback
separate regression,6negative parser rejects excluded,9holder-reward deferred.
These are diagnostic groups,NOT a permanent/tradable allowlist or live READY proof.

Historical early-sim's2executed Triggers at13:36:19.083/13:42:50.300Shanghai both
failed local wallet admission. Current public-key-only EXECUTOR_RPC_URL probe
shows both target ATAs absent;both Token2022mints/sharedWSOL/cashback prerequisites
valid. Existing public management metadata has50records(28Managed/15Legacy/7External),
unchanged sinceNov5;neither target is in its persisted initial set. In-memory
External replacement means this is NOT exact historical entry-missing proof.
Historical per-guard subcause remainsUnknown;current absence cannot fill that gap.
Full catalog capacity independently blocks new validation even for existing ATAs,
reproduced offline;capacity_deferred38593 was repeated admissions,not RPC/Token count.

Minimal repair:typed local guard reasons at original ingress,correlated Trigger ID;
bounded per-target verification transitions;required/admission-deferred counts.
Same admission rules/nonblocking leases/original ingress,cold skip,Monitor category
and all spending guards. No directory expansion/deletion. Query-only unsigned
example uses public signer and production account checks,never a signing key.
Existing capacity variable gets precise adjacent .env.example comments;no newvars.
7read-only public requests succeeded,0errors/429/retries. Additional existing-catalog
ordinary candidate has current account prerequisites,NOT live READY/quote/simulation.

Rust/Cargo1.89.0;full locked/offline workspace508passed,0failed,3externalSurfpool
ignored/unrun. Initial sandbox denied4loopback binds;permitted full rerun passed.
Strictworkspace all-targetClippy,fmt and all3Release binaries+diagnostic build pass.
Five new regressions cover diagnostics and preserved cold/capacity/account guards.
No commit/push. Next:prepare no-send/independently-no-ATA end-to-end acceptance
using a revalidated existing-account candidate;fee/route/Program/majorShred gates
remainOPEN. Do not rescue either expired event or infer new fund authorization.

## Read-only deployed artifact and pool audit — 2026-11-11 (identity verified; state incompatibility observed)

Basec476d6551acf71a563eec61dde0d04634164df72,initially clean. Details and exact
boundaries: [audit report](program-pool-audit-2026-11-11.md). Evidence directory
`/root/mev/arb-runtime/runs/program-pool-audit-20261111T085042Z-92bd8d`.
At16:54:01–16:54:38Asia/Shanghai,37read-only SEARCHER_RPC_URL calls succeeded;
0RPC/HTTP errors,0HTTP429,no retries/fallback,no wallet/simulation/account ops/send.

Mainnet Program→ProgramData owner/layout checked. Atcontext468063504,deployed
482720-byte code prefix SHA256 matches executor-version.lock exactly;all9184extra
capacity bytes zero. Vendored executor IDL hash matches too. Deployed artifact
identity is now verified;previous OPEN statements on this specific hash check
are superseded. Dirty pinned source still prevents reproducible source proof;
actual negative-state/new-mode Program execution was NOT simulated.

32historical MaterialEvent intersection anchors plus bounded counterpart pools:
61current accounts at one confirmed context468063510. Production directory replay
verifies all32current mint relationships.31Pump pools:25parse,6reject with
InvalidVirtualReserves;all6have negative signedi128 virtual reserves equal to
negated observed pending protocol+creator fees.30Meteora Pair parsers pass.
9Pump pools have holder-reward flag,1cashback;new modes/fee arithmetic remain
unverified. Parser success is NOT full route READY,tradability or profitability.
Latest address activity is not necessarily a successful Swap or latency evidence.

Only query-only Rust example and handoff docs added.4diagnostic unit tests,
strictworkspace/all-target locked/offlineClippy,Release example build andfmt pass.
Full workspace business tests/externalSurfpool not rerun. Production source,
pins/IDL,fund settings and sibling Program unchanged;no commit/push.
Pumpv2 remains deferred. Next:establish supported execution-state boundary and
diagnose prior wallet-prewarm failures before no-fund end-to-end simulation.
Real supported major prediction/client simulation and realEarlySmoke remainOPEN.

## Current scope — 2026-11-11 (Pump v2 compatibility deferred by user)

Latest user steering defers implementation of Legacy/v0 Pumpv2 protocol
compatibility. Do not automatically resume the prior recommendation to update
protocol pins/adapters or change/upgrade the Program. Retain existing completed
cache/diagnostic work and current supported direct-single-swap Legacy/v0 scope;
Solana messagev1 remains decoded/skipped,CPI/multiswap excluded.

Pumpv2 instructions and unknown layouts remain failclosed. Executed fallback
retains its independent checks,not a guarantee those pools are executable. Signed
negative virtual-reserve compatibility in Searcher/visible Program source remains
unresolved and can affect continuedv1 execution too. The subsequent read-only audit
above verifies deployed bytecode identity against the lock; source reproducibility
and actual execution behavior on affected states remain unverified.
Deferral does not declare that issue fixed or expand supported pool states.

Real supported major prediction→historical materialization→Trigger→client READY→
build→simulation remainsOPEN. Earlier ordinary comparisons/client observation do
not close it. No new observation,simulation,liveSmoke or account operation starts
by this deferral;any future live send still needs exact separate authorization.
Only handoff documentation changed for this scope update;no new runtime checks,
production code,Program,funds configuration,commit or push.

## Pump v2 execution-boundary check — 2026-11-11 (source incompatibility; deployed parity OPEN)

Read-only follow-up:recognizing another trader's Legacy/v0 Pumpv2 instruction in
Searcher does not require our arbitrage leg to use v2;officialPumpSwap docs permit
v1/v2 on the same non-cashback pool. Changing our own CPI to v2 would require a
separate Program implementation/release review;no such change is authorized here.

A separate concrete state-compatibility issue was found. Sibling checkout
50266bc7d39b650586d8003965b21fcf9a161266 is clean;its quote/accounts.rs
parse_pump_pool reads signedi128 at245 then try_into u64,returningInvalidInput
for negative values. The same parser exists in pinned source commit8cd67f0.
Searcher pump.rs similarly converts signed virtual reserves to u64 and rejects.
Official docs explain v2 retained protocol/creator fees can make this field
negative,while effective reserves remain nonnegative. Thus even continued v1
CPI can encounter a v2-modified pool state that this source rejects. Newfee/pool
fields also need compatibility review,not just discriminator changes.

This is source evidence,NOT proof of deployed-binary behavior. executor-version.lock
records a dirty source artifact and explicitly does not establish deployed parity.
No Program edits/build/deployment,ABI change or mainnet simulation/send occurred.
Before claiming complete tradability of v2-affected pools,verify deployed artifact
and signed effective-reserve/fee behavior. If deployed behavior matches this
source,covering negative-reserve pools needs Program quote/state changes as well
as Searcher fixes,even if originalv1 CPI and public execution ABI are retained.
Do not silently expand the previous off-chain-only implementation scope.

## Shred material-event exclusion audit — 2026-11-11 (coverage gap identified)

Basef2262869bcde1a93adc2f26a3ed95d823e2e11c7,clean at start; previous ADR-089
repair is now included in HEAD. Current stage is diagnosis;
no new production observation/client,real sends,ATA operations or support widening.
Project Rust/Cargo1.89.0. Production source,locks,IDL and fund settings unchanged.

Evidence `/root/mev/arb-runtime/runs/shred-event-audit-20261111T074035Z/report.md`
and case-analysis.json. Rejoin original two600.3s windows by signature+slot+pool;
74 bounded getTransaction queries(56targeted +18unique direct-prefilter cases),
all returned/validated,0HTTP429. SEARCHER_RPC_URL privately loaded by new query-only
Rust example;no wallet,alternate endpoint or event-time lookup. Executed loaded
keys permit post-run parser replay,NOT historical ALT/cache/READY evidence.

264 Material Event records include200executed target-not-in-universe rejects.
Remaining64:40v1,19non-direct records(18unique tx checked:no top-level target),
4extract rejects,1ALT-unavailable. All32Entry intersection-gate cases replay to
same observed pool and also fail executed directory intersection. This excludes
pool-index mismatch/inconsistent gate evidence;does NOT re-prove complete historical
market coverage.12actual selected routes:11v1,1top-level Jupiter;none is a positive
supported-prediction sample.

The5intersection direct cases are3Pump v2,1oldbuy26bytes(expected25)+unknown
auxiliary Program,and1oldsell+sameaux(initiallyALT-unavailable). Thus zero major
predictions is not merely missing market events or a proven prewarm latency bug.
All13extract rejects:6Pump v2,5oldbuy length mismatches(4short24/1long26),2auxProgram.
Pump instruction_v2 differs from Solana messagev1;these v2 cases areLegacy/v0.
Official reference IDL commit8cda1fa30ea658b20909d8aedf002047119388d2,sha256
b7d8c57a4d9c4dd0109a9ab893052352333252d4eedced10ac091d4d66cab89b downloaded
outsideGit only;repository pin9c82f61 unchanged. Newcreator-fee/holder-reward fields
also require review;adding discriminators alone cannot establish arithmetic parity.

7ALT cases:3multiswap,1Pumpv2,1layout mismatch,1auxProgram,1supported-but-outside.
No sole-ALT blocker to a supported intersection major case identified. Original
per-table acquisition/activation/expiry/lock subcause remainsUnknown;prior shorthand
coldALT was too specific.4incomplete traces also outside executed intersection;
post-run structure is known,actual lost runtime step remainsUnknown.

Aggregate historical misses714/1664 and secondary prediction-budget misses457/1372
remain real limitations,but cannot be attributed to these material events. No
supported eligible major case reached estimation,so expanding cache is not a
substantiated fix for this sample. No threshold/guard relaxation or replay rescue.

Audit recommendation (implementation now deferred by user):reviewPumpv2 compatibility
withinLegacy/v0 with hash-matched schema,
new/old account+fee+pool-mode parity and fixtures;unknown24/26-byte encodings/aux
Programs remainfailclosed. Then re-observe and require major prediction→Trigger→
client simulation;ALT subreason instrumentation/coverage budgets need bounded,
event-level evidence. RealEarlySmoke remainsOPEN;do not merely wait indefinitely.

Only query-only examples/shred-event-audit.rs and documentation added. Tool locked/
offlineRelease build,strictworkspace all-targetClippy,format and5offline input-bound
checks passed;503historical regressions were NOT rerun this round. No commit/push.

## Shred Smoke prerequisites — 2026-11-11 (partial real acceptance; no fund authority)

Base516f6665e2324929d3740ef4de25937cdd7da289, initially clean; authorized repair
remains uncommitted. User permits offline tests, real read-only Shadow and explicitly
send-disabled RPC simulation, NOT real sends or ATA create/close. User explicitly
keeps Legacy/v0 direct single-swap business scope and waits for eligible major
samples; v1 stays decoded/skipped, CPI/multi-swap excluded. No threshold relaxation
or observation extension for samples. Project Rust/Cargo1.89.0; global unchanged.

Implemented ADR-089: independent fixed scope seeds and replaceable per-pool pricing
hints; same-slot payload coalescing with bounded conflict fingerprints; isolated
cold-key pressure repair behind a mandatory baseline floor covering ALL discarded
slots. Established-state conflicts/gaps still fail closed. No new subscription,
event-time cohort/route RPC, post-receipt rescue, dependency/lock/ABI/IDL/shared
schema/strategy or configured route/account/byte-budget expansion. Independent
miss/stage/error counters and optional ordinary-estimate comparison remain
observational. .env.example comments, module guidance and historical-state docs
match bounds and permissions.

Final locked/offline workspace **503 passed,0 failed,3 external Surfpool ignored/
not run**; strict all-target Clippy,format and all3 locked/offline Release rebuild
passed. Evidence `/tmp/shred-prereq-v2-{workspace,clippy,release}.log`, also copied
into final runs' verification/. Loopback verifies local historical materialization,
true stream disconnect/reconnect, old evidence invalidation, no original-receipt
rescue, and later-independent-event success. Unit tests cover coalescing/conflicts,
slot/fingerprint/byte bounds, cold baseline floors including future discarded
writes, seed/hint interference and unchanged protocol estimator errors.

Final Shadow run:
`/root/mev/arb-runtime/runs/shred-write-repair-shadow-10m-20261111T051807Z-3fa116`.
Effective UTC **05:21:13.010–05:31:13.270**,600.3s,cold excluded; no Executor.
Same64 scopes/512 keys/64MiB,history references512,queue32,event1000ms/seal2000ms.
Source/3-Release hashes unchanged; owned Searcher→Monitor stopped, manual proxy
retained. Proxy pin/hash/firewall privacy guard verified; NTP synchronized.

- Periodic600.04s counter window starts4.921s before effective window:31739 batches,
  0decode rejects;253213Legacy+372897v0,354572v1 decoded/skipped;108148 intents.
  Independent local view330hits/714misses; a hit is not a usable estimate or Trigger.
  Secondary dependency detail:457whole-set account budget,161outside retained,
  32execution admission,17installation,13baseline,10plan pending,4busy. It is a
  best-effort secondary inspection, not an atomic causal snapshot. Existing
  execution cohorts keep priority; no automatic capacity expansion.
- Rejected impact215:190PumpQuote/arithmetic,25PumpPool/state. Arithmetic class
  includes existing quote/slippage validity guards; this is not proof of overflow.
  Stage alone does not establish each invalid/missing-state cause.
- Exact-window ordinary supported comparisons **114 numeric pairs across9 pools,95exact**;
  absolute error P50=0/P95=5/max34bps. All114 estimates ready before executed local
  receipt:estimate-ready lead P50=157.097ms/P95=253.305ms. None is material.
  Prior-slot state is not actual immediate pre-invocation state; individual
  mismatch causes remain unlocalized. These are NOT Trigger/client/landing leads.
- Exact-window164 Material Events:121v1,24not-direct,8outside intersection,
  6unsupported,4coldALT,1Unknown. **No supported major prediction or confirmation**;
  full material parity/useful Trigger lead remain OPEN. No subscriber means lack
  of Trigger publication alone is not an IPC defect.
- One full-account stream gap at05:21:36.170UTC invalidates proofs; reconnect
  05:21:38.349,first sampled recovered history05:22:08.088. Exact upstream/local
  cause Unknown. Primary Yellowstone stayed synced; no logged source-not-ready
  interval. No observed429/frame/Entry/primary disconnect or VersionCapacity reset.
  Raw queue-full markers0,intent rejections35; not a lossless transport proof.
- Execution READY15–46,local hits10/misses19,event RPC fallback0. Background
  baselines972/fail44(all minimum-slot),rate-limit0;ALT625jobs succeeded/0failed.
  Jobs are not a physical HTTP request census. Resource peaks:Searcher334.46MiB,
  Monitor9.27MiB,proxy909.10MiB;CPU15.07/1.12/15.74% of one core respectively.
- Evidence:report.md,pipeline-analysis.json,supplementary-analysis.json,
  signature-traces.json,monitor.sqlite3,resources.jsonl,searcher.log,monitor.log,
  preparation.json,window-start.json,observation-ended.json,stopped.json,
  verification/final-integrity.json and copied checks/source snapshots.

Independent Early no-fund simulation:
`/root/mev/arb-runtime/runs/shred-write-repair-early-sim-10m-20261111T053156Z-58b15c`.
Effective UTC **05:33:13.857–05:43:14.114**,600.3s,cold excluded. Actual client
Simulate,wallet prewarm=true,create=false,close=false;SEND=false,SIMULATE_ONLY=true,
mainnet acknowledgements empty. Native live Smoke=false with external deadline;
no account-readiness bypass. Critical sources/3-Release hashes unchanged. Client
exit0;client→Searcher→Monitor stopped;manual proxy retained. Release Monitor
explicit-DB summary exit0. This is a completed observation, NOT passed positive
simulation acceptance.

- Periodic600.001s counters start4.884s before effective window:31919batches,
  0decode rejects;215333Legacy+361501v0,384083v1 skipped,96617intents. Independent
  local views959hits/1664misses;1372secondary misses are whole-set prediction
  account budget,164outside retained,remaining reasons in pipeline-analysis.json.
  Rejected impact906:905PumpQuote/arithmetic,1PumpPool/state; not all code defects.
- Exact-window52ordinary numeric pairs across9pools,50exact,absolute error P95=0/
  max2bps;estimate-ready lead P50=10.865ms/P95=30.311ms,all52before local executed
  receipt. This differs from Shadow's157.097ms P50; no fixed latency improvement
  guarantee. All are non-material and do not establish useful Trigger readiness.
- 100Material Events:39v1,24not-direct,24outside intersection,7unsupported,
  3coldALT,3Unknown/incomplete. Material predictions0. Two **executed** Triggers
  published/received;both client-rejected wallet-prewarm-not-ready. Burst0,
  build0,simulation0;CU/chain-result/financial/index evidence is unavailable,
  not a positive result or zero-filled measurement. Underlying per-target wallet
  cause was not isolated; do not assume every miss means first ATA creation.
- Wallet diagnostics retain50targets/46READY,query errors0,creations0,closures0.
  Cumulative journal rent65044320lamports/maintenance140000 are existing totals,
  NOT this-run expenditure. No broadcast/ACK events. Send and account-operation
  permissions were independently disabled, not inferred from mode name.
- Execution READY8–53,local hits23/misses18,event RPC fallback0. Baseline jobs713/
  fail64(all minimum-slot),rate-limit0;ALT567jobs succeeded/0failed. Same-slot
  coalescing12898,cold-write repairs0;no VersionCapacity/conflicting/late-write
  markers. Shadow coalescing7232,cold repairs0. Cold-pressure behavior has unit
  regression coverage but was not exercised in these real windows.
- No observed primary/Entry/full-account disconnect,source-unready interval,
  visible429 or frame/compression error. Raw queue-full markers0,intent rejects33;
  no lossless claim. Signature diagnostic try-lock misses43700/export drops0;
  missing stages remain Unknown. Resource peaks:Searcher163.16MiB,client14.85MiB,
  Monitor9.25MiB,proxy902.98MiB;CPU16.45/0.27/1.14/15.91% of one core respectively.
- Same evidence layout as Shadow,plus executor.log/executor-exit.json. No native
  live-Smoke manifest is expected when Smoke=false. Reports preserve exact versus
  periodic counter windows and separate ordinary matches from major predictions.

Earlier diagnostics preserved (not final acceptance):
- `shred-readiness-shadow-10m-20261111T043902Z-e7258d`:600.2s initial seed/diagnostic
  run,495-test code,0major predictions; superseded by final repair run above.
- `shred-readiness-early-sim-10m-20261111T045230Z-7a8ac5`:5s startup failure caused
  by temporary wrapper incorrectly enabling native real-Send-only Smoke mode.
  No funds operation; corrected wrapper uses Smoke=false + external deadline.
- `shred-readiness-early-sim-v2-10m-20261111T045415Z-6984ad`:aborted395.2s after
  six VersionCapacity resets. Logs did not split hot-slot versus cold-key causes;
  both are covered by ADR-089 regressions. No passed10m claim. Client observed
  walletREADY46/query errors0/create0/close0,but no positive build/simulation.

Remaining blocking evidence:real supported major prediction→exact historical route→
Trigger→client READY→build→simulation,with major numerical and useful lead evidence.
Neither two cold executed Triggers nor ordinary estimates close this gate. Real
known-target-failure revoke/cross-source no-restart observations remain unexercised;
their offline regressions passed. Continue only future bounded observations for
eligible Legacy/v0 samples under the unchanged support/guards; do not expand to v1,
weaken thresholds or enable funds to manufacture acceptance. No additional concrete
correctness bug is established by the remaining aggregate misses. No live Shred
Smoke readiness, spend authority, commit or push claimed.

## Bounded Shred historical prewarm — 2026-11-10 (local path observed; full business OPEN)

Base8877fc5231ef206eb633a091e7f9868926135d51(main), clean before edits. User approved
ADR-088:share existing full-account stream, seal bounded immutable prior-slot
views, local-only prediction/ALT admission and historical route checks, background
repair for later independent events. No Executor/funds authorized or started.
No lock/dependency/toolchain/ABI/IDL/shared schema/strategy change. No new env
variable; changed .env.example comments match code defaults/bounds/coordination.

Implementation:at most4 sealed slot views, unchanged historical-reference budget
(default512); shared conservative prewarm bytes. Preserve account last-write
slots, continuous key acquisition and current epoch. Latest/same-slot/future or
post-ingress state cannot rescue an event. Execution cohorts retain account
priority; pricing extras admit whole sets into remaining capacity. Historical
bytes evict before execution-state repair. Estimation and predicted materialization
have no RPC reader. ALT jobs are background/bounded; reserve direct-target
identity before cold lookup/extraction. Keep8192 identities, with conservative
retired prediction-slot floor on eviction; no token blacklist or Burst extension.
See shred-history-prewarm.md for exact semantics and limits.

Verification:locked offline workspace489 passed,0 failed,3 external Surfpool
ignored/not run. After Searcher-only cold-ALT correction, all272 Searcher tests
passed plus the final bounded identity assertion. These are separate commands,
not a claimed single491-test run. Strict workspace all-target Clippy, format and
locked offline3-Release rebuild pass(55.44s). Real loopback covers prewarm→Entry
workers→local prediction with no event-time RPC, controlled stream gap, immutable
history/acquisition/bounds, actual historical route reads, and original cold ALT
signature never retrying while a later independent signature can use repair.

Cold review run `/root/mev/arb-runtime/runs/shred-history-shadow-10m-20261110T153436Z-f6c80e`
was stopped before any effective window to repair the ALT duplicate boundary.
Its evidence is retained, explicitly NOT acceptance; no funds or Executor.

Final run `/root/mev/arb-runtime/runs/shred-history-shadow-10m-20261110T154231Z-0f2444`:
Monitor880938→Searcher880943,observer880944; user-started proxy868239 pinned/hash/
firewall verified; server NTP synchronized. Explicit shadow/Yellowstone/material-
event, no Feed subscriber/Executor, sends or ATA operations. Same64 scopes,
512 subscribed keys,64MiB payload cap,Shred queue32/reference512/event1000ms/
seal2000ms. Critical source/lock and all3 Release hashes unchanged during run.
Effective **23:45:36.902–23:55:37.288 Asia/Shanghai**,600.4s; cold excluded,
no extension for samples. Searcher→Monitor stopped; manual proxy retained.

- Periodic counters23:45:32.016–23:55:32.016(600s),4.886s earlier than actual
  window:44249 accepted batches,0 decode rejects;290846legacy+505343v0,
  808899v1 skipped,4134 padded.96881 extracted intents before later gates;
  Unknown state789,Unknown impact129,non-material271,material predictions0.
- Independent atomic view selection:**180 hits/789 misses(18.58% of969 attempts)**.
  Misses772dependencies,12busy,3membership,1after-ingress,1no-prior; remaining
  typed misses0. A view hit is not necessarily a valid numerical estimate:
  impact Unknown129; best-effort error stages mostly impact-state126. Some real
  local estimates completed below materiality; no full parity claim.
- Background ALT jobs671started/669ok/2failed-or-timeout, not guaranteed physical
  HTTP totals. Estimator/route readers cannot issue synchronous cohort RPC.
  Historical views1–4,references≤511,conservative history payload≤1313952B.
  Budgets can bind history/coverage despite spare payload bytes; no auto expansion.
- Exact-window logs raw queue-full0,intent rejection24. Existing queue_dropped26
  covers the different periodic interval. No observed primary/Entry/prewarm
  disconnect,visibleHTTP429 or frame/compression error. Not a zero-loss proof.
  Execution prewarm READY9–40;local hits0/misses21,event RPC fallback0;
  background attempts1056/failures90(all minimum-slot),rate-limit0. These are
  separate from Shred history hits and not physical HTTP query counts.
- SQLite238 Material Events/236signature+slot keys;235 Entry witnesses,1no trace.
  Unique reasons128not-direct-target,83v1-skipped,12extract-unsupported,
  5coldALT,1outside-intersection,1history-dependencies,6Unknown/incomplete.
  No material prediction/confirmation:usable early lead and numeric parity Unknown.
  No Trigger without a subscriber is not an IPC defect. Readiness failures here
  are Searcher route state, not Executor ATA readiness.
- Raw receipt lead P50=22.978ms/P95=6013.898ms,max7567.797ms includes skipped/
  unsupported cases, not actionable prediction lead. Long tails occur near
  consumer stall/lag observations; upstream versus local delivery cause unlocalized.
  Sampled source Ready121/121 does NOT prove continuity:logs show3 gaps,
  rpc-head-unavailable1018ms,consumer-stalled1082ms,consumer-slot-lag368ms.
  All protections retained; neither origin nor causal attribution guessed.
- Best-effort timing:parser mean0.468ms/P95 bucket≤1ms,prediction queue mean
  0.083ms/P95≤0.5ms;174 estimator-call observations mean12.37µs/P95≤50µs,
  INCLUDING rejected estimates, not Entry→usable-prediction end-to-end time.
  Trace try-lock misses41724,export drops0; independent counters unaffected.
  Searcher peak RSS350.71MiB/mean16.93% of one core;Monitor9.53MiB/1.27%,
  proxy947.03MiB/21.32%. No controlled A/B incremental overhead measurement.

Evidence:run/report.md,pipeline-analysis.json,signature-traces.json,monitor.sqlite3,
searcher.log,monitor.log,resources.jsonl,preparation.json,stopped.json and
verification/(workspace/searcher tests,Clippy,build,hashes,patch). Native proxy log
remains in its private native-run directory. No .env/wallet/argv/env inspection,
service deployment, install, commit or push.

Passed scope:offline invariants and real local historical read/estimate execution
without event-time RPC. OPEN:pricing dependency coverage,impact-state attribution,
major supported prediction numeric parity/useful lead,real reconnect/target-failure
revocation,predicted Trigger→client readiness and shred-early. No live-Smoke
permission follows from this run. Next investigation should explain missing
pricing cohorts and typed impact-state before tuning budgets or broadening v1/CPI.
Client simulation retains explicit no-send plus independent ATA-create-off gate.


## Shred queue and same-signature diagnosis — 2026-11-10 (diagnosis complete; business gates OPEN)

Base HEAD33896530e28e861463d1c41f2d4c7f6b578e6fe1, clean before work. Bounded
Searcher-only diagnostics default off; no shared schema/dependency, ABI, strategy,
queue/cache budget or Executor change. See [diagnostic semantics and evidence](shred-diagnostics.md).
Changes remain uncommitted; no push. Actual .env/wallet never inspected.

Verification:259 Searcher tests passed,0 failed/ignored; format and strict
workspace all-target Clippy passed. Three locked offline Release binaries rebuilt
in42.93s. Full workspace tests NOT rerun this round; prior470 is historical only.
Critical source/lock and all3 binary hashes unchanged across the observation.

Unique run `/root/mev/arb-runtime/runs/shred-pipeline-shadow-10m-20261110T133935Z-df5b60`.
Original proxy848851 pinned/hash/firewall verified, manually restarted by user.
Monitor854724→Searcher854729, no Executor. Explicit shred-shadow/Yellowstone/
material-event; diagnostic enabled. Runtime confirms queue32/cache512/event1000ms/
state2000ms, existing64-scope execution prewarm retained. No sends/ATA operations.
Effective **21:43:02.722–21:53:02.940 Asia/Shanghai**,600.2s;121/121 sampled
source states Synced/Ready. Cold start excluded; no extension for samples.
Searcher→Monitor stopped at end; manual proxy left running.

- Periodic counter window21:42:56.865–21:52:56.865 (600s,5.857s earlier than
  effective start):34433 decoded batches,0 rejected;255636legacy+388857v0,
  506228v1 decoded/skipped,2905 padded.136918 intents before later gates;
  Unknown state14/impact4656,non-material930,material predictions1,queue_dropped43.
- Exact-window logs:raw queue full0,intent queue rejection43,no observed
  main/Entry/prewarm disconnect,visible429 or frame/compression errors.
  The former137 raw drops were NOT reproduced; no causal fix/zero-loss claim.
- SQLite86 executed Material Events/85 signature+slot keys. All85 have Entry
  ingress witnesses:47v1-skipped,24not-direct-target,7extract-unsupported,
  5outside-intersection,1incomplete/Unknown,1prediction-observed.
  Receipt matching85/85 does not mean prediction coverage85/85. Raw Entry local
  lead P50=14.304ms/P95=37.066ms includes skipped/unsupported transactions.
- One real prediction+executed match, legacy slot467743083, baseline467743082.
  Entry→executed ingress9.997ms, cohort refresh0.709→13.695ms,
  prediction reaches main13.790ms: **usable prediction3.793ms later**, despite
  Monitor receipt-based shred_lead_ms=9. Predicted movement1819bps vs executed
  2000bps; identity match is NOT numerical parity. Only1 sample, tolerance and
  baseline/intervening-state attribution remain unvalidated.
- Best-effort diagnostic histograms:ALT520 observations mean16.129ms,
  cohort4111 mean17.821ms; raw wait P95 bucket≤50µs, parser≤5ms,
  prediction queue≤50ms. New counters lose68275 try-lock attempts; exported
  traces dropped0,evicted229690/expired932318,timing witnesses missing3620.
  They are NOT exact RPC totals/conservation equations; loss is diagnostic,
  not proof of lost Entries. Existing counters/logs are reported separately.
- Execution prewarm READY8–49,local hits2/misses7,event RPC fallback0;
  background reads986/failures37(all minimum-slot),rate-limit0. This is distinct
  from Shred historical cohorts. Proxy40 interval logs:received2874580,
  forwarded2874555,duplicates25,forward/decode/FEC errors0; boundaries approximate.
- Peak RSS Monitor9.31/Searcher342.98/proxy911.39MiB; mean CPU as percent of one
  core1.23/16.87/17.43. Diagnostics recording mean118.75µs per observed batch;
  no disabled/enabled A/B, incremental overhead Unknown.

Evidence:run/report.md,pipeline-analysis.json,signature-traces.json,
monitor.sqlite3,searcher.log,monitor.log,resources.jsonl,verification/.
Next work:reduce diagnostic contention before exact census claims; prioritize
support-scope coverage assessment and removing event-time cohort waits with
provable pre-target immutable state. No same-slot/freshness relaxation. Trace
shows supported-path latency loss, not proof all missing predictions share it.
Raw burst overflow attribution, numeric parity, reconnect/failure revocation,
Entry→materialization→Trigger→client readiness and shred-early remain OPEN.
No Feed subscriber means no published Trigger is not an IPC failure. No live
Smoke authorized by this diagnostic result; further work must preserve boundaries.


## Entry mixed-version/zero-padding repair — 2026-11-09 (wire PASS; business gates OPEN)

Base HEAD37a3740f69613adb362aca43ef33af33a347106f(main), clean before edits.
Operator approved the minimal repair, four compatibility/budget additions and
necessary native Rust adjustment. Changes remain uncommitted; no push.

Implementation and verification:
-Project selects actual rustc1.89.0(29483883e)/cargo1.89.0(c24e10642), with
 rustfmt/Clippy. Official wire dependencies require1.89; an isolated dual-SDK
 probe compiled before changing the pin. Global default restored/preserved as
 unset; native proxy retains its independent1.97.1 selection.
-Exact isolated transaction4.3.0/message4.6.0/wincode0.6.2 decode known versions;
 only original consumed legacy/v0 bytes cross to unchanged2.x business types.
 V1 is fully structurally decoded, counted and skipped. Unknown formats and
 malformed content reject atomically. Parse all declared content before bounded
 all-zero padding; never trim fields or ignore arbitrary tails. Keep raw2MiB,
 Entry4096/transaction4096, legacy/v0 1232B, v1 4096B and64KiB sequence allocation
 bounds. All original lock package versions retained,26 additions, no ledger/
 validator/runtime/RocksDB added. Program/protocol locks and three IDLs unchanged.
-Optional Monitor v5 `shred_counters.wire` preserves old missing metrics as
 Unknown; JSON/SQLite tests and live persistence pass. No schema bump or DB
 rewrite. Existing transactions counter still counts traversed supported txs;
 new version counts cover complete accepted batches before business filtering.
-Format and strict workspace Clippy PASS. Full workspace serial regression:
 **470 passed,0 failed,3 external Surfpool scenarios ignored/not run**. Initial
 parallel command had one existing Monitor500ms wall-time assertion failure
 while its4000-attempt stress test ran. Stress itself passed; isolated deadline
 test passed120ms and unmodified complete serial rerun passed. Initial failure
 log retained; no threshold changed. All other workspace tests also passed in
 a separate run. Fresh locked/offline three-binary Release build PASS(5m45s).
-Nine saved real fixtures all match pinned proxy official version/padding counts:
 retain137 legacy/v0,skip52v1;155/28712-byte padding cases accepted. New bounded
 cold-start Release probe128 batches/1.248s:all accepted,607 legacy+930v0,
2022v1 decoded/skipped. Source/three Release hashes unchanged through observation.

Unique readonly run:
`/root/mev/arb-runtime/runs/shred-wire-shadow-10m-20261109T152124Z-99218a`.
Release Monitor826517→Searcher826522; observer826529; manually restarted original
proxy765228 pin/hash and dedicated firewall guard verified. Explicit shred-shadow/
Yellowstone/material-event, same64 scopes/512 accounts/64MiB prewarm overrides
and never-expire READY retention. No Executor/Feed subscriber, wallet read,
send or ATA creation/closing. Applications load config internally; actual .env
contents never inspected. No deploy.sh/systemd or live parameter/strategy change.

Effective window **23:24:50.746–23:34:50.948 Asia/Shanghai**,600.2s after Synced/
source freshness stable>60s. Cold startup excluded; no extension/restart to obtain
samples. All121 sampled source states Synced/Ready, parser backlog0.

-Counters cover23:24:49.849–23:34:49.869(600.02s),0.897s earlier than effective
 start, not exact per-event boundaries:45,536 processed/decoded batches,
 **0 decode rejected** (Budget/Unsupported/Malformed all0);227,504 legacy+
399,918v0 retained;758,340v1 identified/skipped;4,363 padded batches and
20,440,740 accepted padding bytes.121,813 supported intents before later gating;
 Unknown state26,Unknown impact78,non-material1117,material predictions0,
 queue_dropped179. Different gating stages do not sum to all intents.
-Exact window logs:raw Entry queue-full137,intent queue rejection179,
 prediction-command rejection0. No observed main/Entry/prewarm disconnect,
 visibleHTTP429 or frame/compression error. This is NOT zero-loss acceptance;
 silent Shred ALT/cohort RPC failures and exact RPC totals remain Unknown.
-Exact SQLite:114 executed Material Events,101 route-rejected,12 Searcher
 readiness failures,10 Shred status rows;0 material prediction/confirmation
 matches. No published Trigger/Burst/submission without a Feed subscriber is
 not evidence of IPC failure. Lead P50/P95, numerical parity and complete
 matching coverage remain Unknown, never0.
-Execution prewarm READY0–44;2 Versions repairs. Sampled preparation attempts987,
 failures34 all minimum-slot,rate-limited0;local hits0/misses8,event RPC fallback0,
 scope evictions630,dependency expansions622. These are Yellowstone execution
 prewarm counts, not Shred historical-cohort hit rates or HTTP call counts.
 Stable execution prewarm hits were not validated here; no capacity tuning.
-Proxy40 interval logs:received3,907,081,forward3,907,021,duplicates55,forward
 failures0,Entry records1,337,466,tx1,391,821,deserialize/FEC errors0. Different
 record/batch units and boundaries preclude exact transaction coverage/loss
 claims. UDP forwarding is not transaction broadcast.
-Peak RSS MiB Monitor9.38/Searcher313.02/proxy1007.71;mean single-core CPU
1.24%/18.99%/22.46%. Monitor271 whole-run events have0 internal sequence gaps;
 journal continuity does not prove raw Entry losslessness.

Result: the demonstrated mixed-version/zero-padding compatibility defects are
accepted at this exact proxy pin and observed bounded load. Full Shred business
acceptance remains OPEN: no matched material predictions/parity/lead sample,
queue drops remain, full ALT/cohort cache/RPC metrics and segmented latency are
unmeasured, controlled recovery and real failure cancellation are untested.
V1 business recognition/prediction/execution is deliberately outside scope.
Next:readonly diagnosis of queue waits, supported-intent/cohort coverage; then
separately authorize shred-early client simulation with ATA creation independently
disabled. No current authorization for real Executor/ATA/fund actions.

Evidence:run-local `report.md`,`analysis.json`,`monitor.sqlite3`,`monitor-summary.txt`,
`searcher.log`,`monitor.log`,`resources.jsonl`,`preparation.json`,`window-start.json`,
`observation-ended.json`,`stopped.json`,`wire-probe/wire-probe.json`, and
`verification/` logs,fixture hashes/replay,source patch,three Release hashes and
`verification.json`. Release Monitor summary against the exact DB exited0.
Own Searcher/Monitor stopped in reverse order at23:34:51.350 Asia/Shanghai;
user-started original proxy765228 left running. No commit/push or fund action.

## First native Entry shadow observation — 2026-11-09 (finished; NOT accepted)

Operator manually started the original proxy, then authorized continuation of
read-only acceptance. Entry main HEAD d726fba36c7e6ff33275ff9e2dafbc1b22683591,
clean worktree; all eight earlier diagnostic/documentation files are committed.
Critical source/lock/three Release hashes match the previously verified artifacts.
Actual Rust/Cargo1.88.0; reran all three locked offline Release builds (cached,
pass). Running native proxy PID740332 matches its frozen hash and reviewed pin.
UDP reception and Entry production advance; dedicated Entry guard remains active.

Unique run: `/root/mev/arb-runtime/runs/shred-shadow-10m-20261109T132845Z-hz1gty55`.
Monitor741194→Searcher741199 started; observer741457 completed bounded collection
and reverse shutdown of these two processes at21:41:43.4 Asia/Shanghai. No Executor, Feed subscriber, wallet
read or fund action. Public overrides select shred-shadow/Yellowstone/material-
event, local Entry50052/Feed50171, private socket/SQLite and shared checkpoint.
Retained previous prewarm overrides64 scopes/512 accounts/64MiB, never-expire
READY scopes; no budget/strategy/fee change. Effective observation:
21:31:42.811–21:41:43.170 Asia/Shanghai (600.4s, sampling-loop overshoot0.4s),
after Synced/source-ready stable60s and decoded Entry evidence. Cold start
excluded. No window restart/extension to obtain prediction samples.

Results and limits:
-Periodic Shred counter difference covers600.010s,21:31:23.631–21:41:23.641;
 it is shifted19.180s earlier than the effective window, not exact per-event
 window counts.29,962 processed batches,27,066 decode rejected(90.33%),8,667
 traversed transactions,5,199 extracted supported intents; unknown_state0,
 unknown_impact26,non_material5,predicted_material0,queue_dropped105. Intents
 are counted before registry/WSOL-intersection gating; these categories do not
 sum to all intents, and zero unknown_state is not complete cache coverage.
-Exact effective-window logs:Unsupported26,588,Malformed411,decoded-intent queue
 rejection105. No raw Entry queue-full or prediction-command rejection log
 observed. No primary/Entry/prewarm disconnect or visible429/frame-protocol
 error observed. This does not prove zero raw/upstream loss or exclude unlogged
 Shred ALT/cohort RPC errors. No controlled outage was injected.
-Exact SQLite window:169 executed Material Events,38 route-selected,106 route-
 rejected,12 Searcher account-readiness-failed records,10 Shred status records.
 No material prediction/confirmation/target-failed pair. No published Trigger,
 Burst or submission:Executor/Feed subscriber absent, so publication absence is
 not evidence of IPC failure. Quote/profit/send/ATA tests were not performed.
-Forty proxy15s interval reports overlapping the window:2,495,663 received,
2,495,645 successful UDP forwards,17 duplicates,0 forwarding failures;952,794
 Entry records/983,396 transactions,0 deserialize/FEC-recovery errors reported.
 These interval boundary samples and concurrently read counters are not an
 exact loss/transaction-coverage denominator. UDP forwarding is not a trading
 broadcast; Entry-record counts differ from Searcher's batch count.
-All121 sampled source states Synced/source-ready. Route READY3–42; sampled
 prewarm differences:34 local hits,6 misses,0 event RPC fallbacks,1,056 background
 baseline preparation attempts,77 failures all classified minimum-slot,0 rate-
 limited. Preparation attempts are not exact HTTP request counts; these are
 Yellowstone route counters, not Shred ALT/cohort cache metrics.
-Peak sampled RSS MiB:Monitor9.39,Searcher294.45,proxy881.74;mean one-core CPU
0.99%/10.04%/13.88%. Log-parser backlog0. Monitor's346 whole-run records have0
 internal sequence gaps;this does not prove lossless raw ingestion.

Initial findings: high Unsupported rejection and some Malformed rejection.
Bounded local Entry probe128 messages/5s, at most3 files per observed class;
offline helper using the proxy's actual Agave4.3.0/wincode0.6.2 accepts all9 saved
samples. Three Unsupported samples mix legacy/v0 with v1; Searcher2.2.3 SDK
supports legacy/v0 only and rejects the whole batch. Three Malformed samples
contain otherwise valid Entry data followed by all-zero padding (155 or28712
bytes). Current strict decoder rejects that trailing data. No live decoder,
SDK, queue or protection change; these findings are not a compatibility pass.
Evidence: `wire-probe/wire-probe.json`, `upstream-wire-check.json`, bounded raw
public-chain samples; helpers are forensic only, not a second production decoder.
The proxy's resolved lock uses wincode0.6.2;manifest0.6.1 is a compatible version
requirement, not the resolved version. Large-limit forensic decoding still fails
on mixed-v1 samples; simply increasing a packet budget is not a solution.
No new SDK or production V1 decoder was added.

Prediction value parity, P50/P95 lead, complete supported-event matching, exact
ALT/cohort hit rates and RPC totals, segmented receipt→readiness latency,
dedup/failure cancellation and controlled recovery remain UNVERIFIED/Unknown,
not zero. Transport is operational but real Shred acceptance is NOT PASSED.
Historical next step was to review padding and mixed-v1 compatibility while
preserving the1.88.0 baseline. ADR-087 and the newer repair checkpoint above
supersede that build/decoder restriction with operator-approved isolated official
wire types and1.89.0. Preserve Unknown, ABI and strict tails; no early/live sends.

Artifacts:run-local `report.md`,`analysis.json`,`monitor-summary.txt`,`resources.jsonl`,
`monitor.sqlite3`,`searcher.log`,`monitor.log`,`window-start.json`,
`observation-ended.json`,`stopped.json`,`public-overrides.json` and `wire-probe/`
samples/results/helper sources. Release Monitor summary against this exact DB
exited0. Own Searcher/Monitor stopped;the user-started proxy740332 remains running
in its separate native run directory. No actual .env/wallet/secret inspection,
business-code/SDK/strategy change,account operation,send,deploy,commit orpush.

## Native LocalShred proxy preparation — 2026-11-09 (build passed; manual startup pending)

Operator authorizes the staged native build preparation; no Docker, live
Executor, account operation or transaction. Searcher HEAD remains f66d2e6 with
the eight known uncommitted diagnostic/documentation files from the entry below.
Proxy checkout remains at 40a789cc0dbcf27a22b29f8cb5fcf873a0e29c9b.

Installed the nine missing native build packages and their dependencies: 26 new
packages, zero upgrades/removals. Existing packages were not reinstalled and
service restarts were deferred. Installed the proxy-selected Rust/Cargo 1.97.1
and its declared components. Rustup also self-updated 1.29.2→1.29.3 and implicitly
set a global default where none existed; restored `rustup default none` immediately.
Actual project selections rechecked: Searcher Rust/Cargo 1.88.0, proxy 1.97.1;
global default is again absent. No repository toolchain or lockfile change.

Upstream checksum-pinned solana-ledger 4.3.0 fetch/patch completed. Single-job
`cargo build --release --locked --bin localshred-lite-proxy` passed in 26m41s.
Native Linux x86_64 binary reports `localshred-lite-proxy 0.3.0`; actual help
includes `--grpc-service-port`, `--src-bind-port` and `--dest-ip-ports`, and
documents API_KEY environment support. Version/help ran with proxy-specific
environment removed; they did not start a listener or heartbeat. Dynamic library
resolution passes. Proxy source tree stays clean and its initial lock/toolchain/
fetch-script/patch hashes match. Binary SHA-256:
`04db84b4bbac65ae6206c25f10b4efaf24976bb3d1cd279b112e9085acab2f86`.
This is a native build pass, not live provider acceptance. Evidence directory:
`/tmp/localshred-native-build-20261109/` (package plan/install, rustup, ledger and
build logs; initial public source hashes).

Also reran all three application Release builds with the project-selected
Rust/Cargo 1.88.0 using `--locked --offline --jobs 1`; all pass (cached build,
not a fresh dependency compilation). Log: `apps-release-build.log`. No new Rust
business change or repeated full test matrix in this native setup stage.

Read-only host checks: NTP synchronized, no matching app/proxy process or listener
on candidate TCP 50052 / UDP 20000 / Feed 50171. UFW inactive; nftables ruleset
empty and iptables INPUT/OUTPUT policies ACCEPT. Original Entry service binds
all IPv4 interfaces. Operator separately authorized the dedicated port rules:
runtime-only nftables table `inet localshred_lite_guard` now drops non-loopback
TCP 50052 and permits UDP 20000 only from loopback or the documented provider
IPv4 senders 45.154.33.229/45.154.33.129. Syntax check and rule readback pass;
no SSH/default-policy/unrelated-port/persistence change. Evidence includes
`localshred-guard.nft` and `firewall-applied.json`. External ingress has not been
probed, so rule installation is not proof of provider UDP delivery. Rules must
be checked again after reboot or another firewall manager changes them.

Operator confirms the API key can be obtained and will be entered privately
later; no secret file or process environment read. Proxy is not started. Real
wire, prediction parity, lead time, disconnect/resource gates remain open; build
preparation is not a Shred Smoke pass.

Installed the private-input native launch wrapper in the unique directory
`/root/mev/arb-runtime/localshred/native-20261109T091327Z-twnck1yx/`.
Operator command: `bash` followed by that directory's `run-proxy.sh`. It verifies
the pinned source and frozen binary/lock hashes, exact guard rules and port
availability before hidden key input. Clears inherited proxy/discovery/metrics
settings without reading their values; uses the documented AMS upstream,
IPv4 UDP 20000, Entry TCP 50052 and compatibility UDP destination
127.0.0.1:8001. API_KEY is only supplied privately in the child environment;
no secret file, argument, history entry or key supplied to Codex. Logs append
to the private run's `proxy.log`; manual foreground output remains visible.
There is no automatic proxy, Searcher or Executor startup.

Bash syntax passes. Six isolated network-preflight
cases pass: ready, each of the three port conflicts, altered guard rules, and
counter-only changes. These tests use fake socket listings and read the real
dedicated nft table; they do not start the proxy or request a key. Evidence:
`proxy-preflight-tests.json`. Two additional full-launcher preflight cases run
against the actual frozen artifact: EOF and empty key both reject before proxy
execution, with explicit messages (`launcher-no-key-tests.json`). Native
provenance/CLI/dependencies are checked; no actual key was entered and no
upstream authentication, UDP or Entry observation has run. `.env.example` now
uses illustrative local port 50052 and precise existing-variable comments, to
avoid confusing it with upstream control port 9999; no configuration semantics
or actual .env change.

Next: operator manually starts the native wrapper and privately enters the key;
then verify heartbeat, UDP counters and actual Entry batches before bounded
Monitor→Searcher `shred-shadow` observation. Keep Executor absent. Real wire/
coverage, prediction parity, matched local receipt lead, reconnect and resource
acceptance remain open. No account operation, mainnet send, deploy, commit/push.

## Shred prediction queue diagnostics — 2026-11-08 (offline verified)

Entry main HEADf66d2e6,clean worktree. Operator authorized filling the audited
prediction-command admission diagnostic gap;no proxy startup orfund action.
Searcher now uses a nonblocking `ShredHandle::try_predict` entry point. Full and
closed command lanes increment existing Monitor v5 `queue_dropped` once per
rejected command,andlog only `queue_stage=prediction-command` plus
`queue_failure=full/closed`. No raw intent/signature/pool orprovider error is
logged. No waiting,retry,replay,authoritative reset orcache invalidation is
introduced. Healthy admission preserves the original event;later independent
events may enter after capacity recovers.

Three new Rust regressions cover full/recovered,closed andhealthy admission,
including exact counter/log labels andidentity redaction. The existing real
Entry→RPC-cohort→prediction loopback now uses this same nonblocking entry point.
Documented aggregate counter scope:decoded intent,prediction-command andsignal
delivery;raw Entry loss still requires transport logs andcannot be inferred
from a zero aggregate. No new variable,dependency,wire schema,RPC query,strategy,
source-freshness,account readiness,fee orProgram change. `.env.example` only
clarifies the existing queue capacity comment;ADR-077 has a dated clarification.

Actual Rust/Cargo1.88.0;fmt andstrict workspace/all-target Clippy pass. Locked
offline Searcher regression247 passed (205 library,18 binary,24 integration),
shared contracts19 passed. Full workspace/Monitor pressure/Executor suites and
external Surfpool scenarios were not rerun for this diagnostic-only change.
Fresh locked offline Release builds of Searcher,Executor Client andMonitor pass.
Evidence:`/tmp/shred-command-diagnostics-20261108/` contains fmt/Clippy/test/build
logs andverification hashes.

Read-only proxy check:`/root/mev/shredstream-proxy` isclean at the reviewed pin
40a789cc0dbcf27a22b29f8cb5fcf873a0e29c9b;its own toolchain specifies1.97.1.
Proxy checkout/configuration was not modified;no toolchain/packages installed,
secret configuration inspected,proxy/production process started,firewall changed,
account operation,broadcast,commit orpush. Real Entry wire/coverage,prediction
parity,lead time,reconnect andresource acceptance remain open. Next:separately
authorize missing native build prerequisites andproxy startup,then bounded
send-disabled shadow observation before any simulation/live-send gate.

## One-second Burst live Smoke — 2026-11-05 (finished; exact results complete)

Final effective window:12:24:52.002–12:44:52.002 Asia/Shanghai,1200s.
Executor stopped normally with duration-limit/exit0;tee,Release exact-manifest
export,completeness and latency export all exit0. Own Searcher then Monitor
stopped at12:46:19 after collection;all artifacts retained in the run below.
Initial failed configuration launch is archived separately and spent nothing.

Final results:
-281 Material Events,16 published/received Triggers,3 actually started Bursts,
 2 participating Tokens.12 Triggers skipped wallet-prewarm-not-ready;1 updated
 same-target context without restarting/extending a Burst. Burst broadcasts:
 46/46/32;recorded lifetimes973/963/957ms,end reason timeout.14 ticks waited for
 refreshed execution context (log-classified ContextUnavailable;not broadcasts).
 No source-freshness orSender-capacity skip event recorded.
-124 unique broadcasts/all ACK,124 landed reverts,0 success/expired/unknown.
 NoProfitableDirection92,QuoteIncomplete32,other terminal errors0. Terminal,
 details,financial andblock-index coverage complete;missing counts all0.
 AverageCU75274(integer report),range60928–110646. Arbitrage fees633020lamports
 (0.00063302SOL),actual paid tip0,gross WSOL delta0,net-0.00063302SOL.
-12 newly confirmed ATA creations,0 closes,0 pending operation. New receipts
 only:rent18140680lamports(0.01814068SOL),maintenance60000lamports(0.00006SOL).
 Earlier16 receipts excluded. Session creation-start count12;prior cumulative
 fee80000 plusnew60000=140000lamports,not reset. Max40 remained an upper bound;
 wallet directory remained50 total slots. Sampled wallet READY39–50,0 query
 errors/0 batch-unavailable logs;last42 batches/717 local query admissions.
 Capacity-deferred66907 is a repeated internal admission counter,not unique
 Tokens,transactions orRPC calls. Not every cold-ingress cause was reconstructed.
-One full-account stream opened after the configuration fix,no full-account or
 primary disconnect/explicit429/frame-error observation through shutdown.
 Route READY samples43–56. Background minimum-slot failures persist;event RPC
 fallback0. Monitor sequence groups have0 internal gaps andall124 exact
 signatures complete;this is not proof of lossless raw ingestion.
 Peak sampled RSS MiB:Monitor13.85,Searcher123.05,Executor15.27;CPU one-core
 means1.25%/7.68%/0.31% over1195.5s sampledspan.

Per-Burst first-submission timings: detection→publish29/37/42ms,
publish→receive0/1/1ms,receive→Burst0/0/0ms,Burst→submit1/0/0ms;
detection→submit30/38/43ms,submit→ACK6/6/27ms. First local terminal observations
1594/1482/1835ms after detection;not exact chain execution latency. Target→first
landed slot gaps1/2/1,confirmed bysix read-only getBlock/signatures matches.
Full signatures,slot/index pairs andtimestamps are archived in
[latency-baselines.md](latency-baselines.md). This is3 samples,not proof that
shortening a Burst caused earlier landing. Raw receipt/exact execution times
remain unknown;Shred was not enabled or accepted by this run.

Evidence:`final-analysis.json`,`smoke-report.monitor.json`,exact
`smoke-report.broadcasts.json`,`latency-report.json`,`burst-pair-comparison.json`,
`burst-pair-block-index-lookup.json`,logs,`monitor.sqlite3`,resources,
new `account-control-receipts/`,`stopped.json` andthe preservedfailed attempt.
No business source/ABI/SDK/fee/amount/profit orconcurrency change,secret-file
inspection,install,deploy,commit orpush. All fresh test/build claims are listed
below;thefull461-test matrix wasnot rerun. Further live/fund/closure/Shred work
requires itsown bounded authorization.

Corrected operator launch succeeded at12:24:36 Shanghai;wallet startup took
15.107s and the effective1200s trading window began12:24:52.002,scheduled to end
12:44:52.002 or30000 broadcasts,whichever first. Monitor604718,Searcher605605,
Executor606019. Startup39 ready targets;native config boundary confirmed all
limits. The earlier configuration rejection below is a failed pre-window
attempt,not part of the trading window. No automatic restart/window extension.

Initial manual launch at12:14:46 Shanghai failed in ExecutorConfig::from_env:
activation max age exceeded the new1000ms Burst. The wrapper's prior8 fake-
process cases did not exercise native cross-field parsing;preparation missed
this coupled setting. Failure occurred before Monitor client/signer/transport
initialization:0 Executor events/submissions,no manifest,no wallet journal or
control-receipt change,no fund operation. Trading window never started.
Preserved all failed launch logs/statuses/marker and previous configuration at
`attempts/launch-1-config-rejected/` inside the same run;no report was overwritten
or failure counted as a successful empty Smoke.

Fix:explicit shared EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS=1000 in public run
overrides,applied to both Searcher and Executor as required by the handoff.
Validation remains unchanged;no fee/amount/profit gate relaxation. Only the
owned Searcher was restarted for this setting;Monitor remains running and
source/route stability is re-established before the operator retries. Real
Executor is not automatically restarted. The failed single-launch marker was
archived only after proving no send/fund work;the same manual path can be used
once readiness passes again.

Added a run-local config-only Rust helper linked against the current locked
Release libraries with Rust1.88.0. It invokes both real from_env parsers and
checks the exact authorized envelope before a launch marker or real process.
Application-internal dotenv loading only;no signer/wallet read,RPC,account
worker or scheduler. Old10000ms age is rejected,new1000ms configuration passes.
9 isolated wrapper cases now pass,including native-preflight failure blocking
startup. This does not replace native parser evidence or claim a live retry.
No repository business source,dependency or binary changes were needed.
At12:21:11 Shanghai,the restarted Searcher is Synced/source-ready with20 warm
scopes and83.4s stability;native config preflight and frozen source/binary hashes
pass. `startup-fix-result.json` records the checks. Real Executor remains
unstarted after the fix;operator may retry the same absolute script path.

Operator authorizes1200s mainnet Smoke using the previous Yellowstone/route+
wallet-prewarm envelope,changing Burst to1000ms/max50 attempts,and subsequently
raising the per-Smoke new-target-ATA cap to40. Global broadcast cap remains30000;
rent0.2SOL/rolling24h starts100/cumulative maintenance-fee cap0.2SOL unchanged.
Automatic closing remains disabled;the50-slot wallet catalog limit is unchanged.
No guarantee of40 actual creations or50 sends per Burst;all finite account,
event/source/blockhash,budget/capacity/deadline protections remain active.

Entry main HEAD `ddf831282355bfc447941b12de0e1f8a1056db2c`,clean worktree.
Actual Rust/Cargo1.88.0;three Release binaries rebuilt --locked --offline --jobs1.
Business source hashes match the prior verified real-Smoke implementation;the
full461-pass matrix was not rerun. All3 pinned IDLs match. No process/service/
port conflict;NTP synchronized;.env existence only. Public legacy/v2 state
signer matches,no pending account operation or owner lock. Preserved50 catalog
records and cumulative80000-lamport maintenance accounting. Only a new monotonic
authorized session epoch is selected;no journal/cache deletion or cumulative
budget reset. No business-source/ABI/dependency/fee/amount/concurrency change.

Unique run:`/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261105T040823Z-f43958`.
User interruptions resumed this same directory;no extra run was created.
Monitor→Searcher started manually,not systemd/deploy. At12:11:52 Shanghai,
Synced/source freshness/route readiness stable89.3s,25 scopes READY,one full-account
stream opened,no disconnect/explicit429/frame-error observation in preparation.
Real Executor has NOT been started and remains operator-manual.

Public wrappers show live tee output,preserve independent exit statuses,recheck
HEAD/business/binary hashes and current readiness,reject duplicate launch,and
export with Release Monitor against this exact database/manifest (300s bound).
Runtime and reporting use this same run directory;checkpoint and wallet journals
remain shared. Baseline receipt filenames/public budget counters were saved so
later reports count only this run's new control receipts,not the prior16.
Snapshot/resource/per-Burst first-submission timing tools are prepared. Existing
raw-receipt/exact-execution timestamp limitations remain;do not infer ACK landing.

Validation:all8 isolated fake-process wrapper cases pass,including new1200s/
1000ms/50-attempt/40-ATA values;no real binary/network used in those tests.
Shell/Python syntax,formatting and documentation whitespace checks pass. This
preparation changes only public run scripts and work-status;no wallet/config
secret read,ATA operation,broadcast,install,commit or push. Next:operator invokes
this run's `run-executor.sh` once;observe1200s or30000 broadcasts,whichever first,
then bounded collection,first-pair timing comparison and own-process shutdown.

## Latency comparison sample archived — 2026-11-04 (documentation only)

Entry main HEAD `24b57e28d63c616d323d473d3a211fdbfa64007f`,clean worktree.
At the operator's request,[latency-baselines.md](latency-baselines.md) now retains
the2026-11-03 first-Burst pair's complete public signatures,slots/indexes,local
timestamps,72ms detection→submission,12ms submission→ACK and1524ms detection→
terminal observation. Values were rechecked against the unchanged private
SQLite and saved reports;source artifact hashes and measurement limits are
included. ACK is local response-processing time,not chain execution. Raw receipt,
per-stage slot boundaries and exact chain execution times remain unknown.
No business code/configuration change,new RPC query,service start,fund operation,
Rust build/test,commit or push. Documentation/evidence checks only.

## Executor wallet-prewarm live Smoke — 2026-11-03 (finished; one positive local-wallet path)

Operator now explicitly authorizes a new bounded600s mainnet Smoke,using the
previous10-minute envelope with Burst duration changed from60s to20s. Separately
approved target-ATA rent cap0.2SOL,rolling24h creation cap100,maintenance-fee
cap0.2SOL;the per-Smoke cap remains20 new targets. Automatic closing is disabled.
Real Executor launch remains operator-manual;no broadcast/account operation has
been performed during preparation. This supersedes the earlier budgets-pending
authorization statement for this run only,not its failed positive-path evidence.

Entry main HEAD `2c1c05e52d4f675578af2daadf861efdd3e60b43`,clean worktree.
Actual Rust/Cargo1.88.0;all three native Release binaries rebuilt
`--release --locked --offline --jobs 1`. Business implementation hashes match
the previous final461-pass matrix;that full matrix was not rerun this round.
All three pinned IDL hashes match. Formatting and whitespace checks passed.
No business-code,ABI,Program,dependency,endpoint,fee/amount/concurrency changes.
Only .env presence checked;public persistent catalog matches the previously
confirmed signer and preserves15 entries. No conflicting process/service;
Feed port available;host reports NTP synchronized. No install/deploy/systemd.

Run:`/root/mev/arb-runtime/runs/ys-wallet-live-10m-20261103T081020Z-62c460`.
Monitor database/socket ready,Searcher Yellowstone selected and Synced,source
freshness and route readiness stable107.6s at2026-11-03 16:14:09 Shanghai;
21 route scopes READY at that sample. Exactly one full-account stream opened,
no explicit429/frame-error observation during preparation. Executor wallet
readiness/fund lifecycle is still untested for this run until manual launch.

Envelope:Yellowstone/material-event,strict local route and wallet prewarm,
helius-swqos,best-direction/dynamic0.005–0.25WSOL,CU350000/price300/tip5000,
20ms spacing,Burst20000ms/max3000 attempts,Smoke600s/max30000 broadcasts/max20
new targetATAs. Max3000 is unchanged;shorter duration limits actual attempts.
Shared persistent checkpoint/legacy catalog and a separate persistent v2 wallet
journal are explicit;no cache deletion or run-local fund journal reset.

Private public-only wrappers use latest Release binaries,show live tee output,
retain independent Executor/tee/report exit codes,recheck HEAD/source/binary
hashes and readiness,reject duplicate launches,and export against the exact
manifest/database with300s collection deadline. Eight isolated fake-process
wrapper cases passed,including missing budget/readiness/manifest,duplicate
launch,Executor/tee failure and incomplete report;no real binary/network used.
Resource sampling and per-Burst timing export prepared. Times are local event
emission/terminal-observation times;raw transport receipt and exact chain
execution timestamps are not persisted and must remain unknown. Missing
observations are not zero. Preparation scripts contain no process-stop action;
Monitor/Searcher remain running for the operator's launch.

Actual effective window (Asia/Shanghai):16:18:03.542–16:28:03.542,exact600s
after15.113s wallet startup. Executor exited0 at duration-limit;the Release
Monitor exact-manifest export and completeness checks exited0. All owned
processes stopped afterward (Searcher then Monitor at16:30:18);files preserved.

Results and limits:
-113 detected material events:104 target-not-in-universe rejections,6 strict
 local-state skips,2 local empty-reserve rejections,1 published/received Trigger,
 1 actually started Burst and1 target token. Do not count non-started rows in
 the bursts table as Burst activations.
-930 unique broadcasts/all ACK,930 known landed reverts,0 success/expired/unknown.
 All930 return instruction-2-no-profitable-direction;QuoteIncomplete/other
 terminal errors0. Terminal/details/financial/index coverage complete,each
 missing count0. Final authority is `smoke-report.monitor.json`,not Executor's
 monitor-pending placeholders. Average CU69773 (integer report),range69770–69777.
 Arbitrage fee0.00474765SOL,actual paid tip0 (reverted),gross WSOL delta0,
 net after all arbitrage fees-0.00474765SOL. No profitable execution sample.
-16 confirmed ATA creations,0 closes,no pending control operation. Immutable
 receipts show rent paid0.02419604SOL and maintenance fees0.00008SOL,separate
 from arbitrage cost. The conservative per-run creation-start counter reached20;
 it is not20 confirmed creations. Existing catalog/ownership was retained.
 No receipt-count or budget reset. Actual fund-enabled creation/reconciliation
 now has evidence;automatic closing/crash reclamation remains untested.
-Wallet samples24–40 READY,50 catalog slots,last sample24 batches/501 query
 admissions,0 RPC errors and0 batch-unavailable logs. Those are samples,not
 exact whole-run/per-event wire counts. A positive Trigger passed original-
 ingress local wallet admission;readiness and ingress-to-check both0ms at
 millisecond resolution.1 later tick was skipped wallet-account-not-ready;
 no source/capacity skip event was recorded. Cold/expired proofs still fail
 closed. Raw throughput930/20s≈46.5TPS for the only Burst,not sustained50TPS.
-One full-account stream transport disconnect at16:23:02.067,reopened
 16:23:04.281 (~2.213s);main Yellowstone stream disconnect0. No explicit429 or
 frame-error logs. The positive Burst occurred after recovery;this is not proof
 of uninterrupted readiness or all failure modes. Sampled route READY33–60;
 short invalidation intervals can occur between samples. Background baseline
 minimum-slot failures persist;executed-event RPC fallback remains0.
-Monitor ingestion briefly lagged producer timestamps by~76s under Burst load.
 It drained before final collection;Executor sequence1..3724 andMonitor1..930
 have no internal gaps,all930 exact manifest entries have complete records.
 Searcher sampled drop counters0. This is not raw-input losslessness proof.
 Peak sampled RSS MiB:Monitor17.21,Searcher287.41,Executor16.16.

Only Burst first transaction timing (local process/Monitor observations):
event detection16:25:35.459,target slot464830847;Trigger publish/receive,
Burst start,build and first submission16:25:35.531;ACK16:25:35.543.
Detection→publish72ms,publish→receive/receive→Burst/Burst→submit each0ms at
recorded resolution,submit→ACK12ms. First transaction landed slot464830849,
index16;first local terminal observation16:25:36.983,or1524ms after detection.
That1524ms includes collection and is not exact chain execution latency. Raw
transport receipt/exact chain execution timestamp remain unknown. Full public
signatures and stage times are retained privately in `latency-report.json` and
archived as a durable comparison sample in [latency-baselines.md](latency-baselines.md).
Subsequent two-block read-only lookup via internally loaded MONITOR_RPC_URL
confirms target index125 and first-Burst index16 (both zero-based);evidence:
`first-burst-block-index-lookup.json`. No wallet loading/signing/broadcast.

Evidence:`final-analysis.json`,`latency-report.json`,`smoke-report.monitor.json`,
exact `smoke-report.broadcasts.json`,logs,`monitor.sqlite3`,resources and
`stopped.json` in this run. Shared immutable control receipts reside at
`/root/mev/arb-runtime/state/ata-cache-state.wallet-v2.wallet-operations/`.
Analysis helpers are run-local;Trigger Debug identity is normalized to the
SQLite canonical base58 identity. No business-source or runtime-secret change.
Next:any additional real Smoke or create/close/recovery experiment requires its
own bounded authorization. One positive path does not establish broad token,
long-run lifecycle,profitability,or real Shred acceptance.

## Executor account prewarm — 2026-11-03 (development complete; real positive path NOT accepted)

Operator approved development and explicitly chose read-only acceptance first;
fund budgets remain undecided. No authorization to broadcast/create/close.
Entry main HEAD `3271e27acdad6dc069a590aa714c484b97476d4c`;preserved earlier proposal
and work-status edits. Changes remain uncommitted. No Program/ABI/IDL/dependency
pin changes,secret-file inspection,install,deploy/systemd change,commit or push.
Native Rust/Cargo1.88.0;see ADR-086 and `executor-account-prewarm.md`.

Implemented boundaries:
- Independent schema1 AccountPreparationFeed on the existing local Feed server,
  at most64 retained scopes/mints plus known token-program/cashback requirements.
  Metadata can precede full route READY;unknown metadata/disconnect is not deletion.
  No extra external Yellowstone stream or existing Candidate/Trigger/Monitor bump.
- Executor batch validation,finite wallet proofs,original Trigger ingress,
  permanent cold-event skip and nonblocking permits through queue/readiness/
  Active/Pending/submission. Strict event account preparation performs no RPC,
  ATA operation or disk wait;source/blockhash guards and Sender cadence remain.
- 50 target catalog slots;independent default-off create/close;durable rent,
  rolling24h creation,maintenance-fee and restart-preserved Smoke creation budgets.
  Monotonic ATA_PREPARER_BUDGET_EPOCH does not reset rolling/cumulative budgets.
  Unknown operations retain reservations;confirmed control receipts are separate
  from arbitrage fees. Shared WSOL cannot be treated as a target for auto-closing.
- Durable expiry reservation before send-capable readiness:background reserves
  latest validity+512 block heights;send ticks only compare locally. Recovery
  releases a prior crash hold only after finalized height exceeds the recovered
  bound,retaining current references/in-flight protection. Missing historical
  bounds and unproven legacy ownership are never guessed. Graceful stop revokes
  account permission atomically before cancelling tasks;Smoke startup and trading
  windows are separate. Ownership lock requires the same shared temporary
  filesystem namespace;cross-PrivateTmp/container/multi-host control is not covered.

Final offline verification:461 passed,0 failed,3 external Surfpool scenarios
explicitly ignored/not run. Includes all19 Monitor tests and its4000-attempt
pressure scenario (247.07s Monitor suite),115 Executor library and13 binary tests.
Formatting,strict --locked --offline workspace/all-targets Clippy and all three
native Release builds --locked --offline --jobs1 passed. No checks excluded to
obtain this result. The historical829 unknown transactions/reports are unchanged.

Remote read-only result (Asia/Shanghai):
- Run:`/root/mev/arb-runtime/runs/ys-wallet-readonly-10m-20261103T060049Z-89d18e`.
  Effective2026-11-03 14:04:23.667–14:14:23.667,exact600s after source/route/wallet
  readiness. Monitor→Searcher→LocalBuild client;send=false,simulate=false,
  readiness bypass=false,legacy ATA preparation/create/close independentlyfalse.
  All owned processes stopped afterward;no production process remains.
- Effective window:133 material events,10 published/received Triggers,4 target
  mints. All10 were skipped locally with wallet-prewarm-not-ready;persisted
  receipt→failure deltas0ms at millisecond resolution.0 Bursts/builds/broadcasts,
  no simulation or chain result sample. **Positive Trigger→build NOT PASSED.**
- Post-run read-only checks:all4 mints supported,all4 canonical target ATAs absent;
  shared WSOL/cashback prerequisites valid. This supports the missing-account
  explanation but is a current snapshot,not a reconstructed historical ingress
  state. No accounts created to force a pass,no old event replayed or gate lowered.
- Wallet ready21 at window-start sample,23–24 in subsequent diagnostics;last
  sample50 catalog targets,24 ready,15 LegacyUnverified,0 managed,40 batches,
 536 query admissions,0 batch errors,10 cold skips,36 capacity deferrals,
 0 creates/closes. Wallet READY counts include revalidated retained catalog
  entries,not necessarily the current Trigger targets. These are sampled
  background admissions,not physical/per-event wire counts. Resource peak RSS:Monitor9.20MiB,Searcher284.72MiB,Client14.49MiB.
- One full-account stream opened,no disconnect;no frame-error log or explicit
  HTTP/RPC429;baseline rate-limit counter0. Last sampled background minimum-slot
  failures175,executed-event RPC fallback0. Background baselines still use RPC.
  Bare substring429 searches were invalid because slot digits matched;do not
  reuse those early counts as evidence of rate limiting.
- Monitor persisted executor sequences1..20 and searcher1..321 without internal
  gaps;no sampled drop report. This is not proof of zero loss for all raw inputs.

Remote issue fixed before that window:the chosen EXECUTOR_RPC_URL request path
succeeded for1 and repeated2/8 public-account entries,but32/64-entry requests
hit the actual3000ms timeout. A fragmented32-account loopback response succeeds.
Use ATA_PREPARER_RPC_BATCH_SIZE=8 by default (bounded1..100),retain query spacing
1s and all guards. This does not establish a universal provider limit or its
network/server root cause. Earlier failed startup directories are preserved:
`ys-wallet-readonly-10m-20261103T053713Z-a8a2b6` (observer45s threshold vs60s logs;
corrected75s;no client/effective window),
`ys-wallet-readonly-10m-20261103T054052Z-1ae0c0` and
`ys-wallet-readonly-10m-20261103T054808Z-be5940` (large-batch readiness timeout).
None is counted as a completed10-minute window.

Evidence in the successful-duration run:
`readonly-acceptance.json`,original `readonly-result.json`,public overrides,
monitor/searcher/executor logs,monitor.sqlite3,samples/resources,
post-run prerequisite checks and `verification/`. `binary-sha256.txt` identifies
that observation's frozen binaries. Durable expiry-recovery/shared-WSOL guards
were completed afterward and verified by the final offline matrix;their final
Release hashes are separately archived. Do not claim a fund-enabled restart or
latest-build positive mainnet path from this observation.

Next gates:operator fund budgets and separate account-operation authorization
remain pending. Before real Smoke,obtain a positive strict-local build and
send-disabled/ATA-disabled simulation using actually prepared accounts. No real
ATA create/close,unattended fund recovery,Sender broadcast or Shred acceptance
is claimed. User chose budgets later;do not automatically spend or reuse a
historical mainnet authorization.

## Executor wallet-account prewarm proposal — 2026-11-03 (historical review checkpoint; subsequently approved)

Operator accepted keeping wallet/ATA maintenance in Executor Client and requested
a consolidated design before implementation. Read-only inventory:main,
HEAD `3271e27acdad6dc069a590aa714c484b97476d4c`,clean at entry.
Proposal:`docs/executor-account-prewarm-proposal.md`;all added capabilities and
parameter names are PROPOSED,not implemented or accepted runtime defaults.

Recommended scope:Searcher publishes a bounded separate local preparation
directory from its existing route-prewarm set;Executor deduplicates wallet
requirements,validates in background batches and publishes local readiness.
Strict Trigger path performs no account RPC/create/close/disk wait;cold events
are skipped permanently,background work serves later independent events.
Preserve current event/source/blockhash guards,Sender cadence,Program/ABI,
fees/amounts/strategy and deferred real Shred gates.

Lifecycle design includes explicit route/active/pending/in-flight references,
zero-reference idle grace,periodic confirmed zero-balance managed-account
cleanup,external-account protection,race-safe local use permits and conservative
crash recovery. Preserve50 target slots;add explicit locked-SOL/creation/fee
budgets and reserve unknown operations. Slots cannot be freed by forgetting
managed accounts;no safe victim means no additional creation. Existing3600s
idle default/lower300s retained as review baseline. New finite verification
TTL60s/renewal~30s and background query1/s are proposals only. Money budgets
remain unset pending review;fund operations default disabled.

This checkpoint changes documentation only. No source/config/lock/IDL changes,
no .env/wallet reads,no application start,RPC query,account mutation,build/test,
commit or push. Documentation whitespace/link checks only;new behavior has no
test evidence. Monitor drops829 incomplete results/known pressure failure remain
independent unresolved gates before any future live Smoke. Next:user review,
then separately authorized implementation and staged no-send verification.

## Prewarm-enabled ten-minute live Smoke — 2026-11-02 (finished; incomplete Monitor coverage)

Operator explicitly requested a real600s mainnet Smoke using the last
pre-prewarm ten-minute transaction envelope, after simulate-only was blocked by
missing target ATAs. This authorizes the historical bounded ATA preparation
(max20 new targets) for the manual live run; it does not retrospectively pass
the simulation/build gate. Real Executor remains operator-manual.

Entry HEAD `1c8a2f71f915c654af7bf6b6eda0c3a22b08b3aa` was clean and commits the
previously verified prewarm work. Actual Rust/Cargo1.88.0; all three Release
binaries rebuilt --locked --jobs1. Business source/binary hashes match the
same final verified code from the prior simulation. No strategy/ABI/Program,
fee/amount/TPS/concurrency/dependency changes, secret-file inspection, global
Rust change, install, systemd/deploy or commit/push. Prior same-source422
applicable test evidence retains its three ignored external scenarios and
known independent excluded Monitor pressure failure.

Historical10/29 and10/30 ten-minute envelopes agree: Yellowstone/material-event,
SWQoS-only, best-direction/dynamic0.005–0.25WSOL, CU350000/price300/tip5000,
20ms interval, Burst60000ms/3000, Smoke600s/30000 broadcasts, max20 new target
ATAs. Other internally loaded runtime settings retained. Historical10/29 had
complete results;10/30's saved final report has incomplete terminal/financial
coverage and must not be described as a complete pass or profitable result.
This run retains enabled strict local-only prewarm64 scopes/512 keys/64MiB.

Unique run directory:
`/root/mev/arb-runtime/runs/ys-prewarm-live-10m-20261102T130241Z-b2807a`.
Monitor -> Searcher ready. At13:09:06 UTC /21:09:06 Asia/Shanghai,
Synced/source freshness/prewarm READY stability60.8s passed;26 READY scopes,
recent FIFO progress, both processes alive. No observed disconnect/HTTP429
during preparation. The manual wrapper rechecks these conditions at launch. No conflicting process/service, free Feed
port and synchronized clock at preflight. .env existence only checked. Public
persistent ATA catalog trader matches the previously confirmed signer,12
managed entries preserved; no cache deletion or wallet/path content inspection.

Public-only run scripts use this directory for all logs/socket/database/reports
and shared persistent checkpoint/ATA cache. Manual Executor wrapper enables
real sending/non-simulation and existing explicit mainnet/ATA acknowledgements,
keeps live tee output and separate exit codes, rejects repeated launches and
changed HEAD/source/Release hashes, rechecks current readiness before starting.
Release Monitor exports exact broadcasts manifest against this database with
300s collection deadline. Missing/unknown data cannot be represented as zeros.
Bash syntax and isolated fake-process cases passed: success, Executor failure,
tee failure, incomplete report, readiness failure, missing manifest and duplicate
launch rejection. No real binary/network/wallet invoked by those wrapper tests.

Manual launch attempts initially returned silently before Executor startup.
Root cause: historical `public_overrides.RUN_DIR` was copied after the new path,
so common.sh overwrote the current run directory and silent binary hash checks
read the historical run. No launch marker/PID/log/manifest was created. This was
a run-script generation defect, not Searcher or trading behavior.
Fixed the actual common.sh and public run-config to one current directory,
added fixed-directory rejection and visible preflight errors to the launcher,
and corrected the temporary generator. The previous fake-process fixture had
replaced common.sh, masking this bug; it now uses the actual public config and
adds a wrong-directory case. Seven offline cases pass; actual sourced-path
regression fails on preserved pre-fix config and passes after repair. No real
Executor was invoked by tests. Original scripts/config preserved beside fixed
ones, with run-dir-fix.json and wrapper-validation-after-run-dir-fix.json.
At13:15:29 UTC readiness passed with57 READY and443.7s stability; source/binary
hashes unchanged. Trading/fee/ATA limits and the unique run directory unchanged.

Operator manually started the repaired wrapper. Actual send window
13:16:27–13:26:27 UTC /21:16:27–21:26:27 Asia/Shanghai,600s;
duration-limit stop, Executor/tee exit0. Bounded300s result collection ended
around13:31:27 UTC; owned Searcher/Monitor stopped by13:31:32.956718 UTC.
Final process audit confirms all three absent. No automatic Executor restart,
additional send, window extension or configuration change.

Exact manifest5595 unique broadcasts,5595 ACK,zero ACK errors/unknown.
Three Bursts2746/2793/56 across three tokens. Send-window persisted155 Material
Events,11 Trigger publications/11 receipts. Known chain results4766 reverted,
zero known successful/expired,829 unresolved:809 absent attempts plus20 still
build-succeeded. Do not label unresolved as rollback/expiry. Known errors4695
NoProfitableDirection,56 QuoteIncomplete,13 ProgramFailedToComplete,2
ComputationalBudgetExceeded; generic failure causes not individually reproduced.
Known4766 have details/financial/index coverage; CU60886–350000,mean66417.70.
Each known fee5105 lamports,total known24330430 (0.02433043SOL);known paid tip0,
gross WSOL delta0,net -24330430. Full totals remain null due829 unknown; ATA
creation count/rent not independently collected and not mixed into those fees.

Main operational failure: Executor last periodic monitor_dropped_events=5258
(events, not transactions; unsampled final total may be higher). Monitor
sampled detail/index backlog peaked1078/3983. Exact-manifest export uses Release
Monitor and this database; export exit0 means written, completeness exit2:
terminal_states_complete=false,financial_totals_complete=false,complete=false.
Zero missing details/indexes refers only to known landed attempts. Overall
coverage4766/5595; waiting cannot reconstruct missing producer entrance events.
The generic collection-deadline error alone does not prove database read failure.

Prewarm evidence is distinct from Monitor failure:106 send-window preparation
jobs (26 event,80 context refresh),all local-only/prewarm;90 local checks,
86 successes. Event preparation P50/P95/max42/253/272ms, excluding downstream
client preparation/signing/send. Current-event skips persisted14; zero observed
event RPC fallback. READY periodic samples58–60,healthy;prewarm stream opened
once,405 in-stream filter updates over whole process. No observed HTTP429 or
explicit compression/frame error; no controlled disconnect injection. Last
process periodic counters13:31:05 UTC baseline_reads930,min-slot274,rate-limited0,
rpc_fallbacks0 include startup and collection,not all RPC calls. Source freshness
never changed to unavailable during send;176 recorded context-wait ticks and1
sender-capacity tick are skips,not sends,and Executor telemetry is incomplete.
Full-window average broadcasts9.325/s,not sustained50TPS.

Temporary read-only supplemental RPC example built --locked but completed after
the original deadline:NOT RUN,no supplemental RPC. Source/build log archived
under this run and temporary source removed; no database/event reconstruction.
Final production source/lock/IDL/three Release binary hashes still match.
Sampled resource peaks and exact per-Burst correlation are in run-analysis.json
and burst-analysis.json; CPU/RSS tracker misses first147s of Executor.

Evidence in the run directory:acceptance.md,run-analysis.json,burst-analysis.json,
monitor.sqlite3 with logs,exact smoke-report.broadcasts.json,canonical
smoke-report.monitor.json,unresolved-monitor-attempts.json,resource/exit/hash/build
and public-script evidence. smoke-report.json remains monitor-pending submission
evidence,not final chain results. Original raw files preserved.

Current phase: live window and collection FINISHED,full acceptance NOT PASSED.
Next prioritize Monitor backpressure/event-loss diagnosis before another live
Smoke. recheck-report.sh performs Release local SQLite export only and cannot
recover absent entrance records. Completing829 outcomes needs a separately
bounded read-only chain-query window; no new send/ATA operation is authorized by
this result. Real Shred source and active reconnect tests remain deferred.

Operator subsequently requested exact signatures/slots/indexes for the three
trigger transactions and each Burst's first manifest transaction. A separate
60s-bounded read-only lookup at13:51:10 UTC used the existing compiled temporary
helper and internally configured MONITOR_RPC_URL;three getTransaction plus
three getBlock signature-list queries completed exit0. No wallet/signing/send,
process restart,production source change or original DB/report rewrite.
Trigger slots/indexes (zero-based):464509267/6,464509913/269,464510524/212;
first manifest transactions' original Monitor slots/indexes:
464509273/208,464509914/174,464510529/108. Exact local detection-to-first-broadcast
deltas1278/66/1072ms;not precise on-chain execution-time differences. Independent
evidence and complete signature/time CSV/JSON/Markdown are under this run's
burst-detail-20261102T135110Z/. This three-trigger lookup does not resolve the
829 unknown arbitrage transactions or retrospectively pass Monitor acceptance.

Further exact lifecycle timing: publish-to-first-submission995/1/871ms is not
Sender delivery latency. TriggerReceived-to-BurstStarted993/1/871ms precedes
arbitrage submission and contains account readiness plus activation handoff;
individual RPC/ATA creation durations were not logged at the enabled level.
First submissions' measured Sender ACK latencies25/20/10ms do not establish
leader receipt or execution time. client-sender-timeline.json preserves this
distinction; no endpoint/fee/account-preparation policy changed.

## Yellowstone prewarm client simulation — 2026-11-02

**COMPLETE but NOT PASSED: blocked by missing target Token ATAs.** Operator
explicitly authorized simulate-only and independently disabled ATA creation.
Preserved `289e3b0` plus existing verified uncommitted work; no business Rust,
ABI/schema/dependency/strategy, private configuration, commit or push change.
Rust/Cargo1.88.0; all three Release binaries rebuilt with --locked and source/
binary hashes matched final prior verification. Pinned IDL hashes matched.
Previous same-source 422 applicable tests/Clippy/format evidence is reused,
not claimed rerun; three external cases and known independent Monitor pressure
failure remain unrun/excluded as documented below.

Run: `/root/mev/arb-runtime/runs/ys-prewarm-sim-20261102T101550Z-7913d5`.
Monitor -> Searcher -> Executor, after Synced/source freshness/READY stable60s.
Client window 10:20:54.086–10:30:54.535 UTC / 18:20:54.086–18:30:54.535
Asia/Shanghai, 600.448 seconds. External bounded deadline, then reverse stop;
all stopped by 10:31:02.617 UTC. Executor/Searcher SIGINT -2 is a deadline stop,
not successful simulation. No extension/restart, send, account/ALT create/close,
wallet/secret contents inspection, permission change or deployment. Apps loaded
configuration internally; .env checked only for existence. No endpoint fallback.

Explicit SEND=false, SIMULATE_ONLY=true, ONE_SHOT=true, SMOKE=false,
SKIP_ACCOUNT_READINESS=false, ATA_PREPARER=false, both real-operation ACKs empty.
Maximum one simulation and600s wait; actual simulations zero. Original normal
readiness, freshness and configured existing ALT checks retained. Prior public
best-direction/dynamic amount and CU/price/tip envelope retained; not real fees.

Results:
- Exact client window119 Material Event records;22 Trigger publications and22
  receipts, exact IDs22/22, four target mints. All22 received events have an
  Executor account-readiness-prerequisite-missing record. Zero Burst starts,
  builds, signatures prepared, simulations, broadcasts or chain execution records.
  Feed delivery and fail-closed account rejection passed; transaction account
  readiness, construction and simulation/result persistence did not pass/run.
- Whole attempt including warmup130 Material Events,38 readiness failures:
  22 Executor prerequisites,16 Searcher unknown-local-state skips. Searcher271
  preparation jobs include233 context refreshes and38 identified event jobs;
  no event ID retried, all jobs local-only, zero route-preparation RPC.
  Background/context jobs are not distinct signals or Burst sends.
- Post-window read-only diagnostic, via configured EXECUTOR_RPC_URL and existing
  SigningKey public-key-only boundary, confirmed signer matches the operator's
  earlier public address. Shared WSOL and cashback WSOL ATAs exist with correct
  mint/authority/initialization. All four targets lack BOTH Legacy and Token-2022
  derived ATAs. No query errors;10 getAccountInfo calls with>=500ms spacing after
  each response. Current-state diagnosis supports the observed rejection; it is
  not a historical replay of each failed check or a balance sufficiency proof.
  No signer.sign_message, simulate/send or account mutation in this diagnostic.
- The diagnostic reused unchanged pinned account derivation through a generated
  visibility wrapper. Temporary Cargo example compiled --locked, archived to the
  private run directory and removed from the worktree. No dependency changes;
  final three application binary/source hashes still match. No wallet material
  crosses the component boundary; only public key and public account metadata.
- One cold-start primary http2_transport/internal disconnect, Replay requested
  and recovery completed before Executor. Prewarm one stable Subscribe/no
  disconnect. One cold-start version-capacity repair plus authority-gap repair.
  No HTTP429 or explicit compression/frame-format error observed. No claim of
  zero upstream loss, controlled reconnect injection or established root cause.
- Final periodic process totals919 baseline starts,221 minimum-slot failures,
  zero rate limits; not all RPC calls or event-time reads. Executor start READY25,
  later samples about45–56, final53. Peak RSS KiB: Searcher323484, Monitor9680,
  Executor13716; peak one-core CPU24.99%,2.50%,1.00% respectively.

Evidence: acceptance.md, analysis.json, account-readiness-diagnostic.json,
monitor.sqlite3, all three logs, public run-config/scripts, preflight/window/
stop metadata, hash/build evidence and generated diagnostic source/provenance.
Release Monitor summary/attempts/bursts exports explicitly use this DB and all
exit0; export success does not imply simulation success. No Smoke manifest is
expected or fabricated. Unsent simulation fees/tips/profit are not chain metrics
and absent data stays unknown/not-applicable. Final process/hash audit passed.

Next: separately confirm missing target-account preparation before repeating
strict no-send simulation. Do not silently turn on ATA preparation, bypass the
check, retarget the event or enter real Smoke. Simulated Program path, full-fill
execution, simulated terminal persistence and real Shred remain unverified.

## Strict local executed-event preparation — 2026-11-02

Operator requested removing event-time route-preparation RPC with prewarm on,
and explicitly chose: skip the current cold event; repair only for later
independent events. ADR-085 supersedes earlier enabled executed-path fallback.
Existing uncommitted ADR-083/084 changes on `289e3b0` are preserved; no reset,
branch switch, commit/push, Program/ABI/schema/dependency or strategy/fee/amount
change. Resource budgets and safety gates are unchanged.

Implemented:
- Enabled executed preparation uses only coherent immutable local accounts and
  existing Materializer checks. Complete current state can produce success or
  known failure even if a recipe never passed background validation. Historical
  failure labels and old cached choices cannot replace the current check.
- Unknown/unavailable state skips only its event ID, without direct RPC fallback
  or one-second retry after background repair. Existing dedup and later distinct
  events remain; no token cooldown/blacklist or active-lease extension is added.
- Every required key needs baseline acquisition before actual ingress receipt
  in its uninterrupted retained epoch. Repair/removal clears that witness;
  compaction and refresh preserve it. Positive AND negative asynchronous results
  require current epoch/context/age proof at consumption. Intact state retains
  the existing <=500-ms bounded gRPC catchup; cold state cannot wait for RPC.
- Startup snapshots, background baselines/recovery, source health and downstream
  RPC roles remain. Prewarm-off compatibility and predicted Shred's separate
  real pre-target RPC lane are preserved. No historical Shred bank is claimed.

Final Rust/Cargo 1.88.0: format, strict locked workspace/all-target Clippy and
all three locked Release builds passed. Applicable workspace regression:
**422 passed, three external Surfpool cases ignored/unrun, one known independent
Monitor pressure failure excluded/unresolved**. New regressions cover cold-event
non-rescue/later independent use, gRPC ahead of RPC, never-READY negative checks
changing on current bytes without RPC, baseline witness reset/retention,
asynchronous proof expiry, per-ID skip and Monitor label contract. Initial
restricted loopback bind denial was not counted as a pass.

Read-only observation COMPLETE:
`/root/mev/arb-runtime/runs/ys-prewarm-local-only-20261102T094630Z-f60375`.
Effective window 09:50:45.343–10:00:45.464 UTC / 17:50:45.343–18:00:45.464
Asia/Shanghai, 600.122 seconds, after Synced/source freshness/READY stability
for 60 seconds. Only Monitor then Searcher; both stopped by 10:00:48.512 UTC.
No Executor/subscriber, wallet/secret contents read, ATA, signing, sending,
systemd/deploy or external mutation. Preflight had no process/service conflict,
free loopback port and synchronized time; only .env existence was checked.

Exact-window evidence:
- Six jobs / six distinct event IDs, each exactly one attempt, all declaring
  prewarm-local-only. **Zero event preparation RPC jobs**; no RPC retry/rescue.
  Three positive checks, one known empty quote-window check, two Unknown skips
  (one missing dependency after checking, one pending admission before checking).
  Including warmup: seven IDs / seven jobs, one additional admission skip.
- All three accepted local contexts equal their event slots. Preparation 20 ms,
  <1 ms and <1 ms (integer-zero resolution). Monitor detection record to local
  acceptance 25.728, 24.351 and 24.426 ms. These are not transaction execution,
  Feed delivery, Burst-first-send or profitability measurements. Three bounded
  catchups succeeded, no timeout (periodic process totals).
- Journal: 73 material detections, 67 cross-venue route rejection records, three
  selected routes, two readiness-failed records; zero attempts/started Bursts.
  No Feed subscriber means Trigger delivery/client readiness remain untested.
- The known local rejection initially used an uppercase Debug-derived normalized
  label, rejected by Monitor's lowercase/digit/hyphen contract. Its Searcher
  decision is proven by logs/counters but its Monitor record is absent. Do not
  backfill/invent it. **After the window**, normalized labels were fixed and a
  contract regression added. Final 422-test/Clippy/Release verification includes
  this telemetry-only fix; no second real window was run after it. The observed
  binary had 421 passing regressions. Original observation hashes matched at
  completion; final source/binary changes and hashes are recorded separately.
- READY periodic window samples 39–62, zero supervisor-estimated unqualified
  seconds. One READY account-cohort eviction in process totals, zero READY scope
  evictions; not all routes are guaranteed ready. Window key samples 453–512,
  peak stored bytes 1,244,510 (~1.19 MiB). Whole-attempt Searcher RSS peak
  284,280 KiB (~277.62 MiB), CPU 26.79% of one core; Monitor 9,444 KiB / 1.80%.
- One full-account Subscribe, 265 filter replacements (190 in window), zero
  observed main/prewarm disconnects, HTTP 429 or framing/protocol-response
  errors. No zero-loss claim. One initial reset and one pre-window version
  capacity repair; no subsequent repair or sampled global readiness loss.
- Last periodic totals including warmup: 637 background baseline starts, 389
  continuations, 48 minimum-slot failures, zero rate limits. These are not all
  system RPC calls or exact-window counts. They did not become event RPC.

Evidence: `acceptance.md`, `analysis.json`, original logs/database and samples,
original verification logs/hashes, plus `post-label-verification.json`, final
verification logs/hashes in that directory. Original logs and DB preserved.
Final preflight confirms no application processes remain. Local route-preparation
zero-RPC behavior is demonstrated for this window; final telemetry fix has only
offline acceptance. Full Feed -> client simulation, real Smoke, injected provider
reconnect, sustained capacity and real Shred acceptance remain unrun. Next stage
needs separately confirmed no-send/no-ATA client simulation; this observation
does not authorize mainnet sending.

## Established-cohort retention and event attribution — 2026-11-02

Operator requested diagnosis and repair of local-view misses and event-time RPC
fallback. Preserved the prior uncommitted ADR-083 work on
`289e3b06e5d016acc8d7997530a8c0b4631aa6d8`; no reset, branch switch or commit/push.
Old logs confirm 80 event-bound RPC preparation attempts, not 80 events or all
RPC calls. They lack per-attempt identity; exact historical attribution remains
unrecoverable. New attempt records correlate existing public Trigger IDs.

Three reproduced defects and repairs (ADR-084):
- Cold ordinary account residence could displace an older READY cohort. Pins
  and recent events still lead; admitted established cohorts now precede cold
  preparation residence. Finite recovery timeouts remain; prior success grants
  retention priority only, never readiness.
- At the scope ceiling, cold minimum residence could leave only READY victims
  for a new ordinary hint. Unfinished ordinary scopes now leave first; if their
  minimum residence prevents that, defer the new ordinary hint. Current pins
  can still preempt, and an all-established set permits capacity LRU.
- All unattempted first reads preceded a successfully started cohort's newly
  discovered dependencies. Within the resource priority tiers, continue a
  successfully baselined finite cohort before opening cold work. Failed first
  reads earn no progress priority. Actual worker + RPC/Geyser loopback with 64
  scopes failed the four-second bound before repair and passed in 1.24 seconds
  after repair, one Subscribe and fewer than 16 starts. This is fixture evidence,
  not provider latency. Production remains one RPC in flight, >=500-ms spacing.

Typed miss reasons distinguish budget, installation, missing/ahead baselines,
validation, candidate coverage, event/head fences and transport. Address-free
scope snapshots distinguish the current retained instance's prior readiness,
known readmission cause and baseline progress. Bounded 256-entry retirement
history is diagnostic only; unknown history is not proven never-prewarmed.
Periodic retained-scope validation failures are not per-event error attribution.
No extra stream, budget, dependency/pin, Feed/Monitor schema, strategy, fee,
amount, event, freshness, coverage or RPC retry/expiration change.

Final Rust/Cargo 1.88.0: formatting, strict locked workspace/all-target Clippy
and all three locked Release builds passed. Applicable workspace regression:
**416 passed, three external Surfpool cases ignored/unrun, one previously
reproduced independent Monitor pressure failure explicitly excluded**. The
initial restricted loopback socket-bind failures were environment restrictions,
not counted as passes. No unqualified full-workspace or release-readiness claim.

Final read-only observation COMPLETE:
`/root/mev/arb-runtime/runs/ys-prewarm-completion-20261102T084902Z-0b3c8e`.
Only Monitor then Searcher, Yellowstone/material-event and the same explicit
64 scopes / 512 keys / 64 MiB with independent retention controls. Preflight
found no process/service conflict, free loopback port, synchronized time and
checked only .env existence. No Executor/subscriber, wallet or secret-file
contents read, ATA operation, sending, deploy/systemd, commit or push.

Window: 08:52:10.863–09:02:10.990 UTC (16:52:10.863–17:02:10.990
Asia/Shanghai), 600.128 seconds after initial qualification. Supervisor sampled
zero unqualified seconds; periodic in-window READY samples 36–62, zero READY
scope/account evictions and zero READY idle expiration across the attempt.
These are sampling evidence, not proof for every event or long-term uptime.
Owned Searcher/Monitor stopped by 09:02:14.070 UTC and were verified absent;
source/all three binary hashes match the built versions.

Results and remaining limits:
- One distinct real event accepted through the qualified local path; context
  equals event slot, preparation 189 ms including one successful bounded catchup,
  journal detection to acceptance 193.913 ms. No earlier RPC job for that event
  appears in this run's correlated records. Zero local rejects/catchup timeouts.
  This is one sample, not general latency/coverage or profitability evidence.
- Exact-window 105 jobs belong to 18 distinct events: one local and 104 RPC jobs
  for 17 other events, all carrying identity. Seven events each made ten attempts;
  the largest first-to-last attempt interval is about 9.51 seconds. No overlap
  of local and RPC identities. RPC jobs: three successes, 83 minimum-slot failures,
  15 empty-reserve failures and three empty quote-window failures. **Event-time
  RPC reduction was not demonstrated**; workload differs from the old window.
- RPC selection reasons: 71 background validation failures, 16 missing baselines,
  eight pending subscription installations, eight pending budget admission and
  one pending validation. All exact-scope snapshots had not yet succeeded in
  their current retained instance; this does not prove no prior warming before
  eviction. Background failure summaries include PumpAccount/empty-reserve/empty
  quote-window classes, but do not identify every event's precise background
  failure class. Remaining fallback cannot all be blamed on READY eviction,
  gRPC lag or insufficient memory. Existing validation and fallback semantics
  were preserved; no invalid route was relabeled READY to reduce RPC counts.
- Exact-window journal: 93 material detections, 75 route rejections, four route
  selections, three account-readiness failures and eight expirations. Zero
  execution attempts/started Bursts. No subscriber means delivery/client
  readiness remains untested, not an IPC fault.
- Two stable streams: no observed main/prewarm disconnect, HTTP 429 or frame/
  protocol-response error. Prewarm one Subscribe and 238 filter replacements
  across the attempt (177 in-window). One normal initial connection invalidation;
  no subsequent continuity/version/byte-pressure repair. No zero-loss claim.
- Last periodic process totals include preparation: 652 baseline starts, 418
  continuation starts, 125 minimum-slot failures, zero rate limits; 288 ordinary
  scope evictions, nine account-cohort evictions, all with zero READY victims;
  seven unfinished expirations and 2,271 deferred hints. These are not distinct
  events, dropped transactions, exact-window or global RPC call counts.
- In-window samples: <=512 keys and peak stored bytes 1,358,037 (~1.30 MiB).
  Whole-attempt peak RSS: Searcher 284,520 KiB (~277.85 MiB), Monitor 9,596 KiB;
  peak five-second CPU 25.19% and 1.80% of one core. No memory-budget increase.

Two earlier diagnostic rounds remain preserved, incomplete and not passed:
`ys-prewarm-retention-20261102T082949Z-e57c76` stopped before qualification on
scope-residence evidence; `ys-prewarm-retention-check-20261102T083757Z-b88b19`
was interrupted after its window began to reproduce/fix baseline queue starvation.
Both stopped only owned processes. Their full paths are in final run-config.json.

Evidence: analysis.json (per-event deidentified cases and precise aggregates),
verification.json, hashes, before/after regression and final test/build logs,
SQLite, process logs, public scripts/configuration, resource/diagnostic samples
and stop records. Next diagnostic target is the exact background-validation
failure for the remaining events and safe treatment of already-known local
failure; retaining more READY scopes alone cannot eliminate those fallbacks.
No additional negative-result/admission shortcut was introduced in this repair.
Feed/client simulation, real Shred, injected reconnect, new-pool live samples,
external Surfpool, the independent Monitor pressure failure and earlier primary
recovery-fence review remain open. Real sending needs separate authorization.

## 64-scope prewarm admission and retention — 2026-11-02

Operator approved ADR-083 implementation and read-only testing. Started from
clean `main` at `289e3b06e5d016acc8d7997530a8c0b4631aa6d8`; preserved that commit
and made no commit/push, dependency, ABI, strategy, fee or main-ingestion change.
Default scope ceiling is now 64, with unchanged 512 deduplicated keys, 64 MiB
payload ceiling, one background RPC and existing pacing. READY defaults to no
idle expiry but remains subject to capacity eviction and all state proofs.
Unready/recovery timeout and recent-event protection are independent finite
timers. Repeated hints/errors cannot extend unfinished preparation indefinitely.
Full-cohort budget admission defers scopes that cannot fit while allowing
smaller/shared scopes to progress; admission alone is never installation/READY.

Expanded regressions additionally found/fixed intact future-baseline RPC polling
and unrelated same-family siblings exhausting a complete small view's 100-key
limit. The sibling test failed before repair. Request-time selection and all
generation, epoch, execution, freshness and liquidity checks remain required.

Rust/Cargo 1.88.0: formatting, strict locked workspace/all-target Clippy, all
three locked Release builds passed. Final workspace: **408 passed, three
external Surfpool cases ignored/unrun, one previously reproduced unmodified
Monitor pressure failure explicitly excluded**. Coverage includes 64 shared
scopes, exact 512-key pressure, smaller tasks progressing, dependency growth,
protected retention, independent timeout/legacy settings and real worker +
loopback waiting for consumed progress without repeated baseline RPC reads.

Read-only observation COMPLETE; continuous-readiness gate NOT PASSED:
`/root/mev/arb-runtime/runs/ys-prewarm64-20261102T051241Z-7236a4`.
Preflight found no application/service conflict, free loopback Feed port and
synchronized system time; only checked `.env` existence. Monitor then Searcher
started, Yellowstone/material-event, prewarm enabled with explicit independent
timers. No Executor or Feed subscriber. Effective 600-second window begins
only after synchronization, source freshness and READY remain stable 60 seconds.
Fixed preparation deadline; owned processes stop in reverse order. No wallet
or secret configuration read, account operation, sending or deployment.
Fixed window: 05:15:52.727–05:25:52.845 UTC (13:15:52.727–13:25:52.845
Asia/Shanghai), 600.119 seconds after initial qualification. READY samples later
fell to zero; the supervisor estimated 180 unqualified seconds from periodic
diagnostics. This is not ten continuous effective minutes and is not an exact
per-event downtime measurement. No extension/restart or parameter adjustment.
Owned Searcher/Monitor stopped by 05:25:55.884 UTC and were verified absent;
source and all three binary hashes match the built versions.

Evidence and limits:
- Five distinct real checked events successfully prepared locally, with no
  event-job RPC and no local rejection. Four context slots equal their event
  slots; the fifth context is later. Two bounded event-fence catchups succeeded,
  none timed out; cross-scope reuse counter reached two. Job times were <1, <1,
  21, 21 and <1 ms. These are successful-job times, not first-detection latency
  or proof that the event never tried RPC earlier. Journal detection to accepted
  materialization was 39.135, 39.233, 71.034, 71.151 and 4,223.310 ms; nearby
  failures do not have exact event-ID attribution in the attempt log.
- Exact-window Monitor: 69 material detections, 49 route rejections, 10 route
  selections, six account-readiness failures and four expirations. Zero execution
  attempts/started Bursts. Exact-window RPC preparation: 80 attempts, five
  successes, 67 minimum-slot failures, six empty quote-window failures and two
  PumpAccount failures. Attempts include retries, not distinct opportunities.
- Two stable streams: no main/prewarm disconnect, observed HTTP 429, frame or
  protocol-response error. Prewarm used one Subscribe and 363 filter replacements
  across the attempt (300 in-window). One initial connection invalidation;
  zero subsequent continuity, version or byte-pressure repair counters. Logs do
  not prove zero queue/upstream loss. Controlled reconnect remains untested here.
- Capacity boundary worked: 64 retained scopes throughout periodic window
  samples, 446–512 subscribed keys, READY 0–4. Last periodic process totals
  including preparation: 1,220 scope evictions, 474 account-cohort evictions,
  726 account deferrals, 10 unready expirations, zero READY idle expirations.
  An additional 386 ordinary scope hints were deferred and 288 oversized initial
  recipes rejected. These are different counters, not dropped transactions.
  Frequent replacement and incomplete scopes remain an acceptance limitation;
  64-scope capacity does not establish 64 READY routes or improved coverage.
- Stored payload sample peak 422,155 bytes (~0.403 MiB); Searcher RSS peak
  285,968 KiB (~279.3 MiB), peak five-second CPU 26.40% of one core. Monitor
  peaks 9,636 KiB and 1.80%. Neither bytes nor total process RAM was near its
  payload limit. No observed READY idle age exceeded 120 seconds; default
  unlimited idle retention is regression-proven, not long-duration live proof.
- Last periodic background totals: 1,277 baseline starts, 104 minimum-slot
  failures, zero rate limits; 88 unavailable-dependency local misses/fallbacks.
  These include preparation and are not global/exact-window RPC call counts.

`analysis.json`, `verification.json`, `verified-hashes.json`, test/build logs,
SQLite, both process logs, public scripts/configuration, resource samples and
stop records remain in the run directory. Next technical gate is diagnosing
scope/account replacement and incomplete preparation under the fixed 512-key
budget; do not assume a larger scope ceiling alone improves readiness. No
automatic budget increase or strategy change. Feed delivery/client readiness,
simulation, new-pool live samples (none observed), real Shred, injected reconnect,
external Surfpool, the independent Monitor pressure failure and earlier primary
recovery-fence review remain unverified. Trading needs separate explicit
authorization. Prewarm remains opt-in; private configuration was not edited.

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

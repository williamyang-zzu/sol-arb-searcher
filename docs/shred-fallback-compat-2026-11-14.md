# Five executed-fallback input compatibility

Base `eb4d2de27a1a9efad16f3a96b1baff42825d7f18`. This extends only Entry input
attribution. Yellowstone decoding, impact arithmetic, event policy, Trigger and
Monitor wire, Executor, on-chain Program/ABI, dependencies and toolchain remain
unchanged. All three new profiles require independent explicit early permission;
observation does not grant sending or account-operation authority.

## Original samples and scope

| Previous Burst | Original target | Entry result after this repair |
| --- | --- | --- |
| 1 | `2TJxfCQV3XiKUvcpSL6BDmmuTXymV4KsLaqmRynf9Xq9xBxM1uf1BUD5WUZG2LTBhQydVd12WSJ1kAZxxrHfMDvP` | `pump-sell-v2`: official17-account/24-byte direct sell |
| 2 | `3vT3AimxFiyy2iinEfecN3kfJFHvTVR4wgWQyqvCJoz1bTEE33dRYB96xdc9aWEVw97ky2aNs7ycSnz52HCpYbYN` | `jupiter-pump-fee-sell`: exact single-hop PumpSellV4/output-fee shape |
| 4 | `2CXtrA5srsnVfRw3G617wKdnvKyTJyTsQMkw2AdogL5Se35DUqwe4URQkD61Erh3G4JKKCmZYwwLeTboTWnSnEFA` | `pump-isolated-buy`: explicit independent Pump input only |
| 5 | `eMHmtvrKRuggS6PHECy3HDwQDjhnkwMMA9nVpNsfJJ3RhFa7kZVkeP2xXm6jgqtjydPJVumqZ2jwaiKC76hRzH6` | Unsupported: prior DynamicV2 output determines subsequent Pump input |
| 6 | `fqFQ3CrcPwY5fAcktQ1mwSrsyzt9nFo5ZbpCmEBbP8xva9KYNLzXNt8iNgqAff8577UEozJA6oW3t8Vjq3Ygxqf` | `pump-sell-v2`, same narrow layout as Burst1 |

Original wire/signatures and execution-resolved keys are fixtures. These prove
input interpretation, not that a historical pre-Entry cohort or activated ALT
was available, nor that the original events would have produced early Triggers.
Old decoders run first and existing supported outputs are retained.

## Schema and amount proof

`pump_amm_entry_v2.json` is a separately hash-pinned official schema at
`pump-fun/pump-public-docs` commit `8cda1fa30ea658b20909d8aedf002047119388d2`.
It does not replace the old account/Executor schema pin. Only `sell_v2` is added;
other instruction-v2 names and unknown pool modes are not implicitly supported.
`sell_v2_supported.json` and `isolated_buy_supported.json` are local evidence
specifications, explicitly **not official IDLs**, atomically pinned with fixtures.

The new Jupiter shape has31accounts/40bytes, one full-weight PumpSwapSellV4
with `close_volume=false`, no positive-slippage fee, and1..9999bps output fee.
Only the evidenced WSOL fee destination is accepted. Fixed deployed Jupiter SBF
transfers that fee after Pump; its amount is floor(Pump quote * fee_bps /10000).
The pinned destination is proven to be its authority's canonical legacy WSOL ATA.
The entire declared Token input goes to Pump. Unknown destination/asset, input
fee, other flags, route steps, truncation or extra bytes stay unsupported. This
does not estimate net router proceeds or prove the outer minimum succeeds.
Actual observed inner sell minimum is0;the projection retains a conservative
positive-output floor1,not an assertion that the CPI uses1. No zero-output event
can meet the unchanged positive material admission floor.

The isolated-buy shape permits only the evidenced adjacent outer sequence
Raydium AMMv4 → DLMM → explicit Pump exact-quote buy → DLMM, with fixed interface
shapes. It emits one selected Pump intent. No other instruction may write any
complete selected pricing dependency, including a globally writable shared mint
or an alias; additional selected accounts cannot alias that cohort. Signer and
message-level writability are checked. This uses Solana account-access isolation,
not a Raydium quote or generic unknown-program exemption. Other swap results,
user funding, whole-route success and atomic rollback remain unpredicted.

Burst5's three-step plan is DynamicV2 input0/output1 followed by parallel DLMM
and Pump input1/output3. Outer input is not Pump input. Determining that amount
requires dynamic upstream output estimation, beyond the accepted local single
target scope. Its original wire is an explicit rejection regression; executed
fallback remains available. Do not assign total input to that Pump pool.

## Controlled execution and limits

Evidence directory:
`/root/mev/arb-runtime/runs/shred-phase1-compat-20261114T145450Z-be1bed`.
Capture uses configured `MONITOR_RPC_URL` internally; no endpoint, key or wallet
is exported. Native examples retain official original codecs and unsigned
counterfactual construction. The already installed isolated LiteSVM engine runs
only offline; no global/project dependency or package installation occurs.

First stage has3atomic current banks, fixed Pump deployment458921517 and Jupiter
deployment468023491 with exact code hashes in the spec. Of11local execution
cases,9whole-message successes agree exactly with the unchanged executed log
decoder in pool/side/base/quote/vault delta/pre-reserves/virtual reserve. One
entire original message succeeds unchanged. Two other original messages fail
their original minimum in current state; retained failures are excluded from
the9passed cases. Four Jupiter successes include1/85/9999bps output-fee rounding.

Second stage has3successful selected-Pump executions, including the original
selected instruction and two odd inputs, with full numerical agreement. The
entire original v1 envelope is used for extraction and noninterference checks;
a separate unsigned component message executes only Pump. Whole multi-Swap
success is **Unknown**, not true. The new profile alone normalizes its BuyEvent
curve-quote field using the existing normalizer; old direct outputs are unchanged.

All banks are current confirmed snapshots with explicit in-memory payer/input
funding. They are not original prestate, mainnet replays, fresh production cohort
proof, security audits, or profitability evidence. The full protocol state and
extension guards, original ingress/strict prior-slot/epoch bounds, local-only
materialization, failed-target handling and cross-source dedup remain required.

## Real Shadow checkpoint

Monitor/Searcher-only effective window15:44:09.888576–15:54:09.891578UTC,
600.0s after Synced/source/local history and60s stable prewarm; apps then stopped,
manual proxy retained. No Executor or fund operation. Same source and three
explicit Release hashes held through the window. SQLite quick-check passes.
Rust/Cargo1.89.0 workspace605pass/0fail/3external Surfpool ignored;fmt and strict
workspace/all-target Clippy pass. A subsequent forensic-only loaded-address unit
and the final6fixed-bank tests pass separately; these do not rerun Surfpool.

Sampled approximately600.02s lane-counter delta:35363Entry batches,
1216124transactions,95333intents,6778unknown state,2430unsupported impacts,
2912non-material and25material estimates across all existing/new inputs.
These are diagnostic interval totals, not new-profile totals. Exact local-receipt
window has2834positive observations with2777successful counterparts/57known
failed targets; ordinary observations must not be called qualifying major events.
No new-profile qualifying major comparison was captured. There were110intent
queue rejection logs and43216diagnostic contention misses; no raw Entry queue,
decode,429,frame or reconnect warning was observed. This is not zero-loss proof.

Finite per-profile evidence captured5direct sell_v2 estimates (2before the valid
window) and9Jupiter output-fee estimates (1failed target,1not joined to a main-loop
observation); no isolated-buy sample. Effective-window matched samples are3direct
and7Jupiter. Their Entry-receipt lead P50/P95 is14.094/22.334ms and10.215/40.513ms;
main-loop estimate-ready lead P50/P95 is13.439/21.285ms and9.343/39.828ms.
These small selected samples are not population latency/coverage estimates.

Bounded follow-up used13distinct original transactions plus1v0 re-read, without
account queries. All12successful targets have exact pool/side/input attribution;
all original captured cohorts reproduce their recorded predictions. Eight quotes
are identical;4Jupiter quotes differ and show changed execution-pre base/quote/
virtual reserves with unchanged Token input. This establishes different pricing
states, not an amount/route decoding error; exact intervening write order was not
queried. The known failed target remains failure evidence, not numeric success.
The v0 forensic helper now validates execution-supplied loaded-address counts;
those addresses do not establish historical Entry-time ALT/cache readiness.

Prewarm READY10–49;source-ready samples remain true. Sampled executed-event RPC
fallbacks0,background baseline1056reads/93failures (87minimum-slot,0rate-limited);
background work is distinct from the local event path. Peak RSS Monitor11.5MiB,
Searcher342.8MiB,proxy909.0MiB;mean CPU about1.8/23.7/18.5%of one core. Per-profile
2048record budgets truncate some later attribution records; captured recognition/
estimate counts are lower bounds, not full coverage. Unknown evidence stays null.

Artifacts: `shadow/shadow-summary.json`, `new-profile-original-cohort-audit.json`,
`v0-original-cohort-followup.json`, captured cohorts, traces, resources/logs and
SQLite beneath the evidence directory.

## Early no-send client checkpoint

Effective window16:03:24.199418–16:13:24.204390UTC,600.0s. Runtime overrides allow
only these3new profiles for prediction activation;actual configuration remains
unchanged. Native parsing and startup evidence independently enforce Simulate,
ATA creation=false/closure=false,legacy ATA preparer disabled,zero fund budgets
and empty send/account acknowledgements. Live-only Smoke limiter is disabled;
the observer owns the deadline. No real sending or account mutation is performed.

150Material Events,16published/received Triggers,all executed fallback;1Burst
builds42transactions and gets42actual RPC simulation responses,all Program
NoProfitableDirection,0QuoteIncomplete/other simulation errors. CU62511–66440,
P50/P95 66053. The13certificate-missing skips plus1same-target context refresh and
1same-target ignored activation account for the remaining15Triggers;neither
same-target event restarts or extends the Burst. These are existing runtime
behaviors,not new-profile end-to-end acceptance. Source target signature:
`5cPpSM18QQVeGFeDXBn3odSuDQ5cTLtT27znHoTwjyZ8fy4PsAU1FBgWcsUC1C3NRWQBKu3hvrMTuXF1wfuwFVoT`,
slot469390620. First simulation signature
`3guNK7YQwiLRKfcwoWJaYic38wwWHu1AFFcWZPXgcewDVFhECJQmDaev7a1vCru9EPY7NFcTAaMp8q1kkCohMY5i`
was not submitted or landed;there is no corresponding own block index/time.

841positive ordinary+material observations,795successful counterparts/46known
failed targets. No qualifying new-profile prediction completes the client path;
isolated-buy still has no real sample. The13missing-certificate skips cover2targets;
prior native verification logs show target ATA missing in all13cases. They are
expected skips with creation disabled;no new wallet/receipt/journal lookup was used.
Wallet READY49–55,query errors0 and
create/close counters0. Historical journal rent/maintenance totals are not this
round's expenditure. No journal/receipt inspection or artificial funding is used.
42intent queue rejections observed;no429/frame/reconnect/raw-entry warning seen,
not proof of zero loss. Peak RSS Monitor11.5MiB,Searcher344.4MiB,client15.6MiB,
proxy926.3MiB. Source/binary fences and SQLite check pass. Apps stop in reverse
order by16:13:24.606751UTC;manual proxy remains user-managed.

Artifacts: `early-sim/early-summary.json`,captured cohorts/traces,resources,
logs,SQLite,`native-preflight-verified.json`,deployment fences and`stopped.json`.
The7final fixed-bank/wire tests include an additional official v0 counterfactual;
an extra forensic helper unit validates executed loaded-address counts. Final
strict workspace/all-target Clippy and format checks pass. The original605test
workspace count excludes that later v0 test;external3Surfpool cases remain unrun.
No new-profile live send or account operation has been performed/authorized.
Missing real qualifying samples remain unverified; old Smoke results cannot
be reused as new-profile activation acceptance.

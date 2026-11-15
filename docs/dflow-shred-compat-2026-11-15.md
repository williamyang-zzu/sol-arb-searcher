# DFlow Entry input evidence — 2026-11-15

DFlow prediction compatibility is **NOT accepted**. The observed instruction is
recognized, but its stated Pump amount is not proved actual input. ADR-103 adds
an explicit `route-balance-dependent-input` rejection and preserves executed
fallback. No DFlow early profile, event RPC or arbitrary trader-account cache
is added. Existing Yellowstone, impact arithmetic, Trigger, Executor, Monitor,
Program and their ABI remain unchanged.

## Original specimen and provenance

Original signature:
`2KGb4euLV6hi6jqnyQdAwkD38nKn3byHxb8pRft3arwJ8TicqL6tG2SJ4DUZGAUYzWaLn1dkEXtTwYVWgt5vmGXo`

Slot469570374; supplied explorer index235 is not independently getBlock-verified.
Successful v1 transaction, DFlow `Swap` with182bytes,8actions and82account references.
Original earlier trace: wire decode505us, no-supported-target-program905us,
executed Material Event19711us after Entry receipt. Those are historical local
receipt offsets, not block-execution timestamps or a new observation.

Three bounded read-only MONITOR_RPC_URL calls captured original wire, canonical
Anchor IDL/discovery and atomic70-account bank at469576662. No retry, fallback,
wallet query, signing or send. Current canonical IDL account
`Cp2dCjxCWdktak2JiSrh87X6sz31EnDVKoTGtsHJvhYq` is owned by
`DF1ow4tspfHX9JwWJsAb9epbkA8hmpSEAtxXy1V27QBH`.
IDL SHA256 `f4a6f4564bdfd670c4265144c5a628f8a73578a3b2c0d2a04b94166a0cccd19c`.
It contains Action82 `PumpFunAmmBuyV2`, unlike the older inspected community
schema. `idl/dflow_entry_evidence.json` is local evidence, NOT an official IDL.
Both files and public fixtures have separate hashes in protocol-versions.lock.

DFlow deployment469017374, code/capacity SHA256
`5636b105fe4a56336f29ccc7b9e9855f895d886160005fcf7cd7426a77e1f76c`.
Pump deployment458921517, code/capacity SHA256
`6a7ad34596d83b4c435b32f458a56e718e9f82eb4ad38e4316616d15d24d8ff7`.
Other fixed images are recorded in the evidence specification. A deployment
header fence is not a continuous full-image hash monitor or an ABI guarantee.

## Why the stated amount cannot be predicted as exact input

Actual historical route: USDC->WSOL Bison and Whirlpool, then WSOL->target Token
Pump BuyV2 and DLMM. The **outer** plan also permits a dynamic Bison/Pump-sell
candidate choice before the selected Pump buy. The selected buy's declared
budget is83,879,562,211lamports. Executed metadata confirms what happened, but
cannot establish the intermediate balance before an unexecuted Entry.

An isolated DFlow action retains fixed DFlow/Pump deployed images and exact
selected roles, with explicitly LOCAL payer/WSOL funding. The original whole
message is not represented as successfully replayed. Eight same-pricing-bank
controls (two flag values, four input balances) yield:

| Declared budget (lamports) | Local WSOL balance | Actual user quote input |
| --- | --- | --- |
| 1,000,000,001 | 500,000,000 | 500,000,000 |
| 1,000,000,001 | 1,000,000,001 | 1,000,000,001 |
| 1,000,000,001 | 2,000,000,002 | 1,000,000,001 |
| 1,000,000,001 | 100,000,000,000 | 1,000,000,001 |

Both controlled flag0/flag1 executions exhibit this behavior. This establishes
clamping for the tested action/deployment, NOT a complete interpretation of all
flag bits or other router layouts. Five further ample-balance selected-component
executions succeed; all13isolated controls are noncommitting. They are not proof
of original future input, whole-route success or historical pre-Entry readiness.

A naive existing exact-quote projection also yields9fewer base units than actual
BuyV2 for the original budget in this bank, despite equal quote/vault delta.
That projection has its own established rounding and is deliberately unchanged;
we do not introduce numeric tolerance to call it exact. The production path
returns Unsupported before any cohort query or estimate.

Original unchanged whole-message execution in this CURRENT bank fails upstream
with15999/InvalidInstructionData, before selected Pump. Its underlying upstream
cause is not established; do not mislabel it a historical transaction failure,
whole-message pass or numeric comparison. All local funding and modified-message
cases are explicit and never signed or submitted.

## Changes and verification

Production changes are limited to recognizing DFlow in the outer prefilter,
validating this finite schema/account envelope, and emitting the explicit
unsupported-amount reason. Malformed layouts/flags/fees/accounts fail closed.
Original v1 fixture contains no execution metadata input. No newly usable early
permission is advertised; actual.env remains untouched.

Offline capture/variant/audit examples are checked in. The native SVM runner and
fixed account bank are retained in the external evidence run. Regressions verify
original wire rejection, all truncated prefixes, overlong/unknown shapes, fee
and flag rejection, pricing dependency aliases, duplicate calls, current IDL
indexes/hashes and independent unchanged executed-decoder balance evidence.

Native Rust/Cargo1.89.0: full workspace **620passed/0failed/3external Surfpool
ignored**; strict workspace/all-target Clippy, formatting and diff checks pass.
Three explicit Release binaries and the bounded capture/variant/audit/deployment
examples rebuilt with --locked --offline. No package or dependency upgrade.

## Bounded real Shadow observation

Run: `/root/mev/arb-runtime/runs/shred-dflow-compat-20261115T033611Z-fd9856`.
Monitor->Searcher only; Executor never started. Native config-only check confirms
send=false,simulate=true,create=false,close=false,fund budgets0and empty new early
permissions. No actual.env/wallet/journal inspection or edits. Policy unchanged.

Effective UTC window **03:43:03.785368–03:53:03.788220**,600.0s after stable
Synced/source/history/prewarm readiness. Automatic reverse shutdown completed
03:53:04.190024; manual proxy retained. Sources/three binaries/deployment headers
match; SQLite quick_check=ok. Cold start is excluded, no window extension/replay.

| Evidence | Result |
| --- | --- |
| Sampled Entry batches / transactions | 26,382 /864,933 |
| Versions Legacy /v0 /v1 | 275,993 /285,029 /303,911 |
| Extracted intents /unknown state /unsupported impact | 92,349 /519 /7 |
| Non-material /material estimates | 254 /0 |
| Sampled rejected budget /unsupported wire /malformed wire | 0 /0 /0 |
| Exact-window ordinary prediction observations | 255 |
| Successful executed counterparts /known failed /unmatched | 255 /0 /0 |
| Equal nominal quote /different quote /unknown quote | 163 /92 /0 |
| Source-unready samples /READY range | 0 /2–59 |
| Event RPC fallback attempts, sampled | 0 |
| Background baseline reads /failures | 933 /78, all minimum-slot; rate-limit0 |
| Background ALT jobs started /successful | 1,197 /1,197 |
| Intent queue rejection log records | 133 effective,145including startup |
| Prewarm disconnects | 1, recovered; primary/Entry disconnect not observed |
| Diagnostic contention misses /export drops, sampled | 34,818 /0 |

These are different counter domains: sampled cumulative counters span approximately
600s, whereas exact-window SQLite observations use observation timestamps.
255ordinary counterparts are NOT255material predictions or DFlow samples. The
92quote differences are not individually attributed to pricing-prestate changes
or other causes in this task and do not pass numeric parity. Capture budgets and
diagnostic contention limit coverage; absent traces do not prove absent traffic.
No recorded new qualifying DFlow prediction exists; its admission remains closed.

Across the255recorded OTHER supported observations, Entry receipt lead over
Yellowstone local receipt P50/P95=133.007/248.562ms, estimate-ready lead
P50/P95=131.976/247.933ms. This is local receipt timing, not block time or DFlow
lead-time acceptance. DFlow estimate/materialization/Trigger/client-readiness
segments remain Unknown. Raw pipeline histograms are retained separately; no
missing stage or unmatched identity is filled with zero.

No429,frame/compression error,raw-Entry queue or size/slot warning was observed
in the bounded application logs. This is NOT a zero-loss claim: Monitor queue
counts do not cover all raw losses and intent/diagnostic drops are nonzero.
The one prewarm disconnect at03:45:59 did not show429/frame text; its underlying
cause is unclassified. Recovery invalidated incomplete views before READY
returned. Exact live stages include119Material Events and3local route selections.
No Executor/Feed subscriber was started; missing Trigger delivery here does not
establish an IPC failure. No DFlow predicted Trigger/client chain is passed.

Peak RSS MiB Monitor9.91/Searcher337.00/manual proxy894.93; mean one-core CPU
1.23%/22.09%/13.95%. Early part overlaps offline regression work, so this is not
an isolated performance benchmark. ALT job and cache-stage counters are not
physical HTTP request totals or an independently established ALT hit ratio.
Detailed counters, dependency misses and histograms remain in evidence files.

Artifacts: `offline/{target,discovery,bank,fixed-images,original-svm,svm-results,
balance-controls,balance-evidence-v2}.json`; `verification/` contains native
helper/runner/analyzer sources and actual build/test logs; `shadow/` contains
`monitor.log`,`searcher.log`,`monitor.sqlite3`,`shadow-summary.json`,
`shadow-latency-summary.json`,`resources.jsonl`,`signature-traces.json`, native
preflight/deployment fences/window deadlines/stops. All paths are under the run
above. No real send/account creation/closure, Program change, commit or push.

Client simulation for a DFlow prediction was **not run/not passed** because its
input is deliberately rejected before an estimate/Trigger. Starting an executed
fallback Burst would not validate the missing DFlow input proof. Keep that gate
OPEN and do not enable a nonexistent DFlow early-allowlist name.

## Further scope required for predictive support

A future design must establish the actual intermediate input using validated
upstream dependencies/execution or another complete input-proof mechanism, and
separately reproduce BuyV2 amount/rounding. Neither pool pricing alone nor a
post-execution source balance is sufficient. Such work must remain bounded and
requires separate review; generic local SVM, event RPC and arbitrary trader
subscription fanout are not implied by this compatibility task.

# Jupiter RouteV2 staged compatibility — 2026-11-15

User authorized development, controlled offline execution and no-fund acceptance.
No real sends/account operations or on-chain Program changes are authorized by
this record. Base main `d09c8e940125112e8aec411bd4a9137c9bbf9eb9`, initially clean.

## Delivered scope

- Full typed syntax for all211Swap variants reachable from the existing pinned
  Jupiter IDL, including nested candidate/option/remaining-account fields. Generated
  Rust is checked in; the generator is offline development tooling, not a second
  runtime decoder. No new dependency, SDK/toolchain, wire or executor ABI change.
- Explicit budgets:4096instruction bytes,16steps,32logical token registers,
  32elements per nested vector and256combined nested-vector elements. Over-budget
  valid-but-larger inputs remain unsupported. Unknown enum tags, invalid Boolean/
  option bytes, truncation or trailing bytes never become partial accepted plans.
- Logical DAG and minimal predecessor closure separated from binding/prediction.
  A logical register index cannot be used as a transaction account index. Invalid
  cycles/forward inputs/incomplete allocations/disconnected outputs fail closed.
- Cursor-based known PumpV4/DLMMV2 roles, logical mint/token-program/user-account
  continuity, complete recognized tails and bounded DLMM BinArray segments. No
  plausible-account/program scan. Unknown DEXs cannot advance the binding cursor.
- Original two-branch split profile accepts exactly two evidenced terminal marker
  addresses. Other checks and its existing permission stay intact.
- Independent default-off `jupiter-pump-parallel-buy`: selected Pump buy only in a
  fully bound2/3-branch same-input/output WSOL plan. Known canonical input-fee ATA,
  read-only shared mints, exact fee/allocation rounding, unique pools and complete
  sibling/auxiliary pricing-write isolation required. Reuses existing prediction
  math; no sibling quote, combined profitability or whole-plan success inference.
- Unsupported serial/unknown binding plans are classified before ALT work rather
  than mislabelled absent programs. Full parsing does not hydrate all Jupiter
  routes: only existing supported paths/new evidenced parallel syntax enter the
  bounded local-ALT pipeline. No event RPC/new stream/new queue/cold-event rescue.

Existing Yellowstone parsing, authoritative state/recovery, policy admission,
Trigger/Executor scheduling, fees/amounts and cross-source identities are preserved.
Old split permission cannot enable the new generalized parallel profile. Ordinary
v1 parsing does not depend on legacy serialization of a projected message.

## Five original Smoke inputs

Input-only fixtures retain the original wire and public account/instruction keys.
No logs/inner CPI are supplied to production decoding. Historical loaded keys
remain retrospective evidence, not proof that ALT state preceded Entry ingress.

| Burst | Signature | Outcome in this stage |
| --- | --- | --- |
|1|`FzuYdn8hTWFHtwkVQ1VHDLDNWgXyhwRyiXHGZAaShEWZNVscuxPEcaHrAXsQJbGu9gxzh1tY45Rvx4Dxm3u7mNn`|Three serial legs decode; target is third DLMM. Token/Token Pump predecessor impact and an additional route tail are unaccepted. No hot-path ALT repair for this unsupported plan.|
|2|`A3upqRJDezJefsaqfU7Xpk7nwZNLe9itVJm1cyTg65QDxPcw7sK5BMvfPpXTRtWEMg54VmX4U7gCw9Fu5ayoTEb`|Three serial legs decode; target Pump input is first, but full BisonFiMarketBackedV3/JupiterLend downstream binding/isolation is unaccepted. No fabricated prediction.|
|3|`4n3gUBrcuGWrXdfhat1RJCcHLHFEARqPy4Y4PeYis2PCTq4rFGi9wMe4GWP7k16Wx9cdt1Tso1Crd2XLvbTaP6M7`|Original marker variant now passes actual full-message extraction under existing split profile.|
|4|`4z9JxdeAuP4Zu6iW9F5A6TPhtk5fmMgGruedEjDf6mRKHhf58SP3Gbs2LasngPZADHxhYqHawW7finp8JNBGrnAN`|No Jupiter account/top-level RouteV2. Unknown DRSw wrapper remains unsupported; applying a Jupiter parser would be incorrect.|
|5|`4LV2EyAJEzE2P5YLkSfzheCgRQcKipD8jwkyL3V2Hau9V6tHPCV46HgmmLr2BTFwTxMayzVgdnuYNNz8uUbD2RSW`|Original three parallel branches bind and pass full-message extraction using the independent new profile; early activation remains separately gated.|

These outcomes do not establish that either historical event would have met
prior-slot state, policy, timing, execution-route or wallet readiness at ingress.
Serial propagation and unknown wrapper coverage remain unfinished, explicit scope;
there is no assertion that all five originals can now trigger from Shred.

## Controlled numerical evidence

Two atomic current account banks469691105/469691117, full deployed SBF images
matched to pre-existing fixed image pins. Program images are not upgraded.
`jupiter-route-capture` internally uses only selected MONITOR_RPC_URL, four total
read-only calls (genesis, program pointers, two atomic banks; actual summary is
retained). No wallet/keypair/journal is loaded. Full banks/images stay outside Git.

Eight complete local executions succeed: both unchanged original V1 messages,
plus three unsigned amount/funding/minimum controls per original. Only local
payer lamports are funded; signature/blockhash checks are disabled for controlled
execution. Pool state is unchanged after each simulation. This is current-bank
execution, not historical prestate replay or an authenticated sendable message.

Every case matches the unchanged executed event decoder for forwarded input,
base output, curve quote, quote-vault delta, pre-reserves and virtual reserves.
The final parallel branch receives the remainder after preceding floor shares:
for original5, raw Pump input23394391665, while a naive final-weight floor yields
23394391664. Small/tiny controls expose discrepancies of up to2lamports. These
must not be rounded away or replaced with a tolerance.

Evidence spec `idl/jupiter_route_v2_supported.json` is explicitly NOT an official
IDL; hash-pinned with both original/control fixtures in protocol-versions.lock.
The official syntax IDL itself is unchanged. Fee account proofs retain public
mint/authority/context and canonical ATA derivation, not private configuration.

Offline artifacts: `/tmp/jupiter-route-v2-banks-20261115` (capture summary,
atomic banks, variants, full local results, native parity outputs). Compact
reproducible evidence is in repository fixtures. Test logs and remote gates are
summarized in work-status.md; pending/absent samples are never passes.

## Real Shadow and original-cohort acceptance

Effective UTC10:37:33.747–10:47:33.752 (Beijing18:37–18:47),600seconds AFTER
Synced/source freshness/history/warm readiness stabilized.121/121source-ready
samples; execution READY10–52. No Executor, sends or ATA operations. Owned apps
stopped by10:47:34.155UTC; manually launched proxy retained.

Nearest native counter samples are10:37:33.675–10:47:33.683UTC (about72ms before
the effective boundaries):22499Entry batches,716096transactions,73307intents,
0batch decode rejects,2694unknown-state/1034unknown-impact/89nonmaterial estimates,
0material predictions. Exact SQLite window85positive predictions:82successful
counterparts/3known target failures/0unmatched;77equal movement/35equal quotes.
These all-profile aggregate comparisons are observational, not acceptance of
other profiles, all prediction values or an upgraded Kipseli deployment.

The new independent parallel profile has exactly1real supported counterpart.
It is a **two-branch DLMM/Pump-last shape**, not a live three-branch sample.
The three-branch original remains fixed-bank controlled evidence. New sample:

- Signature `4xRiSxdxcE22kCbbK3QhBgzqmK8jFtsHngjC8VaxLv9PWW4jUYw2eFouT1ADusLhYXAoUHXXp9W8ed1fidcPXEpZ`.
- Target slot469698732; original baseline469698730/version472, complete original
  pricing cohort retained. Actual Entry receipt lead232.169ms; estimate-ready
  lead230.935ms (local receive/ready timestamps, not chain millisecond timing).
- Native input-only extraction matches target pool, direction and exact forwarded
  input169635512lamports from the actual Pump CPI. The cohort replays unchanged;
  predicted/executed quote167872846 and rounded movement both match.
- Base output is NOT identical: original-cohort44955254842 versus executed
  45760245944. Executed pre-base/pre-quote/virtual reserves differ from the prior
  cohort. A separate Rust numerical control using those executed pre-reserves
  reproduces the exact executed base output; it never substitutes that state into
  Entry history or relabels it as prior-slot evidence. Exact causal account writes
  remain unknown. Thus no claim of complete live base-output parity at old state.
- No major movement. New-profile predicted Trigger/client gates remain open;
  the operator explicitly selected Shadow only, so client simulation is unrun.

All supported comparison logs86pairs: receipt leadP50/P95142.431/236.990ms,
estimate-ready141.407/236.553ms;0material pairs. Absent/unmatched evidence is
Unknown, not zero. Exact window has45intent-queue rejection warnings; sampled
queue_dropped delta45. No observed raw-Entry-full/429/frame/disconnect warning,
not zero-loss proof. Diagnostic contention28514/export drops0. EventRPCfallback
sampled0; background728reads/61minimum-slot failures,0rate-limit. No freshness,
coverage or admission guard was relaxed. No all-state/queue-health pass claimed.

Peak RSS:Searcher330.93MiB,Monitor9.60MiB,proxy871.62MiB. Mean CPU as one-core
percent:20.04/1.20/12.72 respectively; no Sender/client resource assertion.
No Feed subscriber exists:2selected routes without published/delivered Triggers
are not by themselves an IPC failure.

Offline/workspace verification:635passed/0failed/3external Surfpool ignored;
then an additional real-original/cohort/forensic regression was added and the
complete23-case router wire suite passed. Strict all-target Clippy/fmt/diff pass
on final sources. Three locked/offline Release binaries rebuilt; no install,
SDK/Cargo.lock/Program/ABI/send/account/commit/push change.

Evidence root:
`/root/mev/arb-runtime/runs/jupiter-route-shadow-10m-20261115T103102Z-86ff65`.
Contains monitor.sqlite3,searcher.log,monitor.log,resources.jsonl,analysis.json,
original native profile/cohort evidence,parallel-live-input-audit.json,
deployment-before/after.json (explicit fixed scope),deployment-all-failed.json,
and stopped.json. Full atomic banks/SBF logs/variants preserved under
`offline-controlled/`, not only/tmp. Compact originals,8SBF controls and real
cohort are hash-pinned in Git fixtures; future clones need no Mac/tmp artifact
for their Rust regressions.

## Remaining gates

Originals1/2serial dependency/binding and original4wrapper remain unsupported.
New-profile major predicted Trigger/client simulation is unrun, per operator's
Shadow-only selection. All-profile deployment acceptance fails at the retained
Kipseli change. New profile stays default-off; no runtime.env or actual.env edit
or automatic funded Smoke follows this checkpoint.


All-profile deployment preflight during this task found a separate Kipseli
upgrade469615968->469687506. Its old OKX evidence/pin is retained, not accepted or
silently renewed. The explicit `jupiter-route-v2` observation fence checks only
this extension's8fixed dependencies;7are upgradeable header checks and the
legacy image is matched in the full captured bank. All early permissions are
empty and only Monitor/Searcher run. The default all-profile check still fails
closed. This scoped Shadow does not make the old OKX profile production-ready.

The post-observation real fixture adds one regression, not another live window:
original wire attribution plus unchanged cohort replay, then a separately labelled
executed-slot numerical pre-reserve control reproduces the actual base output.
`jupiter-route-v2-live.json` is pinned with the updated evidence spec/lock. Existing
production Rust source hashes match the observation. Final Release binaries were
rebuilt after this evidence/test addition; preserve their hashes separately from
the binaries used in the completed observation rather than claiming byte identity.


## Subsequent exploratory live run

The separately authorized [ten-profile20minute Smoke](shred-ten-live-2026-11-15.md)
renewed Kipseli only for the isolated OKX Pump-component scope after same-bank
controls and restored the all-profile header fence. It does not change this
Shadow's original outcomes. That live run has3prediction-origin Bursts and1
profitable executed-fallback trade; none is established as a new parallel-profile
activation. The new parallel major/client gate remains OPEN; early permission
was explicit exploratory authorization, not completed profile acceptance.

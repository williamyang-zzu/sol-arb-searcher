# Pump App limit-order first-leg compatibility — 2026-11-15

User authorized a minimal Shred compatibility repair and no-fund verification.
Base main `eba5da68ad56278fff6dc39f7ac391598bf37cfa`; previous OKX evidence and
completed Smoke documentation changes were already present and are preserved.
No Program/ABI, SDK, Cargo.lock, strategy policy, Executor or Yellowstone parser
change. No commit/push, real send or account operation is authorized by this work.

## Original and precise rejection

Original Burst9 target:
`2JP7pSnF3PEBm1SDEjeUx6D34G4YE3w1syd2fyrDZHLLrzfyN6P4s13Dnfszo6UjxJQSotvmV14HVkASX79JQA8D`,
slot469745863, native message v1. Its root is Pump App
`6Vo3245eszAb5wuqEMw8mGdbfRUdKbHhDHP5LcaGuTAB`, instruction ExecuteLimitOrder,
74bytes and86account roles. The previous26byte app_sell branch rejects it before
Jupiter parsing; simply adding an existing Jupiter permission cannot repair it.

The wrapper embeds exactly54bytes of RouteV2 after an opaque order ID and a
length-prefixed vector. Existing typed syntax decodes the entire plan. The first
parallel Pump sell receives floor(Token input *7300/10000); the second branch is
DLMM, followed by a ZeroFi WSOL-to-USDC leg. The evidenced49bps platform fee is
output-USDC denominated, not deducted from the Token input. Exact original input
9000104175673 yields Pump input6570076048241, matching the original sell_v2 CPI.
The pinned fee destination is an initialized legacy-Token USDC account, **not**
the captured authority's canonical ATA. Keep its exact address/owner/mint proof;
do not infer an ATA derivation or accept arbitrary replacement fee accounts.

## Delivered boundaries

Independent `pump-app-limit-sell`, default-off; old pump-app-sell/Jupiter
permissions and old decoder behavior stay unchanged. Only this exact finite
layout/weights/fee/sides are admitted; broader limit-order routes remain Unknown.
Canonical config/authority PDAs and token ATAs, keeper signature, exact role
cursor, token-register continuity and complete tail consumption are required.
All shared mints must be transaction-wide read-only. Every other wrapper,
sibling and auxiliary writable role must exclude the complete pricing cohort.

Only the private limit binding accepts the distinct keeper and evidenced terminal
ZeroFi block. Ordinary Jupiter binding still rejects these differences. This is
not a new ZeroFi estimator or an arbitrary downstream route decoder. The unchanged
Pump estimator uses six pricing dependencies; order, user balances, DLMM/ZeroFi
state are not added to event-time queries. No new RPC, stream or speculative bank.
Existing strict prior-slot history, freshness, movement/amount admission, route
materialization, dedup and wallet checks still apply. Prediction does not assert
that the pending target succeeds or that our later transaction is profitable.

Router evidence keeps the existing budgets and old profile indices; the new
profile uses index11 in12fixed slots. Trigger/Monitor wire schemas do not change.
`.env.example` documents the new accepted name but does not enable it. Actual
private configuration is untouched. A new profile needs its own Shadow/client
review before permission is enabled; passing unit tests does not authorize funds.

## Fixed deployment and controlled execution

User explicitly authorized the native read-only collector's internal dotenv load
after automatic approval initially rejected that operation. The collector uses
only MONITOR_RPC_URL, never prints endpoint/configuration, loads no wallet and has
no signing/send path. No public RPC substitution. The canonical Anchor IDL account
for Pump App is absent; the new supported-profile spec is **not an official IDL**.

Four read calls capture the original native transaction, program pointers and one
atomic current bank469763585, including nine full images. Eight old pins match;
ZeroFi's image is initially discovery-only and subsequently pinned solely for
this isolated forwarding/component evidence. Its broader execution compatibility
is not accepted. Two additional public reads find the order's creation transaction:
`5pgsdiy7LJ6shGTAXbyJgVf2NpwUZcUd4rEZVQK4dvUAYMzi9MSJ39EYXqRVLdoU5Xo1cGsRWy3pnzcjmDoPdGn2`,
also slot469745863. A separate one-call canonical IDL probe finds no account.

The original order has closed. Recreate it **locally** by executing its actual
public CreateLimitOrder instruction in fixed deployed Pump App bytecode. Fund
public payer/source accounts only in isolated memory; never synthesize guessed
historical order bytes or mutate pool pricing. Signature/blockhash checks are
disabled for unsigned controls. Apply only creation post-accounts before the
execution simulations; check unchanged state after every execution case.

| Control | Pump component | Complete current-bank execution |
| --- | --- | --- |
| Original execution bytes unchanged | Exact input/output/reserves/quote match | Later ZeroFi custom5 rollback |
| Small odd input1000000007 | Exact match | Later ZeroFi custom5 rollback |
| Medium odd input5000000123 | Exact match | Later ZeroFi custom5 rollback |
| Tiny rounding input10013 | Exact match | Later ZeroFi custom5 rollback |
| Input10000000000000, escrow12000000000000 | Exact match, no stored-order clamp observed | Later ZeroFi custom5 rollback |
| Original input, escrow10000000000000 | Exact match | Later ZeroFi custom5 rollback |
| Input10000000000000, escrow9000104175673 | Not invoked | Pretarget custom6024 rejection |
| Original input, escrow1000000000 | Not invoked | Pretarget custom6024 rejection |

All six component comparisons include pool/side, exact forwarded Token input,
base amount, quote, quote-vault delta, pre-base/pre-quote and virtual reserves.
Expectations come from the unchanged executed event decoder over actual SBF logs,
never from a synthetic quote supplied to production decoding. The whole-route
failure is retained. No historical prestate, full-order success or guaranteed
historical early Trigger is claimed. The existing solders0.29.0 engine was reused,
with no install/global environment change. The checked-in driver reproduces all
eight full logs/CU/errors/state hashes; Release variants/oracle reproduce the
official v1 controls and pinned compact fixture exactly.

Full captured images/banks stay outside Git. The original input, actual CPI,
public order-creation instruction, six original pricing cohorts, actual output
logs and two pretarget rejections are compact, hash-pinned fixtures. Supported
spec and protocol-versions.lock are updated together. See
[reproduction tools](../tests/router-branches/README.md).

## Verification and remaining gates

Actual native Rust/Cargo1.89.0, selected by project toolchain. Full workspace
645passed/0failed/3external Surfpool ignored. Targeted protocol compatibility
28passed; old router wire23passed; OKX6passed; new original/evidence/guard/parity
5passed. Prior-slot gRPC/Entry worker loopback passes default-off and explicit-on
material prediction, disconnect invalidation and zero event-path RPC. It does
not start a real client, construct a funded transaction or prove landing.
Strict all-target Clippy, formatting/diff checks and three locked/offline Release
binaries pass. No ignored/external test is counted as passed.

An added fee-destination check initially failed because it assumed a canonical
ATA. The captured bytes show an initialized fixed USDC token account instead;
the evidence/test now explicitly asserts its non-ATA identity and correct mint/
owner/authority. No production acceptance guard was relaxed. The five limit
tests and strict Clippy were rerun after this evidence correction. A further
ordinary-Jupiter regression verifies that even normalizing the header/keeper
still rejects ZeroFi outside the private limit binding.

## Real Shadow closeout

Effective15:00:55.789–15:10:55.792UTC (23:00:55–23:10:55Asia/Shanghai),600seconds
after source/history/prewarm readiness stabilized.121/121source-ready samples;
execution READY14–46. No Executor, sends or ATA operations; SQLite attempts0,
quick_checkOK and producer sequence gaps0. Owned Searcher/Monitor stopped by
15:10:55.994UTC; manual proxy retained. No automatic extension or replay.

The **new limit profile has zero observed recognized identities/cohorts** in
this window and entire startup. Its live input parity, material prediction,
predicted Trigger and client gates remain **OPEN/Unknown**. Only original-input,
fixed-bank component and prior-slot worker acceptance are passed. No historical
claim that Burst9 would necessarily have triggered early is made.

All-profile positive estimates80:79successful executed counterparts,1known target
failure,0unmatched at collection;75equal rounded movement,29equal quote. These are
mostly existing profiles, not evidence for the new limit profile. Remaining
numerical differences were not individually attributed here.78best-effort
comparison records have74equal movement and0material; local receipt lead
P50/P95132.089/259.294ms, estimate-ready lead131.591/258.632ms. This is local
ingress timing, not on-chain execution milliseconds. Exact SQL and diagnostic
counts use different asynchronous observation surfaces; they are not forced to
equal. Best-effort diagnostics have contention and do not prove complete capture.

Nearest native counters run15:00:55.475–15:10:55.475UTC,about314/317ms before the
effective bounds:29814batches/990576transactions/98144intents,0decode rejects,
1593unknown-state/122unknown-impact/80nonmaterial/0material. Exact effective
transport logs205intent queue rejections, matching this sampled queue_dropped
delta. No observed raw-full/Entry/primary/prewarm disconnect,429 or frame warning
in-window; **not a zero-loss claim**. Pipeline diagnostic contention45906/export
drops0 are latest cumulative samples, not exact-window totals. New profile has
no successful estimates; do not attribute queue losses or other profile misses
to this adapter without evidence.

Sampled eventRPCfallback0; background853reads/41minimum-slot failures/0rate-limit.
These are background account preparation, not event-path RPC or a new stream.
Mean one-core CPU Searcher21.92%/Monitor1.32%/proxy16.07%; peak sampled RSS
342.89/10.17/887.90MiB. Sampling does not prove continuous availability or capture
all server peaks. Router audit export/budget losses are retained in analysis.json.

Scoped deployment headers match before/after:8upgradeable Programs and the
separately captured immutable legacy Token image. This is the fixed limit
component scope, not an all-protocol/whole-ZeroFi compatibility claim. Runtime
binary hashes remain unchanged through observation; final rebuilt artifact
hashes are recorded separately. The final rebuild after evidence/comment
refinement differs from the observed hashes; no second live observation is
claimed for those exact final files. The final Release oracle still reproduces
all six exact components and two pretarget rejects. No wallet/private configuration/journal/receipt
inspection, dependency/Program upgrade, funds, commit or push.

No Feed subscriber/client ran. Absent predicted Trigger publication alone is
not an IPC failure. The new permission remains default-off and the private
allowlist remains untouched. Next acceptance is a real supported limit-profile
counterpart, then a separately authorized no-send/no-account client run; real
mainnet spending remains a distinct authorization.

Private evidence directory:
`/root/mev/arb-runtime/runs/pump-limit-shadow-10m-20261115T145551Z-a09f31`.

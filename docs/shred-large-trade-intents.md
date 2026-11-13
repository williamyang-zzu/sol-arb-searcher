# Entry large-trade intent interface and acceptance

Historical ADR-094 interface. ADR-096/[predicted movement admission](shred-impact-admission.md) supersedes the production amount-only rule,negative executed veto and new-signal scheduling described below. Existing decoding and historical journal compatibility remain.

ADR-094 supersedes the Entry movement-admission part of ADR-077/093 only.
Yellowstone successful-event movement admission remains unchanged. Implementation
and actual verification status: [work-status](work-status.md) and the
[2026-11-12 acceptance](shred-large-trade-acceptance-2026-11-12.md).

| Signal mode | Entry behavior | Executed Yellowstone behavior |
|---|---|---|
| yellowstone | No Entry connection | Existing movement admission |
| shred-shadow | Nominal amount observation only | Existing movement admission |
| shred-early | Qualified nominal intent may activate | Existing movement fallback, except an already-known below-threshold decision for the exact event |

The optional Searcher setting `SEARCHER_SHRED_MIN_TRADE_QUOTE_LAMPORTS` uses integer
lamports and an inclusive comparison. Its adjacent `.env.example` comments define
the default, strict empty/invalid handling and Yellowstone isolation. It controls
Entry admission only. Fallback movement signals are explicitly PriceMovement and
need not meet the Entry amount threshold.

The shared Trigger v4 reason is PriceMovement or LargeTradeIntent. LargeTradeIntent
carries DeclaredWsolInput, LocalTokenInput or LocalTokenOutput valuation provenance;
its movement is absent, never a synthetic positive bps. Pre-execution evidence
retains the strict historical state slot/version and instruction identity. The
Program remains the final profitability/execution authority. No ABI upgrade.

Declared WSOL input is a nominal budget/input, not proven consumed WSOL. Token
inputs and direct Pump exact-base outputs are marked using qualified prior local
state, rounded downward with checked arithmetic. Maximum-spend and minimum-output
constraints are not actual trade amounts. Unsupported extensions, missing price,
invalid relationships or overflow are Unknown. No event-time RPC or waiting for
new subscriptions is allowed. Minimal Pump cohorts omit target fee configuration;
DLMM sells need only the active price Bin from the same historical version. The
execution route's own Bin liquidity/coverage checks remain mandatory.

## Initial router boundary

`protocol-versions.lock` pins the public Jupiter on-chain Anchor IDL captured at
context468439910 and official dex-interface IDL at repository commit
cc068c9d1df0060c62f9a8a4fc37ea13ea7b9b39. A schema pin is not a deployed-code hash.
The instruction-only public vectors under `crates/protocol-adapters/fixtures/`
retain original identity and exact account order; they are not historical state.

The adapter admits only complete, fee-free, one-hop exact-input `route_v2` plans
for the explicitly decoded Pump V4 forwarding and DLMM variants. It checks route
allocation, input/output indices, mint/program/user-account correspondence and
fixed AMM account positions; the qualified local cohort independently verifies
pool ownership, vault relationships and Token support. No raw scanning for an
amount or pool address, arbitrary CPI execution, or inference from quoted output.
A cheap supported-plan filter precedes ALT job admission; unrelated Jupiter plans
must not cause whole-market ALT hydration.

| Original Burst target | Message | Outer call | Current attribution boundary |
|---|---|---|---|
| 1 | v1 | Jupiter route_v2 / Pump V4 buy | Nonzero platform fee: Unknown/unsupported |
| 2 | v1 | Custom proVF… | Unknown ABI; execution metadata contains multiple AMM Swaps |
| 3 | v1 | Jupiter route_v2 / Pump V4 sell | Instruction/amount/core-account extraction supported; historical cohort and activation unproved |
| 4 | v0 | Jupiter route_v2 / Pump V4 sell | Nonzero platform fee: Unknown/unsupported; Entry also needs qualified local ALT |
| 5 | v1 | Custom DF1… | Unknown ABI; successful fallback does not establish Entry attribution |
| 6 | v1 | Custom proVF… | Unknown ABI; no guessed adapter |

Pump V4 routing attribution does not enable the direct Pump `_v2` instruction
family or relax the existing pool-state/virtual-reserve compatibility boundary.
Nonzero platform fees, arbitrary remaining-account descriptors, transfer hooks,
ExactOut, Token Ledger, split/multi-hop, other router enums and custom Programs
remain fallback. No claim that all previous six targets now activate via Entry.

## Reconciliation and observation

A bounded exact-event negative ledger applies in Early only. Unknown/cold skips
never become negative valuations; later repair serves independent future events.
Late valuations cannot undo an executed admission. Capacity retirement is logged
and closes ambiguous old-slot admission rather than inventing a price or amount.
Epoch reset clears it. Existing cross-source activation dedup and known-failure
cancellation of unsent work remain in effect.

One Active/one Pending is retained. Typed pending priority never compares SOL
amounts to bps. Amount and mixed-kind signals do not actively preempt; old movement
preemption remains. Same-token refresh does not restart or extend Active.

Monitor records all qualified positive nominal observations, including below-threshold
ones, without activating them. A nominal value that floors to zero remains a
bounded decision counter/trace rather than a positive trade-identity record.
Monitor v6 adds nullable reason, actual executed quote amount and signed local
receipt/evaluation-ready lead in microseconds. Existing `shred-predicted` and
`shred-confirmed` stage labels are retained for compatibility; inspect reason to
distinguish amount observation from old impact estimates. A matched Token nominal
valuation is not expected to equal realized output. Missing counterparts stay
Unknown. Receive/ready lead is measured by local monotonic ingress instants, not
block time, and is not Trigger readiness or landing latency.

Old Monitor v1–v5 journals remain readable, with absent new fields null. Trigger
v4 requires coordinated Searcher/Executor binaries; all three Release binaries
must be rebuilt for acceptance. Queue/counter exports remain bounded and lossy;
raw Entry transport drops must also be checked in logs. No observed counter of
zero establishes a lossless stream.

Acceptance consists of deterministic parser/valuation/contract/scheduler/loopback
regressions, strict Clippy, full workspace checks and all-three locked Release
build, followed by a bounded real Shadow window and separate no-send client
simulation with ATA create/close independently disabled. Report positive samples,
actual misses and unverified coverage separately. No automatic extension to seek
a sample, threshold reduction, public-RPC fallback or live send is permitted.

Counter compatibility: in the v6 amount runtime, legacy `unknown_impact` counts
post-cohort validation/nominal-valuation rejection, not a completed impact quote.
`predicted_material` is retained for old price-impact records and is not increased
by new amount signals. Use `large_trade.amount_pass` and the typed reason for
current admission; compare historical counters with producer schema/source.

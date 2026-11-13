# Entry predicted movement admission

ADR-096 supersedes ADR-094's amount-only Entry production rule. It retains
Legacy/v0/v1 decoding,strict known-router attribution,prior-slot history and
existing execution boundaries. Verification status is in work-status.md.

## Policy and configuration

A supported complete local single-pool estimate must meet an inclusive minimum
WSOL amount AND minimum pool-price movement. Unset Entry overrides inherit
executed MaterialEventPolicy;explicit values remain independent overrides.
`SEARCHER_SHRED_MIN_TRADE_QUOTE_LAMPORTS` uses positive u64 lamports;
`SEARCHER_SHRED_MIN_PRICE_MOVE_BPS` uses positive u32 bps. Explicit empty,zero,
invalid or overflowing values fail Shred startup. Pure Yellowstone ignores
Entry-only overrides. The old explicit amount setting does not disappear when
its default changes;the operator privately removes/changes it before migration.
See the adjacent .env.example comments for exact defaults and prerequisites.

Pure Yellowstone remains executed amount+movement admission. Shadow estimates
and compares without predicted activation. Early may activate qualified
predicted PriceMovement;unsupported/cold/low predictions never veto executed
movement fallback. Existing published-event dedup and failed-target handling
remain. No amount-only fallback is used when impact is Unknown.

## Local computation and support

Pump estimates effective reserve prices and fees;DLMM estimates bounded start/
end Bin prices with full-fill/slippage and reserve identity checks. Nominal
mark values remain diagnostic helpers,not authoritative admission amounts.
The estimator always returns valid results independently of threshold decisions,
so below-threshold and zero movement observations remain measurable. Missing
state,invalid relationships,unsupported extensions and incomplete target
coverage are Unknown;zero movement is not Unknown. Integer rounding is shared
with the executed detector. Profitability and trader amount search remain on
chain;no opposite-market trade freshness or observed-gap startup gate is added.

Direct supported swaps and checked single-hop exact-input,zero-platform-fee,
zero-positive-slippage-fee router projections share protocol arithmetic. The
V4 Pump forwarding account layout is explicitly mapped,never cast to the old
direct ABI. Router quoted output/slippage determines a checked minimum output.
Nonzero positive-slippage fees still parse nominally,but their full impact is
Unknown until a separate evidenced fee model exists. Arbitrary CPI,split,
multi-hop,unsupported pool modes or protocol-v2 layouts are not enabled.

The full-account stream proactively seeds Pump global/fee state and a bounded
DLMM Bin window from retained routes. Filter membership updates reuse the
stream. Execution cohorts retain priority and all route/account/byte/history
limits remain unchanged. Dynamic hints replace finite sets,not accumulate an
unbounded bank. A target's complete coherent history version is strictly earlier
than its slot,sealed before original Entry receipt,and revalidated for epoch/
age. Missing extra accounts can hint background preparation for future events;
they cannot rescue this event. The target traversal budget does not expand the
Program's arbitrage search window.

## Interface and observation

New Triggers use PriceMovement with Predicted evidence and a real positive bps
value. Predicted/Executed evidence remain separate. Existing pending priority
and stronger-event preemption use bps,not SOL;all margins/caps/cadence/deadlines
and same-token refresh rules are retained. Legacy amount journal rows remain
readable;all3programs must be rebuilt together with Trigger4/Monitor6.

Monitor retains positive-amount low/zero-impact observations and their executed
counterparts. Zero-quote dust is counted without fabricating an identity amount.
`valued`/`below_threshold`/`amount_pass` now describe complete estimates and the
amount floor;`predicted_material` counts both-gate estimates,not publication or
activation. Bounded diagnostic counters distinguish movement-below,full-estimate,
impact-admission,Unknown stage and downstream rejection. Event timestamps and
monotonic receipt/ready lead remain separate;diagnostic contention/drop and raw
transport logs must be reported. Missing matches and unparsed coverage are
Unknown. Old amount-only reports must not be merged as impact parity evidence.

## Acceptance ladder

Run parser/arithmetic/cohort/policy/fallback/preemption regressions,strict Clippy,
workspace tests and all3locked Release builds. Verify no event-time RPC with
actual loopback workers and Legacy/v0/v1+known-router inputs. Include large weak
impact,sub-old-floor strong impact,amount-floor rejection,zero impact,missing
coverage,stale/same-slot/late acquisition,output constraints and unknown fees.

Then use a bounded10minute real Shadow window starting after stable readiness,
followed by Early simulation with send/create/close independently disabled.
Report sample absence rather than extending windows or lowering gates. Historical
executed bps can classify the prior six low-impact targets;without original
pre-target snapshots they cannot establish historical prediction replay. Full
single-pool prediction does not prove whole-transaction success or arbitrage.
Real sending and account operations require a separately renewed authorization.

## Recorded verification

See [the 2026-11-13 acceptance record](shred-impact-acceptance-2026-11-13.md).
Offline regression and real Shadow passed;Early predicted impact,local route
materialization and Trigger delivery have a real sample. Complete client
build/simulation remains unpassed because the existing wallet catalog is full
and the qualified target lacks a current ATA while account operations are
disabled. No live send or capacity/spending permission is inferred.

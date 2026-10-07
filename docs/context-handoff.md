# Context handoff

## Purpose

This document transfers the stable, non-secret context needed to develop
`sol-arb-searcher` without depending on a single long-running Codex thread. It
intentionally excludes private opportunity-discovery logic, pool-ranking rules,
credentials, wallet paths, mainnet run configuration, and historical secret
material.

For the current runtime-mode matrix, module ownership, change-impact checklist,
and exact test ladder, continue with `docs/development-testing-handoff.md`.

## System boundary

The system is split into two repositories:

- `sol-arb-executor`: an Anchor Program that validates accounts, performs the
  supported PumpSwap AMM and Meteora DLMM CPI route atomically, enforces the
  requested minimum WSOL profit, and emits execution events.
- `sol-arb-searcher`: an off-chain Rust application that observes supported
  public chain state, maintains candidate route inputs, builds executor calls,
  schedules broadcasts, and monitors results.

The searcher must not duplicate or weaken executor safety checks. The executor
IDL and on-chain account validation are the final authority for whether a route
can execute.

## Target architecture and routing responsibility

The intended system evolves toward multiple off-chain candidate pools feeding
one atomic executor call at a time:

```text
public chain updates
    -> pool registry with multiple token/pool candidates
    -> successful-Swap Material Event and event-anchored structural pair selection
    -> one PumpSwap pool + one Meteora pool + one bounded burst profile
    -> fixed-direction or on-chain best-direction executor instruction
       with explicit fixed or bounded dynamic amount mode
    -> final on-chain profit and balance invariants
```

The default scheduler selects the target token and a single PumpSwap/Meteora
pool pair for one globally exclusive short burst per qualifying market event. The historical
Top-10 cadence remains an explicit compatibility mode rather than the default.
`execute_best_direction` chooses only between the two
directions for that supplied pair; it does not search across tokens or pools.
Candidate ranking remains private and is deliberately absent from this
document.

## Accepted product scope

The first production-oriented searcher should contain the following logical
modules, with typed boundaries between them:

1. Chain ingestion: consume public account/transaction updates and normalize
   them into internal events.
2. Pool registry: maintain the latest supported PumpSwap and Meteora account
   relationships and freshness metadata.
3. Candidate evaluation: select which prepared route candidates are eligible
   for transaction construction. Its proprietary decision rules are private
   and are not specified in this repository-level handoff.
4. Executor client: derive accounts, construct Anchor instruction data, order
   remaining accounts, and compile v0 transactions against the pinned IDL.
5. Submission pipeline: construct/sign on schedule, broadcast without waiting
   for prior confirmations, and apply bounded retry/idempotency rules.
6. Outcome monitor: track each signature independently and persist the
   operational record defined below.

These modules belong in one Rust repository. The searcher and off-chain
executor client are separate binaries/processes even when deployed on one host,
and may later run on different hosts. They share versioned typed contracts
rather than mutable global state. Outcome monitoring is a third independently
runnable process and remains outside the submission critical path.

## Executor capabilities the client may use

The pinned executor exposes:

- a fixed PumpSwap-to-Meteora path;
- a fixed Meteora-to-PumpSwap path;
- an on-chain best-direction path that evaluates the two supported directions
  for one supplied amount and executes an eligible direction atomically;
- a separate bounded dynamic best-direction path that selects a complete amount
  and direction inside caller-supplied limits and accounts.

The three compatibility modes accept one exact fixed first-leg WSOL input in
base units and a minimum gross WSOL profit in lamports. The dynamic instruction
instead accepts minimum/maximum WSOL input plus the same minimum-profit
requirement. It is opt-in; fixed remains the client default. Dynamic selection
does not scan tokens or pools and does not change Searcher admission or burst
semantics.

The executor supports legacy SPL target tokens and a deliberately restricted
Token-2022 subset. It also accepts the Pump accounts required by the current
cashback-capable interface. Exact accounts and limitations are documented in
`executor-contract.md` and the vendored IDL.

## Transaction pipeline decisions

- Use v0 transactions plus a reusable, already-activated ALT for the large
  account set.
- Keep transaction construction/signing and status monitoring decoupled.
- Schedule broadcasts from absolute target times rather than sleeping after
  each RPC response.
- Give every newly signed transaction a unique signature and track it through a
  terminal state: success, reverted, or expired.
- A repeated broadcast of the exact same serialized signed transaction is the
  same transaction, not a new attempt. Never regenerate a signature merely
  because an RPC acknowledgement is uncertain.
- Use the explicitly configured RPC/transport only. An implementation must not
  silently fall back to an unrelated public RPC when the configured endpoint is
  slow or rate-limited.
- Compute-unit limit and compute-unit price are client transaction settings,
  not executor instruction arguments. Simulate representative paths before
  changing their production defaults.

## Outcome record requirements

For every unique signed transaction, retain a redacted record containing:

- job/sequence identifier and signature;
- planned and actual broadcast timestamps;
- schedule delay, construction/signing duration, and RPC acknowledgement time;
- blockhash context slot and blockhash age at send time;
- route snapshot version and snapshot age;
- slot observed at broadcast, landed slot, and transaction index in the block;
- blockhash-context-to-landed and broadcast-observed-to-landed slot deltas;
- terminal state: `success`, `reverted`, or `expired`;
- normalized error class plus the original redacted RPC/transaction error;
- compute units consumed, total network fee, and priority-fee metadata when
  available.

An RPC acknowledgement error is not a terminal transaction result. Continue
monitoring the already-created signature until it lands or its blockhash
expires.

## Verification gates

Development should advance through these gates:

1. Rust unit tests for decoders, account derivations, wire formats, and state
   machines.
2. Deterministic fixture tests for all executor instruction modes and token
   compatibility branches.
3. Surfpool or an equivalent controlled mainnet-state clone for real PumpSwap
   and Meteora CPI regression, including both directions and best-direction
   behavior.
4. A small, explicitly authorized mainnet smoke test only after the earlier
   gates pass.

The regression matrix must include legacy SPL, supported Token-2022, Pump
cashback, one incomplete direction with the other still executable, both
directions incomplete, no profitable direction, profit rollback, v0 + ALT,
and sender outcomes for success/revert/expiry.

## Current non-goals and deferred work

- Unbounded/global amount optimization across accounts, pools, or tokens remains
  out of scope. The accepted dynamic path is bounded to one supplied route and
  the existing account-coverage budget.
- Jito bundle submission, durable nonce flows, and multi-machine rebroadcast
  are optional later transports, not prerequisites for the initial pipeline.
- A possible later split is a small fixed-amount on-chain-direction path over
  normal RPC/TPU and a separately measured larger-amount client-directed path
  that may use Jito. This is a design hypothesis, not an accepted production
  policy.
- Supporting arbitrary DEX programs, arbitrary Token-2022 extensions, or
  unvalidated transfer-hook accounts is out of scope.
- No document in this repository should disclose the private candidate scoring
  or opportunity-selection strategy.

## Current implementation status

The workspace now contains the first Searcher and Executor Client runtime:
Yellowstone account/transaction/slot ingestion, fail-closed RPC reconciliation,
protocol decoders, a compact cross-DEX universe, a Material Event burst trigger
detector, a separate non-durable Trigger Feed, a bounded snapshot-validated
event queue, the retained historical latest-candidate compatibility path,
loopback-first gRPC transport, pinned instruction and account construction, reusable-ALT v0
compilation, signing, absolute-cadence scheduling, bounded non-confirming
broadcast, and account-readiness checks.
Live sending remains disabled by default.

Executor Client supports an explicit amount-selection matrix. Fixed mode keeps
the historical instruction bytes and amount argument. Dynamic mode requires
best-direction execution and passes configured minimum/maximum WSOL bounds to
the pinned Program; Searcher never chooses the actual amount. The fixed and
dynamic instructions share the same account contract, v0/ALT transaction path,
burst scheduler, and independent Monitor lifecycle.

The independent Monitor is implemented for the default Material Event path,
including one burst projection and independently replayable attempts.
Searcher emits versioned public detection, concrete pool-route selection and
structured rejection telemetry; Searcher and Executor enqueue later lifecycle
events without waiting; a background worker delivers them over a private Unix
socket to a
single SQLite WAL writer. Pre-execution rows remain separate from execution
attempt summaries. The Monitor separately resolves submitted signatures
to landed, reverted, or expired states and exposes replay-oriented CLI queries.
It does not select opportunities, sign, broadcast, or retry transactions.
Automatic ATA preparation is available as a separately authorized Executor
Client control plane with a persistent, bounded target-account cache; it
remains disabled by default. The repository-owned, fail-closed Surfpool E2E
harness is implemented and its four real-protocol scenarios have executed
successfully against a currently viable public-state fixture and a hash-matched
Executor artifact. The same harness now also validates the default Material
Event boundary from deterministic normalized Swap observations through route
validation, Trigger Feed, deduplicated activation, two distinct burst attempts,
and local simulation. Live
Yellowstone transport remains a separate read-only acceptance boundary. Any
mainnet smoke test remains separately authorized.

ADR-025 accepts Yellowstone gRPC as the external real-time data plane while
retaining HTTP RPC for complete snapshots and bounded enrichment. The
provider-neutral runtime source and Yellowstone implementation now exist;
production candidate ranking requires Yellowstone transaction metadata because
standard WSS logs do not reliably contain Anchor self-CPI event payloads.
PublicNode capability probing confirmed the three
required streams, dynamic subscription replacement, and `from_slot` replay;
its standard health service is optional and unavailable. G2 is complete:
subscription-first recovery now narrows broad Meteora support coverage to a
snapshot-derived, versioned exact-account set, and bounded/coalesced dirty-mint
evaluation preserves unrelated ranked routes. Dependency-set changes fail
closed into a new recovery rather than publishing partial state. G3 is also
complete: a versioned public-state checkpoint enables bounded `from_slot`
replay only when the provider covers the full interval; incompatible, stale,
incomplete, or discontinuous recovery falls back to a fenced full snapshot.
ADR-066 adds runtime short-disconnect recovery: reuse the complete in-process
directory with consumer-fenced bounded replay when the provider covers the
entire interval; otherwise retain snapshot recovery. Recovery transactions cannot
activate bursts, and expired pending work is dropped before preparation/publication.
The compact disk checkpoint format remains unchanged and is not a full runtime
baseline. Actual production reconnect latency remains a read-only observation
gate, distinct from deterministic transport tests and provider capability probing.
G4 read-only operational parity is complete: deterministic tests, four
controlled Surfpool paths, Yellowstone cold start, bounded replay, checkpoint
persistence, capability probing, and account-state parity all passed. Searcher
now also maintains non-checkpointed rolling successful-swap metrics in a
separate bounded lane, waits for a real 60-second warm-up, incrementally updates
affected target mints, and keeps price/profit quoting in the Program. This is a
data-plane acceptance, not a security audit, profitability claim, or authority
to send a mainnet transaction. Detailed gates and evidence are in
`docs/yellowstone-migration.md`. No credential is stored in repository
artifacts.

Read-only revalidation on 2026-08-27 corrected an obsolete exact-size Pump
pool filter and exposed the cost of eagerly materializing every joined route.
ADR-036 now separates the complete compact relationship universe from a bounded
warm execution set. Token owners, complete Pump/Meteora state, reserve balances,
and `BinArray`/bitmap coverage are loaded asynchronously only for warm routes;
checkpoint schema 6 persists only the compact directory (including Meteora
target-token X/Y orientation and bin step) and Pump global state.
A Meteora pool whose two reserve balances are zero is excluded at pool scope,
without excluding another viable pool for the same Token. Deterministic local
tests, strict linting, subsequent read-only Yellowstone observations, bounded
on-demand materialization, and the Material Event to Trigger Feed simulation
boundary cover this architecture. This is not permission to weaken account
coverage or publish partially materialized state.

The default Material Event runtime now separates bounded event-detector state
from the retained historical candidate statistics. It keeps successful-event
deduplication. Pump reconstructs the current Swap's pre/post effective reserve
prices from its event-carried reserve transition; Meteora uses the current
Swap's emitted start/end bin range and Pair bin step,
and prefers `Swap2Evt` over duplicate legacy `Swap` output from the same invocation,
but does not require an opposite-venue trade or use cross-venue trade freshness,
notional or observed-gap admission. It also does not allocate the
10-second/60-second activity and Opportunity windows, wait for rolling warm-up,
rank a Warm Set, or use Candidate Feed state to activate a burst. Candidate
Feed is reused only as a bounded latest-state execution-context revision plane
for recently triggered routes. The event's triggering
venue pool remains fixed. For a Pump-triggered event, the bounded materializer
first checks the compatible Meteora Pair and reserve accounts, excludes only
reserve-ineligible pools, then selects one eligible pool before loading its execution support
accounts. A Meteora-triggered event remains fixed to its exact pair. Current
account relationships, fee state and complete account coverage must pass before
a Trigger may be published.
Executor rejects stale activations, owns one active burst plus one pending
candidate, schedules the first attempt immediately, and uses absolute intervals
without waiting for confirmation. Pending replacement and preemption use only
price movement plus a configured margin; every attempted send has a distinct
nonce, message, signature, and Monitor identity.
Searcher keeps recently triggered route contexts warm for a bounded lease and
publishes newer complete snapshots without fabricating another Material Event.
Executor atomically applies only newer revisions for its active Token; this does
not restart the burst or alter already built transactions. Known-expired or
quote-incomplete context pauses individual send ticks until refreshed.

## Active handoff milestone: physical-server acceptance

The three same-host systemd units and commented deployment/management scripts
are checked in. Their offline fixture verifies start/status/stop ordering and
prevents Executor startup when Searcher Feed readiness fails. They have not yet
completed a real systemd Linux deployment acceptance.

The next milestone is therefore a send-disabled physical-server deployment:
build locked release binaries, install the three services, verify Monitor
socket readiness, verify Searcher loopback gRPC readiness, confirm Executor
stability, and observe the services for at least two minutes. Simulation,
server reboot, ATA creation, and live mainnet sending are later, separately
authorized gates. The exact remote-Codex procedure is in
`docs/remote-deployment-handoff.md`.

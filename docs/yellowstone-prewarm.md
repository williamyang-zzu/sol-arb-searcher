# Bounded Yellowstone execution-account prewarm

## Scope and rollout

The primary Yellowstone stream retains its sliced directory, successful-Swap,
slot, recovery and source-health responsibilities. Optional
`SEARCHER_PREWARM_ENABLED=true` opens a second long-lived processed account/slot
stream against the same configured `SEARCHER_GRPC_URL` and authorization.
Defaults remain disabled pending real-provider acceptance. No Executor, wallet,
account preparation, signing or sending is started by this feature.

Local route preparation uses the same Materializer checks as ordinary RPC.
An immutable `LocalView` has no RPC handle: a missing key returns Unknown and
cannot silently become a missing PDA or select a different cached pool. A known
absent PDA is represented explicitly. Existing fee, relationship, directional
output-presence and finite coverage checks remain. Positive output presence is
not a quote, complete-fill guarantee or proof of profit.

Only a bounded execution subset of the compact Pump/WSOL–Meteora/WSOL mint
intersection is hydrated. Recent ordinary successful swaps supply preparation
hints; current pending/context scopes receive retention pins. This changes
resource placement, not Material Event criteria or route selection. The full
set of Pair/reserve inputs needed by the existing selector must be available;
support payloads are discovered through that selector's ordinary bounded
preferred/fallback validation. Shared accounts are subscribed once.

## Subscription lifecycle and proof

`Subscribe` is called once per connection. Account-set changes send a complete
replacement request through the retained request sink, coalesced at the
configured interval. No membership-driven cancellation/reconnect is allowed.
Slot filters, commitment and no-slicing settings accompany every replacement.
An empty account set omits account filters instead of matching the whole market.

Filter names include a local generation. A matching `SlotProcessed` response
is the installation witness for that generation; sink send completion and Pong
are not installation acknowledgements. At most one generation awaits this
witness. Older labelled responses for retained accounts remain consumable while
a replacement installs; added/re-added accounts have no readiness until their
own activation and complete baseline. Service semantics and quotas remain a
real-provider gate; unsupported/missing label evidence cannot authorize READY.
`SlotCompleted` only reports all shreds received and is deliberately ignored
for these account proofs; accounts can still change before execution completes.

Installation evidence is per retained key: a pending replacement for unrelated
keys does not revoke previously installed members or block their baseline work.
Removed/re-added members have no inherited witness. Background baseline work
selects the least recently attempted eligible cohort, preventing a failing
cohort from monopolizing the bounded worker within its scheduling tier. Current
pins, recent events and established recovery lead ordinary work. Within a tier,
a cohort that has loaded a valid baseline continues its discovered dependencies
before unrelated first reads. A failed first read gets no continuation priority;
unchanged backoff and finite deadlines bound unsuccessful work. The hint resets
on connection loss/account eviction and never grants READY. This prevents a
wide first-read queue from consuming a cohort's preparation residence before
its second or third dependency read can run.

The account and Completed-slot messages use the same bounded FIFO and one
consumer. The primary stream's slot watch cannot certify this account view.
True transport failures clear usable state, use bounded exponential backoff
and restore the latest full subscription. Membership changes never reset the
primary stream's recovery cursor. This first implementation repairs the small
prewarm set with fresh baselines after reconnect; account-stream Replay is a
future optimization, not a claimed capability.

## Baselines, versions and local use

After installation, background `getMultipleAccounts` uses **confirmed** state
and `minContextSlot` at the installation boundary. Each cohort fits one request
(up to 100 keys), so it never combines unrelated RPC batch contexts. Complete
accounts, owner, explicit absence and actual context slots are retained.
The immutable confirmed baseline avoids ambiguous same-slot stitching of a
processed RPC response with Geyser writes. Requests use `SEARCHER_RPC_URL`,
never the directory snapshot endpoint or Sender. The prewarm response body is
capped at 4 MiB and each decoded account at 16 KiB.

Buffered account writes are ordered by slot/write_version and applied above
that baseline; a consumed `SlotProcessed` fence certifies the common view. An
unchanged account keeps its actual last-write slot even when the common context
advances. Future writes cannot leak into an earlier completed view. Conflicts,
unexplained late writes, dead slots, overflow or missing state fail closed.
Views and asynchronous results retain an epoch; disconnected/stalled epochs
cannot publish through an old result or cached route. Main source health,
activation age, candidate TTL and Executor readiness remain independent gates.

Executed-event admission requires a complete view at/after that event's slot,
within the main head lag and age limits. The local path does not chase the
moving global RPC minimum. With prewarm enabled, executed-event preparation
uses only the local view: missing/unknown/stale state skips that event permanently,
without direct RPC fallback or retry after background RPC repair. Background
work prepares later independent events. Disabling prewarm retains legacy RPC
preparation. This supersedes the event-time fallback in ADR-080 through ADR-084.
An event is still checked independently: earlier READY or an older cached
route cannot bypass its directional window and coverage checks.

A complete, coherent account view may be used for the current check even if the
background route validation never reached READY. The same Materializer runs
again on current bytes; success and known failure are both local results.
Historical failure labels cannot reject a new event. Missing dependencies remain
Unknown, schedule background repair only, and skip this event. Each required key
must have obtained its first baseline in its uninterrupted retained epoch before
the signal's actual local receipt instant. Removal/re-addition and state repair
clear that witness; refresh/compaction do not manufacture earlier acquisition.
Thus newly fetched state cannot indirectly rescue an already received cold event.
Both positive and negative results carry epoch/context/age proof, rechecked by
the result consumer. Invalidated proof skips the associated event. No token ban,
long cooldown, extension or interruption of an already active context is added.

Dependencies discovered after Pair movement are added through the existing
stream and repaired in the background. Previous bytes are not silently
relabeled complete for the new dependency set. Dependency keys are bounded;
coverage or resource-budget exhaustion cannot be hidden by truncating arrays.

## New discoveries

The initial snapshot/checkpoint directory is captured before live recovery
updates, once per process. Online discoveries continue to enter the directory
and receive preparation hints. Their creation/first unprepared events cannot
activate; they are discarded rather than replayed after warming. A later
independent event must follow a prior readiness boundary at an earlier slot.
First successful readiness records a bounded process-local maturity boundary.
A later cache outage does not turn that pool back into a newly created pool:
subsequent independent events still require qualified local state when prewarm
is enabled; maturity alone does not authorize a cold event. At most 4,096 such
lightweight boundaries are retained; eviction conservatively requires warming
again. Observed account deletion removes its old eligibility.
Final selected Pump and Meteora pools are checked as well as the triggering
pool, so an old pool cannot implicitly route through an unready new pool.

This is readiness-based admission, not a permanent token blacklist, pool-age
threshold or cooldown. First discovery cannot prove an account's creation age;
unknown online discoveries are handled conservatively. Compatibility RPC paths
do not exempt such a discovery from the new-pool gate.

## Operational bounds and telemetry

Defaults (operational, not trading policy): 64 retained scopes, 512 unique
subscribed keys, 64 MiB stored account bytes, no READY idle expiry, filter updates
no faster than 2s, one background cohort request in flight and request starts
at least 500ms apart. Hard ranges are validated. The 64 MiB setting bounds stored
payloads, not total process RSS: queues, temporary immutable views, decoding and
other Searcher state consume additional memory. Account versions and the 256
message transport FIFO are bounded. SDK request sending is owned by one task;
only one filter generation and one heartbeat await evidence.

An admitted ordinary scope has a minimum residence of 30 seconds, capped by
the configured unready timeout. This gives installation and bounded baseline
repair time to progress under a stream of unrelated hints; it does not delay
events or change trading admission. Pending/active pinned scopes outrank this
ordinary preparation lease and may replace unpinned scopes immediately. All
route/account/byte bounds still apply, and no unbounded waiting list is created.
After pending/active pins end, their scopes retain priority over ordinary hints
for the separate recent-retention interval (default 120s). This recent-event lease is
independent of whether a Feed subscriber received the trigger; it grants no
publication, replay or trading authority. New pending/active work still outranks it.

`SEARCHER_PREWARM_READY_IDLE_MS=0` disables only READY idle expiration;
capacity eviction and all state/freshness checks remain. A positive value must
be 5,000–600,000 ms. `SEARCHER_PREWARM_UNREADY_TIMEOUT_MS` defaults to 120,000 ms
and is a finite preparation deadline, not an activity-refreshed idle lease.
Losing READY starts a new recovery deadline; repeated hints/errors do not reset
that deadline. Current pins remain protected; unpinned unfinished/failed tasks
expire when it elapses. `SEARCHER_PREWARM_RECENT_RETENTION_MS` separately defaults
to 120,000 ms and remains finite. Both finite timers accept 5,000–600,000 ms.
The deprecated `SEARCHER_PREWARM_IDLE_MS` remains a finite fallback for unspecified
timers, including READY expiry for compatibility; new explicit settings take
precedence. Legacy zero remains invalid. Operators must explicitly select the
new READY setting when retaining an old private configuration; never edit or
inspect private configuration as part of acceptance.

Account admission fits complete dependency sets into the deduplicated budget:
current pins, recent-event scopes, already admitted established cohorts, cold
admitted scopes within their minimum residence, then ordinary scopes by recent
use. Established means previously successful in the current retained instance;
it grants retention priority only, never readiness. Dependency recovery keeps
that priority within the finite unready timeout. Already admitted protected scopes
precede a new request at the same protected tier. An individually over-budget
scope is deferred and cannot be READY, while later smaller/shared sets can still
fit and the valid subscription replacement proceeds. Dependency growth may evict
lower-priority account cohorts; it never truncates a cohort or stalls the whole
filter update. Metadata stays within the 64-scope bound. Account-admitted does
not mean installed or READY; all generation/baseline/FIFO proofs still apply.
Scope-count eviction likewise releases unfinished ordinary work before
established scopes within the same protection tier. Higher-priority work can
still evict established accounts; full budgets are not expanded automatically.
When cold residence protects all unfinished victims, a new ordinary hint is
deferred rather than forcing an established eviction. An all-established set
still permits capacity LRU replacement; current pins retain preemption.
An intact confirmed baseline ahead of consumed execution waits for the stream;
it does not cause repeated baseline RPC reads just because a view is not ready.

Event reads require READY sources in the same mint/Pump family, rather than
accepting a recipe containing only its initial Pair/Pump/mint keys. Certified
bytes may be shared between Pump-anchored and exact Meteora scopes when they
cover the request's own candidate set. The immutable projected cohort stays
within 100 keys and the existing selector runs on the current request; cached
pool choices are never substituted. Activity metadata changes keep dependencies,
while actual Pair membership changes revoke recipe readiness and repair state.
Prefer one qualified source that already covers the request; combine only
relevant sources when needed. Unrelated sibling scopes must not push a complete
small request over the 100-key view limit as the retained scope count grows.

If such a complete cohort is healthy but has not yet crossed an executed event's
slot, the asynchronous preparation task may wait at most 500 ms, also capped by
the existing activation-age budget. It does not hold the RPC semaphore or block
ingestion. Epoch loss aborts; stale/cold/incomplete views do not wait. Timeout
skips the current event without RPC fallback. Existing event expiration and
publication checks still apply and are never extended. Shred predictions never use this wait.

Searcher emits independent periodic `prewarm diagnostics`: local view selections,
successful/rejected local checks, misses by transport/scope/coverage/staleness/
dependencies, local deferrals/known failures, cohort reads/failures, repairs, new-pool
skips, resource rejection, retained keys/bytes and consumed slot. Counters cover
this process and are not a substitute for transport logs. Reconnect logs classify
rate limits, protocol response, queue and continuity failures without provider
URLs or raw response bodies. `warm route materialized` identifies `prewarm` or
`rpc` origin. Monitor remains best effort and outside the critical path. Normalized rejection
labels must satisfy its existing lowercase/digit/hyphen contract; failed emission
is not proof that the corresponding local decision did not occur.
Repair telemetry distinguishes initial connection, transport gap, primary
authority gap, behind-fence writes, conflicting versions, version capacity and
byte capacity. A rejected write records only its slot/fence/generation and
whether a baseline was loaded; account identifiers and provider text are omitted.
Local rejection counters distinguish missing state, liquidity rejection and
other validation failures. Missing dependencies feed only bounded background
repair. Every preparation attempt records local/RPC origin, success/failure
category, preparation policy, whether a local check actually ran, actual local
context, whether it checked a trigger, and job latency (including any catchup
wait). Local view misses must not be counted as completed local checks. Legacy
fallback telemetry is retained but enabled executed preparation cannot use it.
Shared-view selections and catchup waits/successes/timeouts are separate.
Scope-capacity evictions, READY idle expiration, unready timeout, account-budget
deferrals/evictions, admitted/blocked scope counts and oldest READY idle age are
separate diagnostics. Account deferral counts blocked transitions, not every
maintenance tick; repeated hints are not distinct opportunities.

`prewarm readiness detail` separates typed local miss totals, the current
retained scopes' unavailable-state reasons and their last validation failures.
In particular, complete state can fail an ordinary liquidity check; this is
different from an account transport outage. Preparation attempt logs include
the existing checked Trigger identity, miss reason and an address-free snapshot
of the exact scope before selection/catchup. This enables distinct-event and
retry counts without inferring identity from nearby timestamps. Shared views
may serve an exact scope that is absent; that exact-scope snapshot is diagnostic
only. `prepared_before` describes the current retained instance, not all history.
A bounded 256-entry retirement history distinguishes recent capacity eviction
and timeout from absence; older unknown history is never reported as proven
never-prewarmed. A readmitted scope retains its known retirement cause only for
diagnostics. Neither history nor prior success can authorize an invalid view.

## Shred boundary

ADR-088 adds bounded immutable prior-slot views before execution-cache compaction,
using this same full-account stream. Executed views still require at/after-event
coverage; predictions require strictly earlier context sealed before Entry
receipt. The latest compacting execution view is never substituted for historical
state. Extra pricing dependencies are separately admitted within remaining
account capacity; history shares the byte limit and yields first under pressure.
See [Shred history](shred-history-prewarm.md) for exact proofs and bounds.
Predicted estimation and materialization are local-only; background RPC repair
serves later independent events. Signal mode selection grants no sending authority.

## Acceptance

Deterministic tests must cover full-filter replacement without extra Subscribe
RPCs, true disconnect restoration, installation/READY separation, preserved
members, explicit absent accounts, slot/write ordering, stale/overflow/dead
state, new discovery non-retroactivity, shared checks and fixed bounded resources.
Loopback RPC/Geyser integration must prove baseline acquisition, no intact-state
RPC polling, local preparation and fail-closed recovery. Strict local-only
regressions additionally cover cold-event non-rescue after baseline acquisition,
a later independent event using gRPC ahead of RPC, current negative checks on a
never-READY cohort, changing that negative with current bytes, acquisition witness
reset/retention and positive/negative asynchronous proof expiry. Verify permanent
per-ID skip without rejecting later work or introducing cooldowns. Re-run real-process
`runtime_recovery` and workspace regressions with locked dependencies.

After local gates, real acceptance remains send-disabled Monitor + Searcher:
verify two-stream capability/quota, generation witness, actual full payloads,
cache coverage, local success and miss reasons, RPC load, reconnect/429/protocol
response counters, resources and detection-to-publication latency. Start a
10-minute effective window only after primary synchronization, source freshness
and prewarm readiness. No actual hit means local hot-path acceptance is still
open. Simulation requires explicit no-send AND no-ATA settings; real Smoke and
LocalShred are separate later authorizations.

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
cohort from monopolizing the bounded worker.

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
moving global RPC minimum. A missing/behind view retains the bounded ordinary
RPC fallback for existing pools, with existing retry/expiry protections.
An event is still checked independently: earlier READY or an older cached
route cannot bypass its directional window and coverage checks.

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
subsequent independent events may use ordinary fallback. At most 4,096 such
lightweight boundaries are retained; eviction conservatively requires warming
again. Observed account deletion removes its old eligibility.
Final selected Pump and Meteora pools are checked as well as the triggering
pool, so an old pool cannot implicitly route through an unready new pool.

This is readiness-based admission, not a permanent token blacklist, pool-age
threshold or cooldown. First discovery cannot prove an account's creation age;
unknown online discoveries are handled conservatively. RPC fallback does not
exempt such a discovery from the new-pool gate.

## Operational bounds and telemetry

Defaults (operational, not trading policy): 16 retained scopes, 512 unique
subscribed keys, 64 MiB stored account bytes, 120s idle retention, filter updates
no faster than 2s, one background cohort request in flight and request starts
at least 500ms apart. Hard ranges are validated. The 64 MiB setting bounds stored
payloads, not total process RSS: queues, temporary immutable views, decoding and
other Searcher state consume additional memory. Account versions and the 256
message transport FIFO are bounded. SDK request sending is owned by one task;
only one filter generation and one heartbeat await evidence.

An admitted ordinary scope has a minimum residence of 30 seconds, capped by
the configured idle retention. This gives installation and bounded baseline
repair time to progress under a stream of unrelated hints; it does not delay
events or change trading admission. Pending/active pinned scopes outrank this
ordinary preparation lease and may replace unpinned scopes immediately. All
route/account/byte bounds still apply, and no unbounded waiting list is created.
After pending/active pins end, their scopes retain priority over ordinary hints
for at most the existing idle-retention interval. This recent-event lease is
independent of whether a Feed subscriber received the trigger; it grants no
publication, replay or trading authority. New pending/active work still outranks it.

Event reads require READY sources in the same mint/Pump family, rather than
accepting a recipe containing only its initial Pair/Pump/mint keys. Certified
bytes may be shared between Pump-anchored and exact Meteora scopes when they
cover the request's own candidate set. The immutable projected cohort stays
within 100 keys and the existing selector runs on the current request; cached
pool choices are never substituted. Activity metadata changes keep dependencies,
while actual Pair membership changes revoke recipe readiness and repair state.

If such a complete cohort is healthy but has not yet crossed an executed event's
slot, the asynchronous preparation task may wait at most 500 ms, also capped by
the existing activation-age budget. It does not hold the RPC semaphore or block
ingestion. Epoch loss aborts; stale/cold/incomplete views do not wait. Timeout
retains ordinary bounded RPC fallback. Existing event expiration and publication
checks still apply and are never extended. Shred predictions never use this wait.

Searcher emits independent periodic `prewarm diagnostics`: local view selections,
successful/rejected local checks, misses by transport/scope/coverage/staleness/
dependencies, ordinary fallback count, cohort reads/failures, repairs, new-pool
skips, resource rejection, retained keys/bytes and consumed slot. Counters cover
this process and are not a substitute for transport logs. Reconnect logs classify
rate limits, protocol response, queue and continuity failures without provider
URLs or raw response bodies. `warm route materialized` identifies `prewarm` or
`rpc` origin. Monitor remains best effort and outside the critical path.
Repair telemetry distinguishes initial connection, transport gap, primary
authority gap, behind-fence writes, conflicting versions, version capacity and
byte capacity. A rejected write records only its slot/fence/generation and
whether a baseline was loaded; account identifiers and provider text are omitted.
Local rejection counters distinguish missing state, liquidity rejection and
other validation failures. Missing dependencies feed only bounded background
repair. Every preparation attempt records local/RPC origin, success/failure
category, whether it checked a trigger, and job latency (including any catchup
wait). Shared-view selections and catchup waits/successes/timeouts are separate.

## Shred boundary

This milestone prioritizes Yellowstone executed events. Shred retains its
existing independently bounded RPC cohorts, strict pre-target baseline, age,
Unknown/fallback and dedup/target-failure semantics. Predicted materialization
cannot use the new post-execution local view. The compacting prewarm cache is
not a historical Shred bank. Reusing it for prior-slot prediction requires a
separately tested immutable historical-view design; real LocalShred acceptance
is deferred. Signal mode selection does not grant sending authority.

## Acceptance

Deterministic tests must cover full-filter replacement without extra Subscribe
RPCs, true disconnect restoration, installation/READY separation, preserved
members, explicit absent accounts, slot/write ordering, stale/overflow/dead
state, new discovery non-retroactivity, shared checks and fixed bounded resources.
Loopback RPC/Geyser integration must prove baseline acquisition, no intact-state
RPC polling, local preparation and fail-closed recovery. Re-run real-process
`runtime_recovery` and workspace regressions with locked dependencies.

After local gates, real acceptance remains send-disabled Monitor + Searcher:
verify two-stream capability/quota, generation witness, actual full payloads,
cache coverage, local success and miss reasons, RPC load, reconnect/429/protocol
response counters, resources and detection-to-publication latency. Start a
10-minute effective window only after primary synchronization, source freshness
and prewarm readiness. No actual hit means local hot-path acceptance is still
open. Simulation requires explicit no-send AND no-ATA settings; real Smoke and
LocalShred are separate later authorizations.

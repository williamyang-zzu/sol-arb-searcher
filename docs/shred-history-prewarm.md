# Bounded pre-target account views

ADR-088 replaces event-time Shred cohort reads with immutable local historical
views. It does not add v1/CPI support, a local SVM, cross-pool profit quotes,
wallet preparation, or permission to send. Yellowstone remains authoritative.

## Lifecycle and ownership

Shred modes require `SEARCHER_PREWARM_ENABLED=true`. They reuse the existing
second long-lived full-account stream against `SEARCHER_GRPC_URL`; there is no
third stream and no membership-driven reconnect. Ordinary swap hints and pinned
execution scopes retain their previous selection and retention rules. Pricing
dependencies are prepared only inside those retained scopes, not the full market.

Fixed ordinary-swap pricing seeds belong to the retained scope independently of
per-pool Entry hints. Refreshing a fixed seed cannot remove current dynamic bins;
replacing one pool's dynamic hints cannot remove fixed mint/config dependencies
or another pool's hints. Their deduplicated union still uses the same whole-set
admission and per-scope100-key guard. This separation corrects an accidental
replacement boundary; it does not reserve extra account capacity.

The execution and prediction dependency sets have separate purposes. Original
execution cohorts get the existing account budget first. Additional prediction
sets are admitted whole only into remaining capacity; deferred pricing keys do
not revoke execution readiness. Pump pricing keys are derived by the protocol
adapter from the parsed pool and pinned PDAs; DLMM mint keys and supported intent
dependencies are added through the same bounded background plane. Per-pool hints
replace the previous dependency set instead of indefinitely accumulating old bins.

ADR-090 keeps the existing retained-scope priority for extra pricing admission
after every execution cohort has had its first claim. Whole-cohort admission
does not imply READY. Periodic budget diagnostics distinguish execution and
combined key demand, actual subscription count and historical reference capacity.
The latter counts per-view members, not distinct accounts across all views.
Diagnostic resource overrides are not runtime defaults or proof of completeness.

Original prediction selection can retain at most eight missing public keys with
its eligible prior context/version and current gaps. Missing eligible context
stays Unknown; later repaired state cannot reconstruct or rescue that event.
These traces are bounded and best effort, while atomic miss counters remain
independent. See shred-cohort-wallet-repair-2026-11-11.md for current evidence.

Full confirmed RPC baselines still use `SEARCHER_RPC_URL` in the existing
background worker, after subscription installation. Added keys require their own
baseline and execution progress; a successful filter send is not READY. Normal
healthy writes do not cause polling RPC. Primary continuity loss, full-stream
failure, conflicting/late writes and version gaps invalidate historical proofs.
Reconnect requires fresh baseline repair before reuse. The primary replay cursor
and the prediction cache are not interchangeable.

ADR-089 retains one final payload per account/slot (highest write version), up to
128 unconsumed slots, with up to4096 SHA-256 write fingerprints per account for
duplicate/conflict checks. Fingerprints charge48 bytes each to the existing byte
budget. Unknown-key pressure discards only uncertified writes and raises its
mandatory RPC baseline floor through every discarded slot; it does not reset
other ready keys or certify the cold key. Older in-flight snapshots reject and
pre-repair events remain cold. Established-state exhaustion stays fail closed.

At each consumed SlotProcessed FIFO fence, seal eligible keys before execution
cache compaction. SlotCompleted is not execution completion. A view records
common context, monotonically increasing version, local seal instant and per-key
membership/acquisition witnesses. Preserve each account's actual last-write
slot/write version. Unchanged accounts share immutable data across slot views;
a later write never rewrites a previously sealed account. Context coverage is not
an invented account write. An initial confirmed baseline has its actual RPC
context witness; no unavailable historical write provenance is fabricated.

## Event path

An Entry retains its original local ingress instant through parsing and queues.
For a supported intent, select the newest complete view satisfying all of:

- View context strictly earlier than target slot; same-slot ordering is unknown.
- View sealed no later than original Entry ingress, not just before estimation.
- Current retained membership, baseline acquisition and connection epoch match.
- Existing state seal-age, main source age and slot-lag limits hold.
- Every pricing dependency is represented with complete bytes or explicit absence;
  known missing mandatory state still rejects estimation.

There is no awaited cohort read, subscription install or catch-up on this path.
An unavailable view skips this prediction; dependency repair serves later
independent events, never replays this cold event. Executed fallback retains its
existing independent eligibility and dedup/target-failure rules. Cold/new pools
continue entering the directory; their first unprepared event cannot activate.

The estimator has no RPC reader. Its immutable projection permits account
last-write slots below the common view context but rejects future writes. The
selected view's version and real context remain in existing predicted evidence.
The main consumer revalidates the version before accepting a signal. Shadow
only compares; Early is still separately gated and is not live-send authority.

Predicted route materialization uses that exact historical version through a
local AccountReader and the existing selector, relationship, coverage and
liquidity checks. It cannot substitute a newer post-target execution view or an
ordinary cached route. Unknown keys schedule background preparation only; current
materialization fails locally. An asynchronous result retains an epoch/age proof.
Ordinary executed materialization keeps ADR-085 behavior. A prediction can be
observable while its full route is unavailable; estimate readiness is not Trigger
or client readiness. Chain Program quotes/profit checks remain final authority.

## ALT preparation

Runtime parsing uses a separate bounded asynchronous ALT cache: at most128
tables,32 hint batches,8 table keys per transaction,8248 bytes per table and30s
residence. One background RPC job at a time, request starts at least500ms apart,
5s per-key retry spacing and1s job timeout. Attempts are bounded to128 keys.
All reads use `SEARCHER_RPC_URL`, no public endpoint fallback. These controls
are query work, not Sender pacing. An ALT loaded after Entry ingress cannot
rescue that event. Missing, invalid, extended-at-target or deactivated tables
remain Unknown. Legacy needs no ALT read. No unbounded per-event task spawning.
Direct-target identities are reserved before cold lookup/extraction exits, so a
repeated Entry cannot retry its original event after ALT repair. The existing
8192-identity budget remains. On eviction, a conservative retired-slot floor
rejects older/same-slot prediction work rather than pretending its first receipt
is known; executed fallback and unrelated active work are unaffected.

## Bounds and telemetry

No new environment variable is introduced. `SEARCHER_SHRED_ACCOUNT_CACHE_CAPACITY`
(default512,range16..4096) now limits the combined number of account-version
references, including explicit absences, across at most4 distinct slot views.
It is not a token count; with512 keys per view the budget can retain only1 view,
so four versions are an upper bound, not guaranteed coverage. Older whole views
are evicted to fit. A single snapshot larger than this budget is not sealed,
never truncated; coordinate this bound with actual complete subscribed keys when
raising `SEARCHER_PREWARM_MAX_ACCOUNTS`. Unavailable pre-target history stays Unknown.

Stored historical payload bytes are conservatively added to the existing
`SEARCHER_PREWARM_MAX_BYTES` budget (shared payloads can be counted more than
once). History is evicted before byte pressure repairs the execution plane.
This does not bound total process RSS or transient local projections. Default
Yellowstone mode allocates no history and retains the existing stream layout.

`SEARCHER_SHRED_STATE_MAX_AGE_MS` (default2000ms) bounds seal age, not time since
an arbitrary cache read. Existing source freshness can be stricter. Queue, event
age, send cadence, amounts, fees, ABI/IDL and Monitor/Trigger schemas are unchanged.
All changed `.env.example` comments describe these semantics.

`shred local state counters` contains independent atomic hit/miss totals, typed
history miss totals and background ALT job outcomes. They do not depend on the
lossy per-signature trace mutex. `shred history diagnostics` reports depth,
account-version references, capacity, conservative bytes, evictions and latest
context. Per-signature traces and timing histograms remain best effort; missing
steps are Unknown and do not override atomic totals or transport loss logs.
Receipt-based Monitor `shred_lead_ms` still differs from prediction-ready lead.

Dependency misses additionally classify outside-retained scopes, execution or
prediction account admission, installation, missing/ahead baseline and historical
coverage. This is a best-effort second local inspection after rejection, not an
atomic snapshot of its original cause; contention has its own bucket. Independent
impact-stage totals identify where the existing protocol estimator rejected a
view (pool/relationships/mint/vault/config/bitmap/bin/quote). A stage is not a
full root cause, and the original Unsupported/State/Arithmetic/Coverage error
semantics remain unchanged. Neither diagnostic authorizes repair of that event.

Stage/error-class matrix counters preserve the exact rejection class even when
signature traces lose an update. Unsubscribed pricing diagnostics additionally
separate an unretained hint set, whole-set account budget and pending plan work;
these are still secondary observations rather than atomic causal snapshots.

With SEARCHER_SHRED_DIAGNOSTICS_ENABLED, a separate nonblocking comparison cache
joins supported estimates, including below-materiality swaps, to executed movement
by signature/slot/pool. It retains at most8192 records for5s and128 pending exports.
It reports estimate/execution observations, matched counterpart records, expiry,
eviction, contention and export drops. Matching with unknown executed movement is
not numerical parity. Original ingress and post-estimate local Instant timestamps
produce signed receipt and estimate-ready leads; neither is Trigger/client
readiness or landing time. Prior-slot state can differ from actual pre-invocation
state, so numerical differences require attribution rather than invented tolerance.
This instrumentation never changes policy, emits a Trigger or requests RPC. Major
prediction/confirmation and real client readiness gates remain independent.

A prior-slot view is not the exact pre-invocation state: earlier transactions in
that target slot are not locally replayed. The pinned Entry feed supplies slot,
not a proof that a future executed bank shares the baseline fork. Known dead or
conflicting state invalidates the epoch; identity/numeric/execution comparison
remains necessary and no prediction is promoted to successful execution.

## Verification gates

Generated and loopback tests cover immutable prior bytes, real last-write slots,
same-slot/future/after-ingress rejection, missing/removed/re-added keys, epoch
repair, capacity and shared payloads, byte-pressure isolation, prewarm-only
prediction through real Entry workers without event-time RPC, and a true gRPC
stream gap. Existing primary recovery and subscription lifecycle tests remain.
A local reader cannot issue RPC by construction. Offline tests cannot prove
PublicNode semantics or production coverage.

After format/strict Clippy, locked workspace regression and all3 Release builds,
run only Monitor→Searcher in read-only Shadow for10 effective minutes after
Synced/source-ready stability and a real historical view. Report same-signature
coverage, useful prediction-ready lead, exact local counters, numerical error,
queue/cache/RPC/provider/resource evidence and cold/recovery behavior. No automatic
extension for samples. Unknown matches and unavailable metrics are not zeros.
True provider reconnect/failed-target revocation and full Trigger/client readiness
remain separate gates unless actually exercised; simulation and live funds each
require their established authorization boundaries.


## Real-provider checkpoint — 2026-11-10

Read-only final run `shred-history-shadow-10m-20261110T154231Z-0f2444`, under
`/root/mev/arb-runtime/runs/`:23:45:36.902–23:55:37.288 Asia/Shanghai,600.4s.
Source/binary hashes unchanged, no Executor/Feed subscriber/funds. Same64 scopes,
512 subscribed keys/512 historical references/64MiB payload budget. Owned
Searcher/Monitor stopped; manual proxy left running. Full result in work-status.md
and the run's report.md/pipeline-analysis.json/signature-traces.json/verification/.

Real view selection180 hits/789 misses (18.58% after earlier gates), including
772 missing-dependency misses. Impact Unknown129, with sampled stages mostly
impact-state; a local read hit is not numerical prediction success. Some supported
ordinary intents completed estimation below materiality. No material prediction
matched, so usable material lead and numeric parity remain Unknown. Independent
local counters worked despite41724 lossy trace-lock misses. Four slot views are
an upper bound; observed1–4 and at most511 retained key-version references.

44249 batches decoded with0 rejection; v1 remains skipped. Exact window raw-full
logs0,intent rejection24 (periodic aggregate26 uses earlier boundaries). No
observed disconnect,visible429 or frame/compression error; background ALT671 jobs,
669ok/2failed-or-timeout. Execution prewarm still has independent minimum-slot
background failures and0 event RPC fallback. All three source freshness gates
remain:1018ms head-unavailable,1082ms consumer-stalled,368ms consumer-slot-lag.
Five-second source samples121/121Ready missed these short gaps; not continuous
availability proof. Raw receipt P95 has a seconds-scale tail in unsupported cases
and is not an actionable advantage; delivery-delay cause remains unlocalized.

Offline workspace489 pass/3 external ignored,then final affected Searcher272
pass and extra identity-cap assertion; strict Clippy/format and locked3-Release
build pass. A first cold startup was aborted before its effective window to fix
cold ALT replay; its separate directory is preserved and not counted as acceptance.
Local path observed; dependency coverage,impact rejection attribution,real business
parity and Early/Trigger/client gates remain open. Do not expand budgets, change
support policy or weaken freshness to manufacture a positive result.

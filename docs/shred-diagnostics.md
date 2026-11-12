# Bounded Shred pipeline diagnostics

This is observational evidence, never a signal, account proof, or permission to
send. Enable `SEARCHER_SHRED_DIAGNOSTICS_ENABLED=true` for a bounded read-only
`shred-shadow` run after offline regression. Default false; Yellowstone mode
creates no diagnostic worker/cache. No additional subscription/RPC, retry, queue
capacity, eligibility, baseline freshness or execution policy is introduced.
The actual .env remains private; the program logs only public runtime limits.

## Evidence and bounds

`shred pipeline diagnostics` logs cumulative counters and fixed upper-bound
microsecond histogram buckets for raw queue wait, complete batch decode, batch
parser wall time (including ALT waits), wire trace recording, ALT resolution/RPC,
intent/command/signal queue waits, cohort RPC and impact estimation. Bucket
quantiles are bounds, not exact percentile samples. Cancelled RPC timers include
time until cancellation. Counters and durations are best-effort observations:
try-lock contention can lose either side independently, so started minus
completed is not an exact count of unfinished calls and can even be negative.
ALT hits/misses count lookup-table references; RPC counters count reconciler
invocations, not guaranteed physical HTTP requests. Periodic and event-driven cohort RPC share cumulative totals; per-event
traces identify event-driven refresh waits. Counters at different gates do not
share a denominator. Missing metrics remain Unknown, never invented zeros.

Only existing public executed Material Events cause per-signature exports.
`shred signature trace` has signature+slot, version, known stages, microsecond
offsets, at most two actual cohort slots, and optional evidence of raw queue
loss in the same slot. It contains no thresholds, amounts, RPC URLs or error
bodies. Keep operational logs private. Join to Monitor's public signature+slot
and keep each material event/pool identity from Monitor separately.
Later evidence emits a revised snapshot; the latest snapshot for that key is
used. Entry can arrive after executed observation: signed offsets preserve
ordering, not absolute chain execution time. Positive executed-material offset
means Entry receipt preceded that local executed ingress. This is not a block
time, landing timestamp or new proof of prediction accuracy.
The existing Monitor `shred_lead_ms` is likewise Entry receipt versus executed
ingress, not estimator completion. Compare `executed-material` with
`prediction-observed` to establish whether the usable prediction actually
reached the main lane earlier; a positive receipt lead can coexist with a late
prediction after cohort RPC. Missing either witness remains Unknown.

The tracker holds at most65536 signature+slot records for30 seconds from first
diagnostic observation, at most20 distinct stages each; pruning is bounded to64
records per operation. Duplicate delivery preserves first Entry ingress; forks
with different slots are separate. Trace exports use256 slots, no awaited send.
Counters/histogram names cap128/32, raw-loss evidence retains128 slots. Lock
contention, eviction, expiry, stage limits and export loss are counted. The main
lane uses try-lock/try-send; losing diagnostics never changes execution state.
No exhaustive per-transaction log or unbounded historical bank is retained.

Raw queue drops and batches expired before decoding have no known signatures.
They are not decoded on the receiver to manufacture attribution. An absent
Entry trace means Unknown: upstream absence, eviction, retention, diagnostics
contention, age rejection and raw loss can all explain it. A same-slot raw drop
is contextual evidence only, not proof it contained that transaction.

## Stage interpretation

- Wire: fully accepted Legacy/v0/v1 observations all record `wire-decoded` under
  ADR-093. Historical `v1-skipped` traces describe the earlier business exclusion;
  do not infer that disposition from the message version in new runs. No
  observation from a partially rejected batch escapes.
- Parser: non-direct target, duplicate, age expiry, lookup timeout/RPC failure/
  invalid state, extraction failure, or intent admission/rejection. A successful
  account RPC with a missing/unusable ALT is distinct from a failed RPC.
- Main lane: not Synced, source not ready/stale, epoch mismatch, outside the
  existing market intersection, or admitted. Queue timing starts at the enqueue
  attempt; rejected attempts do not represent accepted work.
- Worker: expired work, policy input rejection, cache budget, cohort RPC result,
  non-prior/stale/invalid baseline, typed impact failure, non-material estimate,
  material prediction and signal delivery. Policy rejection counts do not imply
  that a complete numerical estimate was performed.
  `impact-arithmetic` retains the adapter's combined arithmetic-or-slippage
  category, including quote errors and target instruction limit checks; it is
  not proof of an integer overflow. `extract-unsupported` also combines multiple
  support guards and is not by itself proof of a specific instruction subtype.
- Existing Monitor predicted/confirmed/failed events remain authoritative for
  prediction reconciliation; diagnostic traces cannot activate a Burst.
- After a material prediction reaches the main lane, bounded stages distinguish
  shadow-only suppression, unavailable route/immature pool, pending admission,
  duplicate/known-executed/known-failed guards, replacement/eviction, local
  rejection, waiting for route/context proof, publication and no subscriber.
  The existing20-stage bound and contention/export-loss rules still apply;
  missing terminal evidence remains Unknown. Queue admission is not publication,
  and a completed estimate is not an executable-route readiness certificate.

## Acceptance

Use deterministic generated/loopback tests for expiry, duplicates, cache bounds,
lock/export saturation, raw queue overflow and slow ALT reads. Then build all
three locked Release binaries and run Monitor→Searcher only, retaining actual
RPC/provider configuration. Begin10 effective minutes after source Synced and
freshness stable60 seconds, with an independent run directory and no Executor.
Compare exact-run Material Events against latest signature+slot trace snapshots;
keep unmatched, evicted and right-censored records Unknown. Report histogram
sample boundaries, queue losses, diagnostic overhead and observer gaps. Do not
increase budgets or weaken freshness to improve these diagnostic results.

## Real shadow evidence — 2026-11-10

Run `/root/mev/arb-runtime/runs/shred-pipeline-shadow-10m-20261110T133935Z-df5b60`:
effective21:43:02.722–21:53:02.940 Asia/Shanghai,600.2s,121/121 sampled source
states Synced/Ready. Only Release Monitor/Searcher, no Executor. Source/binary
hashes unchanged. See `report.md`, `pipeline-analysis.json`, `signature-traces.json`
and `verification/` in that directory; aggregate checkpoint in work-status.md.

86 executed Material Events represent85 unique signature+slot keys; all85 have
Entry receipt witnesses. Reasons by unique key:47v1-skipped,24not-direct-target,
7extract-unsupported,5outside-intersection,1incomplete/Unknown,1prediction-observed.
Raw local receipt lead P50=14.304ms/P95=37.066ms includes unsupported/skipped
transactions and is not usable prediction lead. Exact-window raw-full logs0,
intent rejection43. Previous raw137 losses were not reproduced, not fixed by
this observational change. No observed429,disconnect or frame/compression error.

The real matched legacy transaction is
`xQizeuLsG715DmhfugXH4A68VR38KkSuHjK7UDzr2SEkzvBnD9FzxK7F4QdCSzyeZX8rcim1xgo22bDbL2mzH4R`,
target slot467743083,actual immutable baseline467743082. Relative to local Entry:

| Witness | Offset |
| --- | ---: |
| Wire decoded |0.324ms|
| ALT resolution complete (legacy, no ALT RPC) |0.528ms|
| Main admission |0.622ms|
| Prediction worker start |0.678ms|
| Cohort refresh starts |0.709ms|
| Yellowstone executed ingress |9.997ms|
| Cohort ready |13.695ms|
| Material estimate ready |13.745ms|
| Prediction received by main |13.790ms|

Thus the receipt-based Monitor9ms lead coexists with prediction reaching main
3.793ms **after** executed ingress. Cohort refresh wall time12.986ms is the
dominant measured stage in this sample; only one actual match, not a general
causal claim. Predicted1819bps versus executed2000bps differs181bps; identity
correlation alone does not validate numeric parity or a tolerance. No Trigger/
client readiness/landing measurement without a subscriber/Executor.

Diagnostic evidence is lossy:68275 try-lock misses,0 export-queue drops,
229690 cache evictions,932318 expirations,3620 missing timing witnesses over the
600s periodic counter interval (5.857s earlier than the effective window).
Therefore new counters/histograms are best-effort samples, not exact full-stream
RPC counts. Mainstream counters and transport logs are retained independently.
The single incomplete trace stays Unknown even though its Entry witness exists.
Searcher peak RSS342.98MiB and mean16.87% of one core include all application
work; no A/B measurement isolates diagnostic overhead. Wire trace recording
itself averaged118.75µs per observed batch. Default remains off.

Remaining gates:root cause of prior raw overflow,exact-census diagnostic loss,
supported numerical parity,usable prediction lead distribution,true reconnect/
target-failure revocation,and end-to-end shred-early. Do not expand queue/cache
limits or relax pre-target/freshness constraints to turn these into passes.

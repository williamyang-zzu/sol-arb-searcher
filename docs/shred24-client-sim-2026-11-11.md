# Post-compatibility Shred early no-send acceptance

Date:2026-11-11. Base `02901f2dff11461cdf739ca11b35c4315231643c`, initially
clean. The operator restarted the proxy and continued the explicitly authorized
ten-minute no-send acceptance. No production code, dependencies, protocol/ABI
pins, strategy or account-operation permissions changed in this observation.

**The executed-fallback production-client path reached wallet readiness,
construction and actual Program simulation. The major predicted-event to client
gate remains OPEN: no major prediction or predicted Trigger occurred.** These
are separate results; this observation does not authorize or pass live Smoke.

## Runtime and boundaries

Evidence directory:

```text
/root/mev/arb-runtime/runs/shred24-client-sim-10m-20261111T151737Z-26b431
```

Effective window **23:21:00.753–23:31:01.086 Asia/Shanghai**,600.3 seconds
(15:21:00.753–15:31:01.086 UTC). Snapshot/replay and at least60seconds of source
and nonzero prewarm readiness stabilization were excluded. All121 window samples
were Synced/source-ready; no source-unready transition was logged. NTP reported
synchronized. No primary/full-account/Entry disconnect, recognized HTTP429,
frame/compression error or raw Entry queue-full message was observed in the
process logs. This is bounded local evidence, not a lossless-provider guarantee.

Actual project-selected Rust/Cargo1.89.0. All three Release applications were
rebuilt with `--release --locked --offline`;fmt/diff checks passed. This round
did not rerun the workspace tests, strict Clippy or external Surfpool scenarios;
the preceding repair recorded515passed and3ignored external tests.

Monitor started before Searcher; Executor started only after readiness. Startup
confirmed `submission_mode=Simulate`, wallet prewarm enabled, ATA create/close
false. `EXECUTOR_SEND_ENABLED=false`, `EXECUTOR_SIMULATE_ONLY=true`, readiness
bypass false, legacy ATA preparer false, mutation acknowledgements empty and
new-operation budgets zero. Applications loaded configuration internally;
diagnostic tools did not inspect .env or signing-wallet contents.

Signals were `shred-early`, with authoritative Yellowstone ingestion and
material-event selection/scheduling. Best-direction/dynamic input range remained
5,000,000..250,000,000lamports; CU350000, price300micro-lamports, configured tip5000.
Burst10seconds/500attempts, interval20ms; activation max-age1000ms unchanged.
The configured Sender envelope did not turn ordinary RPC simulation into a send.
Live-only Smoke mode was false; its count variables were inactive. The observer
owned the600-second deadline and a900-second startup timeout.

Execution prewarm retained64scopes/64MiB. Temporary resource overrides matched
the preceding survey:1024subscribed accounts and4096historical account references.
Code defaults remained512/512. Four historical views retained at most3116account
versions, conservative payload estimate5,604,448bytes. Neither this profile nor
the prior short survey proves that1024subscriptions are necessary.

At23:31:01.690 all three owned applications had stopped in Executor→Searcher→
Monitor order; Executor exited0. The operator-started proxy was left running.

## Exact business-window funnel

The following partition joins per-event Trigger IDs, rather than subtracting
unrelated aggregate counters.102events represent94unique triggering signatures.

| Material Event outcome | Count |
| --- | ---: |
| Outside current mint intersection |77|
| Searcher local-prewarm current-event skip |13|
| Local checks reject all candidate reserves empty |1|
| Local checks reject all candidate quote windows empty |1|
| Trigger published and received |10|

All10Triggers carried executed evidence. Eight were skipped at original wallet
ingress with `entry-not-admitted`; this proves absent local admission, not that
each target ATA was absent. One started a Burst; the second route for that same
target refreshed context without restarting the Burst, confirmed by the client
log. No cold-event rescue, delayed activation, new ATA or closure occurred.

The Burst scheduled/built477attempts.461reached RPC simulation:460returned
`instruction-2-no-profitable-direction`,1returned
`instruction-2-best-direction-quote-incomplete`. All461have CU observations:
minimum63938, median63941, maximum99911. The other16built attempts each have a
`sender-capacity` tick-skip record and did not start simulation; they are not
unknown chain outcomes. Simulated Program rollback is useful execution evidence,
not a successful Swap/profit result. The Burst ended by timeout.

Wallet diagnostics sampled47READY entries throughout,50catalog records,
37required targets and24admission-deferred targets at the last sample. Final
query admissions281, RPC errors0, creations0, closures0. Repeated
`capacity_deferred=55367` is neither a distinct-token count nor an RPC count.
The public management journal was unchanged, SHA256
`25a3e2c82d4dc0ba41fa2a0d367627e1f90b0c9f432b0c3bafb8e6ce7eb55f36`.
Its existing rent/fee accounting is historical; no such spending occurred here.

## Concrete client latency sample

Target mint:`EwX2T1p2PmgTsSq2Bi6XtQYxPC5krR4P2fxPfN4Qpump`.
Trigger ID:`8Wfq1DnAEswayPdnFz2LnTC21cQCWaRRLN7QcskhXsjf`.
Original transaction:
`zo59Egb9d9MDoyD8Sx75o4U9NsVVyLRvAdajUFgsqN4fdF8NeJUc5h8zAgpAuxQCGF2qVKBpoHVWboSynBd3kyv`,
slot468173172. This Trigger carried **executed** evidence.

| Local producer stage,Asia/Shanghai | Time | Delta |
| --- | --- | ---: |
| Material Event detected |23:26:48.218|—|
| Trigger published and received |23:26:48.549|331ms after detection|
| Burst started and first build completed |23:26:48.550|1ms after receipt|
| First simulation response recorded |23:26:48.600|50ms after build|

First locally signed simulated identity:
`4HNGX9QA9FGjmgCyzUfqgbDhvNSwFDBDAneHEgn6CV8A27yLqKZUnbHXgCmY7xi4YA25hsqoVRQ1BVtSxsHGCy3B`.
It was **not broadcast** and has no observed landed slot/index. There was no
Sender ACK. These timestamps are local observations, not exact chain execution
times. Zero event-path RPC fallback does not identify the cause of the331ms
preparation interval; do not attribute it to RPC, network or a particular local
stage without finer evidence.

## Shred coverage, comparisons and losses

Periodic counter window **23:20:55.935–23:30:55.935** is600seconds but starts
4.818seconds before the effective window. Its values are not exact business-
window totals. Different best-effort/atomic diagnostics also need their own
sample boundaries; their counter values are not interchangeable.

| Lane counter delta | Value |
| --- | ---: |
| Accepted/decoded batches |37763|
| Wire transactions, all versions |1242336|
| Legacy / v0 / decoded-and-skipped v1 |257038 /455089 /530209|
| Legacy/v0 traversal / extracted intents |712127 /137343|
| Batch decode rejection |0|
| Accepted padded batches |3548|
| Unknown state / unsupported-or-failed impact |318 /885|
| Non-material / material prediction |283 /0|
| Aggregate queue rejection |76|

Exact effective-window transport logs independently contain76intent queue
rejections; full-run logs contain166, including90before the window. Monitor's
queue counter does not cover every raw Entry loss. Best-effort diagnostic busy
admissions increased56949 and export drops0 in the pipeline-counter window.
Do not infer a specific signature's missing stage from a coincident queue loss.

The94unique major-event traces classify as69v1skipped,9not-direct,5outside
intersection,6localALT unavailable,1unsupported extraction,3incomplete traces
and1without an exported trace. The latter4remain Unknown; the unsupported shape
cannot be called the repaired24-byte case without transaction-level proof.
This breakdown is separate from the102event-ID route funnel above.

There are198ordinary supported prediction/execution numeric pairs: absolute
error P50=0/P95=1bps. Prediction-ready lead relative to local executed receipt
P50=11.778ms/P95=46.632ms;195positive,3nonpositive. All198are non-material. Raw
Entry receipt lead over93traced major-event signatures, including excluded
versions/calls, is P50=17.307ms/P95=53.672ms; it is not prediction/Trigger lead.
Unmatched transactions remain Unknown, not zero error or failed estimates.

Independent atomic state hits1089/misses318; history misses293dependencies and
25busy, all other recorded history classes0. Background ALT started/OK797/797,
failed0. Impact-failure details contain885PumpQuote arithmetic classifications;
the shared class includes quote/slippage guards and does not by itself identify
the exact per-transaction cause or prove a parser defect.

Execution prewarm sampled11..59READY; periodic deltas report630baseline reads,
50failures, all50minimum-slot errors,0rate-limit classifications. Event-path RPC
fallback0. Background baseline/ALT/wallet/head work still uses ordinary configured
RPC. Neither these overlapping counters nor the diagnostics establish a complete
whole-system RPC count. No fallback provider was selected.

Sampled peak RSS:Searcher347.38MiB, Executor15.32MiB, Monitor11.45MiB,
proxy920.52MiB. Mean CPU in one-core units:21.75%,0.38%,1.82%,19.60% respectively.
These are process samples, not memory-budget completeness proofs.

## Artifacts and remaining gate

The directory retains `preparation.json`, public `common.sh` and three launch
scripts, `window-start.json`, `observation-ended.json`, `resources.jsonl`,
`executor-exit.json`, `stopped.json`, all three logs, `monitor.sqlite3`,
`pipeline-analysis.json`, `signature-traces.json`, `client-analysis.json`, their
analysis scripts and `final-checks.json`. Release Monitor summary/bursts/attempts/
failures exports all exited0 with the explicit run database; SQLite quick_check
returned `ok`. No live Smoke manifest/report was fabricated for simulated
signatures. No landed identity, chain fee, actual paid tip or realized profit
sample exists; simulation CU and rollback results remain separate from finances.

No source fix or additional installation was made. Only this report, work-status
and the Shred integration checkpoint are updated. No commit/push.

Remaining live gate: a new independently qualifying **supported major prediction**
must reach Trigger, original-ingress continuous wallet READY, normal construction
and client simulation under unchanged guards. Ordinary matches and this executed
fallback sample do not replace it. Wallet admission capacity and cold targets
remain real coverage constraints; no owned record deletion, capacity change or
account operation was authorized to bypass them. Pumpv2/message-v1 business and
new pool-state compatibility remain deferred. Queue loss and best-effort Unknown
traces remain recorded limitations. Do not auto-extend the observation, lower
thresholds or start live sending to obtain a sample. Any next live Smoke needs
its own reviewed bounds and operator manual Executor launch after this gate.

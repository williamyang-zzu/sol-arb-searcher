# Entry impact policy: 20-minute live Smoke, 2026-11-13

Status: completed; trading and account receipts reconciled. Times below use
Asia/Shanghai unless explicitly marked UTC. This is a bounded mainnet trial,
not a profitability guarantee or a general production acceptance.

The operator renewed real-send and ATA creation/closing authorization after the
preceding no-send test could not complete the client chain. That earlier test
remains incomplete; it is not relabelled passed by this authorization.

The unique evidence directory is
`/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924`.
Base HEAD is `b5ac81b114f69a884a01d7bea3d34066d8c978da`. Approved source changes
raise only the Smoke new-target-ATA attempt ceiling from 50 to 60 (ADR-097),
with corresponding example comments and boundary tests. Source and Release
fingerprints are recorded in `verified-hashes.json` and `preparation.json`.
No dependency, lock, ABI, Program, private configuration, fee or concurrency
change is included. No commit or push was performed.

The run uses `shred-early` with complete local predicted movement admission,
explicitly inherited native executed policy, Yellowstone authority and executed
fallback, strict local-only Searcher and wallet admission, official AMS HTTP
SWQoS-only Sender, best-direction/dynamic 0.005–0.25 WSOL, CU limit 350000,
CU price 300 micro-lamports and configured tip 5000 lamports. Existing explicit
plaintext-transport consent applies. The signer is public key
`DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`. No endpoint or secret is
recorded here. Strategy thresholds remain in private operational evidence.

The authorized stop is 1200 seconds or 30000 broadcasts, whichever occurs first.
Each Burst has a 1000 ms deadline, at most 50 attempts and 20 ms submission
spacing; activation age is 1000 ms. These limits do not establish actual TPS.
The new-target-ATA attempt cap is 60, separate from the 80-entry wallet directory,
0.2 SOL rent cap, rolling 24-hour creation cap of 100 and cumulative maintenance
fee cap of 0.2 SOL. The operator separately approved 300 seconds of continuous
idle grace for this run; the code default remains 3600 seconds. Ownership,
zero-balance, references, users, expiry/finality and recovery guards remain in
force. LegacyUnverified records are not promoted or blindly deleted.

Rust/Cargo 1.89.0 was actually selected. All three latest Linux Release builds
passed with `--locked --offline`; 143 Executor tests, strict workspace/all-target
Clippy, formatting and four isolated Bash launcher cases passed. The full
547-pass/3-ignored workspace result belongs to the preceding policy change and
was not rerun for this parser boundary. The zsh wrapper fixture was not run
because zsh is absent. Verification logs are in `verification/` under the run.

Monitor and Searcher started at 17:21:52. Source, Entry, history and route
readiness passed before manual Executor launch at 17:28:35. Native Send,
create=true and close=true boundaries match authorization. Wallet startup took
23094 ms; the actual trading window starts at **17:28:58.820097** and ends at
**17:48:58.820097**, reaching the duration limit. Cold startup and bounded result
collection are excluded from the effective trading window.

Exact broadcasts are taken from `smoke-report.broadcasts.json`, not skipped
ticks or the client's monitor-pending placeholder. Release Monitor exports
against this run's explicit database with a 300-second collection limit.
Account maintenance receipts and refundable rent are separate from arbitrage
transaction fees and profit. Missing chain results, fees or indexes remain
Unknown. Local event emission and Sender ACK do not establish an exact chain
execution timestamp.

The observer stopped only owned Executor, Searcher and Monitor processes, in that
order, after collection or its fixed outer deadline. The manually managed
LocalShred proxy was left running; its original PID/start identity was verified
on the host after shutdown. All files are retained; no automatic retry,
window extension or gate relaxation is authorized.


## Results and completeness

The native trading window completed all 1200 seconds. Client/tee/export/
completeness/latency-export exit codes are all zero. Monitor collection completed
without consuming the five-minute allowance; owned apps and observer had stopped
by 17:49:03.845. Host verification confirms all four exact PIDs exited and the
user's original proxy remained alive. DB `quick_check` is `ok`; source and all
three Release fingerprints match. Monitor sequences have no internal gaps for
this run's Searcher, Executor and Monitor producers. This does not establish
zero loss in upstream queues or best-effort diagnostics.

| Item | Exact trading-window result |
| --- | ---: |
| Executed Material Events | 654 |
| Trigger published / received | 15 / 15 |
| Burst / participating Tokens | 6 / 2 |
| Manifest broadcasts / unique signatures / ACK | 221 / 221 / 221 |
| Successful / reverted / expired / unresolved | 0 / 221 / 0 / 0 |
| NoProfitableDirection / QuoteIncomplete / other chain errors | 164 / 57 / 0 |
| Missing terminal / details / financial / block index records | 0 / 0 / 0 / 0 |

All 15 Triggers and six Bursts are **executed Yellowstone fallback**, not Entry
predicted activation. Of the 654 detected events, 627 have explicit
`target-not-in-universe` route rejection, 11 have explicit local prewarm skips,
15 publish a Trigger, and one has no downstream reason persisted in the journal.
That last route disposition remains Unknown; it is not a missing chain outcome.
Of the 15 delivered Triggers, nine fail local wallet readiness: six
`entry-not-admitted`, one `certificate-missing`, two `certificate-expired`.
The other six start Bursts; none is retrospectively rescued by background work.

Per-Burst broadcast counts are 17, 40, 45, 44, 36 and 39, all below 50. All six
end by their existing timeout. There are 33 skipped execution ticks, correlated
with explicit waiting-for-refreshed-context logs (29 in Burst 1, four in Burst
2). No explicit sender-capacity or stale-blockhash skip marker occurs. A skipped
tick is not a broadcast. Configured 50 TPS does not establish sustained 50 TPS.
CU average is 87327, P50 66246, P95/max 150675, minimum 62763. Native ACK
latencies have P50/P95 recorded as 0 ms, max 2 ms; this means sub-millisecond
rounding at the counter resolution, not zero physical latency.

Arbitrage transactions pay **1128205 lamports (0.001128205 SOL)** in fees,
actual tip **0**, gross WSOL delta **0**, net after all arbitrage fees
**−1128205 lamports**. Configured tip is not an actual paid tip; these atomic
transactions reverted. The client `smoke-report.json` is a monitor-pending
placeholder; the reconciled `smoke-report.monitor.json` is authoritative.

## Account creation, reclamation and remaining instability

There are 59 confirmed immutable maintenance receipts: **14 successful creates,
45 successful closes**, no pending operation. New rent paid is **21168360
lamports (0.02116836 SOL)**; rent returned is **68072000 lamports (0.068072
SOL)**; maintenance fees are **295000 lamports (0.000295 SOL)**. Rent refunds
are release of locked funds, not arbitrage profit. These totals are selected
from new receipt files inside this Executor lifetime, not historical receipts.
The journal's cumulative reserved-or-paid fee value is 605000 lamports and
must not be assigned entirely to this run.

The directory starts full at 80 entries, with 62 Managed, 15 LegacyUnverified
and three External records. Last native diagnostics report 56 total entries,
31 Managed, the same 15 LegacyUnverified, 39 current requirements, zero deferred
requirements and 52 READY. No unknown ownership record is silently promoted.
The 60-new-attempt cap is an upper bound, not a requirement to create 60 ATAs.

Reclamation begins after the separately authorized idle grace, and subsequent
creation/admission demonstrate that a full directory can safely make room.
However, readiness continuity is **not passed**: 17 of 38 roughly 30-second
wallet diagnostic samples show zero READY. Those samples do not prove an exact
continuous outage duration. There are actual certificate-missing/expired
Trigger skips, so this is a material availability limitation, not merely a
capacity-label issue. The run reports 1134 admitted wallet RPC requests and
zero wallet RPC error counters in its final diagnostic sample. The 21975
capacity-deferred counter counts admission retries, not distinct Tokens or RPC
requests.

Code inspection identifies a concrete contention path to investigate next:
full-directory validation and create/close reconciliation share the bounded
one-request-per-second wallet query budget; the wallet actor awaits control
operations while completed validation batches can wait to be applied. Batches
also read bounded account chunks sequentially. These mechanisms can delay
certificate renewal under continuous reclamation. This run lacks per-control-
operation timing needed to attribute every readiness gap; no causal fix is
claimed. Keep safety checks and budgets, and address renewal/control scheduling
before claiming stable wallet prewarm. No live parameters or code were changed
to conceal the gaps.

## Entry policy and source observations

The exact journal window contains **264 numeric predictions**: 256 reconcile
with successful target execution, eight correlate with a failed target, zero
remain unmatched. These are target transactions, distinct from our 221 reverted
arbitrage transactions. All 264 persist a positive version and state slot
strictly less than the target slot. Of 256 execution matches, 244 have exactly
equal movement; other residuals span −19 to +79 bps. Amount residuals are
preserved in `impact-acceptance-analysis.json`; matching does not imply exact
numerical equality for every sample.

**No prediction passes both admission conditions**, and no predicted Trigger
is published. All 256 known execution matches also fail the actual conditions.
There are 229 amount-floor-passing but insufficient-movement observations,
including ten that would clear the preceding amount-only policy. This is actual
negative-filter evidence; the live predicted Trigger→Burst→landing path remains
unverified for the new policy. No threshold was lowered to manufacture a sample.
A lack of supported qualifying predictions does not prove that all executed
fallback transactions were predictable; unsupported/CPI/state gaps remain
separate boundaries.

Matched local Entry receipt lead P50/P95 is **13.108/39.718 ms**, range
0.360–108.756 ms. Estimate-ready lead P50/P95 is **11.880/38.831 ms**, range
−13.358–107.877 ms. Negative ready lead means that estimate became available
later than the corresponding Yellowstone observation. These distributions are
for the 256 matched supported observations, not the six Burst trigger targets.
They use persisted local monotonic comparisons; they are not block-time-derived
execution timestamps.

All 240 five-second source samples are Synced/source-ready, with 52–63 READY
Searcher scopes. Sampled event RPC fallback delta is zero. The separate
periodic diagnostic interval reports 1184 background baseline reads and 358
minimum-slot failures, zero baseline rate-limit counters. Thus event-local
admission and background RPC work are distinct; there is no claim of global
zero RPC. Exact-window transport logs have no explicit HTTP429, compression/
frame, primary/Entry/prewarm disconnect, or raw Entry-full marker, but there
are **600 parsed-intent queue-drop logs** and **72481 diagnostic try-lock
misses**. Monitor zero-drop counters alone cannot establish losslessness.

Periodic counters cover adjacent diagnostic samples rather than the exact
journal boundaries: 46361 Entry batches, 1570769 transactions (Legacy 375770,
v0 593231, v1 601768), 165150 supported-intent entries, 778 unknown-state,
3526 unknown-impact, 272 non-material and zero predicted-material. Decode
rejections/skipped-v1 are zero. These denominators are not interchangeable with
264 exact-window persisted predictions. Keep timing-witness/diagnostic losses
and unsupported extraction paths in the raw pipeline evidence.

Peak RSS is Searcher 337.66 MiB, Executor 16.33 MiB, Monitor 15.21 MiB and proxy
875.45 MiB. Mean CPU as percent of one core is respectively 26.41%, 0.28%,
1.30% and 11.73%, measured over the sampled window.

## Follow-up: why all six Burst targets used executed fallback

Same-signature live traces and six bounded, post-window `getTransaction` reads
now identify the actual rejection stage for every target. All six were received
through Entry before their executed observation, and all six v1 messages decoded
successfully. None reached cohort selection, impact estimation or the movement
threshold. They are **not** the 264 numeric predictions discussed above.

| Burst | Top-level market instruction | Live Entry rejection | Entry lead to executed observation |
| --- | --- | --- | ---: |
| 1 | `6Vo3245eszAb5wuqEMw8mGdbfRUdKbHhDHP5LcaGuTAB` wrapper | no-supported-target-program | 16.946 ms |
| 2 | Jupiter `route_v2` | extract-unsupported after lookup-ready | 23.891 ms |
| 3 | Same `6Vo324…GuTAB` wrapper | no-supported-target-program | 19.930 ms |
| 4 | `FLASHX8DrLbgeR8FcfNV1F5krxYcYMUdBkrP1EPBtxB9` wrapper | no-supported-target-program | 15.216 ms |
| 5 | Same `FLASHX8…PtxB9` wrapper | no-supported-target-program | 14.186 ms |
| 6 | Same `FLASHX8…PtxB9` wrapper | no-supported-target-program | 0.452 ms |

Post-execution metadata confirms that the five wrapper transactions call Pump
through inner instructions. Neither wrapper has a current attribution adapter.
The Jupiter transaction passes the supported-plan prefilter, but its complete
instruction is rejected by the unchanged production router decoder. This is a
route/account compatibility boundary, not a missing Jupiter adapter altogether;
the precise failed internal account predicate is not separately typed in the
current decoder and is not claimed here. The existing adapter supports only its
pinned, bounded single-hop subset, not all Jupiter instructions or arbitrary CPI.

Yellowstone can use actual successful execution logs/events from those inner
calls. Entry contains pending instructions, not those execution results; it must
attribute the pool, direction and amounts before predicting. Unsupported
attribution retains executed fallback. Changing the numeric movement threshold
does not resolve these six instruction-rejection paths. Any coverage work belongs
in Searcher/protocol adapters; this follow-up makes no Program or strategy change.

Evidence: `six-burst-shred-rejections.json` joins all six original traces with
`six-target-attribution.json`; `six-target-attribution.rs` reuses official wire
decoding and unchanged production extraction. Only six configured
`MONITOR_RPC_URL` reads were made, without wallet access, signing, sending,
alternate endpoints or retrospective event rescue. Historical execution metadata
is explanatory evidence, not proof that it was available before execution.

## Burst first-transaction references

All indexes below are zero-based `getBlock/signatures` positions, confirmed by
a bounded, unsigned query-only helper using application-internal
`MONITOR_RPC_URL`. Twelve unique slots are queried, at most once each; no
alternate RPC, wallet load, signing or transaction submission is involved.
All six first transactions reverted. Millisecond timestamps below are local
process event emission, not raw transport arrival or exact chain execution.

| Burst | Broadcasts | Detected → published | Published → submitted | Submitted → ACK | Target slot/index | First slot/index |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| 1 | 17 | 57 ms | 0 ms | 1 ms | 468877448/277 | 468877449/152 |
| 2 | 40 | 77 ms | 0 ms | 1 ms | 468879274/213 | 468879275/234 |
| 3 | 45 | 39 ms | 2 ms | 0 ms | 468881339/168 | 468881340/203 |
| 4 | 44 | 70 ms | 1 ms | 1 ms | 468881357/30 | 468881358/101 |
| 5 | 36 | 229 ms | 0 ms | 1 ms | 468881377/35 | 468881378/256 |
| 6 | 39 | 171 ms | 1 ms | 0 ms | 468881387/166 | 468881388/215 |

Same-ms stage records do not establish zero physical delay. All first
transactions land in target slot +1; a slot delta does not establish exact
milliseconds between executions. ACK is receipt, not inclusion. Local Monitor
terminal observations are later result-collection times, not execution times.

Burst 1: Token `LaZV2Qz2mzRVwN6xGcZJkG76ziquRmSU2TBy4gxpump`.

- Target: `5Mvmeq8UPxpfRoekTnLW3FrqQ3s8Jc44WEtpXMZvCnNpjVnJySQCo7Fzbr2bbteAgbA2CZ6jKcqYByYE4xeeQk8Z`.
- First: `4zmF2KyAGr4791kv9cXYCG1XuknuxsyWn4AoirkUB43wY2rnGPcSsXc3HSiJRVVnehpbdbaCMYY62kG3iT17SY75`.
- Detection 17:32:26.462; publish 17:32:26.519; receive 17:32:26.519; Burst 17:32:26.519; submit 17:32:26.519; ACK 17:32:26.520.

Burst 2: Token `LaZV2Qz2mzRVwN6xGcZJkG76ziquRmSU2TBy4gxpump`.

- Target: `3fNXCVA2PVSrmdycYXvz9NPN1SCrt9zqTXhAQtZNGFUC9NXAZEXaTJLsjogSfdUeUS9Ehez7W4n5KJKFdbFrkvt2`.
- First: `4eKTc3LKUBVeHunM4GTt9GgcJfCabKUhcJsxSWm3bgNBTp44gAR2CxZ1Qhw5L2AgwhYCon3DyJRpbBT3f4n8gPGY`.
- Detection 17:38:57.961; publish 17:38:58.038; receive 17:38:58.038; Burst 17:38:58.038; submit 17:38:58.038; ACK 17:38:58.039.

Burst 3: Token `LaZV2Qz2mzRVwN6xGcZJkG76ziquRmSU2TBy4gxpump`.

- Target: `294VYR61XL4RQEpVzktZh572hgb4PJjLz4Esvn4mDk8Us5cshZLrhN3MExrUaGXCxaGSu3TNYsGeShxFNdxKvxJn`.
- First: `5YKHePxJBWKZFn4F7H48xYG4bZSudSNjWNWAT1tBTi8ooxT5YSE2BG5rqAW6NoYAzjUUZMZidMqFhpAmDRXzvqtY`.
- Detection 17:46:22.286; publish 17:46:22.325; receive 17:46:22.326; Burst 17:46:22.326; submit 17:46:22.327; ACK 17:46:22.327.

Burst 4: Token `9sFGCTjEsBk78uC2bCdxtwuUM1aartbBhe8WQXwRpump`.

- Target: `5GGJvcwTy1UjksYbztnZdwqZ6Het8KeyZe1JDF5mHxSodrgaSuJqJwSfkW2gVz7XjGmzpL5MhrX1XUXTaDEM3ZQd`.
- First: `5uC4NSpgwrJZL1cbxUUfEkctM9T1nGmVxNrDJ1jCsBqY1RJSxa73vYYBLw41w6KWw3d3iN3W62zNBLfwTW28VP22`.
- Detection 17:46:26.377; publish 17:46:26.447; receive 17:46:26.448; Burst 17:46:26.448; submit 17:46:26.448; ACK 17:46:26.449.

Burst 5: Token `9sFGCTjEsBk78uC2bCdxtwuUM1aartbBhe8WQXwRpump`.

- Target: `2eiPV5Cn5SffnpCxyKjdweSKpQfGVwvbaQrqCYMvfTRB4gpZb24QnMbL6Pupzv1TDjT12uLQQ1nZRv2ChfU1EwY8`.
- First: `RfbqvXkrpHnwZHtFzyVTU5BKnQenuisbZfz1uFzJeX1mQFjaQzo7S81XNSScS1LdXmBjGGm2qTBEu5ff6PkgBNF`.
- Detection 17:46:31.036; publish 17:46:31.265; receive 17:46:31.265; Burst 17:46:31.265; submit 17:46:31.265; ACK 17:46:31.266.

Burst 6: Token `9sFGCTjEsBk78uC2bCdxtwuUM1aartbBhe8WQXwRpump`.

- Target: `3Q4vGJH2oKKDa65Do9rxsRcNiHmatAoNyKwW7dxQtn2mKPGq5sHcsQ2r7a8oxccXVtoepDzmZFhhw4xmgYd46f9j`.
- First: `27yPS61nCjCGJ8qnPYsVWzYqZjBEhJbjnJ48TfYGh9eyW8QPjGrAT5zszWNPLxrUEdpaBqMroXGFPcMeg1BRJHDo`.
- Detection 17:46:33.119; publish 17:46:33.290; receive 17:46:33.291; Burst 17:46:33.291; submit 17:46:33.291; ACK 17:46:33.291.


## Evidence and next boundary

Under the unique run directory:

| Artifact | Absolute path |
| --- | --- |
| `monitor.log` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/monitor.log` |
| `searcher.log` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/searcher.log` |
| `executor.log` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/executor.log` |
| `monitor.sqlite3` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/monitor.sqlite3` |
| `smoke-report.broadcasts.json` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/smoke-report.broadcasts.json` |
| `smoke-report.monitor.json` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/smoke-report.monitor.json` |
| `final-analysis.json` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/final-analysis.json` |
| `latency-report.json` | `/root/mev/arb-runtime/runs/shred-impact-live-20m-20261113T092035Z-8ca924/latency-report.json` |

- `monitor.log`, `searcher.log`, `executor.log`, `monitor.sqlite3` retain logs
  and the journal. Treat logs and manifests as sensitive operational evidence;
  do not publish unredacted endpoints or strategy configuration.
- `smoke-report.broadcasts.json` is the exact signature manifest;
  `smoke-report.monitor.json` is the complete reconciled report.
- `final-analysis.json`, `impact-acceptance-analysis.json`,
  `wallet-availability.json`, `latency-report.json` and
  `burst-pair-indexes.json` preserve denominators, timestamps and references.
- `actual-trading-window.json`, `stopped.json`, `shutdown-verification.json`,
  `verified-hashes.json` and `verification/` establish boundaries and checks.
- `finalize-live.py`, `analyze-impact-base.py`, `summarize-wallet.py` and
  `pair-index.rs` are operational analysis artifacts outside Git. No production
  decoder or constructor was duplicated. An initial analyzer field-name mismatch
  was corrected and rerun; original trades were not rerun.

There are no outstanding chain/financial/index or account-operation records to
backfill for this run. Future report re-export is read-only and must explicitly
select this database and manifest with Release Monitor. A new trading window,
code fix or account-budget change requires its own scope; none was started.
The next priority is wallet certificate continuity under enabled reclamation.
Actual new-policy predicted activation/landing, real routed/v1 qualifying
activation and numerical boundary cases remain unverified by this trial.

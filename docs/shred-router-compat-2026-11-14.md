# Shred wrapper compatibility acceptance — 2026-11-14

Scope: ADR-098, based on HEAD `6ecab6f54ab0278a323095a8882b92a5a5d04705`.
The initial implementation was subsequently committed in `724ad2d`. No real Executor, wallet operations, mainnet sends,
Program/ALT changes or software installation were performed. The operator
manually started the existing native LocalShred proxy. New router early
permissions remain empty/default-off. Existing executed fallback is retained.

## Implemented support

| Profile | Bounded supported input | Historical input fixtures | Controlled SBF cases |
| --- | --- | --- | --- |
| `pump-app-sell` | Evidenced 26-byte/35-account sell with exact route flags | Targets 1, 3 | 4/4 pass |
| `axiom-pump-sell` | Evidenced setup followed by 23-byte/32-account sell branch | Targets 4, 5, 6 | 6/6 pass |
| `jupiter-pump-v2` | Fee-free, one-hop compact route_v2 Pump buy input | Target 2 | 2/2 pass |

This is not generic CPI reconstruction or protocol-wide v2 support. New branches
must pass complete envelope, account identity/alias, canonical global/fee,
supported Token and immutable prior-slot state guards. Unknown branches and
extra pricing writes reject. The estimator cannot prove wrapper postconditions
or whole-transaction success. Neither amount-only activation nor event-time RPC
was added, and no additional account stream was introduced.

No standard Anchor IDL was found at the captured Pump App/Axiom IDL addresses;
the operator has no additional official ABI/SDK/source. The new specs under
`idl/*_supported.json` explicitly identify themselves as fixed-deployment evidence
profiles, not official IDLs, and are hash-pinned with their fixtures. Existing
protocol/executor IDLs, Cargo.lock, toolchain and Trigger4/Monitor6 are unchanged.

The twelve local executions preserve original v1 envelopes and use fixed
deployed SBF images with one atomic current bank per target. Payer/input funding
is local only; output/reference constraints are explicitly lowered. Both the
original-sized input and a smaller controlled input succeed. These are not
historical prestate replays. Predicted base/quote/effective-reserve fields match
the unchanged Yellowstone event decoder in all twelve cases. Axiom v2 movement
includes real plus virtual quote changes. New Jupiter buy observation alone
normalizes fee-inclusive input into the curve quote reported by that event;
old direct/router estimator outputs are unchanged.

## Offline verification

Actual native Rust/Cargo: 1.89.0 selected by the project pin. Locked/offline full
workspace: 558 pass, zero fail, three external Surfpool scenarios explicitly
ignored/unrun. After retaining the real Shadow fixtures, the complete protocol
suite has 50 pass and the Searcher same-transaction suite has four pass; the
full workspace was not repeated solely for that added test/fixture. Strict
all-target workspace Clippy, formatting and all three Release builds pass.
Loopback verifies original ingress/epoch preservation, blocked/explicit router
rollout and zero event-time RPC. Real provider coverage is separate below.

## Real Shadow observation

Run directory:
`/root/mev/arb-runtime/runs/shred-router-shadow-10m-20261114T030222Z-1ba92b`.
Monitor and Searcher only; Shadow uses the existing Yellowstone authority and
local Entry proxy. Sending, ATA creation and closing are independently disabled.
Native configuration checks align Entry policy to executed policy without
printing private settings. Seven upgradeable deployment pointers/slots match
the fixed full-code capture before and after observation; the verification
helper is a bounded read-only check, not a continuous upgrade watcher.

Effective window: **03:10:05.753–03:20:06.013 UTC** (11:10:05.753–11:20:06.013
Asia/Shanghai), 600.3 seconds after synchronization/freshness and warm readiness
stability. Initial cold snapshot/replay is excluded. The first sampler falsely
classified a replaced executable pathname as process exit during cold startup.
Its files are preserved in `observer-attempt-1/`. The original running Searcher
binary hash was verified; Monitor was resumed and the sampler corrected before
the effective window. No trading window was shortened or extended.

The sampled wire interval reports 29,969 decoded batches, 1,004,628 transactions
(302,850 Legacy, 337,819 v0, 363,959 v1), zero decode rejects, 3,011 padded
batches and 96,712 supported intents. There are 2,492 unknown-state and three
unknown-impact decisions, 301 estimates, all non-material, and zero material
predictions. These counters are sampled rather than exact wall-clock boundary
counts; `pipeline-analysis.json` records their timestamps. The pipeline interval
is 600.04 seconds and starts 41.889 seconds before the effective window.

Exact-window Monitor rows: 307 predicted observations, 289 successful executed
counterparts and 18 known target failures; identity-set reconciliation finds
zero unmatched within that observation set. These are mostly non-triggering
estimates, not 307 opportunities. There are 243 executed Material Events, two
route selections and zero predicted Triggers. With no Executor subscriber,
undelivered/unpublished route work is not proof of a broken IPC feed.

The pipeline's best-effort new-profile recognition counters are Pump App 905,
Axiom 13 and compact Jupiter 149. They are input recognitions, not successful
predictions or real activation. Diagnostic lock contention is 38,680 and export
drop is zero in the sampled interval; those counters cannot establish exhaustive
per-stage coverage.

Visible exact-window logs record 358 parsed-intent queue rejections and one
Yellowstone disconnect. The sampled authoritative aggregate queue counter is
334 with different boundaries. No raw Entry queue-full, HTTP429 or frame/
compression error was found in the window's visible logs; this is not a
zero-loss claim. Warm READY samples range 0–59. Background baseline reads are
991, including 121 minimum-context-slot failures and zero reported rate limits;
event RPC fallback remains zero. Reconnect/readiness and queue behavior remain
separate limits rather than being hidden by parser success.

Searcher peak RSS 368.43 MiB and mean CPU 25.28% of one core; proxy 894.85 MiB/
16.13%; Monitor 10.23 MiB/1.28%. Batch-parse histogram P50/P95 upper bounds are
1/5 ms; estimate mean 71.08 microseconds and P95 upper bound 500 microseconds.
These are sampled bucket bounds, not exact per-event quantiles. Raw Entry receipt
lead against 242 exported Material Event traces has P50 10.849 ms/P95 28.792 ms,
including unsupported calls; it is not new-router Trigger lead or landing time.

## Per-profile evidence and open gates

All 289 confirmed counterparts were fetched in bounded batches: 59 Pump App,
one new compact Jupiter, 226 existing paths and three Unknown audit results.
The initial 96-signature selection alone contained 29 Pump App samples. It was
not used to infer missing Axiom/Jupiter coverage; the remaining 193 were checked.
Pool, side and integer movement agree for all 59 Pump App cases; 54 quote values
are exact. A retained Rust regression compares all 59 input amounts, pools, mints,
vaults, Token programs and direction with actual Pump sell CPI. Anchor event
self-CPI is explicitly distinguished from a second Swap. Execution metadata is
an expected value in tests only, never a production decoder input.

Five Pump App quote values differ. One retained example is signature
`33q5tphCAdmMDhdktYhgHFmzq4L2sF1NVHrFdw9EJCKjt1JBLeaQor6CcN6FqppmXuokAnKvg19MNDkVCav3DFUP`,
slot 469172106, prior view slot 469172105/version 1220. Predicted quote
271,798,995 versus executed 272,935,569 lamports; movement is 7 bps on both sides.
Raw forwarded input matches actual CPI. The full original live account cohort
was not retained for numeric replay, so the quote difference is not silently
classified as a solved state-drift issue or ignored as a successful exact match.
The largest relative quote difference is about 3.087% on a zero-bps trade;
all five differences and their public signatures remain in `acceptance-summary.json`.

Pump App local receipt lead P50/P95 is 10.963/23.516 ms; estimate-ready lead
9.978/21.525 ms. One estimate is 0.718 ms later than Yellowstone despite earlier
Entry receipt. These are matched same-transaction local observations, not chain
execution time or guarantees. The single new Jupiter counterpart matches pool,
side, quote and movement, with receipt/ready lead 9.561/8.701 ms. It is a one-case
result, not a distribution or broad Jupiter acceptance. There is no Axiom matched
estimate in this completed counterpart audit; its lead/parity remain Unknown.

Full attribution is retained in `audit-complete.json`. Three audit failures stay
Unknown rather than being assigned to an old/new profile or filled with zeros.
No early activation is enabled on incomplete
per-profile evidence. In particular, recognizing Axiom/Jupiter input is not
their real same-transaction estimate-parity acceptance. No qualifying new-profile
material prediction/Trigger/client simulation occurred in this window. Do not
claim that the six historical Bursts would now all activate or that live Shred
business acceptance is complete. The next gate is profile-specific live parity
and send-disabled full-chain evidence, retaining unchanged policy/readiness;
real sends and any account operations require separate authorization.

## Retained evidence

- `evidence/`: original six transactions/metadata, atomic banks, deployed image
  hashes, original/counterfactual SVM logs/results and helper source.
- `verification/`: workspace/targeted tests, Clippy/build logs and source hashes.
- `deployment-before.json`, `deployment-after.json`: read-only deployment fences.
- `monitor.sqlite3`, `searcher.log`, `monitor.log`, `resources.jsonl`:
  exact-run source records; `pipeline-analysis.json` and `signature-traces.json`:
  timestamped analysis and diagnostic limits.
- `audit-initial.json`, `audit-final.json`, `audit-additional-*.json`,
  `audit-complete.json`: bounded public-signature fetches and typed new/old-path
  attribution; supplemental diagnostics issue read-only RPC, not event-path RPC.
- `stopped.json`: this run's Searcher/Monitor stopped; the operator's proxy is
  intentionally left running. No Executor was started.

The compact original-input, controlled pricing/log and 59 real input/CPI
fixtures are repository files captured in commit `724ad2d`;
full banks stay outside Git. This task has not committed or pushed anything.

Follow-up numerical attribution, fresh Axiom comparison and the still-open
predicted client simulation gate are recorded in
[the closeout report](shred-router-closeout-2026-11-14.md).

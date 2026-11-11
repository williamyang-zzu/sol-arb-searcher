# Pool scope and wallet readiness follow-up — 2026-11-11

Base HEAD `9f190374289a4e976a25ed62250ebf7c61434b15`, initially clean; the user
committed the preceding read-only audit. This follow-up defines an acceptance
sample and diagnoses two historical cold wallet events. Pump v2 implementation
remains deferred. No Program, protocol pin, IDL, wire schema, funds budget,
strategy gate, route selection or real-send/account-operation permission changed.

## Pool-state scope for subsequent no-fund acceptance

Use the confirmed pool bytes at slot468063510 from the
[preceding audit](program-pool-audit-2026-11-11.md), not a new live READY proof.
The31 Pump pools separate into these disjoint diagnostic groups:

| Group | Count | Acceptance role |
| --- | --- | --- |
| Ordinary, virtual quote reserves0, pending fees0 | 1 | Preferred first basic simulation candidate, subject to current revalidation and all route/wallet prerequisites |
| Ordinary, nonnegative virtual quote reserves, nonzero pending fees | 14 | Additional candidates; effective reserve and fee/quote parity still require verification |
| Cashback | 1 | Separate supported-mode regression, including its wallet prerequisites |
| Negative virtual quote reserves | 6 | Excluded from positive acceptance under the present parser; compatibility remains unresolved |
| Holder-reward/new-mode flags | 9 | Deferred pending explicit compatibility review |

All sampled custom creator fee/editable-creator-fee/mayhem fields were zero/false.
The ordinary groups exclude holder reward and cashback; this says nothing about
unqueried global configuration or whole-market coverage. Only field compatibility
and parser acceptance are known. Even the preferred candidate is not proven
tradable. Current pool state, global/fee accounts, supported mint/token extensions,
vault relationships, Bin coverage, source/epoch/context/ingress proofs and wallet
certificates must qualify before later simulation. A live update can invalidate
the classification; never use this snapshot as a permanent allowlist or stale
eligibility proof.

The scope is diagnostic only: no production routing/filter policy was modified.
Searcher still uses its independent current structural/materialization checks.
Shred positive acceptance additionally requires a supported direct single-Swap
Legacy/v0 event, a strictly prior immutable cohort and useful readiness lead.
No v1 business support, CPI/multiswap or Pump instruction-v2 recognition was added.

## Two historical wallet misses

Original run:
`/root/mev/arb-runtime/runs/shred-write-repair-early-sim-10m-20261111T053156Z-58b15c`.
Read its Monitor database with SQLite read-only mode; join exact Trigger IDs.

| Event | Client receipt, Asia/Shanghai | Origin slot | Recorded admission |
| --- | --- | --- | --- |
| A (`uHMW…xPAY`) | 2026-11-11 13:36:19.083 | 468008135 | `wallet-prewarm-not-ready`, local check0ms |
| B (`4iJ7…pump`) | 2026-11-11 13:42:50.300 | 468009954 | `wallet-prewarm-not-ready`, local check0ms |

Both were executed fallback Triggers, not positive Shred predictions. They caused
no Burst, build or simulation. The original client explicitly disabled ATA
creation/closure and real sending. Historical aggregate samples report50 targets,
45 then46 READY, zero wallet query errors and cumulative38593 capacity deferrals.
This counter measures repeated admission attempts across worker iterations,
not38593 Tokens, Triggers, RPC calls or failed transactions.

Public management-journal metadata still has the2026-11-05 modification time and
matches the previously confirmed public signer. It contains50 records:
28Managed,15LegacyUnverified,7External, with no pending operation. Neither target
is in that persisted initial catalog. The readonly worker can replace eligible
External descriptors in memory without persisting them, so catalog absence is
**not proof** that either target never entered the historical in-memory view.
No private signing-key file was read or copied; the journal contains public
management metadata and was not changed.

### Current account evidence

A new public-key-only tool privately loaded `EXECUTOR_RPC_URL` and used the
previously supplied public signer. Between17:10:39–17:10:42 Asia/Shanghai it made
four read-only requests: genesis, two-mint batch, two derived-account batches.
Both mints are supported Token-2022 accounts. At confirmed contexts468068159 and
468068165 respectively:

- Both canonical **target ATAs are absent**.
- Shared WSOL is valid for both; volume and cashback WSOL prerequisites also pass.
- Consequently neither target qualifies for current account readiness. This is
  not an RPC failure, unsupported mint, or missing shared WSOL in this sample.

Current absence cannot reconstruct the exact historical first failed guard, or
prove no intervening external account operation occurred. The older logs did not
record that detail. Therefore the historical outcome remains two confirmed cold
skips with an unrecoverable per-guard subcause; do not retroactively label both
solely ATA creation lag or solely capacity rejection.

There are two distinct concrete blockers: absent target ATAs and capacity-bound
admission. A deterministic worker regression reproduces a full managed catalog
refusing a new target **even when that target ATA exists**. Existing-account reuse
still needs an admitted, verified local record;50 READY records elsewhere do not
prove a new Token is ready. Current max50 journal capacity also counts protected
inactive Managed/Legacy records. They cannot be deleted to free slots. The
Searcher route budget is independent.

An additional three-request public check at slot468068590 found the one ordinary
nonnegative sample whose mint is already in the catalog has valid current target
ATA/mint/shared prerequisites. This supplies a candidate for later no-fund
validation, not a live certificate, numeric quote check or simulation pass. Its
pool lies in the pending-fee group, so fee parity remains required. The preferred
zero-VQR/no-pending-fee sample is not in the persisted wallet catalog.

## Minimal diagnostic repair

- Typed local admission failures retain every original fail-closed condition,
  `try_read`, ingress time, lease accounting and cold-event rejection. Queue ingress
  logs the actual reason with the Trigger ID, public target and cashback requirement.
  No second query, wait, account operation or cold-event rescue is added.
- Monitor's existing `wallet-prewarm-not-ready` category remains unchanged; no
  schema/binary compatibility change is introduced.
- Background per-target verification logs distinguish missing/unsupported mint,
  invalid shared WSOL, absent/invalid target ATA, missing cashback and pending
  operation. They emit on status transitions; stored status is bounded by admitted
  records and removed with External eviction or confirmed closure. Valid account
  prerequisites are explicitly distinct from publishing a READY certificate.
- Periodic counters add actual required-target and admission-deferred-target
  counts, separate from cumulative retry counts.
- `wallet-public-audit` loads no signer, wallet actor, journal or Executor config;
  it permits only `getGenesisHash`/`getMultipleAccounts`, with bounded inputs,
  batches<=8, at most16 requests,512KiB responses,1s minimum spacing,10s timeout,
  no retry, redirect or endpoint fallback. It reuses production account validation
  and ATA derivation. Current prerequisite results do not certify historical READY.
- `.env.example` now precisely explains the existing50-record variable; no new
  variable or runtime default was added.

No capacity expansion, management-provenance deletion, creation or closing was
performed. Moving validation capacity independently of the ownership ledger would
be a separate design change, not a telemetry fix. If new accounts are needed,
fund operation budgets and exact authorization must be agreed separately.

## Verification and next gate

Actual Rust/Cargo **1.89.0**. Full locked/offline workspace regression:
**508 passed,0 failed,3 external Surfpool scenarios ignored/not run**. This includes
five new tests covering admission reasons/cold-ingress preservation, nonblocking
state contention, existing expiry/cashback/drain guards, full managed capacity
despite an existing ATA, and absent versus invalid ATA diagnostics. Initial
restricted execution denied four loopback bindings; the same source was rerun
with loopback permission as part of the passing full workspace run. The existing
Monitor4000-attempt pressure test also completed successfully.

Strict workspace/all-target Clippy and format checks passed. All three application
Release binaries plus the public-only diagnostic were built with `--locked
--offline`. No production services started. Seven total public RPC requests
succeeded, with zero observed errors/429/retries. No operator signing-key file reads, simulations,
account operations, real sends, commit or push.

Next is a separately prepared no-send end-to-end run using a currently revalidated
candidate with existing qualified wallet state, independently disabling ATA
creation/closure. The two expired historical events must not be replayed as
eligible triggers. Positive current account evidence alone does not close
route/fee/Program simulation, major Shred prediction, or useful lead gates.

Evidence directory:
`/root/mev/arb-runtime/runs/pool-wallet-readiness-audit-20261111T090659Z-c7ed43`

Files: `pool-candidate-scope.json`, `historical-triggers.json`,
`wallet-current-prerequisites.json`, `wallet-rpc-evidence.jsonl`,
`wallet-query-completion.json`, `existing-ordinary-candidate/`,
`workspace-test.log`, `workspace-test-exit.json`, `summary.json`, `verification.json`.
The full per-event public identities stay in this private operational directory.

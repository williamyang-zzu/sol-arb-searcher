# Executor wallet readiness operations

The opt-in implementation follows ADR-086 and the approved
[proposal](executor-account-prewarm-proposal.md). This page describes operational
boundaries; exact verification evidence is in [work-status](work-status.md).

## Data flow

Searcher publishes `AccountPreparationFeed.Subscribe` on its existing local
Candidate/Trigger server. It follows bounded prewarm membership, not a synthetic
opportunity ranking. Metadata may be known before full route readiness. Both
the original route proof and an independent wallet proof must qualify.

Executor batches canonical target ATA, mint, shared WSOL and cashback requirements
through `EXECUTOR_RPC_URL`, at most8 accounts per request by default (configurable
1..100 using `ATA_PREPARER_RPC_BATCH_SIZE`). One wallet query is admitted per second;
it has a separate query budget from Sender. It renews proofs approximately every
30 seconds with a 60-second expiry measured from batch start. This is finite
account-validation evidence, not a reservation of balances against external
wallet activity. Chain execution remains authoritative.

The small default follows this server's read-only comparison:one public account
and repeated2/8-entry requests succeeded,while32/64-entry requests timed out at
the configured3000ms. These are request-path observations,not a universal Helius
API limit or proof of a particular provider-side cause. A fragmented32-account
loopback response decodes successfully. Keep batching independent of rate and
trading cadence;never bypass validation or silently change the endpoint.

At Trigger ingress a nonblocking local permit is acquired when already ready.
The original ingress instant survives queueing and duplicate delivery. A later
certificate or recovery cannot make an initially cold event eligible. Each
activation and send rechecks local evidence, event/source/blockhash guards.
Cold events are skipped; no account RPC or account operation runs on that path.
Background blockhash/outcome RPC and an explicitly requested simulation still
use RPC. Pure local builds do not prove successful on-chain simulation.

Short-Burst configuration must keep `EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS`
positive and no greater than `EXECUTOR_BURST_DURATION_MS`. Apply it to both
Searcher and Executor; a 1000ms Burst needs an age at most1000ms rather than the
10000ms default. Validate the real native parsers before starting fund-capable
workers; fake-process wrapper tests alone do not cover this cross-field rule.

## No-fund acceptance settings

Override these independently; do not infer them from signal mode:

```ini
SEARCHER_SIGNAL_MODE=yellowstone
SEARCHER_PREWARM_ENABLED=true
EXECUTOR_ACCOUNT_PREWARM_ENABLED=true
EXECUTOR_SEND_ENABLED=false
ATA_PREPARER_ENABLED=false
ATA_PREPARER_ALLOW_CREATE=false
ATA_PREPARER_ALLOW_CLOSE=false
EXECUTOR_DRY_RUN_SKIP_ACCOUNT_READINESS=false
```

Use `EXECUTOR_SIMULATE_ONLY=false` for local-build observation, or explicitly
`true` for RPC simulation. Both have real sending disabled. Missing accounts
stay unready in this acceptance; do not create them to obtain a passing sample.
Always launch Monitor then Searcher then Executor, use one private run directory,
explicit database/socket/state paths and same-source Release binaries.

## State and budgets

The v2 journal defaults beside `ATA_PREPARER_STATE_FILE`, with extension
`wallet-v2.json`; `ATA_PREPARER_WALLET_STATE_FILE` overrides it. The old catalog
is read-only for migration, checked against network/signer/canonical addresses,
and its entries become protected `LegacyUnverified`, not managed ownership.
Never mix wallets, delete catalogs to regain quota, or put runtime files in Git.
Input journals are bounded to 1 MiB. Files are atomically persisted with mode0600.

`ATA_PREPARER_MAX_TARGET_ATAS` bounds the shared journal/validation directory,
not just new creations or active Searcher routes. It counts distinct
`(mint, token_program)` records across Managed, LegacyUnverified and External
ownership, defaults to50, and accepts1..80. Multiple routes share one record.
Protected retained records continue occupying capacity even if inactive. New
targets can be deferred despite an already existing ATA when no safely replaceable
External descriptor is available. Do not delete management provenance to recover
slots or mistake a full directory for a missing on-chain ATA. The Searcher route
budget is independent; capacity is not a spending authorization.

A descriptor with a pending account operation is never eligible for replacement,
including an External record whose Create has not yet established ownership.
Directory changes and restart recovery retain that record and its reservations
until outcome, fee and account evidence complete reconciliation. A missing record
is a fail-closed invariant error; it cannot justify dropping the operation or
releasing its budget.

The independent flags, finite timings and budgets are documented in
[.env.example](../.env.example). Budgets remain zero until the operator chooses
values. A positive monotonic `ATA_PREPARER_BUDGET_EPOCH` identifies an authorized
fund-enabled session; reusing it preserves the Smoke creation count across
restart. Advancing it does not reset rolling 24-hour starts or cumulative
maintenance fees. The Smoke cap includes startup and background creation attempts.

Managed/unknown records occupy slots until safe reconciliation; capacity never
frees by forgetting them. Unknown legacy rent blocks new rent authorization.
Creation/closure receipts are immutable per-signature JSON files in the journal's
`wallet-operations` sibling directory. Actual fees and rent paid/returned are
separate from arbitrage fees and profit. Unknown results reserve funds and slots.

## Recovery limitations and diagnostics

Directory loss means unknown references: revoke admission, preserve membership,
freeze directory-driven operations and never treat it as an empty set. Reconnect
requires a newer epoch/sequence and resets continuous readiness. Replayed frames
do not renew its lease. Shared account prefixes/extensions are checked fail closed.

Queue, Active/Pending, building/submitting permits and last-valid-height watermarks
protect accounts. Automatic closing applies only to confirmed managed ownership,
zero token balance, zero references, idle grace and safe drain evidence. Shared
WSOL/cashback accounts and external/legacy accounts are never auto-closed.

For crash safety, a send-enabled actor persists an upper allowed transaction
expiry before publishing readiness. It reserves512 block heights beyond the
latest observed last-valid height;the send path checks only the cached bound.
Beyond it,skip until background renewal—never write disk or query RPC on a tick.
The bound does not change transaction validity,fees,amounts or scheduling policy.

Recovered protected records remain held until finalized height strictly exceeds
the **recovered** durable bound. Releasing that hold does not release current
queue/Active/Pending/use permits or newer in-flight expiry guards. Records with
no historical bound cannot acquire one retroactively from a new blockhash;
they remain protected. LegacyUnverified/external ownership still cannot auto-close.
Real fund-enabled restart/reclamation acceptance remains unrun and requires
separate bounded authorization.

A same-host lock is named from public genesis/signer identity under `/tmp`.
An unclean process exit can leave it behind. This lock requires the same shared
temporary filesystem namespace;cross-PrivateTmp/container ownership is not covered.
Never remove a lock while an owner
may still run; prove the exact owner has stopped and investigate first. Multiple
hosts controlling one wallet are outside this ownership guarantee.

`cargo run --release --locked -p sol-arb-executor-client --example
wallet-readonly-probe -- --single-account` is an optional query-only diagnostic.
It requires explicit local-build mode with readiness checks and independently
disabled legacy ATA preparation/create/close;the application loads configuration
internally. `--batch-shape` compares repeated public-account request sizes within
a15-second query deadline. This tool has no scheduler;its completion exit code
alone is not wallet readiness or full-chain acceptance. Use private logs and the
same state-path overrides as the run;never source configuration from a shell.

`wallet prewarm diagnostics` reports target/ready counts, known/unknown rent,
pending reservations, local hits/misses, batch failures and query admissions.
Query admissions count requests started by the local budget, not physical wire
requests or per-event RPC counts. `local wallet trigger admission checked` gives
ingress-to-check and local check latency; match actual event/build identities in
the private Monitor database. A zero sample count is not a successful hot-path
acceptance, and unchanged historical reports are not retroactively completed.

## Latest acceptance boundary

2026-11-03:final461 native tests pass,3 external Surfpool scenarios remain
ignored. The earlier send-disabled observation skipped all10 Triggers and did
not establish positive construction/simulation;its4 target ATAs were absent.
A subsequent separately authorized600s live Smoke obtained1 positive local
wallet-ready Trigger/Burst,930 broadcasts with complete known revert results,
16 confirmed ATA creations and0 closes. The first pair's signatures,chain
positions,72ms detection→submission and12ms submission→ACK are archived in
[latency-baselines.md](latency-baselines.md),with unknown execution-time limits.
See work-status for exact budgets/costs,reconnect and skipped-tick evidence.
This is one positive path,not broad coverage,profitability,automatic-close or
fund-enabled crash/reclamation acceptance. It does not retroactively pass the
earlier missing-account simulation gate or authorize further sending.

2026-11-05:separately authorized1200s Smoke with1000ms/max50-attempt Bursts and
max40 new ATAs completed:3 Bursts/2 Tokens,124 ACKed landed reverts,all outcome/
detail/financial/index records complete,12 new ATA creations,0 closes. First
detection→submission30/38/43ms,ACK6/6/27ms,target→first landed slot gaps1/2/1.
See the same baseline document and work-status for failed-start correction,
costs,cold skips and limits. This broadens samples without establishing successful
simulation,profitability,automatic closing or crash-reclamation acceptance.

The query-only diagnostic also supports `--check-mints /private/public-mints.json`
for up to16 public mint strings in an input bounded to8192 bytes. Its query
deadline is60s and it reports boolean current prerequisites by input index,
without printing addresses. This is post-run evidence,not a historical snapshot
or permission to repair/replay an expired Trigger.

For a diagnostic that never loads a signing key, use the separately built
`wallet-public-audit` example with one private run directory containing
`wallet-public-input.json`: a public `signer` string and1..8 `targets`, each with
public `mint` and explicit `needs_cashback`. It privately loads only
`EXECUTOR_RPC_URL`, checks mainnet genesis, and reads confirmed accounts in batches
of at most8, with at least1s request spacing,10s timeouts and no retry/redirect.
It does not instantiate Executor configuration, a signer, wallet actor or journal;
there are no simulation, account-operation or sending methods. Output files are
create-new/mode0600. Current prerequisites do not prove historical ingress or a
live READY certificate. The existing `wallet-readonly-probe` does load its configured
signer internally; use the public-key-only tool when that is unnecessary.

Local admission now logs `local wallet ingress not ready` with Trigger ID and a
finite reason: directory unknown/stale/re-established, unadmitted entry, missing/
expired/future or post-ingress certificate, missing cashback, draining, stopped or
local-state contention. These are the actual initial local guard results; no new
RPC, wait, rescue or eligibility rule is added. Monitor retains the compatible
`wallet-prewarm-not-ready` category. Background `wallet target verification changed`
logs distinguish missing/unsupported mint, invalid shared WSOL, absent/invalid
target ATA, missing cashback and pending operation. A valid prerequisite message
is not itself proof publication. Transition state is bounded by admitted records.
Periodic diagnostics add `required_targets` and `admission_deferred_targets`.
`capacity_deferred` remains cumulative admission attempts, not distinct Tokens,
Triggers, RPC requests or failed transactions.

The separate `route-state-audit`/`route-unsigned-sim` examples can inspect one
current exact route and simulate its pinned instruction without loading a signing
key. Their finite RPC bank/snapshot checks and direct current wallet validation
are diagnostic evidence, not proof that the live wallet actor had a pre-ingress
certificate or that a Trigger passed the production Feed. See the
[2026-11-11 sample and its limits](candidate-route-simulation-2026-11-11.md).
`--accounts-only` makes no simulation and checks ABI metadata in batches<=8;
empty unchecked/optional PDAs require interpretation, not automatic creation.

2026-11-14 directed no-fund audit:three received Triggers share one admitted
Token-2022 target with target-ata-missing before ingress. Six public-key-only
RPC reads corroborate current absence; shared/mint prerequisites are valid.
Certificate-missing is expected with independent create=false and is distinct
from admission capacity. A new actor regression verifies this boundary and
forbids rescuing old ingress after later mock external preparation. See
[the directed audit](shred-readiness-gap-audit-2026-11-14.md); no account operation
or positive real predicted-source client simulation is performed.

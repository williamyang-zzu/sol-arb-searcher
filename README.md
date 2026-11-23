# sol-arb-searcher

An off-chain Rust system for maintaining supported Solana market state,
constructing calls to the separately deployed `sol-arb-executor` Program,
broadcasting bounded event-triggered bursts of signed transactions, and
monitoring their outcomes.

The first runnable Rust implementation covers public-chain ingestion,
cold-start/gap reconciliation, supported-pool state, a versioned bounded
activation trigger feed, a retained latest-state compatibility feed, pinned
executor instruction construction, reusable-ALT v0 transactions, signing,
bounded event scheduling, and RPC broadcasting. Real sends remain disabled by
default and fail closed.

## Workspace layout

```text
apps/
  searcher/          chain ingestion, pool state, candidate preparation
  executor-client/   transaction construction, signing, scheduling, broadcast
  monitor/           independent signature outcome tracking and statistics
crates/
  contracts/         versioned transport-neutral process contracts
  candidate-feed/    internal gRPC latest-state transport
  trigger-feed/      internal gRPC non-durable event transport
  protocol-adapters/ pinned PumpSwap, Meteora, and token decoding boundary
  executor-program-client/
                     pinned on-chain Program instruction/account construction
  monitor-client/    non-blocking typed operational-event delivery
```

`searcher` supplies selected token/pool-pair execution requests to
`executor-client`. The two are separate processes even when deployed on one
host. Their shared contract is transport-neutral so a later deployment may
place them on separate hosts without merging their responsibilities. `monitor`
is an independently runnable, same-host operational journal: typed events cross
a private Unix socket, one writer batches them into SQLite WAL, and a separate
collector resolves public signatures to landed, reverted, or expired terminal
states. Searcher and Executor perform no socket, RPC, serialization, or disk I/O
on their hot-path task.

Each crate has a local `AGENTS.md` describing its scope, forbidden coupling,
deferred choices, and minimum verification requirements.

## Runtime flow

1. `sol-arb-searcher` opens Yellowstone gRPC account, successful-transaction,
   and slot
   streams before taking discriminator-filtered Pump Pool and Meteora Pair
   directory snapshots. It joins directories by mint into a compact relationship
   universe without hydrating execution accounts for every route, replays
   coalesced updates by `(slot, write_version)`, and publishes nothing until the
   directory is synchronized. A compatible compact public-state checkpoint may instead
   resume through a provider-covered bounded `from_slot` interval; every unsafe
   or incomplete case falls back to the fenced full snapshot. WSS remains an
   explicit rollback transport. `SEARCHER_SNAPSHOT_RPC_URL` may isolate
   directory reads from ordinary RPC with no silent provider fallback. A
   Successful swaps are normalized into a separate bounded lane so transaction
   bursts cannot block authoritative account-state recovery. Standard WSS is
   not accepted by the production ranker because Anchor self-CPI event payloads
   are not guaranteed to appear in logs.
2. In the default `material-event` mode, only a deduplicated successful Swap
   already mapped through the Pump/WSOL and Meteora/WSOL intersection can
   trigger work. Searcher applies the configured material-size and same-pool
   movement filter, anchors the triggering pool, and deterministically selects
   one structural route from the compact universe. It does not require an
   opposite-venue trade or use a cross-venue observed-price gap as admission.
3. A passing event pins one exact route for bounded on-demand preparation.
   Searcher resolves the token Program, reserves, pool reserve eligibility,
   public fee state, bitmap and drift-aware BinArray coverage only then. A
   structurally ready route with a current account snapshot becomes one
   snapshot-bounded Trigger Feed activation; the Program remains authoritative
   for executable quotes, direction, complete fill and profit.
4. `sol-arb-executor-client` consumes Trigger Feed through a tiny FIFO. Overflow
   drops the oldest pending event, disconnect clears pending events, and
   snapshot/event validity is checked before and after account readiness. One
   accepted activation starts an immediate, fixed-cadence bounded burst.
   Globally there is at most one active burst and one short-lived pending
   candidate; preemption compares only the new and active trigger price moves.
   The prior rolling Top-10/fixed-cadence scheduler remains available only when
   both processes explicitly select `historical-spam`.
5. Each burst attempt uses a fresh cached blockhash, a distinct submission
   nonce/signature, the pre-created reusable ALT,
   compute-budget instructions, and the pinned executor ABI. Fixed amount is
   the default; opt-in dynamic amount mode delegates a configured bounded range
   to the Program and requires best-direction execution. Broadcast runs in a
   bounded background task and never waits for the preceding confirmation.
6. When explicitly enabled, Searcher and Executor copy only bounded public
   lifecycle events into an in-process `try_send` queue. A background delivery
   worker retries the local Unix socket until SQLite commit acknowledgement.
   The Monitor journal projects burst lifecycles and distinct attempts for
   deterministic replay and post-run queries while
   never selecting, signing, broadcasting, or retrying a transaction.

For a systemd Linux server, the documented deployment scripts build and install
all three binaries, then start them in the strict order Monitor -> Searcher ->
Executor Client with endpoint readiness checks. See
[`docs/server-operations.md`](docs/server-operations.md).

Searcher emits a throttled, address-free
diagnostic snapshot every minute. The same low-frequency pass reconciles the
registry. It reports only aggregate ingestion, pool-join, event-funnel,
materialization, fee-filter, and freshness counts; endpoints, credentials and
wallet material are excluded.

The execution mode may be `best-direction`, `pump-to-meteora`, or
`meteora-to-pump`. Searcher selection and executor direction remain separate;
the first mode leaves direction selection to the on-chain Program.

Amount selection is independently configured. `AMOUNT_SELECTION_MODE=fixed`
uses the existing `WSOL_AMOUNT_IN`. `dynamic` uses
`WSOL_MIN_AMOUNT_IN`/`WSOL_MAX_AMOUNT_IN`, is accepted only with
`EXECUTION_MODE=best-direction`, and leaves the actual amount to the on-chain
Program's current-state bounded optimizer. This does not alter Material Event
selection, burst cadence, Feed contracts, CU envelope settings, or minimum
profit enforcement.

## Configuration and safe startup

Copy `.env.example` to an untracked `.env` and replace placeholders locally.
Searcher and Executor Client use separate RPC variables so they can later run
on different hosts. Candidate thresholds remain local configuration, not
shared contracts or logs.

For manual local development with Monitor disabled, start Searcher before
Executor Client. When `MONITOR_ENABLED=true`, start Monitor first:

```bash
cargo run -p sol-arb-monitor -- serve
cargo run -p sol-arb-searcher
cargo run -p sol-arb-executor-client
```

The systemd deployment path performs this ordering and readiness validation
automatically; do not use the manual commands as the physical-server runbook.

`EXECUTOR_SEND_ENABLED=false` is the safe default. Mainnet sending additionally
requires the explicit acknowledgement value. The client never creates an ALT
inside the send path and rejects missing, deactivating, or not-yet-activated
tables.

The hot path also requires the trader's WSOL ATA, target-token ATA, and (for a
cashback coin) cashback WSOL ATA to exist. Readiness checks and separately
authorized idempotent ATA preparation run outside the send loop. Target ATAs
are kept in a persistent, bounded 50-entry LRU catalog; a candidate is
suppressed when its accounts cannot be prepared safely.

`EXECUTOR_SMOKE_MODE=true` selects a bounded live-send acceptance mode. It
requires explicit duration, broadcast-count, and new-target-ATA limits, stops
creating attempts when either runtime or broadcast limit is reached, and then
performs bounded reporting. With Monitor enabled, Executor writes a provisional
submission report and `*.broadcasts.json` manifest without repeating full RPC
collection; Monitor exports the exact-run `*.monitor.json` financial report.
Missing fields remain unknown, and block index completion is independent. With
Monitor disabled, Executor retains bounded standalone terminal collection. The
default continuous mode does not apply these per-run limits; the global
50-target-ATA safety cap still applies. Smoke mode and one-shot simulation are
mutually exclusive.

For same-host service installation, data retention, health checks and replay
commands, see [Monitor operations](docs/monitor-operations.md). The Monitor is
disabled by default; enabling it does not enable transaction sending.

The sibling executor repository's TypeScript mainnet smoke sender was used only
as an auxiliary parity reference for compute-budget ordering, v0/ALT handling,
blockhash refresh, fixed cadence, and broadcast/confirmation separation. The
vendored IDL and lock files remain the ABI authority.

## Surfpool integration

The repository now owns an explicitly gated Surfpool E2E harness under
`tests/surfpool/`. It validates real PumpSwap/Meteora account decoding through
Searcher candidate construction and the Rust Executor Client's atomic v0
submission. It accepts only a hash-matched Executor `.so`, generates an
ephemeral local trader, passes only loopback RPC to Rust, executes one
controlled transaction, and tears all local state down afterward.

The scenario matrix includes both fixed directions, both fixed-amount
best-direction outcomes, and dynamic best-direction forward/reverse outcomes.
All use the same direction-neutral one-to-four BinArray coverage contract.

See [the Surfpool harness guide](tests/surfpool/README.md). The ignored Rust E2E
is never executed by ordinary `cargo test --workspace`; the outer gated harness
must start the isolated Surfnet first.

The gated harness also covers the default Material Event boundary from
deterministic, universe-mapped `SwapObservation` values through the production
detector, cross-venue route validation, Trigger Feed, two absolute burst ticks
with distinct transactions, and `simulateTransaction`. Live Yellowstone transport remains a separate
read-only acceptance test rather than being replaced by a local mock.

## Repository boundary

- `sol-arb-searcher` owns public-chain ingestion, protocol state adapters,
  candidate preparation, executor instruction construction, transaction
  submission, and outcome monitoring.
- `sol-arb-executor` owns on-chain account validation, supported PumpSwap and
  Meteora CPI execution, atomic rollback, and minimum gross WSOL profit checks.
- Each executor transaction contains one target token and one PumpSwap/Meteora
  pool pair. Candidate selection across multiple pools remains off-chain.

## Language boundary

- Rust: production logic, integration tests, and performance tests.
- TypeScript: official-SDK parity and auxiliary analysis only.
- Shell: controlled environment startup and CI orchestration only.

## Documentation

- [Atomic arbitrage research backlog](docs/atomic-arbitrage-research-backlog.md):
  three deferred extensions, atomic-settlement boundaries and future acceptance gates.
- [Build environment](docs/build-environment.md): pinned native Rust toolchain,
  optional test tools, host prerequisites and safe build-only commands.
- [Context handoff](docs/context-handoff.md): stable system context and staged
  implementation scope.
- [Development and testing handoff](docs/development-testing-handoff.md):
  current runtime modes, module ownership, change-impact rules and test ladder.
- [Remote deployment handoff](docs/remote-deployment-handoff.md): first
  physical-server acceptance procedure and authorization boundaries.
- [Architecture decisions](docs/architecture-decisions.md): accepted and
  deferred decisions.
- [Executor contract](docs/executor-contract.md): client-facing Program ABI and
  execution invariants.
- [Protocol contracts](docs/protocol-contracts.md): pinned PumpSwap/Meteora
  decoding and compatibility boundary.
- `executor-version.lock`: executor commit and artifact hashes.
- `protocol-versions.lock`: official protocol sources and IDL hashes.

## Security boundary

This repository must not contain or expose RPC credentials, API keys, wallet
files, private keys, keypairs, seed phrases, mnemonics, or private
opportunity-selection rules. Real mainnet sends and other external mutations
require explicit authorization; simulation and controlled fixtures are the
default verification paths.

See [AGENTS.md](AGENTS.md) for the complete development and operational rules.

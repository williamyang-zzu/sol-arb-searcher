# Architecture decisions

This file records stable decisions that future conversations should inherit.
It intentionally omits proprietary candidate-selection and ranking logic.

## ADR-001: Keep the on-chain executor and off-chain searcher separate

- Status: accepted
- Decision: `sol-arb-executor` remains an independent Anchor repository;
  `sol-arb-searcher` is an independent Rust repository.
- Rationale: the Program has a narrow, auditable execution boundary, while the
  off-chain system can evolve its data ingestion and transaction transport
  without forcing Program upgrades.
- Consequence: compatibility is managed through the vendored IDL and
  `executor-version.lock`, not an implicit dependency on the executor's `main`
  branch.

## ADR-002: Keep search, state maintenance, and submission in one Rust workspace

- Status: accepted
- Decision: chain ingestion, pool-state maintenance, candidate evaluation,
  executor client construction, submission, and monitoring live in one Rust
  repository with typed crate boundaries.
- Rationale: shared types and in-process options reduce hot-path serialization
  overhead while a workspace still permits independent binaries/processes.
- Consequence: modules must not communicate through untyped global state.

## ADR-003: Rust is the production hot-path language

- Status: accepted
- Decision: implement latency-sensitive production components in Rust.
- Rationale: predictable performance, strong typing, and direct access to the
  Solana Rust ecosystem.
- Consequence: small auxiliary scripts may use another language only when they
  are outside the production hot path and do not become a second source of
  truth for transaction construction.

## ADR-004: Preserve both executor routing modes

- Status: accepted
- Decision: the client supports fixed-direction instructions and
  `execute_best_direction`.
- Rationale: fixed direction is the lower-CU fast path when direction is already
  known; on-chain direction selection reduces dependence on a stale client-side
  direction decision for small fixed-size attempts.
- Consequence: shared account construction must be identical across modes and
  both paths require regression coverage.

## ADR-005: Keep amount fixed for the initial on-chain selection path

- Status: accepted for the first milestones
- Decision: pass one `wsol_amount_in`; do not search for an optimal amount in
  the current Program/client contract.
- Rationale: dynamic amount optimization adds quote work, implementation risk,
  and compute cost that are not required to validate the initial pipeline.
- Consequence: dynamic sizing is deferred and must be introduced through a
  separately reviewed design.

## ADR-006: Use v0 transactions and reusable ALTs

- Status: accepted
- Decision: compile account-heavy executor calls as v0 transactions using
  pre-created, activated Address Lookup Tables.
- Rationale: the combined Pump and Meteora account set exceeds practical legacy
  message limits.
- Consequence: ALT lifecycle management is an explicit operational concern and
  must not occur automatically inside a latency-sensitive send loop.

## ADR-007: Decouple sender and outcome monitor

- Status: accepted
- Decision: construction/signing/broadcast scheduling proceeds independently
  from per-signature confirmation monitoring.
- Rationale: waiting for transaction N would introduce avoidable spacing before
  transaction N+1.
- Consequence: all jobs need unique identifiers, bounded in-flight work,
  idempotent handling of uncertain RPC acknowledgements, and durable terminal
  outcome records.

## ADR-008: Secrets remain outside source and observability data

- Status: accepted, mandatory
- Decision: `.env`, RPC credentials, API keys, wallet/keypair material, seed
  phrases, and private strategy configuration are never read into documentation
  or emitted in logs/reports.
- Rationale: exposure creates direct financial and operational risk.
- Consequence: configuration validation must operate on redacted metadata or
  explicit user confirmation; broadcaster nodes should not receive private key
  material when a signed-transaction distribution design is used.

## ADR-009: Keep alternative transports optional

- Status: deferred
- Decision: normal RPC/TPU submission is sufficient for the first pipeline.
  Jito bundles, durable nonce flows, and multi-machine rebroadcast may be added
  behind transport interfaces after separate measurement and review.
- Rationale: these mechanisms change fee, freshness, concurrency, and failure
  semantics and should not complicate the initial implementation.

## Decision update rule

When a decision changes, do not silently rewrite its history. Mark the old ADR
as superseded, add the replacement decision, update the executor pin if needed,
and add regression evidence. Do not record private strategy parameters in ADRs.


# Context handoff

## Purpose

This document transfers the stable, non-secret context needed to develop
`sol-arb-searcher` without depending on a single long-running Codex thread. It
intentionally excludes private opportunity-discovery logic, pool-ranking rules,
credentials, wallet paths, mainnet run configuration, and historical secret
material.

## System boundary

The system is split into two repositories:

- `sol-arb-executor`: an Anchor Program that validates accounts, performs the
  supported PumpSwap AMM and Meteora DLMM CPI route atomically, enforces the
  requested minimum WSOL profit, and emits execution events.
- `sol-arb-searcher`: an off-chain Rust application that observes supported
  public chain state, maintains candidate route inputs, builds executor calls,
  schedules broadcasts, and monitors results.

The searcher must not duplicate or weaken executor safety checks. The executor
IDL and on-chain account validation are the final authority for whether a route
can execute.

## Accepted product scope

The first production-oriented searcher should contain the following logical
modules, with typed boundaries between them:

1. Chain ingestion: consume public account/transaction updates and normalize
   them into internal events.
2. Pool registry: maintain the latest supported PumpSwap and Meteora account
   relationships and freshness metadata.
3. Candidate evaluation: select which prepared route candidates are eligible
   for transaction construction. Its proprietary decision rules are private
   and are not specified in this repository-level handoff.
4. Executor client: derive accounts, construct Anchor instruction data, order
   remaining accounts, and compile v0 transactions against the pinned IDL.
5. Submission pipeline: construct/sign on schedule, broadcast without waiting
   for prior confirmations, and apply bounded retry/idempotency rules.
6. Outcome monitor: track each signature independently and record broadcast
   timing, relevant slots, transaction index, success/revert/expiry, error
   class, compute units, and fees.

These modules belong in one Rust repository so they can share types and avoid
serialization overhead in the hot path. They may run as separate binaries or
processes where fault isolation and latency require it.

## Executor capabilities the client may use

The pinned executor exposes:

- a fixed PumpSwap-to-Meteora path;
- a fixed Meteora-to-PumpSwap path;
- an on-chain best-direction path that evaluates the two supported directions
  for one supplied amount and executes an eligible direction atomically.

All three modes accept an exact maximum route input amount in WSOL base units
and a minimum gross WSOL profit in lamports. The Program does not search for an
optimal input size. Dynamic amount optimization remains outside the current
contract.

The executor supports legacy SPL target tokens and a deliberately restricted
Token-2022 subset. It also accepts the Pump accounts required by the current
cashback-capable interface. Exact accounts and limitations are documented in
`executor-contract.md` and the vendored IDL.

## Transaction pipeline decisions

- Use v0 transactions plus a reusable, already-activated ALT for the large
  account set.
- Keep transaction construction/signing and status monitoring decoupled.
- Schedule broadcasts from absolute target times rather than sleeping after
  each RPC response.
- Give every newly signed transaction a unique signature and track it through a
  terminal state: success, reverted, or expired.
- A repeated broadcast of the exact same serialized signed transaction is the
  same transaction, not a new attempt. Never regenerate a signature merely
  because an RPC acknowledgement is uncertain.
- Compute-unit limit and compute-unit price are client transaction settings,
  not executor instruction arguments. Simulate representative paths before
  changing their production defaults.

## Current non-goals and deferred work

- On-chain or off-chain optimal-size search is not part of the first searcher
  milestone.
- Jito bundle submission, durable nonce flows, and multi-machine rebroadcast
  are optional later transports, not prerequisites for the initial pipeline.
- Supporting arbitrary DEX programs, arbitrary Token-2022 extensions, or
  unvalidated transfer-hook accounts is out of scope.
- No document in this repository should disclose the private candidate scoring
  or opportunity-selection strategy.

## First implementation milestone

The next conversation should first scaffold a Rust workspace and define stable
types/interfaces for ingestion, pool snapshots, executor account bundles,
transaction jobs, broadcast receipts, and terminal outcomes. It should then
implement deterministic IDL-based instruction construction and offline tests
before connecting a live RPC source or enabling any real transaction send.


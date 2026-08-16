# Searcher process instructions

## Scope

This binary owns public-chain ingestion, normalized update handling, pool-state
maintenance, candidate preparation, and publication of execution requests. It
does not construct, sign, or broadcast Solana transactions.

## Required boundaries

- Consume PumpSwap and Meteora state only through `arb-protocol-adapters`.
- Exchange data with the executor only through versioned types from
  `arb-contracts`; do not pass process-local pointers or protocol SDK objects.
- Keep ingestion independent from candidate evaluation so either side can be
  replayed and tested deterministically.
- Attach source slot, snapshot version, and freshness metadata to every
  published request.
- Keep private eligibility, ranking, and target-selection rules out of public
  documentation, fixture names, logs, and shared contracts.

## Deferred choices

The concrete subscription provider, inter-process/network transport, storage
engine, and ranking policy are intentionally not selected by this skeleton.
Introduce them behind local interfaces only after review.

## Verification

Use Rust unit and replay tests for normalization, out-of-order updates,
freshness handling, pool-registry transitions, and publication idempotency.


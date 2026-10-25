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
- Snapshot application alone must not mark the registry Synced. On Yellowstone,
  require the current connection's Completed-slot fence to be consumed through
  the account FIFO at or beyond the snapshot/dependency context. The live slot
  watch cannot authorize publication or a runtime Replay cursor.
- Synced is consistency, not live readiness. Require a fresh independent ordinary
  RPC head plus advancing current-connection FIFO consumer progress (ADR-074).
  Emit periodic full-state health leases; never replace latest candidates with
  a health-only payload that loses reconnect state. Fail closed on unavailable
  evidence; do not weaken Replay fences or substitute materialization slots.
- Preserve the pinned provider's account slicing semantics: oversized slices
  are skipped, not clamped. Mixed-layout subscription changes must retain all
  required prefixes, field offsets and bounded support-account payloads.

## Optional Entry signals

The accepted runtime is no longer an unselected skeleton: Yellowstone/RPC,
typed gRPC feeds, Material Event scheduling and the independent Monitor journal
are implemented. Optional Entry integration is described in ADR-077,
`docs/shred-integration.md` and `docs/work-status.md`; read the narrower
`src/shred/AGENTS.md` before changing it.

- `SEARCHER_SIGNAL_MODE` selects exactly one signal policy. Yellowstone remains
  authoritative for account state/recovery in all modes.
- Predictions are NOT successful Swap observations or proof of profitability.
  Shadow cannot activate a predicted trigger. Unknown calls/state fallback.
- Preserve actual baseline slots/versions and current connection epoch checks;
  relax target-slot preparation only for explicitly predicted evidence.
- Local generated/loopback tests are not real provider or server acceptance.

## Verification

Use Rust unit and replay tests for normalization, out-of-order updates,
freshness handling, pool-registry transitions, and publication idempotency.

Run `cargo test --locked -p sol-arb-searcher --test runtime_recovery` when
changing snapshot completion, FIFO control markers or runtime Replay assembly.
This test starts the actual Searcher binary against loopback mocks without
loading operator configuration or accessing a wallet.


# Monitor process instructions

## Scope

This optional binary independently tracks submitted signatures, classifies
terminal outcomes, and produces redacted execution statistics. It must not
select opportunities, sign transactions, or trigger retries by itself.

## Required boundaries

- Consume attempt identities and public signatures through `arb-contracts`.
- Treat RPC acknowledgement as non-terminal; monitor until success, revert, or
  blockhash expiry can be established.
- Record observed/broadcast/landed slots, transaction index, timing, CU, fees,
  and normalized plus redacted original errors when available.
- Keep collection separate from reporting so records can be replayed.
- Never emit RPC credentials, wallet paths, serialized secret material, or
  private candidate-selection metadata.
- Monitor schema 4 separately records configured and chain-paid Sender tip,
  transport and ACK latency. Preserve the old net-after-transaction-fee field;
  complete net profit must also subtract the actual paid SOL tip. Unknown chain
  evidence is not zero. See `docs/helius-sender.md`; migrate databases additively
  and upgrade all process binaries together.

## Deferred choices

- Preserve separate terminal, metadata and index completeness; never block
  terminal persistence on a detail/block RPC. Shared query concurrency/rate
  budgets, slot single-flight and durable deferred work are mandatory.
- Exact-run `smoke-report` reads only SQLite and public-signature manifests.
  Unknown totals must remain null. Enrichment cannot double-count Burst costs
  or regress terminal state. See ADR-070 and `docs/monitor-operations.md`.

The persistence backend, metrics stack, and dashboard are intentionally left
open. Start with a typed sink interface rather than choosing infrastructure in
the domain model.

## Verification

Use Rust state-machine tests for delayed visibility, uncertain acknowledgement,
revert, expiry, duplicate observations, and terminal-state idempotency.


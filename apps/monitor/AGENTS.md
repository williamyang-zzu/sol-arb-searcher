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

## Deferred choices

The persistence backend, metrics stack, and dashboard are intentionally left
open. Start with a typed sink interface rather than choosing infrastructure in
the domain model.

## Verification

Use Rust state-machine tests for delayed visibility, uncertain acknowledgement,
revert, expiry, duplicate observations, and terminal-state idempotency.


# Executor client process instructions

## Scope

This binary is the off-chain client/submission process. It accepts prepared
execution requests, builds calls to the on-chain `sol-arb-executor`, compiles
v0 transactions, signs them, and broadcasts them. Target-token and pool-pair
selection belong to the searcher process.

## Required boundaries

- Accept only versioned, validated request types from `arb-contracts`.
- Construct Program instructions only through `arb-executor-program-client`.
- Preserve fixed-direction and on-chain best-direction modes.
- Treat CU limit, CU price, recent blockhash, ALT, and transport as transaction
  envelope concerns, not Program arguments.
- Use a pre-created, activated, reusable ALT; never create one implicitly in a
  latency-sensitive send path.
- Separate construction/signing/broadcast scheduling from outcome monitoring.
- A retry of the same serialized transaction keeps the same signature; a new
  attempt must have a new identity and explicit policy.
- Never expose key material. Signing interfaces may return only public keys,
  signatures, or signed transaction bytes.
- Real mainnet sending must be explicit and fail closed.
- Require an unexpired Candidate Feed source-health lease and a fresh blockhash
  before material readiness, activation and each send (ADR-074). Pause future
  scheduling on stale evidence, drop pending activation, preserve the original
  active Burst deadline/count and never cancel an already submitted transaction.
- Smoke deadline shutdown must be normal even when readiness closes at the
  same instant. Early worker/feed errors remain non-zero exits, but retain
  submitted identities and finalize reports first. Bound ACK draining, classify
  missing ACKs as unknown (not failed/unlanded), and never resend during cleanup.
- Opt-in wallet prewarm follows ADR-086 and wallet_preparer/AGENTS.md. Strict
  Trigger admission uses only finite local proofs and original ingress time;
  background repair cannot rescue a cold event. Preserve queue/Active/Pending/
  submission references and expiry watermarks. Account create/close permissions
  and durable fund budgets are independent from arbitrage send/simulate flags.

## Deferred choices

Ordinary RPC and opt-in Helius Sender SWQoS-only are implemented submission
choices. Read/control RPC stays separate from arbitrage submission. Follow
`docs/helius-sender.md`; do not silently enable Max or change profit policy.
Sender Max, direct TPU, Jito bundles, durable nonce and multi-machine rebroadcast
remain deferred. Do not encode a transport in the execution request contract.

## Verification

Use Rust tests for instruction/account ordering, v0 + ALT compilation, compute
budget placement, signing boundaries, scheduling cadence, retry idempotency,
and disabled-by-default live sending.

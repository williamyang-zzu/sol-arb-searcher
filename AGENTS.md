# AGENTS.md

## Project purpose

`sol-arb-searcher` is the off-chain Rust system that discovers and maintains
supported market state, prepares calls to `sol-arb-executor`, broadcasts signed
transactions, and records their outcomes. The on-chain Program remains a
separate project and is the authority for execution semantics.

Keep public documentation focused on interfaces, safety boundaries, and
operational behavior. Do not document private opportunity-selection heuristics,
ranking weights, thresholds, or other proprietary strategy details.

## Sources of truth

Use these sources in order:

1. The code and tests in this repository.
2. `idl/sol_arb_executor.json` for the executor ABI.
3. `executor-version.lock` for the pinned executor source and artifact version.
4. `docs/executor-contract.md` for the client-facing interpretation of the ABI.
5. `docs/context-handoff.md` and `docs/architecture-decisions.md` for accepted
   scope and design decisions.

Treat the sibling `sol-arb-executor` repository as read-only unless the user
explicitly requests an executor change. Never silently infer a new ABI from an
unpinned checkout.

## Security rules

- Never read, print, copy, summarize, upload, or persist `.env` contents, RPC
  credentials, API keys, wallet files, keypairs, private keys, seed phrases, or
  mnemonics.
- Do not inspect secret-bearing paths to "verify" configuration. Validate only
  the presence and shape of non-secret configuration when the user permits it.
- Do not place secrets in source code, tests, fixtures, logs, shell history,
  manifests, reports, screenshots, documentation, or Git history.
- Signing components must expose public keys or signatures only. Private key
  material must not cross process or machine boundaries.
- Treat transaction manifests and operational logs as potentially sensitive;
  redact RPC URLs, authorization headers, wallet paths, and strategy metadata.
- Warn the user and request approval before any action that could expose secret
  material or broaden access to it.

## Mainnet and external-action safety

- Local parsing, unit tests, deterministic fixtures, and transaction simulation
  are the default verification paths.
- Never broadcast a mainnet transaction, spend SOL, create or close an ALT,
  create accounts, deploy or upgrade a Program, submit a Jito bundle, or mutate
  external state without explicit authorization for that exact action.
- Before an authorized broadcast, report the network, count, amount limit,
  direction mode, fee settings, signer public key, and stop condition without
  revealing secret configuration.
- Do not convert a simulation request into a real send. A real-send switch must
  be explicit and fail closed.

## Architecture boundaries

- Use Rust for the production hot path.
- Keep chain ingestion, pool-state maintenance, candidate evaluation,
  transaction construction, signing/broadcast, and outcome monitoring behind
  explicit interfaces even when they live in one repository.
- Prefer independently runnable processes for ingestion/state maintenance and
  latency-sensitive transaction submission. Share typed crates, not mutable
  global state.
- Keep executor-specific account derivation and instruction construction in a
  dedicated client crate generated from or verified against the pinned IDL.
- Preserve both executor modes: fixed-direction execution and on-chain
  best-direction execution.
- Use Solana v0 transactions and a pre-created, activated Address Lookup Table
  when the account set does not fit a legacy transaction. Do not create a new
  ALT as an implicit part of a send loop.
- Separate broadcast scheduling from signature-status monitoring. Do not wait
  for transaction N to confirm before constructing or broadcasting transaction
  N+1 unless the workflow explicitly requires serialization.

## Rust quality expectations

- Prefer small crates/modules with typed boundaries and deterministic behavior.
- Use checked arithmetic for token amounts, fees, timestamps, and slot deltas.
- Avoid floating-point arithmetic for on-chain quantities or profitability
  gates; use integer units and explicit rounding rules.
- Add tests for decoding, account ordering, instruction construction, stale
  data handling, retry/idempotency behavior, and error classification.
- Do not add production dependencies or change wire formats without explaining
  the tradeoff and compatibility impact.
- After Rust changes, run the applicable subset of:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

If the workspace has not been scaffolded yet, propose the crate layout before
creating it.

## Documentation discipline

- Update `executor-version.lock` and the vendored IDL together.
- Record durable architectural decisions in `docs/architecture-decisions.md`,
  not only in a Codex conversation.
- Keep `docs/executor-contract.md` synchronized with the pinned IDL.
- Label assumptions and deferred work explicitly. Do not present a smoke test,
  simulation, or historical profitable transaction as a security audit or a
  guarantee of future profitability.


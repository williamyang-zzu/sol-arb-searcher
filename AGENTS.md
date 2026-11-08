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

Use the authority for the domain being changed; do not apply one global order
to unrelated concerns:

- Searcher implementation behavior: this repository's code and tests.
- Native build toolchain: `rust-toolchain.toml` and `docs/build-environment.md`.
  The manifest's minimum Rust version is not the selected build baseline.
- Executor ABI: `executor-version.lock` together with the hash-matched
  `idl/sol_arb_executor.json`. Searcher code cannot override this ABI.
- PumpSwap and Meteora account/instruction schemas: `protocol-versions.lock`
  together with the hash-matched protocol IDLs under `idl/`.
- Client-facing executor semantics: `docs/executor-contract.md`.
- Accepted system scope and architecture: `docs/context-handoff.md` and
  `docs/architecture-decisions.md`.
- Current development modes, module ownership, change-impact rules, and test
  ladder: `docs/development-testing-handoff.md`.
- Active work, exact verification status and next steps: `docs/work-status.md`.
- Optional Entry signal design and remote gates: `docs/shred-integration.md`.
- First physical-server deployment acceptance:
  `docs/remote-deployment-handoff.md` together with `ops/AGENTS.md`.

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
- Use only the RPC endpoint explicitly selected by the user or runtime
  configuration. Never silently fall back to a public/free RPC. Never print the
  configured URL or credentials while reporting which transport was selected.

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
- Keep PumpSwap and Meteora decoding in protocol-specific adapters verified
  against the pinned official schemas. Do not scatter byte offsets or account
  discriminators across business logic.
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
- Write production Rust module tests in Rust. Auxiliary shell or TypeScript
  tooling may prepare external fixtures, but must not become a second source of
  truth for decoding or transaction construction.
- Do not add production dependencies or change wire formats without explaining
  the tradeoff and compatibility impact.
- After Rust changes, run the applicable subset of:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Before a mainnet-capable release, the applicable regression matrix must cover
both fixed directions, on-chain best-direction selection, legacy SPL Token,
the supported Token-2022 subset, Pump cashback pools, one-direction incomplete
quotes, both-directions incomplete quotes, insufficient-profit rollback, v0 +
ALT construction, and sender/monitor terminal-state handling.

If the workspace has not been scaffolded yet, propose the crate layout before
creating it.

## Documentation discipline

- Every new variable in `.env.example` must have its own adjacent, precise
  comments added in the same change. Group headings or links alone are not
  sufficient. Describe:
  - Which process consumes it, its purpose and the behavior it controls.
  - Its type, units and accepted values or operational bounds, as applicable.
  - The actual code default and unset/empty behavior. Distinguish illustrative
    example values from runtime defaults; explicitly say when no default exists.
  - Whether it is required, optional or required only under named conditions,
    including modes or feature flags that enable it or cause it to be ignored.
  - Related variable names and exact coordination requirements: matching
    addresses/paths across processes, prerequisites, mutual exclusions, fallback
    precedence and cross-field constraints, as applicable.
  - Any direct sending, account-operation or spending effect, and which separate
    permissions/acknowledgements are required, where applicable.
  Verify comments against current configuration parsing and use sites. Update
  existing comments whenever those semantics change; never infer a default or
  requirement solely from an older document. Use placeholders for secrets.
- Update `executor-version.lock` and the vendored IDL together.
- Update `protocol-versions.lock` and the vendored protocol IDLs together.
- Record durable architectural decisions in `docs/architecture-decisions.md`,
  not only in a Codex conversation.
- Keep `docs/executor-contract.md` synchronized with the pinned IDL.
- Label assumptions and deferred work explicitly. Do not present a smoke test,
  simulation, or historical profitable transaction as a security audit or a
  guarantee of future profitability.

## Physical-server deployment handoff

- The checked-in deployment scripts have offline orchestration coverage but
  have not yet completed their first physical systemd Linux acceptance.
- A fresh remote Codex session must begin with
  `docs/remote-deployment-handoff.md`; it must not infer production readiness
  from local tests alone.
- Before starting Executor Client, obtain the user's explicit confirmation that
  real sending is disabled. Do not inspect `runtime.env` to confirm it.
- Server package installation, runtime-file replacement, wallet permission
  changes, reboot, and live sending are separate authorization boundaries.
- Preserve Monitor -> Searcher -> Executor Client startup order and the reverse
  shutdown order. Dependency readiness failures remain fail closed.

## Fresh development-session handoff

- A new development or test session must read
  `docs/development-testing-handoff.md` before proposing structural work.
- Also read `docs/work-status.md`; do not infer completion of active work from
  older test counts or conversation history. Update it at meaningful checkpoints.
- `material-event` is the accepted default path. `historical-spam` is explicit
  compatibility behavior and must not silently shape new default semantics.
- Later ADRs may supersede the default role of earlier accepted mechanisms while
  retaining them for compatibility. Check status and chronology before treating
  an older design as the current production path.
- Apply the documented change-impact checklist and test ladder. Do not jump from
  unit tests directly to a live smoke test.

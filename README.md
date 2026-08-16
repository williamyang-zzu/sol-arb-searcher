# sol-arb-searcher

An off-chain Rust system for maintaining supported Solana market state,
constructing calls to the separately deployed `sol-arb-executor` Program,
broadcasting signed transactions, and monitoring their outcomes.

The repository is intentionally at the architecture/bootstrap stage. Its Rust
workspace now defines process and library boundaries, but contains no live data
source, private candidate policy, signing implementation, or enabled transport.

## Workspace layout

```text
apps/
  searcher/          chain ingestion, pool state, candidate preparation
  executor-client/   transaction construction, signing, scheduling, broadcast
  monitor/           independent signature outcome tracking and statistics
crates/
  contracts/         versioned transport-neutral process contracts
  protocol-adapters/ pinned PumpSwap, Meteora, and token decoding boundary
  executor-program-client/
                     pinned on-chain Program instruction/account construction
```

`searcher` supplies selected token/pool-pair execution requests to
`executor-client`. The two are separate processes even when deployed on one
host. Their shared contract is transport-neutral so a later deployment may
place them on separate hosts without merging their responsibilities. `monitor`
is independently runnable and is not on the transaction-submission critical
path.

Each crate has a local `AGENTS.md` describing its scope, forbidden coupling,
deferred choices, and minimum verification requirements.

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

- [Context handoff](docs/context-handoff.md): stable system context and staged
  implementation scope.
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

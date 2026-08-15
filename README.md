# sol-arb-searcher

An off-chain Rust system for maintaining supported Solana market state,
constructing calls to the separately deployed `sol-arb-executor` Program,
broadcasting signed transactions, and monitoring their outcomes.

The repository is intentionally at the architecture/bootstrap stage. Production
crate layout and live data-source choices should be reviewed before scaffolding.

## Repository boundary

- `sol-arb-searcher` owns public-chain ingestion, protocol state adapters,
  candidate preparation, executor instruction construction, transaction
  submission, and outcome monitoring.
- `sol-arb-executor` owns on-chain account validation, supported PumpSwap and
  Meteora CPI execution, atomic rollback, and minimum gross WSOL profit checks.
- Each executor transaction contains one target token and one PumpSwap/Meteora
  pool pair. Candidate selection across multiple pools remains off-chain.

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

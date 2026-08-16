# Surfpool E2E test instructions

## Scope

This package validates the public boundary from real PumpSwap/Meteora account
layouts through Searcher candidate construction and the Rust Executor Client
against an isolated Surfpool instance.

## Safety

- Tests are ignored and fail closed unless the explicit Surfpool harness gate
  is enabled.
- Never connect this package directly to mainnet RPC. The Rust child receives
  only the ephemeral loopback Surfpool endpoints.
- Test key material must be generated per run, stored only in a mode-0600
  temporary file, never logged, and removed during teardown.
- Remote RPC URLs, credentials, private ranking settings, and wallet paths must
  not enter fixtures, reports, stdout, or Git.
- The Executor artifact must match `executor-version.lock` before deployment.

## Verification

Exercise account decoding, supported token-program checks, candidate assembly,
IDL-pinned instruction construction, v0 + ALT compilation, both CPI programs,
profit enforcement, target-token round-trip, and the CU ceiling.

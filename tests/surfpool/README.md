# Surfpool E2E harness

This repository owns this test. The sibling Executor repository is never
modified or executed by the harness; it may supply only a previously built
`.so` whose size and SHA-256 match `executor-version.lock`.

## What the harness validates

1. Start an isolated Surfnet with a caller-selected remote account datasource.
2. Reject an Executor `.so` that does not match the pinned lock file.
3. Deploy the pinned Executor into Surfnet.
4. Clone the selected public PumpSwap and Meteora market accounts.
5. Generate an ephemeral local trader, token accounts, cashback prerequisites,
   and one activated ALT.
6. Create a controlled profitable state by changing only the local Pump quote
   vault balance.
7. Pass raw real-protocol account data to the ignored Rust E2E test.
8. Decode those accounts through `arb-protocol-adapters`, build the candidate
   through the Searcher registry/ranker, and build/sign/broadcast through the
   Rust Executor Client.
9. Assert both CPIs and their order, minimum gross WSOL profit, no residual
   target-token balance change, and consumption at or below 300,000 CU.

The TypeScript harness is environment orchestration only. It is not the source
of truth for decoding, candidate construction, instruction bytes, or v0
transaction construction.

## Scenarios

`SURFPOOL_SCENARIO` accepts:

- `best-forward`
- `best-reverse`
- `fixed-forward`
- `fixed-reverse`

Each invocation runs exactly one atomic transaction and then stops. Run all
four values to cover both fixed paths and both outcomes of on-chain direction
selection.

## Safety and configuration

Configure the dedicated test values in `.env`, using the names documented in
`.env.example`, then run:

```bash
./scripts/run-surfpool-e2e.sh
```

The command loads `.env` directly through Node without echoing it. The optional
`SURFPOOL_E2E_REMOTE_RPC_URL` overrides `SEARCHER_RPC_URL`; otherwise the
Searcher RPC is reused. The remote RPC URL is passed only to the in-process
Surfnet. The Rust child is given only a loopback Surfpool URL. Remote URLs and
API keys are not printed or written to runtime fixtures.

The temporary wallet and runtime fixture are created with mode `0600` under the
operating-system temporary directory and deleted in `finally` teardown. They
must never be copied into the repository or used outside Surfpool.

Surfpool clones the accounts' current state when the test accesses them. It
does not reproduce the historical slot of a prior successful transaction.
Profitability is made deterministic only inside the isolated Surfnet.

## Dependency boundary

The pinned protocol SDK versions intentionally match the Executor compatibility
set. `npm audit` currently reports transitive advisories in the legacy Solana
SDK dependency tree, including `bigint-buffer`; no compatible upstream fix is
available for the pinned set. These packages are restricted to this gated,
ephemeral test harness and are not linked into either Rust production binary.

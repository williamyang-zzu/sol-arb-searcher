# Surfpool E2E harness

This repository owns this test. The sibling Executor repository is never
modified or executed by the harness; it may supply only a previously built
`.so` whose size and SHA-256 match `executor-version.lock`.

## What the harness validates

1. Start an isolated Surfnet with a caller-selected remote account datasource.
2. Reject an Executor `.so` that does not match the pinned lock file.
3. Deploy the pinned Executor into Surfnet.
4. Clone the selected public PumpSwap and Meteora market accounts.
5. Generate an ephemeral local trader, cashback prerequisites, and one
   activated ALT while deliberately leaving the target ATA absent.
6. Create a controlled profitable state by changing only the local Pump quote
   vault balance.
7. Pass raw real-protocol account data to the ignored Rust E2E test.
8. Exercise real idempotent ATA creation for legacy Token and Token-2022, then
   run the Executor Client account-preparation control plane until the actual
   candidate becomes ready.
9. Simulate the full atomic route, then decode those accounts through
   `arb-protocol-adapters`, build the candidate through the Searcher
   registry/ranker, and build/sign/broadcast through the Rust Executor Client.
10. Feed deterministic, universe-mapped successful-Swap observations through
    the production `MaterialEventDetector`, structural route evaluation,
    Trigger Feed, and Executor Burst controller. Verify immediate activation,
    absolute-cadence scheduling, and two independently built/signed simulated
    attempts. Yellowstone transport is tested separately against its read-only
    source; this scenario begins at the normalized `SwapObservation` boundary.
11. Assert both CPIs and their order, minimum gross WSOL profit, no residual
    target-token balance change, and consumption at or below 300,000 CU.

The TypeScript harness is environment orchestration only. It is not the source
of truth for decoding, candidate construction, instruction bytes, or v0
transaction construction.

## Scenarios

`SURFPOOL_SCENARIO` accepts:

- `best-forward`
- `best-reverse`
- `best-dynamic-forward`
- `best-dynamic-reverse`
- `fixed-forward`
- `fixed-reverse`

Each invocation runs exactly one atomic transaction and then stops. Run the four
fixed-amount values to cover both fixed paths and both outcomes of on-chain
direction selection.

Optional `SURFPOOL_E2E_WITH_SENDER_TIP=true` adds the production Sender tip
envelope and one deliberately rejected local transaction after the successful
execution. It verifies actual tip payment on success, tip/token rollback on
failure and retained network fees. It never submits to a real Sender endpoint.

Run both dynamic values when bounded amount search or its
client ABI changes. Every scenario supplies the same bounded bidirectional
BinArray coverage superset to the direction-neutral candidate; fixed-direction
scenarios still execute only their explicitly selected direction.

Dynamic scenarios read `SURFPOOL_DYNAMIC_MIN_WSOL_INPUT` and
`SURFPOOL_DYNAMIC_MAX_WSOL_INPUT`. They assert the same atomic profit/residual
balance invariants and a 300,000-CU ceiling by default. For protocol fixtures
that legitimately exceed that target, `SURFPOOL_E2E_CU_LIMIT` may raise only
the isolated acceptance ceiling, with a hard maximum of 350,000 CU, so the
actual requirement can be measured without weakening production defaults. The
ordinary `SURFPOOL_WSOL_INPUT` remains the exact amount for fixed scenarios.

For the best-direction scenarios, `SURFPOOL_ACTIVE_ID_DRIFT_BINS` may be set
from `-32` through `32`. The harness first captures the Searcher's T0 fixture,
then shifts only the isolated local Meteora pair active id before T1
simulation/execution. A successful run therefore verifies that the Searcher
provided a bounded account superset while the Program still quoted current T1
state. The default is `0`; fixed-direction scenarios reject a non-zero value.

## Safety and configuration

Configure the dedicated test values in `.env`, using the names documented in
`.env.example`, then run:

```bash
./scripts/run-surfpool-e2e.sh
```

The two ATA probe mints are compatibility fixtures only: one must be owned by
the legacy SPL Token Program and the other by Token-2022. They do not need to
belong to the selected PumpSwap/Meteora market.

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

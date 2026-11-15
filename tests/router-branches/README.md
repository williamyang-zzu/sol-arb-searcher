# Fixed-deployment branch checks

The two-target Jupiter parallel-Pump-leg/Stbot repair additionally uses
`split-prep-capture`, `split-prep-variants` and `split-prep-oracle` Release examples.
Capture accepts the same public-target JSON and internally selected MONITOR_RPC_URL,
at most12 reads, one-second spacing, no retry/redirect, and verifies all eight full
pinned images from `idl/split_prep_supported.json`. It retains original v0 loaded
keys and ALT accounts; these are not historical pre-ingress cache evidence.

Run variants/oracle with the same bank/variants/results/output arguments shown
below for the older tools. The shared local engine runner accepts an explicit
`local_token_funding` field only for the public direct-Pump input account, with
owner/mint/authority checks and recorded local modifications. This is isolated
fixture preparation, never a mainnet funding operation. The original scenario
retains each complete v0/v1 message; smaller/odd scenarios are unsigned changes.
Jupiter Pump-component parity can pass while the whole plan rolls back at the
known sibling DLMM coverage error. The oracle marks these component-only cases
explicitly; they must not be reported as successful complete transactions.
See [repair record](../../docs/split-prep-compat-2026-11-14.md).

These are offline controlled fixtures for the narrow `axiom-pump-buy` Entry
adapter. They do not authorize signing, mainnet sending or account operations.
Pump App70-byte USDC/WSOL/Token multi-hop cases remain rejected.

The production official wire codec and protocol adapter remain the decoding and
quote authorities. `run-local-svm.py` only drives the separately authorized,
existing `solders==0.29.0` local engine. It does not load RPC configuration or a
wallet. Installation, if missing, requires separate authorization; do not install
it globally or change project dependencies as part of a test.

Given private public-target input and a new output directory, from the repository:

```bash
cargo build --release --locked --offline -p sol-arb-searcher \
  --example router-branch-capture --example router-branch-inspect \
  --example router-branch-variants --example router-branch-oracle

# Explicit read-only RPC: at most12 calls via internally loaded MONITOR_RPC_URL,
# one-second spacing, no retry/redirect; verifies full pinned images in each bank.
# Input is a JSON array of1..3 public {signature,slot} objects,<=8192bytes.
target/release/examples/router-branch-capture /private/targets.json /private/new-banks
# Offline original CPI attribution through the unchanged executed decoder.
target/release/examples/router-branch-inspect \
  /private/new-banks/targets.json /private/new-input-proof.json

# The remaining commands require a capture containing the exact single-buy branch.
# BANK_JSON means its captured sample file, not a new historical snapshot.
target/release/examples/router-branch-variants \
  /private/new-banks/sample-1.json /private/new-variants.json
python3 tests/router-branches/run-local-svm.py \
  /private/existing-solders-0.29.0 /private/new-banks/sample-1.json \
  /private/new-variants.json /private/new-local-results.json
target/release/examples/router-branch-oracle \
  /private/new-banks/sample-1.json /private/new-variants.json \
  /private/new-local-results.json /private/new-parity-fixture.json
```

Only the capture uses network reads. The local runner verifies the captured image
hashes, keeps the original V1 version, disables signature/blockhash checks and
funds the public original payer in isolated memory. It calls simulation, checks
unchanged state and saves full logs. Modified fixture signatures do not authenticate
the counterfactual message; these bytes must never enter a live send workflow.
Neither original successful public execution nor a current funded local bank is
historical prestate replay or a guarantee of future success.

The oracle extracts each exact tested wire message through the production Entry
extractor and compares the complete unchanged executed event against the existing
predictor. Its six pricing accounts come from that same atomic bank. No future
RPC state, inner metadata or local result is supplied to the production decoder.
Repository fixtures retain compact inputs/CPI, original cohorts and actual logs;
large banks and bytecode stay in private runtime directories outside Git.

Run regressions with:

```bash
cargo test --locked --offline -p arb-protocol-adapters router::compat
cargo test --locked --offline -p sol-arb-searcher --test shred_router_compat
cargo test --locked --offline -p sol-arb-searcher --test shred_entry axiom_buy
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets -- -D warnings
```

The loopback tests cover explicitly permitted and default-blocked **material** V1
prediction, original epoch/ingress, prior-slot cohort, disconnect invalidation and
zero event-path RPC. They do not establish provider parity, wallet readiness,
real predicted Trigger/client simulation or landing. Keep `axiom-pump-buy` out of
the independent early allowlist until its separate acceptance gates are reviewed.

The 2026-11-14 completed Shadow also retains27 original live buy inputs/CPI and
three original pre-Entry cohorts (first/middle/last). Rust checks official wire
fields, attribution and unchanged-cohort replay.17 have identical complete
base/reserve values;10 execute against changed reserves. Curve-only forensic
replay uses already fee-deducted quote with zero additional rates; it neither
asserts real fees are zero nor substitutes future state into an Entry prediction.
The evidence spec hashes both live fixtures. See
[acceptance record](../../docs/axiom-buy-compat-2026-11-14.md).

The ADR-104 RouteV2 extension uses `jupiter-route-capture`,
`jupiter-route-variants` and `jupiter-route-oracle` with the same BANK/VARIANTS/
RESULTS argument patterns above. Capture accepts1..3 of the fixed public
originals1/3/5; it does not refetch transaction metadata or query a wallet. It
checks the existing eight full image pins and builds atomic current banks.
The oracle for this extension requires **complete successful messages**, checks
forwarded exact Pump input (including final-branch remainder), then compares
unchanged estimator/Yellowstone events. Eight compact results are hash-pinned in
`idl/jupiter_route_v2_supported.json`. These are current-state controls, not
historical pre-Entry state or permission to send unsigned fixtures.

`python3 tests/router-branches/generate-jupiter-schema.py` regenerates typed
syntax from the exact existing official IDL hash, using only Python's standard
library. Run `cargo fmt --all` afterwards. The generated Rust has no runtime JSON
or Python dependency. Rust tests independently sweep all211IDL variants, malformed
fields/budgets, logical DAGs, original input extraction and fixed-SBF controls.
Unknown/over-budget inputs are never skipped by guessing enum payload lengths.

For a bounded observation of this extension only, the read-only deployment
helper accepts `--output ABSOLUTE_REPORT --scope jupiter-route-v2`. Its report
explicitly names that fixed eight-image scope. Omitting `--scope` retains the
all-profile fence. A failed all-profile fence must remain recorded; using an
explicit smaller observation scope does not accept unrelated upgraded Programs,
authorize early activation or permit sending. See the2026-11-15 repair record.

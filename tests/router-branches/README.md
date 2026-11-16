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

ADR-105's independent `pump-app-limit-sell` controls use the existing capture
with an explicit fixed scope and two offline Release examples:

```bash
cargo build --release --locked --offline -p sol-arb-searcher \
  --example router-branch-capture --example pump-limit-variants \
  --example pump-limit-oracle --example verify_router_deployments
# Requires separately authorized native internal configuration loading/network reads.
# PUBLIC_INPUT names only the exact Burst9 signature/slot in the supported spec.
target/release/examples/router-branch-capture \
  /private/targets.json /private/new-banks --scope pump-app-limit-sell
target/release/examples/pump-limit-variants \
  /private/new-banks/sample-1.json /private/new-variants.json
python3 tests/router-branches/run-limit-local-svm.py \
  /private/existing-solders-0.29.0 /private/new-banks/sample-1.json \
  /private/new-variants.json /private/new-results.json
target/release/examples/pump-limit-oracle \
  /private/new-banks/sample-1.json /private/new-results.json /private/new-fixture.json
```

The limit driver recreates the closed original order through the exact public
CreateLimitOrder instruction retained in the hash-pinned fixture. Public payer/
source funding and creation post-accounts exist only in its local bank; it has
no network/configuration/wallet access. It never constructs guessed historical
order bytes. All six complete execution controls revert later in ZeroFi, while
selected Pump components compare exactly; two insufficient escrow controls
reject before Pump. Ordinary Jupiter/old Pump App decoding is unchanged.
The new supported spec pins nine full image hashes; a deployment mismatch must
fail capture rather than silently renewing a pin. Current-bank controls are not
historical replay. Regenerate into new private paths, never overwrite evidence
or pass unsigned controls to a sender. New permission remains default-off;
Shadow/client acceptance and live authorization are independent gates.

ADR-106 adds `axiom-extended-variants` and `axiom-extended-oracle`. Capture the
fixed Burst8 public signature/slot with existing `router-branch-capture
PUBLIC_INPUT NEW_DIR --scope axiom-pump-extended-buy` (native configured read
authorization required). The eight full image pins must match. No pin renewal
or public RPC fallback occurs. Existing capture defaults/limit scope stay intact.

```bash
cargo build --release --locked --offline -p sol-arb-searcher \
  --example router-branch-capture --example axiom-extended-variants \
  --example axiom-extended-oracle --example verify_router_deployments
target/release/examples/axiom-extended-variants \
  /private/new-banks/sample-1.json /private/new-variants.json
python3 tests/router-branches/run-local-svm.py \
  /private/existing-solders-0.29.0 /private/new-banks/sample-1.json \
  /private/new-variants.json /private/new-results.json
target/release/examples/axiom-extended-oracle \
  /private/new-banks/sample-1.json /private/new-variants.json \
  /private/new-results.json /private/new-fixture.json
# Diagnostic flag variants are deliberately NOT production-admitted.
target/release/examples/axiom-extended-variants \
  /private/new-banks/sample-1.json /private/new-flags.json --flag-controls
```

The existing local runner executes those flag variants with the same arguments
as amount variants, into a separate new result file. Original/six amount controls
are complete successful transactions. Setup254 fails before Pump; tail0/61 may
execute but remain decoder-unsupported. The native oracle additionally checks
the actual BuyEvent forwarded budget, not only final quote/output. Public payer
funding is local memory only; no wallet, RPC, signing or sending. Do not overwrite
evidence or submit unsigned fixtures to any sender. New profile is default-off
and not granted by axiom-pump-buy/sell. Real Shadow/client gates remain separate.

### Standalone compact Pump exact-quote buy

ADR-107 adds independent default-off `pump-buy-exact-quote-v2` for one direct
17-account/24-byte input. New evidence pins the new Pump deployment separately;
older profiles are not revalidated by this scope. Preserve the original
`4Lp57RSR…K2ivsC9`/slot469744944 identity in PUBLIC_INPUT_JSON.

```bash
cargo build --release --locked --offline -p sol-arb-searcher \
  --example router-branch-capture --example pump-direct-buy-variants \
  --example pump-direct-buy-oracle --example verify_router_deployments
# Native read-only collector internally uses operator-selected MONITOR_RPC_URL.
target/release/examples/router-branch-capture \
  /private/public-input.json /private/new-bank --scope pump-buy-exact-quote-v2
target/release/examples/pump-direct-buy-variants \
  /private/new-bank/sample-1.json /private/new-variants.json
python3 tests/router-branches/run-local-svm.py \
  /private/existing-authorized-engine /private/new-bank/sample-1.json \
  /private/new-variants.json /private/new-results.json
target/release/examples/pump-direct-buy-oracle \
  /private/new-bank/sample-1.json /private/new-variants.json \
  /private/new-results.json /private/new-exact-parity.json
target/release/examples/verify_router_deployments \
  --output /private/new-deployment-check.json --scope pump-buy-exact-quote-v2
```

No wallet, network simulation or send is performed. Engine funding is local only;
modified messages have no valid authorization for live use. Six complete local
controls are not historical prestate replay or a live predicted Trigger/client
pass. All auxiliary mutation/unknown opcode/extra-tail/signature guards remain.
The new profile is observed by Shadow but requires its own permission in Early;
old sell/router buy permissions do not enable it. See
[direct-buy evidence](../../docs/pump-direct-buy-compat-2026-11-16.md).

### OKX outer plan and predecessor controls

ADR-108 adds `okx-predecessor-variants`, `okx-predecessor-oracle` and
`run-okx-predecessor-svm.py`. They are offline controls, **not** a production
quote service. The native capture's optional `NEW_DIR --predecessor` selects
only the fixed public Burst3 signature/slot and ZeroFi image; its default
original split-sell capture is unchanged. Capture needs separately authorized
internal MONITOR_RPC_URL loading/three network reads. It discovers current
images; the SVM driver subsequently requires exact matching separately pinned
deployment slots/full hashes. A new capture must never silently renew evidence.

```bash
cargo build --release --locked --offline -p sol-arb-searcher \
  --example okx-entry-capture --example okx-predecessor-variants \
  --example okx-predecessor-oracle
# BANK is an already captured atomic bank, PINS the nine reviewed image records.
target/release/examples/okx-predecessor-variants BANK NEW_VARIANTS
python3 tests/router-branches/run-okx-predecessor-svm.py \
  EXISTING_SOLDERS_0_29_DIR BANK PINS NEW_VARIANTS NEW_RESULTS
target/release/examples/okx-predecessor-oracle \
  BANK NEW_VARIANTS NEW_RESULTS NEW_PARITY
```

Seven unsigned message controls and three explicit local state controls preserve
the original v1 version. The driver loads no config/wallet and cannot send.
Known public signer/source funding is local only; all simulations leave their
bank unchanged. Rust reads outer plans and independently checks native executed
events; conditional downstream parity does not implement upstream math. Four
selection quotes differ from real local upstream output. All paths/output names
are explicit and create-new; raw images/banks remain outside Git.

`generate-okx-schema.py` generates only Rust syntax from the existing pinned
on-chain IDL, then `cargo fmt --all` formats it. Rust independently sweeps all
153Dex/20DynamicCandidate payloads, resource/malformed guards, exact original v1,
dependencies and fixed-bank downstream evidence. No new early permission exists.
See [open upstream gate](../../docs/okx-predecessor-2026-11-16.md).

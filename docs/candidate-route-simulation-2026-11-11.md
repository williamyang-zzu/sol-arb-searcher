# Current-route read-only and unsigned simulation check — 2026-11-11

Base HEAD `c8d87b71e81ec50b84a118fd9337791e333a9421`, initially clean. The user
committed the preceding wallet diagnostic repair and authorized current candidate
route/fee checks followed by no-send simulation. No actual key file, production
service, account operation, real send, Program change or protocol/ABI update.
Pump v2 implementation remains deferred.

## Scope and current account evidence

Use the one ordinary nonnegative-reserve candidate whose existing canonical target
ATA passed the previous [wallet check](pool-wallet-readiness-audit-2026-11-11.md).
The exact public mint/Pump/Meteora/signer identities stay in the private run input.
This is a diagnostic exact route, not a newly qualifying Material Event. No old
Trigger was replayed and no synthetic event was published.

The new `route-state-audit` example uses production `RpcReconciler` through
`SEARCHER_RPC_URL` for bounded planning of this one exact route. It then reads one
complete confirmed cohort at or after the planning context and reruns the actual
Materializer against those immutable bytes with `check_output_liquidity=true`.
The cohort has13 keys:12 existing accounts and one known-absent bitmap-extension
PDA, not required by the current default bitmap/coverage window. Two supplied
BinArrays pass existing coverage and current-output-window checks. No coverage,
16-Bin quote boundary, fee, profit or strategy parameter was relaxed.

RPC bank context is not an account write slot, Yellowstone continuity proof,
pre-Entry history or live READY certificate. The local reader here represents
only the actual captured confirmed bank. No production prewarm cache is populated.

First standalone preflight:17:35:01.633–17:35:03.784 Asia/Shanghai, confirmed
context468074971. State was freshly acquired again immediately before each
simulation; the earlier diagnostic candidate was not extended or rescued.

### Fees and effective reserves

Both fresh simulation preflights observed the same values:

- Pump raw quote vault:94951082304 lamports.
- Signed virtual quote reserves:17584141813 lamports, nonnegative and exactly
  representable by the current parser.
- Effective quote reserves:112535224117 lamports. Checked signed addition and the
  existing unsigned parser/helper produce the same value for this sample.
- Pending protocol/creator fees:0/363733 lamports. The effective-reserve expression
  already incorporates the signed adjustment; no second fee subtraction is added.
- Existing fee selector:LP2bps, protocol93bps, creator30bps. Pool custom creator
  fee is0; cashback/holder-reward/mayhem/editable-creator-fee flags are false.

The reference fields use the same hash-checked official IDL snapshot as the prior
audit, without replacing the repository pin. The official
[fee-adjustment explanation](https://github.com/pump-fun/pump-public-docs/blob/8cda1fa30ea658b20909d8aedf002047119388d2/docs/VIRTUAL_QUOTE_RESERVES_FEE_ADJUSTMENT.md)
defines effective reserves as vault plus signed virtual reserves. The
[pool field documentation](https://github.com/pump-fun/pump-public-docs/blob/8cda1fa30ea658b20909d8aedf002047119388d2/docs/PUMP_SWAP_README.md)
states that zero custom creator fee selects the standard fee schedule for SOL
pairs. This supports the sample's input interpretation, not broad quote parity
for negative reserves or new modes. Exact independent numeric parity with every
deployed quote is not established by reusing mirrored primitives.

## Two actual RPC simulations

`route-unsigned-sim` uses `EXECUTOR_RPC_URL` and normal Executor configuration
parsing, but never instantiates a signer or wallet actor. Independent flags require
SEND=false, SIMULATE_ONLY=true, legacy ATA preparation/create/close=false and no
account-readiness bypass. It checks current canonical token accounts using the
production account validator, loads/validates the configured existing ALT using
production transport, and invokes the pinned `RouteRequest::instruction` builder.

The resulting v0 message has one all-zero placeholder signature, with
`sigVerify=false`; it cannot be treated as a signed transaction or a broadcast
identity. There is no `sendTransaction`/Sender operation in this diagnostic path.
The configured tip instruction is included; no Sender HTTP endpoint is contacted.
The full production signing/submission builder and its per-attempt Memo nonce are
not exercised. Do not call this real client/Burst/Feed acceptance.

| Check | Current configuration case | Previously used Smoke envelope case |
| --- | --- | --- |
| Local time, Asia/Shanghai | 17:38:50.036–17:38:52.480 | 17:40:58.268–17:41:00.780 |
| Mode | BestDirection/fixed | BestDirection/dynamic |
| WSOL input, lamports | 5000000 | 5000000..250000000 |
| CU limit | 300000 | 350000 |
| CU price, micro-lamports | 300 | 300 |
| Configured tip, lamports | 5000 | 5000 |
| Minimum profit, lamports | 10000 | 10000 |
| Fresh cohort context | 468076044 | 468076642 |
| Simulation context | 468076047 | 468076644 |
| Diagnostic snapshot age before request | 232ms | 242ms |
| v0 packet size | 899 bytes | 907 bytes |
| RPC response interval | 34ms | 45ms |
| Reported units consumed | 53938 | 64708 |
| Program result | `NoProfitableDirection`6017 | `NoProfitableDirection`6017 |
| RPC fee field, simulation only | 5090 lamports | 5105 lamports |

These fee values are hypothetical simulation values, not paid transaction fees.
No actual signature, landed slot, block index, paid tip or realized profit exists
for these unsigned simulations. The timing fields are not landing time or Entry
lead measurements. RPC call success/tool exit0 is distinct from Program success:
both simulations returned a protective Program error, not `err=null` execution.

The dynamic Program log provides useful additional evidence:

```text
kind=no_profit
forward_complete=1 forward_min_complete=1 forward_min_out=4781728 forward_bins=1
reverse_complete=1 reverse_min_complete=1 reverse_min_out=4847930 reverse_bins=2
```

Thus both minimum-input directions were quoted completely in this sample; both
outputs are below5000000 input, before transaction fees/tip. Do not infer complete
quotes throughout the entire requested amount interval from the minimum flags.
No observed pre-quote account-validation/ALT/packet-size failure or missing-array
error blocked these two samples. Neither simulation reached successful two-leg
Swap CPIs or final realized-profit checks.

The first case requested the blockhash context as its RPC minimum; its returned
context was also above the route cohort. Before the second case the diagnostic
was hardened to request max(route context,blockhash context), verify the response
floor, and reject future/expired snapshot timestamps. The observed first case
already satisfies that floor. No fixed-case resimulation or expiry refresh was
used to replace its evidence.

## Complete ABI account metadata follow-up

An initial38-account metadata request produced a sanitized transport-or-timeout
error under the configured3000ms timeout. No HTTP429 was observed. This does not
prove a provider batch-size limit or a specific provider-side cause. Its log and
error are retained in `dynamic-simulation/abi-account-metadata.log` and
`dynamic-simulation/simulation-error.json`; the latter belongs to this later
metadata-only attempt, not the earlier successful RPC simulation invocation.

The diagnostic was adjusted to serialize batches of at most8, with1s spacing,
as the existing wallet query path does. The new independent read-only attempt
completed with6 calls including genesis; it made **zero additional simulations**.
Metadata batches used confirmed contexts468079945/950/955/960/964 and dataSlice0.
This is multi-bank existence/owner evidence, not a single-bank execution proof.

Of38 ABI account entries,36 were present. The two empty addresses are
`pump_coin_creator_vault_authority` and `pump_pool_v2`, not target ATAs. The pinned
client derives both addresses; visible Program declarations treat them as
UncheckedAccount and the adapter validates the required PDA keys. The creator
vault token account itself exists. Do not automatically create accounts for PDA
authorities or conclude that an empty unchecked PDA must be fatal. Equally,
the no-profit path did not test downstream Pump Swap CPI behavior for them;
that remains within the untested successful-CPI gate. No account was created,
funded, removed or substituted to obtain this result.

## Remaining gates

This completes bounded current-route structural/fee-input checks and two genuine
RPC no-fund simulations, including one minimum-input dual-complete dynamic quote.
It does not establish:

- A real supported major Shred prediction with a strict prior-slot cohort,
  materialization, Trigger Feed delivery, continuous wallet READY and production
  client construction/signing/simulation.
- Successful Swap CPIs/full fills, realized profit or full deployed numeric parity.
- New modes, negative-reserve pool compatibility, v1-message business support,
  CPI/multiswap prediction or Pump instruction-v2 recognition.

Next full-chain acceptance must use a new independently qualifying event and
normal source/epoch/ingress/account guards, with real sending and account
creation/closure independently disabled. Do not replay these diagnostic
candidates into the production Feed or weaken thresholds to force an event.
No real Shred Smoke authority or readiness claim is conferred by this report.

## Changes, verification and artifacts

Only diagnostic examples/shared observational IDL helper and documentation
changed. Production parser, strategy, wallet actor, Program, locks, actual runtime
configuration and `.env.example` variables are unchanged. The existing
`program-pool-audit` helper was factored into `examples/support/pump_reference.rs`
for diagnostic reuse, preserving its four existing tests.

Actual Rust/Cargo1.89.0; strict locked/offline workspace all-target Clippy, format,
four existing audit tests, one placeholder-signature/multiple-signer safety test,
three application Release binaries and diagnostic Release builds passed. The
preceding508-pass workspace run/three ignored external Surfpool cases were not
rerun this diagnostic-only round. No production services, operator-key file read,
account operations, real send, commit or push. No provider endpoint was replaced.

Unique run:
`/root/mev/arb-runtime/runs/candidate-route-sim-20261111T093307Z-311ec9`

- Initial `confirmed-cohort.json`, `route-state-result.json`, query log/exit.
- `current-simulation/` and `dynamic-simulation/`: fresh cohorts, diagnostic
  candidates, wallet checks, boundaries, raw RPC results and execution records.
- `abi-account-check/`: final metadata-only result and query/exit record.
- `summary.json`, `verification.json`, `report.md`, diagnostic source snapshots.

Direct simulation helpers record three RPC calls plus three production ALT/
blockhash calls each. Planning preflights are bounded to this exact pair and
cohort; independent physical wire-request accounting was not collected. Preserve
the failed large-batch attempt in error statistics rather than reporting zero
query failures for the entire round.

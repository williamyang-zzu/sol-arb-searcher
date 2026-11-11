# Deployed PumpSwap 24/25-byte comparison and bounded repair

Date:2026-11-11. Base HEAD `62c19dcd4dbaddf9b2d348d880a83022d4b98846`,initially
clean. The operator authorized fixed-deployment/same-state local execution and
the smallest evidenced compatibility repair. A separate authorization installed
only the fixed, hash-checked test engine in a repository-external directory.
The proxy remained paused;no Searcher,Executor or Monitor service was started.

**The identified Pump deployment executes old24-byte `buy_exact_quote_in` with
the same resulting accounts, event bytes and fees as explicit25-byte false in
all eight paired comparisons.** This supersedes the prior audit's unresolved
current-deployment omission question for the tested instruction/state. It is not
an official historical compatibility promise or coverage of all pool modes.

## Fixed artifact and common bank

Evidence root:

```text
/root/mev/arb-runtime/runs/pump24-svm-20261111T145210Z-a843a7
```

Successful frozen fixture: `attempt-3/fixture.json`,one `getMultipleAccounts`
confirmed-bank context **468164149**,52 public accounts including all original
static message keys,Clock,Rent,Program/ProgramData and dependent fee/token code.
This is current state,not the original historical pre-state of the saved trades.

Pump program `pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA`:

- ProgramData:`6naEzKeUuFh1Jeeu51NXQgr5qkXgXtc9WKNct4xynVJc`.
- Last deployment slot reported by its loader state:**458921517**.
- Captured code capacity10,485,715 bytes,including allocated zero capacity.
- Code-capacity SHA256:
  `6a7ad34596d83b4c435b32f458a56e718e9f82eb4ad38e4316616d15d24d8ff7`.

The fee program,legacy Token,Token-2022 and ATA program images are also saved
and hash-identified in the same fixture. Upgradeable Program owner,executable
flag,pointer and ProgramData header were verified. ATA uses the standard legacy
BPF loader;its executable image is direct account data. Missing/unknown loaders
fail closed. No Program was rebuilt,upgraded or fetched through another RPC.
Full loader capacity is hashed and loaded without heuristic zero trimming.

Capture used only the configured SEARCHER_RPC_URL,privately loaded by the Rust
diagnostic. Eight read-only calls total:attempt1 stopped after2calls at the
initial loader assumption;attempt2 after3at the initial diagnostic byte bound;
attempt3 completed3calls. These are collector defects corrected before comparison,
not provider errors or successful partial acceptance. The collector now supports
the observed standard loader variants and Solana's10MiB account bound while
retaining32MiB response/96account/4request per-attempt limits. No retry/fallback,
transaction RPC,operator wallet read,mainnet simulation or mainnet send.

## Isolated execution procedure

The operator-approved engine is `solders==0.29.0` with its bundled Rust LiteSVM,
`jsonalias==0.1.1`,`typing-extensions==4.15.0`,under
`/root/mev/arb-runtime/tools/pump24-svm-0.29.0`. Published wheel SHA256 values are
checked in `engine-plan.json` and installation manifest. No global installation,
Node/validator dependency tree,workspace dependency or Cargo lock change.

Rust `pump-svm-fixture` validates the four saved Legacy transactions and produces
message variants;Python only orchestrates the native execution engine and byte
comparisons. All instruction decoding/pricing authority stays in Rust. The
offline runner has no RPC client,dotenv,signing-key load or send method.

The saved fixture's initial `signature_valid_after_mutation` field was an
unconditional caution flag,not a cryptographic measurement. The collector now
labels this `signature_verification_performed`;the immutable saved bytes are
unchanged. `fixture-metadata-note.json` records that clarification. Original
unmodified messages are not asserted cryptographically invalid.

Actual captured program bytes and account metadata are loaded into one local
bank;captured Clock/Rent replace engine defaults. To make funding independent of
the original traders' current balances,the four public payers receive a local
balance floor of50SOL,identically before every variant. These exact local-only
overrides are recorded. The resulting common pre-state is hashed before and
after **every** simulation;all48 runs preserve the same hash. No state is
committed even inside the local bank. Signature and historical blockhash checks
are explicitly disabled only for these counterfactual local messages. Default
engine/runtime features are not a reproduction of every historical validator
feature set;this is a fixed-artifact controlled comparison.

Each of4saved transaction templates runs6variants at original amounts,then the
same6at a controlled1,000,000-lamport quote input/minimum output1. Only those
two target arguments change in the second group. Original funding,ATA setup,
compute-budget and post-Swap instructions remain in both groups. This is a local
test amount,not a changed production amount,CU,fee or pacing setting.

## Results

| Variant | Runs | Result |
| --- | ---: | --- |
| Original24bytes,omitted trailing flag | 8 | All successful |
|25bytes,explicitfalse | 8 | All successful |
|25bytes,explicittrue | 8 | All successful |
|25bytes,invalid Boolean2 | 8 | All fail at Pump instruction6,custom102 |
|23bytes,truncated second u64 | 8 | All fail at Pump instruction6,custom102 |
|26bytes,two trailing zero bytes | 8 | All successful;still outside Searcher support |

Total48 local simulations:32expected successes,16expected failures. The frozen
input hash is identical throughout. Every24-vs-false pair has identical full
post-account bytes,lamports,owners,simulated network fee and emitted event bytes.
This covers output balances,pool/fee accounts and any volume-account effects in
this state without inferring financial fields from an error label. The original
templates' simulated fees105000/204999/157980/177500lamports are **not paid fees**.

True produces the same post-account state in this snapshot,but its BuyEvent
differs at byte360 from0to1. Thus true is observably distinct in emitted data;
the current snapshot does not demonstrate every active volume-incentive mode.
Omitted consumes2fewer CU thanfalse and4fewer thantrue in each pairing;normal
deserialize cost differences are not an account/financial mismatch. Successful
local CU range105066..111084;these are full target transaction fixtures,not our
arbitrage Program's CU measurement.

Original-pool coverage is one ordinary legacy-Token pool and four trader account
sets. Actual Token-2022/cashback/holder-reward/negative-reserve execution across
other pools was not tested. Loading Token-2022 bytecode alone is not Token-2022
execution acceptance. No historical replay,profit guarantee,real major prediction,
Feed/wallet readiness or production client simulation gate is closed by this test.

## Minimal production repair

Only the old exact-quote discriminator may now have exactly24or25data bytes.
With25bytes,its final byte still must be0/1.24contains both complete nonzero-input
u64 arguments;no bytes are inserted into the message and no flag is used as a
pricing input. Existing account count/owner/mint/extension/cohort/slippage/bin
checks are unchanged. Old exact-base `buy` remains25bytes because this comparison
did not exercise its omitted form. Sell,Meteora,v2/message-v1/CPI/multi-Swap rules
remain unchanged. Extra bytes remain unsupported even though this particular
deployment accepted one tested extra-zero form.

No Executor ABI,IDL/hash pin,Program,shared schema,amount,fee,Sender policy,queue,
readiness protection or event-time RPC change. The existing ABI's declared
`OptionBool` type is retained;ADR-091 records the identified deployed optional-tail
compatibility evidence separately rather than editing the official IDL. No new
environment variable. New Rust regressions cover intent/impact equivalence,
malformed and unrelated encodings,and Legacy/v0 Entry extraction with retained
multi-Swap rejection. Future deployed/format changes remain separate verification.

Reproduction files and results are in `attempt-3`:public `fixture.json`,all five
`program-*.so` images,`run-local-comparison.py`,`svm-results.json`,
`comparison-analysis.json`,`svm-execution.log` and the engine plan. They contain
public account data and local test state,never RPC credentials or signing keys.
The fixture is immutable and the runner is offline;do not reinterpret its saved
post-execution target messages as live pre-Entry state. Tests/build evidence and
final status are recorded in work-status.md. No commit/push or live Smoke.

Final verification:515workspace tests passed,0failed,3external Surfpool scenarios
explicitly ignored;strict workspace/all-target Clippy,format/diff checks and all
three locked/offline Release applications plus examples passed. The post-repair
saved-input probe also verifies24expected decoder/extraction outcomes. These
are distinct from the48native local SVM executions above;see `verification.json`.

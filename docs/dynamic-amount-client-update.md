# Dynamic amount client update

Date: 2026-09-22

## Scope

This update pins the sibling Executor ABI that introduces the opt-in bounded
dynamic best-direction instruction and teaches Executor Client to construct it.
It does not change Searcher target selection, Material Event detection, burst
scheduling, Trigger/Candidate Feed schemas, Monitor wire schema, or account
coverage planning.

## Runtime configuration

- `AMOUNT_SELECTION_MODE=fixed` remains the default and uses
  `WSOL_AMOUNT_IN`.
- `AMOUNT_SELECTION_MODE=dynamic` uses `WSOL_MIN_AMOUNT_IN` and
  `WSOL_MAX_AMOUNT_IN` and requires `EXECUTION_MODE=best-direction`.
- `MIN_PROFIT_LAMPORTS`, compute budget, priority fee, ALT, signer, submission
  mode and burst cadence are shared by both amount modes.

The example dynamic range is 5,000,000 through 250,000,000 WSOL lamports. It is
an operator-controlled risk boundary, not an amount selected by Searcher.

## Compatibility and safety

Fixed instruction discriminators and fixed argument bytes are covered by
regression tests against the vendored IDL. Dynamic plus either fixed direction
is rejected before transaction construction. The dynamic instruction uses the
same account set, direction-neutral one-to-four BinArray superset, v0 message,
reusable ALT, signer boundary and Monitor lifecycle as fixed mode.

The Program—not Searcher or Executor Client—caps the maximum by available WSOL,
requires complete current-state quote coverage, selects the actual amount and
direction, and enforces final gross profit atomically.

## Verification boundary

Required gates are:

1. Program Client IDL/discriminator/argument tests;
2. Executor Client configuration and v0 packet/account-budget tests;
3. full Rust formatting, warnings-denied Clippy and workspace tests;
4. TypeScript harness type checking;
5. controlled Surfpool dynamic forward/reverse execution against the 300,000-CU
   optimization target using the hash-pinned Executor artifact. A sound design
   may be explicitly reviewed up to 350,000 CU instead of weakening correctness
   solely to meet the target.

The accepted public-state fixture completed direct dynamic forward and reverse
transactions at 219,961 CU and 215,963 CU. The repository-owned end-to-end
candidate/ATA/Trigger Feed paths completed at 218,263 CU and 214,248 CU.

No documentation or deterministic test result authorizes a mainnet deployment
or transaction broadcast.

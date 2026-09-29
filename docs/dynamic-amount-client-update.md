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

The pinned Program first quotes the exact configured minimum in both directions.
It expands the bounded amount search only for a direction whose minimum quote has
positive gross spread. Candidate amounts are still re-quoted exactly and the same
final profit check remains authoritative. This avoids paying the full dynamic
search cost for directions that cannot improve at the minimum without moving
selection or safety into the client.

`BestDirectionQuoteIncomplete` remains a route-coverage failure, not a signal to
increase the Program's internal visited-bin limit. Executor Client allows one
newer execution-context retry for a burst and then terminates repeated failures
for the same account shape. Asynchronous feedback from an older send therefore
cannot be hidden indefinitely by continuously refreshed context versions.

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

The established public-state fixture completed direct dynamic forward and
reverse transactions at 258,926 CU and 221,307 CU under a 300,000-CU limit. A
denser public-state route completed at 321,796 CU and 281,947 CU under the
documented 350,000-CU review ceiling. These measurements justify retaining the
300,000-CU ordinary target while allowing a separately simulated 350,000-CU
budget for dense dynamic routes; they do not justify a blanket limit increase.

No documentation or deterministic test result authorizes a mainnet deployment
or transaction broadcast.

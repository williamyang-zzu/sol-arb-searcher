# Executor client contract

## Version authority

This document describes the executor artifact pinned by
`../executor-version.lock`. The machine-readable authority is
`../idl/sol_arb_executor.json`. If this document and the IDL disagree, stop and
update the documentation or pin before constructing transactions.

The pinned Program ID is:

```text
RoroSC7cukdtr1WFantguWKcZ9KTwqjnMRJYo9EcL51
```

## Instructions

| Anchor instruction | Direction decision | Arguments |
| --- | --- | --- |
| `execute_pump_to_meteora` | Client fixes PumpSwap buy, then Meteora sell | `wsol_amount_in: u64`, `min_profit_lamports: u64` |
| `execute_meteora_to_pump` | Client fixes Meteora buy, then PumpSwap sell | `wsol_amount_in: u64`, `min_profit_lamports: u64` |
| `execute_best_direction` | Program evaluates the two supported directions for the supplied amount and executes an eligible one | `wsol_amount_in: u64`, `min_profit_lamports: u64` |
| `execute_best_direction_dynamic` | Program evaluates both directions and a bounded WSOL input range, then executes the complete candidate with greatest absolute gross profit | `min_wsol_amount_in: u64`, `max_wsol_amount_in: u64`, `min_profit_lamports: u64` |

Both arguments must be greater than zero. Amounts use integer token base units;
for WSOL, one SOL equals 1,000,000,000 lamports.

`wsol_amount_in` is the fixed first-leg input considered by the selected route.
It is not an instruction to search a range of input sizes. The executor uses the
actual target-token increase from the first leg as the second-leg input.

`min_profit_lamports` is a gross WSOL account-balance requirement. It excludes
base transaction fees, priority fees, Jito tips, RPC costs, and other costs paid
outside the user's WSOL token account.

For the dynamic instruction, the minimum must be positive and no greater than
the maximum. The configured maximum is capped by the user's current WSOL token
balance and then by the largest amount each direction can quote completely
inside the supplied BinArray coverage. The Program maximizes absolute quoted
WSOL profit, not percentage return. Equal-profit choices prefer the smaller
input; an equal final direction choice retains Pump-to-Meteora precedence.

## Fixed account interface

All four instructions use the same `ExecuteRoute` account layout. The IDL
contains exact ordering, signer, writable, and fixed-address metadata. Client
implementations should generate or verify account metas from the IDL instead of
maintaining an independent hand-written order.

The account groups are:

- Trader and tokens: `trader`, `wsol_mint`, `target_mint`, `user_wsol`,
  `user_target`, `wsol_token_program`, and `target_token_program`.
- Common programs: `system_program`, `associated_token_program`, and
  `memo_program`.
- PumpSwap: the pinned Program, pool, global config, base/quote vaults, protocol
  fee recipient accounts, event authority, creator-vault accounts, global/user
  volume accumulators, cashback WSOL ATA, fee configuration/program, `pool_v2`,
  and buyback fee recipient accounts.
- Meteora DLMM: the pinned Program, LB pair, optional bitmap-extension slot,
  reserve X/Y, oracle, optional host-fee slot, and event authority.

Sentinel or optional-account behavior must follow the current executor source
and tests. Do not substitute arbitrary accounts simply to satisfy an IDL slot.

## Remaining accounts

Meteora Bin Array accounts are the only route `remaining_accounts` accepted by
the current executor interface. Each must be writable, non-signer, owned by the
pinned Meteora DLMM Program, and belong to the supplied LB pair.

- Fixed-direction instructions accept the route arrays required by the Meteora
  CPI: at least one and at most eight validated Bin Arrays.
- `execute_best_direction` and `execute_best_direction_dynamic` accept at most
  four candidate Bin Arrays and order the arrays used by the selected direction
  before executing the CPI. Each direction's quote remains bounded to two
  arrays and 16 visited bins.

Transfer-hook accounts must not be appended to this list. The current executor
rejects Transfer Hook mints.

## Token compatibility

- WSOL is fixed to `So11111111111111111111111111111111111111112` and must use
  the legacy SPL Token Program.
- The target mint/account may use the legacy SPL Token Program or Token-2022.
- For Token-2022, only `MetadataPointer` and `TokenMetadata` extensions are
  accepted. Transfer Fee, Transfer Hook, NonTransferable, PermanentDelegate,
  and other unapproved extensions are rejected.
- The target token program account must match the actual owner of both the mint
  and the user's target token account.
- The client must prepare the user's WSOL and target-token accounts. The
  executor does not wrap SOL or create ATAs as part of a route.

## Pump cashback-capable interface

The current fixed account layout includes `pump_user_volume_accumulator` and
`pump_user_volume_accumulator_wsol_ata`. The client is responsible for deriving
and supplying the correct accounts for the trader and current Pump interface.
The executor validates cashback account relationships before the affected CPI.

Do not infer readiness from the existence of one account alone. Use the pinned
executor behavior and deterministic derivation tests.

For a cashback pool, the Meteora-to-Pump direction requires the trader's
UserVolumeAccumulator and its WSOL ATA to already exist with the expected owner,
discriminator, trader, mint, and token-account authority relationships. If
those accounts are not ready, both best-direction instructions treat that
reverse direction as unavailable rather than selecting a sell path that cannot
execute.

## Best-direction quote outcomes

The best-direction instruction evaluates each direction independently:

- If one direction cannot be quoted completely but the other is complete and
  meets `wsol_amount_in + min_profit_lamports`, the complete direction remains
  eligible and may execute.
- `BestDirectionQuoteIncomplete` means neither direction produced a complete
  quote under the supplied accounts and bounded quote traversal.
- `NoProfitableDirection` means at least one direction was quoted completely,
  but no complete direction met the required gross output.
- When both complete directions meet the requirement, the Program selects the
  one with the greater quoted WSOL output; equal output resolves to
  Pump-to-Meteora.

The searcher should classify these outcomes separately. Missing or stale Bin
Arrays may cause quote incompleteness; increasing retry frequency does not fix
an incorrectly constructed account set.

The dynamic instruction uses the same independent-direction semantics, with one
additional rule: an incomplete larger size does not invalidate smaller complete
candidates. `BestDirectionQuoteIncomplete` still means that neither direction
could produce any complete amount at or above the configured minimum.
`NoProfitableDirection` means that at least one amount/direction was complete,
but none met `min_profit_lamports`.

## Atomic invariants

For a selected route, the executor:

1. records the initial WSOL and target-token balances;
2. executes the first CPI with the supplied WSOL amount;
3. measures the actual target-token increase;
4. uses that increase as the second-leg input;
5. requires the final WSOL balance to be at least the initial WSOL balance plus
   `min_profit_lamports`;
6. requires the target-token balance to return to its initial value.

Any failed validation, incomplete required quote, failed CPI, insufficient
profit, or residual target-token balance aborts the instruction and atomically
rolls back both legs. Network and priority fees are still paid according to
Solana transaction rules even when the instruction rolls back.

## Events

The IDL exposes these Anchor events:

- `RouteStarted`
- `FirstLegCompleted`
- `SecondLegCompleted`
- `RouteCompleted`
- `DynamicAmountSelected`

`RouteCompleted` includes the selected direction, trader, target mint, initial
and final WSOL balances, first-leg target delta, and second-leg WSOL delta.
Failed transactions may contain logs from execution attempts but do not emit a
committed successful state transition.

`DynamicAmountSelected` reports the configured bounds, balance-capped maximum,
largest complete amount for the selected direction, actual selected input,
expected output/profit, and bounded-search counters. The existing
`RouteCompleted` balance fields remain the authority for realized gross profit.

## Errors relevant to the searcher

The complete numeric mapping lives in the IDL. Operational classification
should at minimum distinguish:

- malformed or stale accounts: invalid Program, mint, pool, route, Bin Array,
  cashback account, or foreign account data;
- unsupported assets: token Program or Token-2022 extension;
- quote eligibility: incomplete best-direction quote or no profitable
  direction;
- execution outcome: expected balance did not increase, insufficient final
  profit, residual target balance, or arithmetic failure.

Retain both the normalized class and the original transaction/RPC error in
internal diagnostics, after redacting secret-bearing endpoint data.

## Transaction envelope

The executor ABI does not set Compute Budget instructions, recent blockhash,
durable nonce, priority fee, Jito tip, or ALT. These are client responsibilities.

The executor IDL is not sufficient to decode PumpSwap Pool/FeeConfig or
Meteora LB Pair/Bitmap/Bin Array state. Those client-side schemas are pinned
separately by `protocol-versions.lock` and described in
`docs/protocol-contracts.md`.

The current account-heavy transaction is expected to use a versioned v0 message
with a reusable, activated Address Lookup Table. A 300,000 CU limit has been
used as a validated integration baseline for representative fixed-direction and
fixed-amount best-direction success paths. The pinned dynamic forward/reverse
artifact has also completed isolated real-protocol execution within this limit;
future artifact changes must repeat that acceptance before being treated as
production-ready.

## Off-chain activation reason (ADR-094)

Trigger schema v4 separates PriceMovement from LargeTradeIntent; the latter is
pre-execution nominal amount evidence with an explicit valuation basis and no
fabricated price bps. This is an off-chain activation interface only. Candidate
accounts, Program arguments, execution modes, amount search and final profit
checks are unchanged. Amount and mixed-kind pending work cannot preempt Active;
existing movement-to-movement rules remain. All source/blockhash/wallet guards
and exact-target cancellation of unsent work still apply. See
`shred-large-trade-intents.md` for supported attribution and fallback boundaries.

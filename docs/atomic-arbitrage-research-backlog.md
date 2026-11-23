# Atomic arbitrage research backlog

Recorded: 2026-11-23 (Asia/Shanghai).

Status: deferred research ideas, not approved implementation designs or verified
profitable strategies. The order below is a suggested research order based on
reuse of existing infrastructure and integration scope, not expected returns.

## Purpose and current boundary

Preserve three possible future extensions discussed with the operator:

1. Cross-quote triangular arbitrage.
2. Liquid staking token (LST) protocol conversion versus DEX arbitrage.
3. Order-book taker versus AMM arbitrage.

The preference is a single Solana transaction that starts and ends in the same
base asset, with no newly accumulated intermediate-token inventory. Exclude
cross-transaction exposure, resting maker orders, centralized-exchange legs,
delayed unstaking and yield strategies that require holding positions.

The currently pinned executor supports one supplied PumpSwap/WSOL and Meteora
DLMM/WSOL pool pair, with fixed or on-chain best-direction execution and an
optional bounded dynamic amount range. None of the three extensions can be
enabled through configuration alone. See [Executor contract](executor-contract.md)
and [Context handoff](context-handoff.md).

This note does not authorize development, deployment, Program upgrades, account
operations or mainnet transactions. It does not change the existing Yellowstone
or Shred admission, prediction, Trigger or execution behavior. Private selection
rules, thresholds and ranking weights are intentionally omitted.

## 1. Cross-quote triangular arbitrage

### Concept

Close a three-leg conversion loop across markets with different quote assets:

```text
WSOL -> Token X -> USDC -> WSOL
```

The reverse direction may also be evaluated. Token X must have actual usable
markets for the required legs. Protocol support for arbitrary pairs does not
prove that a particular pair exists or has executable liquidity.

Here, a "long-tail token" means a less prominent asset with established,
tradable markets. It does not inherently mean a newly launched token, a tiny
market capitalization or an illiquid pool. The possible edge comes from
inconsistent executable conversion rates across the complete loop.

### Initial research candidate

An illustrative combination is PumpSwap X/WSOL, Meteora DLMM X/USDC and Meteora
DLMM USDC/WSOL. Prioritizing DLMM initially may reuse existing decoding,
BinArray handling and account-prewarm infrastructure. It is an engineering
hypothesis, not evidence that DLMM offers the best coverage or profitability.

Distinguish the X/USDC leg, which determines token coverage, from the USDC/WSOL
bridge leg, which closes the loop. They may use different DEXs. Raydium CPMM or
CLMM, Orca Whirlpools and Meteora DAMM v2 are possible later integrations;
DAMM v2 is not interchangeable with DLMM. Jupiter is an aggregator, not a
substitute for identifying and validating the underlying execution venues.

### Questions to resolve before implementation

- Measure the intersection of existing X/WSOL markets with usable X/USDC markets.
- Compare complete execution for representative sizes, including all three
  swap fees, depth, rounding, supported token behavior and transaction costs.
- Establish bounded account coverage and recovery proofs for every leg; do not
  hydrate an unrestricted market graph.
- Check transaction size, reusable ALT coverage, account locks and compute
  requirements. Three legs add costs and complexity compared with two legs.
- Design a separately reviewed executor interface for three-leg settlement and
  final base-asset and intermediate-balance invariants.

First gate: read-only market coverage and coherent-state quote observation.
Spot-price multiplication and TVL alone are insufficient evidence of an edge.

## 2. LST protocol conversion versus DEX arbitrage

### Concept

An LST represents a share of staked assets. Its protocol conversion rate is not
necessarily one SOL per token. A protocol conversion uses a staking protocol's
deposit, withdrawal or supported conversion instructions, rather than buying
or selling against a DEX liquidity pool.

Possible loops, where all required operations are immediately composable:

```text
SOL/WSOL -> protocol deposit/conversion -> LST -> DEX -> SOL/WSOL
SOL/WSOL -> DEX -> LST -> eligible immediate protocol conversion -> SOL/WSOL
```

The possible edge is a difference between actual protocol conversion output
and actual DEX execution, after every applicable cost. Protocol accounting
value is not an unconditional promise of immediate redemption at that value.

### Questions to resolve before implementation

- Verify the exact deployed protocol, current conversion rules, fees, reserves,
  deposit/withdrawal permissions and supported token programs.
- Distinguish withdrawal of available reserve SOL from receiving a stake account
  that still needs deactivation. Reject paths requiring an epoch boundary or a
  later transaction to return to the base asset.
- Verify reserve-backed instant liquidity, its availability and fees when used.
  A SOL-to-LST deposit path does not prove the reverse path is immediately usable.
- Account for SOL/WSOL wrapping, account rent, temporary-account cleanup and any
  protocol-specific account requirements separately from trading profit.
- Design the required protocol CPI adapters and executor balance checks; existing
  PumpSwap/DLMM support does not implement these operations.

First gate: document and simulate one exact immediate conversion loop against
fixed deployments and complete account state. Evaluate capital requirements and
observed opportunities before assuming suitability for the current wallet.

## 3. Order-book taker versus AMM arbitrage

### Concept

Trade against already resting orders on an order-book DEX and liquidity on an
AMM, settling both legs inside one transaction:

```text
WSOL -> buy X on an AMM -> sell X into resting order-book bids -> WSOL
WSOL -> buy X from resting order-book asks -> sell X on an AMM -> WSOL
```

Manifest is a possible order-book integration; PumpSwap or Meteora could provide
the AMM leg when the matching markets actually exist. This is taker execution,
not placing a maker order and waiting for a future fill.

### Questions to resolve before implementation

- Verify executable order depth and backing funds, rather than only the best
  displayed bid or ask. Orders can disappear before execution.
- Match token units, rounding, venue fees and actual AMM output to the quantity
  the order book can consume.
- Explicitly enforce required fill and settlement semantics. Do not assume a
  core swap instruction automatically provides fill-or-kill behavior; wrapper
  and core-program capabilities must be checked separately.
- Validate market, vault, authority, seat and settlement accounts as applicable
  to the selected venue and deployment.
- Reject partial outcomes that leave new intermediate-token inventory; fail the
  whole transaction if the required fills or final profit cannot be achieved.

First gate: replay and simulate representative taker fills and AMM round trips,
including disappearing orders, insufficient backing, partial fills and rollback.
New order-book decoding and executor CPI/settlement support are required.

## Shared future acceptance requirements

1. Review a concrete design and exact supported scope before implementation.
   Preserve the current process ownership: Searcher prepares bounded market
   views, Executor Client prepares/signs/submits, Monitor records outcomes, and
   the on-chain executor enforces execution and final balance invariants.
2. Pin deployed interfaces and official schemas. Use checked integer arithmetic
   and explicit rounding. Unsupported tokens, stale or incoherent state and
   incomplete quotes remain Unknown or rejected, never fabricated as profitable.
3. Keep market-state prewarm bounded. Use complete baseline/update/recovery
   evidence and immutable views; do not add unbounded hydration or event-time
   synchronous RPC waits as an implicit prerequisite.
4. Start with read-only coverage and observation, then deterministic fixtures,
   fixed-state execution comparisons and applicable offline regressions. Follow
   the [existing test ladder](development-testing-handoff.md) before live use.
5. Before client simulation, independently disable real sending and account
   creation/closure. A simulation flag alone is not an account-spending boundary.
6. Separately review any Program/interface change and mainnet acceptance plan.
   Require explicit authorization for deployments, account spending and live
   transactions. Research notes are not release approval.
7. Measure net results after network fees, paid tips and applicable protocol
   costs. Report account-maintenance fees and refundable rent separately; missing
   values remain Unknown. Atomic rollback protects trading balances but still
   incurs network fees. A Sender ACK is not proof of execution or exact landing
   time.

No net-profit estimate, reliable opportunity frequency or completed end-to-end
acceptance is established for these extensions. Public leaderboard observations
are research leads only: identified arbitrages do not establish all failed
attempts, total capital employed or sustained net profitability.

## Reference material

These are protocol research entry points, not pinned deployment authorities.
Recheck current source, deployed interfaces and compatibility before future work.

- [Meteora pool creation: DLMM and DAMM v2](https://github.com/MeteoraAg/docs/blob/main/user-guides/creating-a-liquidity-pool.mdx)
- [Raydium CPMM source](https://github.com/raydium-io/raydium-cp-swap)
- [Raydium CLMM source](https://github.com/raydium-io/raydium-clmm)
- [Orca Whirlpools source and Rust SDKs](https://github.com/orca-so/whirlpools)
- [Sanctum Router conversion interfaces](https://learn.sanctum.so/docs/technical-documentation/router.md)
- [Sanctum Reserve](https://learn.sanctum.so/docs/technical-documentation/reserve)
- [Manifest source and core/wrapper design](https://github.com/Bonasa-Tech/manifest)
- [Solana transaction fees, including failed transactions](https://solana.com/docs/core/fees/fee-structure)

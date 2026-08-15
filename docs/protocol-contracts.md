# Protocol data contracts

## Purpose

The executor IDL describes how to call `sol-arb-executor`; it does not define
the external account layouts that the searcher must observe. This document
defines the public, version-pinned PumpSwap and Meteora decoding boundary.

Exact source commits, local paths, and SHA-256 hashes are recorded in
`../protocol-versions.lock`. Do not build production decoders from an unpinned
upstream branch or UI/API response.

## PumpSwap AMM adapter

The adapter must use the pinned official Pump AMM IDL and validate at least:

- Program ID, account discriminator, base/quote mints, and pool vaults;
- global configuration and fee-program configuration needed to interpret the
  currently applicable public fee schedule;
- creator, `pool_v2`, protocol-fee, creator-fee, and buyback-fee relationships;
- global/user volume accumulators and the cashback flag/account relationships;
- token-program ownership for legacy SPL and the supported Token-2022 subset;
- the account slot/version used to produce each decoded snapshot.

Fee-tier and cashback interpretation are protocol correctness, not private
candidate strategy. Keep their decoding inside the Pump adapter, while keeping
private pool-ranking thresholds outside public documentation.

## Meteora DLMM adapter

The adapter must use the pinned official Meteora IDL/SDK behavior and validate
at least:

- Program ID, LB Pair discriminator, token X/Y mints, reserve accounts, and
  token-program ownership;
- active bin, bin step, static fee parameters, variable/volatility parameters,
  and the time/slot context required to evaluate current state;
- default and extension bitmap coverage;
- Bin Array discriminator, index, LB Pair membership, and freshness;
- initialized liquidity traversed in either direction and bounded account
  coverage needed by the executor;
- limit-order capability/state where present in the pinned layout;
- oracle, host-fee sentinel, event authority, and `swap2` account semantics.

The searcher must not assume the fee displayed by a UI is the complete current
fee state. Decode the pinned on-chain fields using integer arithmetic and
explicit rounding behavior verified by parity fixtures.

## Shared token boundary

- WSOL uses the legacy SPL Token Program.
- Target tokens may use legacy SPL Token or the executor-supported Token-2022
  subset.
- Before creating a candidate, bind mint, user token account, pool vaults, and
  token Program consistently.
- Transfer Fee, Transfer Hook, and other unsupported Token-2022 extensions must
  be rejected before transaction construction rather than appended as unknown
  remaining accounts.

## Snapshot and parity requirements

Every decoded pool snapshot must carry its source slot and an internal version.
Transaction jobs must record which snapshot version and age were used. A stale
snapshot policy belongs to the candidate pipeline and must fail closed.

Protocol decoder changes require deterministic parity fixtures based on known
account snapshots. Where the searcher calculates a public protocol quote, its
integer output and traversed account set must be checked against the pinned SDK
or a controlled real-protocol simulation. Do not log private eligibility or
ranking inputs as part of parity output.

## Upgrade process

1. Select an explicit official upstream commit.
2. Download the public IDL and verify its Program address and metadata.
3. Update the vendored file and SHA-256 entry together.
4. Review account-layout, fee, instruction, and remaining-account changes.
5. Update adapters and parity fixtures.
6. Run the full regression matrix before accepting the lock update.


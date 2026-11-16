# Protocol adapters instructions

## Scope

This crate decodes and validates public PumpSwap, Meteora DLMM, SPL Token, and
supported Token-2022 state for the searcher. It does not rank pools, choose
targets, sign transactions, or broadcast.

## Rules

- Use only the IDLs and versions pinned by `protocol-versions.lock`.
- Keep protocol discriminators, byte layouts, fee interpretation, bitmap/bin
  traversal, cashback fields, and token-extension checks inside this crate.
- Validate Program ownership, discriminators, mint/vault relationships, and
  source slot before producing a typed snapshot.
- Use checked integer arithmetic and protocol-accurate rounding; no floating
  point for amounts or fees.
- Preserve raw public provenance needed for parity without leaking private
  candidate policy into snapshots.
- TypeScript may verify official-SDK parity but must not become the production
  decoder or quote source of truth.
- Optional `impact` adapters estimate one supported direct or explicitly attributed target Swap from an
  immutable complete cohort. They do not prove whole-transaction success, search
  cross-pool profit, choose the trader's amount, or mutate authoritative state.
  Keep supported Token extensions/input-account subsets explicit. Unknown state,
  insufficient target coverage and excessive traversal must not fabricate impact.
- Mirrored pure integer/layout primitives have recorded source hashes in
  `docs/shred-integration.md`. Keep their rounding vectors and IDL checks; do not
  reintroduce the Program's smaller search-policy caps into target prediction.
- ADR-091 allows the evidenced24-byte omitted tail only for old exact-quote Pump buys;explicit tails remain Boolean0/1 and overlong/other instructions stay closed. Preserve the fixed-deployment comparison limits;do not infer broader optional-field or pool-mode compatibility.
- ADR-098 wrapper compatibility is a bounded input adapter, not generic CPI
  reconstruction. New evidence specs explicitly are not official IDLs. Preserve
  fixed-deployment/input/state/log fixtures and default-off profile rollout.
  New Jupiter buy normalization changes only that profile's curve-quote field;
  existing prediction math and old direct/router outputs must remain unchanged.

- ADR-099 adds only the evidenced Axiom exact-quote buy branch with independent
  default-off permission and complete canonical fee-state evidence. Pump App
  USDC/WSOL multi-hop remains outside scope. Exact input/curve quote does not
  imply identical output when execution prestate changes; keep both original
  cohort replay and executed-prestate forensic checks.

- ADR-100 permits only the evidenced Pump leg of a two-leg parallel Jupiter
  input-fee plan and a constrained Stbot setup around a direct Pump sell. No
  generic fee/split/auxiliary-program permission; no sibling impact, combined
  quote, or whole-transaction success inference. Keep independent default-off
  profiles and exact same-state component/full-sell evidence.

## Verification

ADR-101 adds only official sell_v2, the evidenced Jupiter output-fee sell and an
explicit isolated outer Pump buy. Keep the old decoder first, default-off profile
permissions, exact same-bank SBF fixtures and complete pricing-write isolation.
DynamicV2 predecessor output is not the declared Pump input; keep it Unknown.
Component evidence must never be labelled whole-transaction or historical success.

ADR-102 adds only the evidenced OKX SwapTob split-sell Pump component. Pin the
current on-chain IDL separately from local supported-profile evidence; old public
source and community decoders are not authorities for the current deployment.
Validate the entire finite route/account envelope, exact input share/rounding,
canonical SA and selected CPI roles, and sibling pricing isolation. Do not quote
the dynamic branch or infer success from a later-reverted transaction's Pump CPI.

Require deterministic Rust fixtures and parity tests for every decoder or quote
change. Any IDL update must be atomic with `protocol-versions.lock` and its
fixture review.


ADR-103 DFlow evidence establishes balance-clamped PumpBuyV2 input, not an exact
input adapter. Preserve the explicit Unsupported classification, fixed-SBF
balance controls and separately pinned current on-chain IDL. The same declared
budget produces different inputs; no amount/rounding tolerance or historical
CPI substitution may authorize prediction. Existing math and fallback stay intact.

ADR-104 adds generated bounded typed RouteV2 syntax and logical-token DAG, not a
universal routing quote engine. Keep official syntax separate from nonofficial
supported-profile evidence. Bind only known cursor-delimited DEX roles; logical
register indices cannot select transaction accounts. Preserve old decoder first.
A new isolated parallel Pump buy has independent default-off permission, exact
canonical input-fee denomination, final-branch remainder, unique-pool and sibling
pricing isolation controls. Unknown predecessor amounts/DEX bindings/repeated
pools cannot borrow the outer total or a historical CPI. No whole-plan success
is inferred from a component estimate. Regenerate only from the hash-pinned IDL;
production remains Rust with explicit step/byte/vector budgets.

ADR-105 adds only the separately pinned Pump App74-byte ExecuteLimitOrder /
86-role sell envelope. Ordinary Jupiter binding stays unchanged; only this
private binding mode accepts its distinct keeper and terminal ZeroFi roles.
The selected first Pump input is exact; downstream quote/order success is not
predicted. Keep all unselected roles disjoint from complete pricing dependencies,
canonical PDA/ATA and transaction-wide shared-mint guards. Fixed-SBF order
creation and escrow/input controls are local component evidence, never historical
state or whole-order success. Independent default-off pump-app-limit-sell permission
does not widen pump-app-sell or any previous Jupiter permission.

ADR-106 adds independent default-off axiom-pump-extended-buy only for its
setup255/tail60/Token2022/fixed SOL-distribution envelope. Preserve old Axiom
branches and actual wallet signer, complete pricing isolation and read-only
mints. The full declared input reaches Pump; router distribution is separate.
Keep whole-message fixed-SBF amount/flag evidence and exact integer parity;
do not infer generic affiliate layouts, arbitrary flags or trader state coverage.

ADR-107 adds direct buy_exact_quote_in_v2 only, with an independent default-off
profile. Preserve the official17-account/24-byte shape and minimum output; reuse
the existing typed projection and compact buy normalization, not a new formula.
Keep single-Swap,canonical roles,read-only mints and auxiliary pricing isolation.
Exact-base buy_v2 and multi_hop_swap are not covered. New-deployment controlled
evidence is separately scoped; old evidence pins must not be silently renewed.

ADR-108 separates complete pinned OKX syntax from supported dependency/binding
semantics. The dynamic-predecessor buy branch emits no intent until a separately
verified execution-output adapter exists. Selection quotes are not execution
outputs; fixed-SBF controls demonstrate context-dependent differences. Preserve
explicit Unknown, final-branch remainder, old split-sell behavior and separate
evidence pins. Historical CPI is offline validation only; no runtime SVM/event
RPC or generic trader-state hydration is authorized by syntax decoding.

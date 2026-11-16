# Standalone compact Pump exact-quote buy — 2026-11-16

The operator requested the minimal Burst7 repair. Base main
eba5da68ad56278fff6dc39f7ac391598bf37cfa; prior uncommitted changes are preserved.
No actual private configuration/wallet inspection, software install, dependency
update, service startup, mainnet simulation/send or ATA operation. No Executor,
Yellowstone policy, on-chain Program/ABI, amount,fee or scheduling change.

## Defect and supported scope

Original signature
`4Lp57RSRAhXQkaW11Qwqa2G4FDHU4vtTKyx7JXw3nohL7m3PbLBnTizwWUFvGVSqkNnxME4jmPJY7NLdgK2ivsC9`,
slot469744944,Legacy,successfully executes one top-level Pump
buy_exact_quote_in_v2 at instruction6. Its17-account/24-byte shape and
19166000000lamport budget were unsupported by legacy direct buy extraction.
The separate direct sell_v2 and router-contained compact buy adapters did not
cover this branch. Original wire reproduces extract-unsupported before state
or prediction work; the gap predates Pump's later deployment change.

ADR-107 adds independent default-off pump-buy-exact-quote-v2. Keep old direct
decoder first; only exact compact quote-input buys enter this new typed adapter.
Preserve original spendable_quote_in and min_base_amount_out. Canonical global,
fee config,user volume,event and program roles; actual writable user signer;
read-only shared pricing mints; supported Token programs/extensions; unique
pricing relationships and full auxiliary pricing-write isolation are required.
Exactly one Pump invocation. Unknown instruction tails/roles, arbitrary CPI,
exact-base buy_v2 and multi_hop_swap remain unsupported.

Reuse existing projection,integer math and established compact-buy curve-quote
observation normalization. The nominal WSOL input remains the full instruction
budget. Add only audit index13under14finite slots; previous indices, per-profile
limits and queue capacity unchanged. No new event RPC,subscription,trader-state
cache,predicted authoritative writes or Trigger/Monitor wire schema.

SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST accepts the new name independently;
existing direct/sell/router-buy permissions do not enable it. Actual private
configuration is untouched, and the illustrative .env.example list omits it.
The existing256byte bound includes commas/newlines/whitespace and is unchanged;
select a subset rather than assuming all14names fit. Shadow remains observation
only; Early still requires original strict-prior cohort/freshness/movement/amount/
materialization/wallet rules and independent send/account-operation permissions.

## Fixed current-bank execution evidence

The native collector internally loads only the configured MONITOR_RPC_URL under
the existing read-only authorization. Four bounded requests capture original
Legacy wire and one atomic current bank at470051663,29public accounts,5full
program images. Pump deployment469811067/code-capacity SHA256
b66918d6b1300c8698acd1b92ad1d76ddc2832c7cd2ca3231f450f7f203ab5f1
matches the prior read-only deployment capture. Fee,legacyToken,Token2022 and
immutable ATA images also match their pins. No public endpoint fallback.

This new profile's nonofficial evidence spec and fixtures are hash-pinned
separately from the unchanged official compact IDL. Older profile deployment
evidence is not silently renewed. The global verification tool rejects mutually
different historical Pump pins; use the explicitly named scope to check these
five dependencies, not to certify all existing profiles.

Reuse the authorized installed solders0.29.0 engine with the captured programs,
Clock and Rent. Local public payer funding only; signature/blockhash checks are
disabled for offline unsigned counterfactuals. The original Legacy message is
preserved; variants change only the selected input/minimum arguments. Every
simulation keeps the starting bank unchanged. This is current-state controlled
execution, not the transaction's historical pre-Entry state.

| Case | Input lamports | Full local transaction |
| --- | ---: | --- |
| Original bytes including original minimum |19166000000|Success|
| Original input/minimum1 |19166000000|Success|
| One SOL/minimum1 |1000000000|Success|
| Point-one SOL/minimum1 |100000000|Success|
| Odd input/minimum1 |1000000007|Success|
| Tiny rounding input/minimum1 |10013|Success|

All six complete successes:actual BuyEvent forwarded budget equals input-only
extraction. Unchanged predictor/executed decoder agree exactly on pool/side/base
output,curve quote,quote-vault delta,pre-base/pre-quote and virtual reserves.
No tolerance, inserted transaction bytes or historical CPI substitution. This
selected pool executes Token2022; it is not exhaustive pool-mode/extension
acceptance. Reported local fee173682lamports is simulated,never paid; no rent,
tip,arbitrage profit or live execution result is inferred.

## Verification and remaining gates

Actual Rust/Cargo1.89.0. Protocol3tests and original-wire/whole-message/signer/
minimum-output/missing-state/hash/parity6integration tests pass. Actual Entry and
Yellowstone loopback passes both Legacy and official synthetic-v1 with permission
off/on, strictly pre-target cohort, retained ingress,dedup,disconnect invalidation
and zero event-path RPC. Synthetic re-slotting is test setup, not live history.
Full workspace664passed/0failed/3external Surfpool scenarios ignored/not run.
Strict workspace/all-target Clippy,format/diff checks,locked/offline three Release
applications and all four audit tools pass. Final Release variants/oracle reproduce
the saved inputs and exact compact fixture. Post-control scoped verification
matches all four upgradeable dependency headers; immutable ATA full image was
checked in the captured bank. No continuous deployment watch or acceptance of
older profiles with different Pump pins is inferred.

No live proxy/Shadow observation, predicted Trigger/client simulation or live
activation is performed for this new branch in this repair. Those gates remain
OPEN; successful extraction does not prove source freshness, accepted routing,
wallet readiness, target success or eventual arbitrage profit. No live send
authorization follows from these offline tests. No commit/push.

Evidence:
`/root/mev/arb-runtime/runs/pump-direct-buy-repair-20261116T075033Z-88758d`.
See offline-controlled/captured-bank, original variants/SBF outputs/exact parity,
verification logs, separately scoped deployment proof and final build hashes.
Reproduction commands are in tests/router-branches/README.md.

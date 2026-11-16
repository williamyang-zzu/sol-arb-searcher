# Pump AMM deployment review — 2026-11-16

Read-only research and offline compatibility controls requested by the operator.
No production source, protocol pin, dependency, toolchain or private configuration
changed. No services, mainnet simulation, sends or account operations. Existing
installed solders0.29.0/LiteSVM reused without installation. Prior user changes
are preserved; no commit/push.

## What is confirmed

PumpSwap program `pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA`, ProgramData
`6naEzKeUuFh1Jeeu51NXQgr5qkXgXtc9WKNct4xynVJc`, now records deployment469811067
instead of458921517. The deployment slot's block time is2026-11-15T17:20:20UTC,
or2026-11-16T01:20:20Asia/Shanghai; this is block-level seconds, not exact
instruction-execution milliseconds. Existing authorized native internal
MONITOR_RPC_URL loading was reused, with no endpoint/wallet disclosure.

One additional read-only account RPC captures finalized ProgramData at context
469986506. Loader variant, owner and complete length checked. Both code-capacity
images are10485715bytes, and upgrade-authority metadata is equal. Complete hashes:

- Old: `6a7ad34596d83b4c435b32f458a56e718e9f82eb4ad38e4316616d15d24d8ff7`.
- New: `b66918d6b1300c8698acd1b92ad1d76ddc2832c7cd2ca3231f450f7f203ab5f1`.

Thus the deployed bytes differ; it is not just a changed slot header. These
capacity hashes alone do not explain source-level behavior changes.

## Public documentation does not identify this release

Official [public repository](https://github.com/pump-fun/pump-public-docs) HEAD
queried as639b87fb45c3adeffa6f7c4a1bf0cb85e392bf22,2026-10-13. Its AMM IDL's
latest path commit is8cda1fa30ea658b20909d8aedf002047119388d2,2026-10-07.
Downloaded current idl/pump_amm.json is byte-identical to this repository's
idl/pump_amm_entry_v2.json, SHA256
`b7d8c57a4d9c4dd0109a9ab893052352333252d4eedced10ac091d4d66cab89b`.

The official [v2 documentation](https://github.com/pump-fun/pump-public-docs/blob/main/docs/instructions/PUMP_SWAP_TRADE_V2.md)
describes compact accounts and fee retention, with legacy instructions retained.
Those published features predate this deployment and were already partly adapted
here. They must not be presented as the newly discovered release's changelog.
No corresponding November15release explanation was found in the reviewed
official repository/history and developer channel. Full on-chain-code-to-source
mapping and a complete semantic diff remain Unknown.

## Controlled old/new code comparison

Keep the saved public pricing/account snapshots, messages, arguments and all
other program images fixed; replace only Pump code and its ProgramData metadata.
Hybrid banks deliberately set atomic_snapshot=false and explicitly record the
code substitution. They are offline counterfactuals, not a new atomic current
chain bank or historical replay. Signature/blockhash checks are disabled only
inside the existing local engine. Public local payer/token funding is identical
to the original controls; each simulation preserves its starting state.

| Existing fixture scope | Controls | New vs old |
| --- | ---: | --- |
| Legacy exact-quote buy, four templates/two amount scenarios/omitted or explicit tail and malformed controls |48|32successes/16expected failures unchanged; all successful returned post-accounts and event bytes equal; successful CU+873, failed CU+473|
| Axiom extended compact exact-quote buy, original and five amount/reference controls |6|All complete successes; returned post-accounts and event bytes equal; unchanged production predictor/executed decoder exact; CU+596|
| Pump App limit sell component and escrow rejection controls |8|6identical Pump SellEvent payloads,2same pretarget rejections; all whole routes still fail as before; component cases CU+542..574|

The sell controls are **not** successful whole-route execution: downstream ZeroFi
still returns custom5; two insufficient-order cases return6024before Pump. No
missing fees or failed-route profit is filled with zero. Axiom numerical equality
comes from the existing Rust Release oracle; Python only drives local SBF and
compares emitted bytes/returned accounts. No new production decoding authority.

## Impact and recommendation

No observed instruction-shape, event or numerical regression in these tested
subsets; keeping current Shred extraction/prediction unchanged is justified for
them. CU differences do not by themselves establish a changed quote formula or
justify changing production CU/fees. Do not claim all pool modes or routes pass:
cashback/holder rewards/negative-reserve/other token-extension and boundary states
were not exhaustively exercised. Unknown instruction/account shapes retain
existing rejection/fallback; same-layout semantic changes would require numerical
controls and are not automatically caught just by decoding successfully.

Deployment verification still rejects the old pin. This review does not refresh
it or constitute full new-deployment acceptance across all profiles. Current-state
cohort controls, affected pin consistency and the outstanding real new-profile
Shadow/Trigger/client gates remain separate before new early permission rollout.
There is no evidence here requiring an upgrade to our on-chain executor Program.

Evidence directory:
`/root/mev/arb-runtime/runs/pump-deployment-review-20261116T035410Z-a57439`.
Includes public GitHub responses, full old/new images and hash comparison,
explicit hybrid banks, local drivers/results, Rust oracle output and provenance.
Prior atomic banks and their original baseline results remain in their original
run directories. No live observation or trading window was started.

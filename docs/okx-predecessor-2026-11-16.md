# OKX outer plan and predecessor-dependent input

Status: outer syntax/dependency implementation and offline downstream controls
passed. **Upstream production quote is not implemented or enabled.** No new
early permission exists. This work does not accept a predicted Trigger/client
or authorize a live send. Base main `98cbe0cb9eae82dd1a2f13f264f775aa114473b8`.

## Original and implementation

Original signature:
`2y11dLEF7yozWj3BM2Xt8x8FE5qRWMXYLhqr5gkBW1xhCijn4sr1va5tXgTSQ3ifCiyjcJZrAKo5ewWywvSwZRo3`,
slot470075103. The successful v1 message contains one104byte SwapTob with83roles.
Its outer instruction alone declares a dynamic USDC→WSOL hop (Kipseli and
ZeroFiWithSig, Auto), followed by parallel Pump buy and DLMM legs. This differs
from the previous171byte/116role first-stage split-sell adapter.

`router/okx_plan` decodes all153Dex and20DynamicCandidate layouts from the
existing hash-pinned on-chain IDL. Finite bounds:4096instruction bytes,
16elements per vector,128total vector elements. Unknown tags, invalid Booleans,
truncation and trailing bytes fail closed. Generated Rust is the production
decoder; Python only regenerates source from the exact pinned schema.

Only the evidenced topology is interpreted/bound. Routing bytes are never
transaction-account indices. The dependencies explicitly distinguish declared
USDC input, a Pump share of upstream WSOL output, and the DLMM remainder. No
outer total, quoted final Token output or historical CPI fills missing output.
The old split-sell implementation stays first and unchanged for its shape.
Recognized new inputs currently stop at `route-upstream-quote-unavailable`;
malformed/unsupported plans retain their specific rejection. No target intent,
account hydration, new stream, event RPC or activation is added by this branch.

## Controlled evidence

Three native configured MONITOR_RPC_URL reads captured the public original,
program discovery and atomic current bank470096575 (66accounts). The collector
internally loads configuration under the user's existing authorization; no
endpoint/credential/wallet inspection or fallback. Current state is **not** the
original historical prestate. Nine executable images are separately pinned in
`idl/okx_predecessor_evidence.json`; old profile evidence pins are not renewed.

The existing solders0.29.0 engine ran original v1 bytes and unsigned controls,
with signature/blockhash checks disabled. Foreign public signers and public
input USDC receive explicit local-only funding; no private key or remote state
operation exists. Absent optional accounts remain absent; no unknown oracle
bytes are fabricated. Every simulation leaves its starting bank unchanged.

Ten controls:7whole-message successes and3pre-target failures. Successful
controls use the independently executed upstream output to test allocation and
feed the **unchanged** Pump/Meteora estimators offline. All7match complete Pump
numeric fields and DLMM consumed input/start/end Bin. This verifies downstream
composition **conditionally on correct upstream output**, not a production
upstream quote implementation. Native self-CPI events are independent test
outcomes only, not runtime parsing inputs.

| Control | Kipseli selection quote | Executed WSOL output | Pump input | DLMM input |
| --- | ---: | ---: | ---: | ---: |
| Original unchanged |16397452004|16397452004|16243315955|154136049|
| Small odd input |1405290667|1405009600|1391802509|13207091|
| Half input |8198739294|8197099488|8120046752|77052736|
| Odd input |14052794324|14049983664|13917913817|132069847|
| Larger input |28105559056|28099937747|27835798332|264139415|
| Forced Kipseli |Unknown/not quoted|16394172397|16240067176|154105221|
| Authority WSOL +1SOL |16397452004|16397452004|16243315955|154136049|

Four selection quotes exceed executed output by approximately0.02%. Forced
Kipseli changes the original outer minimum/selection context but forwards the
same25byte Kipseli CPI payload as the original and produces different output.
Therefore amount and pool data alone cannot be assumed sufficient; the complete
execution context must be modelled. These observations do not identify the
precise Kipseli fee/context branch or justify applying a universal discount.

Forced ZeroFi fails custom5 before Pump; empty Kipseli WSOL vault causes Auto to
select ZeroFi then fail custom5. Clock+100slots makes Kipseli stale and ZeroFi
unavailable, then OKX rejects6100/JitNoViableCandidate. These are preserved local
controls, not successful quote/activation samples. A positive selection quote
does not prove the candidate can execute.

## Remaining upstream work

Implement a version-specific Rust quote adapter only after layout, full context,
candidate selection, execution-output calculation and failure semantics are
established for both candidates. Cohort history must include every real pricing
dependency, strictly pre-target/pre-ingress with existing epoch/freshness proof.
Unknown candidates must not be treated as zero or silently removed from Auto.
Then connect proven output to existing estimators, verify immutable shared-state
isolation, and run Shadow before any separately authorized client/live gate.

The checked primary sources did not supply a directly reusable, current pure
Rust Kipseli/ZeroFi execution-output implementation. The
[old OKX source](https://github.com/okxlabs/Web3-DEX-Router-Solana-V1) describes a
different router deployment. Official
[Pallas](https://github.com/okx/dex-solana-binary) is a separately authenticated
binary aggregator with its own state ingestion; it is not a drop-in pure quote
on our immutable cohort. No binary was downloaded, installed or run.
Its [release notes](https://github.com/okx/dex-solana-binary/releases/tag/v0.3.13)
also document Kipseli slot-gap staleness handling. These references support
research only; current fixed images and controlled execution remain evidence.

User selected **pure Rust protocol quoting**, with Yellowstone executed fallback
for incomplete upstream adapters. Production SBF quote components and their
runtime dependencies are outside this extension. The existing local SBF engine
remains an offline validation oracle only. No epsilon, historical-output cache
or RPC substitution bypasses the missing adapter. This decision does not enable
any new early permission or require an operator configuration change.

## Artifacts and gates

Evidence directory:
`/root/mev/arb-runtime/runs/okx-predecessor-repair-20261116T102306Z-f31f22`.
`captured/bank.json`, `fixed-images.json`, `predecessor-variants.json`,
`predecessor-svm-events.json`, `predecessor-parity-compact.json` and the local
initial control are retained. Earlier preliminary outputs are not overwritten.
Compact public original/pricing/control fixtures and separate evidence hashes
are checked into this change. Raw bank/program images remain outside Git.

Final Rust/build results are recorded in work-status.md. No real Shadow/client
run is claimed for this unfinished upstream adapter. No production process,
Executor, send, ATA action, configuration change, new package/dependency,
Program/ABI change, commit or push occurred.

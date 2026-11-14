# Two original Smoke input repairs — 2026-11-14

Base `2089d420002f93c1d1840f8eaf062928a0d6718f`, main, clean at entry.
The user requested a narrow repair and validation against the two original
targets below. This development task does not renew live sending or account
creation/closure authority. The existing proxy is retained; no app is started.

## Original inputs and resulting attribution

| Original target | Slot / wire | Previous rejection | Repaired attribution |
| --- | --- | --- | --- |
| `2cWCdTneNbGY6Qwok3fCtMsem92tho5vzEUBfG4YEryjBYbpozvL7MS94889kGN8op9t1mWjo6JmuuymQ9f77erq` | 469266205 / v0 | route_v2 plan rejected before estimation | Pump buy leg of the exact parallel Pump V4 / DLMM v2 input-fee shape |
| `2XLPKLf9Ei6EAbUd6YX9mBqEyBgFbeBZ85EXA3SE3DTWmkQ1aZxYaT13XN1RfQ9eWNj8AqUGikQc4EAmcY5FTR9a` | 469266872 / v1 | unknown Stbot auxiliary call rejected the transaction | Direct Pump sell with the exact adjacent temporary-WSOL preparation/close sequence |

Jupiter's original outer input is 5,000,000,000 lamports. After its 10bps input
platform fee, the Pump share is exactly **4,704,790,500 lamports**, inclusive of
Pump fees. Original Pump CPI independently carries that amount. The DLMM share
is not assigned to Pump. The accepted fee account is restricted to the captured
canonical legacy-WSOL ATA; its mint/authority/derivation evidence is pinned.
A different or output-token fee account remains unsupported, rather than guessing
the input allocation. This is parallel splitting with the same input/output
nodes, not serial multi-hop. Only the selected Pump component is predicted;
there is no sibling impact, combined-output check or cross-pool profit quote.

The Stbot instruction is not the sell itself: it uses opcode8/seed `uK` to
prepare the temporary WSOL output account; the next outer instruction is the
direct Pump sell. Original raw sell input is **22,788,614,240,775 Token units**.
The new decoder checks the exact data/account sequence, seed-derived output,
payer/authority/signing/writability and absence of pricing-account overlap.
Stbot is never added to the generic benign-program list. Other seeds, opcodes,
route flags/fees, unknown programs and ambiguous multiple swaps remain rejected.

## Runtime and rollout boundary

The original decoder runs first. New branches are bounded protocol-adapter
fallbacks, each with an independent default-off early permission:

```text
jupiter-pump-split-buy
stbot-pump-sell
```

They use the existing `SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST`; existing
`jupiter-pump-v2` does not enable the new split branch. Actual `.env` was not
read or modified. Shadow cannot activate them. Profile recognition does not
change movement/amount gates, freshness, prior-slot immutable cohort, local-only
materialization, per-pool cross-source identity, failure association or client
readiness. The sibling's successful executed observation retains its original
independent pool identity. One attributed Pump signal is produced per original
Entry, without rewriting the detector/dedup rules.

There is no new subscription, event-time RPC, dependency/toolchain change,
Trigger/Monitor wire version, Program/ABI, Executor or wallet-manager change.
The native nine-program deployment header fence now also covers Stbot/DLMM;
full code hashes are pinned in the fixed-bank evidence. This is a point-in-time
fence, not continuous upgrade detection or official ABI publication.

## Evidence and limitations

The bounded capture used internally selected `MONITOR_RPC_URL`: six total
read-only calls, no retry/redirect/provider fallback. It captured both original
wire messages plus two atomic current banks and eight complete deployed images.
Program/code/deployment pins agree in both banks. New Stbot/DLMM image evidence
is explicitly nonofficial, under `idl/split_prep_supported.json` and its matching
`protocol-versions.lock` hash. Fixture hashes are pinned with that spec.

Neither historical pre-Entry pricing cohort was retained. Original v0 loaded
execution keys are retrospective fixture evidence, not proof that the old local
ALT cache was ready. No late state is substituted into production prediction.

The first original-wire current-bank local run rolls back because DLMM now
needs different coverage (`BitmapExtensionAccountIsNotProvided`,6036). Its Pump
buy and volume-account close succeed before the sibling failure. The second
initial original-wire run reaches Pump but lacks the public seller's input
balance. Both failures are retained, not relabelled as historical failures or
successful whole-transaction replays.

The separately authorized existing solders0.29.0 engine is reused without
installation. Controlled cases keep each complete pricing cohort unchanged,
disable signature/blockhash verification, explicitly fund only the local public
payer/input account and use unsigned counterfactuals for smaller/odd inputs.
Both original complete wire messages are retained unchanged in the first
scenario for each target. Only the smaller/odd cases change inputs/limits.
No real account or transaction is altered. Complete Pump base/quote/reserve
predictions match the unchanged executed-event decoder in all five cases:

| Case | Scope | Predicted / observed curve quote or sell output, lamports |
| --- | --- | --- |
| Jupiter original gross input | Successful Pump component; whole plan rolls back at sibling | 4,646,706,666 / 4,646,706,666 |
| Jupiter odd gross input | Successful Pump component; whole plan rolls back at sibling | 4,646,706,778 / 4,646,706,778 |
| Jupiter odd input and different split weight | Successful Pump component; whole plan rolls back at sibling | 493,432,272 / 493,432,272 |
| Stbot original input | Complete local sell | 4,735,457,723 / 4,735,457,723 |
| Stbot smaller odd input | Complete local sell | 222,673,001 / 222,673,001 |

A failed whole Jupiter transaction contributes no authoritative successful Swap
or financial result. Its successful component logs are used only for isolated
arithmetic/forwarding verification. This is not historical prestate replay,
provider Shadow acceptance, a new predicted Trigger/client simulation, landing
acceptance or a profitability guarantee.

Generated loopbacks exercise new-profile default-blocked and explicitly allowed
material predictions through the actual Entry worker and full-account stream.
They preserve epoch/ingress/prior-slot evidence, reject duplicates after proxy
reconnect, invalidate cohorts after account-stream loss and assert zero event
RPC. Original v0/v1 extraction, fixed-state numerical parity, official Jupiter
schema tags, malformed/fee/weight/alias/unknown-opcode and writable-account guards
have deterministic Rust coverage. Full build/check results are in work-status.

## Final verification

Actual project-selected Rust/Cargo:1.89.0. Final commands complete successfully:

```bash
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets -- -D warnings
cargo test --locked --offline --workspace
cargo build --locked --offline --release \
  -p sol-arb-searcher -p sol-arb-executor-client -p sol-arb-monitor \
  --bin sol-arb-searcher --bin sol-arb-executor-client --bin sol-arb-monitor
cargo build --locked --offline --release -p sol-arb-searcher \
  --example split-prep-capture --example split-prep-variants \
  --example split-prep-oracle --example verify_router_deployments
```

Full workspace: **591passed,0failed,3external Surfpool cases explicitly ignored**.
The final point-in-time deployment fence uses one additional read and matches
all9upgradable Program headers, including Stbot and DLMM. This yields seven
mainnet read-only RPC calls total for this task; local loopback calls are separate.
Correction found during subsequent live preparation: the earlier combined
`cargo build ... --example ...` selected examples, leaving the three application
Release binaries stale. The old `verification-summary.json` hashes identify
those old binaries; its three-application-build acceptance claim is invalid.
The591passing tests and five native example comparisons remain valid. Explicit
`--bin` builds and a separate tool build are required, as shown above. The
subsequent run records the corrected application hashes and startup acceptance.
Final native oracles reproduce the compact results.
No production process is started and no real account creation/closure is tested.

## Files and next gate

Runtime evidence:
`/root/mev/arb-runtime/runs/split-prep-compat-20261114-2089d42`.
Compact committed-to-worktree regression inputs are under
`crates/protocol-adapters/fixtures/split-prep-{originals,controlled}.json`;
large banks/code remain outside Git. `evidence/workspace-tests.log`,
`evidence/clippy.log`, `evidence/release-build.log`, original and controlled local
results/variants/banks, `deployment-after.json` and `verification-summary.json`
retain the exact verification boundary. No commit/push is performed by this task.

Before enabling the new profiles for live sending, run a separately bounded
read-only Shadow observation, compare original Entry attribution/estimation with
the same successful Yellowstone transactions, then validate a qualifying
predicted event through client readiness/build/simulation with sending and ATA
creation/closure independently disabled. A user may renew a precisely bounded
exploratory live test separately; this development task grants no fund authority.

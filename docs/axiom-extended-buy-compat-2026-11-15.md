# Axiom extended buy compatibility — 2026-11-15

User authorized the Burst8 Shred input-compatibility repair and no-fund tests.
Base main `eba5da68ad56278fff6dc39f7ac391598bf37cfa`; all previous uncommitted
OKX/limit-order/Smoke evidence changes are preserved. No actual private config,
wallet, account-operation journal or receipt is read by the agent or changed.
No send, ATA operation, Program/ABI/SDK/Cargo.lock change, install, commit or push.

## Original and exact rejection

Target `3hp7PkZKKVzVwTvagnTpdUJw1uaTLmpw6KgXx3rKkZZQ7C3oga49VswS9NZfqkTVLT2jWQXuwAZTyEkbobThi5kQ`,
slot469745005, native message v1, top-level Axiom router. Actual underlying call
is one Pump BuyExactQuoteInV2 with declared/forwarded input12870000000lamports.
Previously the parser selected buy only for a23byte instruction ending
`[0,2,53,0,50,0]`; this input ends60 and falls into the sell decoder, which rejects
the buy shape. Fixing only that discriminator is insufficient: setup ends255
rather than254, and outer roles28–30 are actual accounts rather than Axiom
program sentinels. Offline original-outer inspection reproduces those three
successive rejection guards. Diagnostic byte substitutions were never accepted
as evidence for broadening production parsing.

## Delivered profile

ADR-106 introduces independent default-off `axiom-pump-extended-buy`. Keep old
buy/sell branches and their permissions unchanged. New scope is exactly setup255,
matching setup/main amount, main-tail60,32roles, supported Token2022 target/WSOL,
and the evidenced fixed SOL-distribution destinations. No general affiliate,
optional-account, arbitrary flag or variable destination support is claimed.

Project the exact compact Pump CPI roles, including actual wallet signer at
outer role1/7. Require canonical volume/event/global/fee identities, full alias
pattern and transaction-wide read-only pricing mints. Every unrelated setup,
distribution or auxiliary role must exclude all six pricing dependencies.
Retain full-message benign-program and pricing-write guards. No event RPC,
new subscription, trader-account hydration or speculative execution state.

The full declared WSOL budget is the Pump input. Router SOL distribution is
separate; no router fee is subtracted from it. The unchanged existing predictor
and buy curve-quote observation normalization are reused for this profile only.
No new arbitrage quote engine, admission policy, Trigger field, Executor behavior
or Program upgrade. Audit adds index12 in13fixed slots with existing budgets
and old indices preserved; Trigger/Monitor schemas are unchanged.

The private `.env` is untouched. `.env.example` precisely documents the new
accepted allowlist name and leaves it out of the illustrative enabled list.
Existing axiom-pump-buy/sell cannot enable it. Early activation still requires
complete strict-prior-slot state, source freshness, existing movement/amount
gates, local materialization and wallet readiness. A correct intent does not
prove target success or our transaction's profit.

## Fixed deployment, input and fee controls

The existing native read-only collector internally loads the configured
MONITOR_RPC_URL under the user's existing authorization. Four calls capture
genesis, the exact original native v1 message, Program pointers and atomic
current bank469779675. All eight full images match existing pins, including
Axiom deployment467825541/code-capacity SHA-256
`e7df9a7192dabe0cab52b023a755c9fae16ef7c35c9d1f6b26cc59e29de8a54b`.
No public endpoint fallback or wallet load. The previous absence of a canonical
Axiom IDL is not converted into an official ABI claim; new spec is nonofficial.

Reuse the separately authorized installed solders0.29.0 local engine. Fund only
the public payer in isolated memory, disable signature/blockhash checks, preserve
the native v1 message and verify unchanged bank after each simulation. The exact
original bytes and five unsigned input/reference variants all execute completely:

| Case | Declared and actual Pump input | Full local transaction |
| --- | --- | --- |
| Original input/reference, unchanged bytes |12870000000|Success|
| Original input, reference1 |12870000000|Success|
| Smaller input/reference1 |1000000000|Success|
| Smaller input/reference1 |100000000|Success|
| Odd input/reference1 |1000000007|Success|
| Tiny rounding input/reference1 |10013|Success|

All six actual BuyEvent forwarded budgets equal the input-only extraction.
Existing executed decoder and predictor agree exactly on pool/side/base output,
curve quote, quote-vault delta, pre-base/pre-quote and virtual reserves. No
tolerance or substituted historical CPI/state is used. This is one current bank,
not historical pre-Entry replay or a signed counterfactual sendable transaction.

Separate same-bank flag controls establish why the checks remain narrow:

| Diagnostic control | Full result | Observed effect |
| --- | --- | --- |
| Original setup255/tail60 |Success|SOL credits to roles2/28/29/30:95875000/29250000/2925000/1950000lamports; bridge role27net0|
| Setup254 with original accounts |Failure before Pump|PrivilegeEscalation at preparation instruction0|
| Main tail0, other roles unchanged |Success|Role28credit0; role2credit125125000; other two credits unchanged|
| Main tail61, other roles unchanged |Success|Role28credit29737500; role2credit95387500; other two credits unchanged|

Thus the setup parameter affects preparation authority and the tail changes
SOL distribution. No complete symbolic ABI/seed derivation or general commission
formula is inferred. These diagnostic alternatives deliberately remain production
unsupported. Roles28–30 are accounts owned by another vault program, with one
public data byte each; that owner is not an invoked CPI here. Their complete
interface is not claimed. Fixed destination identities and pricing isolation
keep this profile separate from arbitrary vault support.

Input/control/flag fixtures and the explicitly nonofficial supported spec are
hash-pinned together in protocol-versions.lock. Full banks/images and raw local
results stay outside Git. Checked-in Release variant/oracle tools reproduce the
exact official v1 control bytes and compact parity fixture; the existing local
runner reproduces complete execution. See
[reproduction instructions](../tests/router-branches/README.md).

## Verification and remote gate

Actual native Rust/Cargo1.89.0 from the project pin. New protocol envelope/alias
regressions2passed; new native wire/signer/write/parity/spec tests4passed.
Prior-slot Entry/Yellowstone worker loopback passes default-off/explicit-on
material prediction, disconnect invalidation and zero event-path RPC. This is
not a live Trigger/client or wallet test. Strict workspace/all-target Clippy,
format/diff checks and the three locked/offline Release builds pass. The initial
workspace run failed one existing Monitor test: its fixed600ms sleep expired
before terminal persistence under concurrent load. The isolated rerun passed.
The test alone now holds the mock429 until both terminal results and the other
signature's metadata are persisted, then permits recovery; production Monitor
code is unchanged. Final workspace653passed/0failed/3external Surfpool cases
ignored/not run. Final mock-fault condition rerun, strict all-target Clippy and
fmt/diff checks pass. The three Release binary hashes still match those used
in observation; the follow-up test-only edit changes no production binary.

Monitor/Searcher-only Shadow completed15:45:54.925–15:55:54.929UTC on2026-11-15
(23:45:54.925–23:55:54.929Asia/Shanghai),600effective seconds after stable
readiness, empty early allowlist and no client/send/ATA operations. Source121/121
ready samples; execution READY14–47. **New profile0observed identities and0cohorts:
real parity, major prediction->Trigger and client gates remain OPEN/Unknown.**
No Trigger without a subscriber is not an IPC failure. The window was not
extended to manufacture a sample.

All-profile92positive estimates have90successful counterparts,2known failures
and0unmatched. All baseline slots are strictly before their targets;71rounded
movements and47quote values equal among the90successful counterparts. Other
differences have not all been attributed; these aggregates cannot accept the new
profile. Separate91diagnostic comparisons include3material estimates; local
Entry receipt leadP50/P9514.624/185.053ms, estimate-ready lead13.658/183.306ms.
These measure local reception/processing, not exact chain execution time.

Nearest native status counter differences:30828batches,1003367transactions,
81286intents,0decode rejects,1740unknown state,18unknown impact,90non-material,
3material. Legacy325502/v0328945/v1348920; skipped v1zero. Counter boundaries
are15:45:53.461–15:55:53.485UTC, not the exact effective window. Exact-window
transport logs show58intent-queue rejections and1prewarm-stream disconnect;
no raw-full/primary-or-Entry disconnect/429/frame warning observed in that
window. Startup-inclusive logs contain4raw-full and128intent rejections, so
zero loss is explicitly NOT claimed. Prewarm is healthy again at the final
sample. Latest cumulative diagnostic contention39214/export drops0 are not
window totals; cache/history/dependency misses and ALT work are in analysis.json.

Sampled event RPC fallback0; background907baseline reads,120minimum-slot
failures,0rate-limit failures. This does not mean no system RPC. Peak RSS:
Searcher337.90/Monitor9.97/proxy892.03MiB; mean one-core CPU21.77/1.30/16.96%.
The initial workspace regression overlapped part of this observation, including
its local Monitor pressure workload; resource/queue results describe that run,
not an isolated production performance benchmark.
SQLite quick_checkOK,producer sequence gaps0,attempts0. Runtime binary hashes
match the pre-observation proof through stop. Owned Searcher/Monitor stopped
by15:55:55.330UTC; the user's proxy was left running at that time. At the later
closeout scan none of these applications or the proxy was running.

## Delayed deployment recheck — release acceptance blocked

Before observation, scoped7upgradeable Program headers matched; the fixed bank
also includes the immutable ATA image (8full images total). This is not a
continuous deployment watch. The delayed2026-11-16T03:33:59UTC check
(11:33:59Asia/Shanghai) fails: Pump program
`pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA` now reports deployment469811067,
where the captured controls require458921517. It occurred after the recorded
observation slots; it does not invalidate the old fixed-bank results, but those
results **do not establish compatibility with the new deployment**. No complete
new image/hash was collected. The first mismatch stops verification; remaining
current headers are not certified by this failed check. Pins are unchanged.

Keep the new early permission disabled. Before new-deployment activation,
capture/review its full image and repeat the same-bank controls, then resolve
all affected profile pins consistently; never merely replace a deployment slot
to make verification pass. A supported real profile counterpart and separately
authorized禁发/禁账户 client acceptance are also outstanding. No live-send
authorization follows from this repair.

Follow-up:the [November16read-only deployment review](pump-deployment-review-2026-11-16.md)
subsequently captures the full new image and repeats six Axiom controls by an
explicit offline code swap with state fixed. All six complete executions and
predictor results agree; CU+596. That limited result supersedes only the absence
of a new image/hash, not the open current-state/real-profile/client gates or
unchanged deployment pins.

Evidence directory:
`/root/mev/arb-runtime/runs/axiom-extended-shadow-10m-20261115T154014Z-ea4e61`.
Key artifacts:analysis.json,monitor.sqlite3,searcher.log,resources.jsonl,
release-proof.json,deployment-before.json,deployment-after-failure.json,
stopped.json and offline-controlled/. No historical .env/wallet files are copied.

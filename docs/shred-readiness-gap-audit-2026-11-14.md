# Wallet and missed-material-event audit — 2026-11-14

Base commit `387e755d96a928bf011dc618d84e2f31efa6a3ed`, branch main, initially
clean. The operator authorizes diagnosis and evidence-based minimal repairs.
No real sends, account creation/closing, Program/ALT operation, installation,
production configuration inspection/change, commit or push is performed.

This is a bounded retrospective audit of the completed no-send run, not another
live observation and not completion of predicted-source client simulation.
Original run:
`/root/mev/arb-runtime/runs/shred-predicted-chain-10m-20261114T045423Z-a44f2b`.
Follow-up evidence:
`/root/mev/arb-runtime/runs/shred-readiness-audit-20261114T052533Z-fefdd8`.

## Three received Triggers: one missing target account

All three Triggers concern the **same Token-2022 mint**,
`EjoWiu2PLuEs6roeM1H9YxApa3LQ3guo9E27Lcu5pump`, with no cashback requirement.
The historical background worker logs `target-ata-missing` at **04:56:33.309 UTC**,
before all three ingress checks at **05:03:49.772**, **05:04:21.632** and
**05:06:55.595 UTC**. No later target-validation transition is retained. Each
ingress correctly returns `certificate-missing`.

The target had been admitted; this is not catalog-capacity rejection. No wallet
RPC error is recorded in the original run. Its create flag and budgets were
independently disabled, so the actor had no authority to repair an absent ATA.
The code invalidates the certificate when target validation fails. A background
prerequisite status is not a certificate or retroactive READY proof.

A fresh public-key-only audit makes **six read-only calls** through the
application-selected `EXECUTOR_RPC_URL`, verifies mainnet genesis and validates
current accounts without loading the signer/wallet/journal. At account context
**469209949**, the mint is supported, shared WSOL/volume/cashback accounts are
valid, but canonical target ATA
`3yEbvU49fg7p6fgPusqLKsbC2sH2niNfc3hxuqyVfwKJ` is absent.
Historical logs establish the earlier failure; this separate current bank only
corroborates present absence and cannot recreate the exact old ingress bank.

Current unsigned preparation proposal: **one ATA**,170 bytes, rent **1513840
lamports (0.00151384 SOL)**, basic message fee estimate **5000 lamports
(0.000005 SOL)**. These estimates require fresh validation before any creation;
no transaction is signed or sent. They do not authorize an operation or imply
future fee/rent certainty. No directory limit increase or automatic closing is
needed to admit this already tracked target.

## Why these same events could not activate through Shred

Original runtime traces and production extraction of the original public wire
bytes agree on `route-instruction-unsupported` for all three:

| Original event signature | Slot | Exact outer-input boundary |
| --- | ---: | --- |
| `4nV2vSCa8yMp94CJ2tRYXjGvGVALF7uQczUZFdFe8otJAG7VMrDXjREJgynw7DhRqA1hwcaSu6hrZTGbUY5xMKYe` | 469203828 | Pump App70-byte instruction,46 accounts; outside pinned26-byte sell profile |
| `2ZPhgAXExKwcYzcupGvonCPKJt72m6yznjyrz82FN3ArRCxtoaKABrPGYrmEvU5fR7Exk2zZszbkY4bWYkcM7w5v` | 469203977 | Pump App70-byte instruction,47 accounts; same unadapted discriminator |
| `2t4E9pBWg92fvd2JLYDhe9r2M6uMh5PdwreeLCDCBuXffPZhpaozeVhPi7hLjeZtBukhXuqp1BfuaS6Dihik6XQ8` | 469204696 | Axiom23-byte main instruction,32 accounts; does not match pinned sell parameter suffix |

The two Pump App discriminator bytes are `[60,94,71,74,35,157,167,73]`;
the current sell profile requires `[175,5,25,129,160,216,56,157]` and exactly26
bytes. The Axiom profile requires a complete fixed parameter shape, not just a
matching program ID/opcode/data length. Unknown branches are not assigned a buy,
sell, amount or pool interpretation by guesswork. No new branch is enabled.

Yellowstone uses successful execution evidence; Entry sees the outer input
before execution and cannot infer arbitrary inner CPI. These are distinct
boundaries. Creating the wallet ATA would only repair wallet prerequisites for
later events; it would not add these unknown Shred input variants. No evidence
here requires upgrading our on-chain Program or changing prediction arithmetic.

## Same-signature ledger for all124 effective-window Material Events

Every original event is retained by signature/slot and observed pool. All124
signature/slot identities are distinct;120 have a retained material trace.
One incomplete trace is supplemented by independent router lifecycle evidence.
Original best-effort diagnostic gaps remain explicit.

| Observed runtime reason | Events |
| --- | ---: |
| No supported outer target at prefilter | 53 |
| Router instruction unsupported | 24 |
| Existing extraction unsupported | 8 |
| Router envelope unsupported | 8 |
| Router account layout unsupported | 3 |
| Outside current mint intersection | 17 |
| Local ALT unavailable | 2 |
| Prior cohort dependencies unavailable | 2 |
| Unknown: trace missing / no Entry witness / incomplete stages | 4 /1 /2 |
| **Total** | **124** |

Thus96 fail current outer-input/extraction/structure support,17 fail the
intersection gate,four lack required local evidence,and seven retain Unknown.
This explains why124 executed Material Events do not imply124 supported Entry
predictions. It is not evidence that the entire market had no major moves.
The298 whole-run numeric predictions and280 sampled effective-span non-material
estimates use different event/counter boundaries; they are not this124-event
population or a denominator for universal Shred coverage.

The two recognized supported events at slots469202900 and469203147 fail with
**OutsideRetained**, each needing four unsubscribed dependencies out of six.
Original immutable context slots are469202899/469203146; the retained subscribed
sets have748/806 accounts against a1024 cap. This specific reason means the pool
was absent from retained recipes at ingress; do not relabel it as an account-cap
exhaustion, provider staleness, or wrong quote. Current scope membership cannot
repair the past pre-Entry proof. These events must remain skipped.

## Bounded transaction cross-check

62 `getTransaction` calls through internally selected `SEARCHER_RPC_URL`, no
current dependency/account reads, one-second spacing,10s timeout,512KiB response
budget, no retry and HTTP429 stop. All62 reads and validations succeed:
48 v1,10 v0,four Legacy. Selection covers all54 identities except the17
intersection and53 prefilter rejections,plus the chronologically first eight
prefilter rejections. It is an explicit bounded selection, not random or full
124-transaction coverage.

Post-run production extraction:25 instruction rejections,23 existing-extractor
rejections,eight envelope rejections,three account-layout rejections,three
supported inputs. Runtime24 instruction/eight envelope/eight extractor/three
account-layout categories all reproduce exactly for their selected identities.

The three post-run supported inputs are the two original OutsideRetained events
and one original ALT miss. Their extracted pool matches the observed pool.
The other ALT miss is additionally unsupported when retrospectively resolved.
Retrospective v0 loaded-address metadata can explain input support but does not
prove the ALT was available before original Entry ingress. All seven original
Unknown cases retrospectively extract as unsupported; this does not repair their
missing original diagnostic stages or establish transport loss. Keep both columns.
No original account snapshot is replaced by present RPC state.

## Minimal diagnostic repair and regression

`shred-event-audit` previously requested max transaction version0 and decoded
with the old business SDK, so it could not independently audit v1. It now wraps
exact transaction bytes in the existing production wire decoder's single-Entry
container, retaining official structural validation, original signatures, slot,
per-version/aggregate budgets and strict raw-byte consumption. Raw RPC transaction
padding is rejected even though bounded validated Entry padding remains legal.

The helper uses production `extract_detailed` to retain the finite rejection
stage. Exact v0 loaded-key counts are mandatory. No v1 projection is mutated or
serialized as an older transaction: leave-one-out probes are explicitly marked
unrun for v1. HTTP redirects are disabled. Count/rate/dependency-read boundaries
remain unchanged. This affects only an explicitly run diagnostic example, not
Searcher/Yellowstone/estimation/Trigger or Executor production behavior.

Three audit tests pass: six original real v1 router inputs and signature identity;
Legacy/v0 compatibility,truncation/unsupported bytes and exact padding; strict
retrospective v0 address-count validation. Wallet-preparer **40 tests pass**,
including a new actual actor regression: an admitted missing ATA stays cold
when creation is prohibited, existing targets remain ready, no mutation occurs,
and later external preparation in a mock bank only enables new independent
ingress. It cannot rescue the original cold event. Existing predicted Feed/
wallet/build/simulation regression also passes in that suite; controlled tests
are not a new positive real predicted-source sample.

Actual Rust/Cargo1.89.0; locked/offline Release public-audit and event-audit
examples build,fmt and strict workspace/all-target Clippy pass. Initial helper
compile type-inference failure is retained with the corrected passing outputs.
Full workspace and the three unchanged application Release binaries were not
rebuilt/retested solely for this diagnostic/test change. No new dependency,
lock,IDL,ABI,production setting,fee or policy change.

## Remaining work and evidence

There is no demonstrated production wallet/estimator/Trigger defect to bypass.
A future supported target needs independently authorized account prerequisites
where absent. Extending these Pump App/Axiom branches requires fixed-deployment,
complete input/pool/amount attribution and controlled execution/Shadow evidence
for each exact new profile before early activation. Program IDs alone are not
an ABI. Existing supported opportunities can still qualify when their prior
cohort and wallet proof exist before ingress; broad coverage is not guaranteed.

The real predicted-source Trigger→Burst→build→actual simulation gate remains
open. No new10-minute observation was started in this audit. Do not replay these
old events, relax prior-slot/ingress/account guards or treat retrospective parsing
as successful live prediction. Any future live send or account operation needs
its own explicit authority.

Follow-up artifacts: `followup-summary.json`, `material-event-ledger.json`,
`event-audit-input.json`, `event-audit-output.jsonl`, `wallet-public-input.json`,
`wallet-current-prerequisites.json`, `wallet-rpc-evidence.jsonl` and
`verification/` (sources/helpers,build/test logs and hashes). Keep operational
logs and transaction data private; no secret configuration or signing key is read.

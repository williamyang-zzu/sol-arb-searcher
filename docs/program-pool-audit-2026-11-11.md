# Read-only Program and pool compatibility audit — 2026-11-11

Base HEAD `c476d6551acf71a563eec61dde0d04634164df72`, initially clean.
Query window: 2026-11-11 16:54:01–16:54:38 Asia/Shanghai
(08:54:01–08:54:38 UTC). No production services, wallet loading, simulation,
account operations, Program build/upgrade or real transaction sending.
Pump v2 implementation remains deferred by the user.

## Deployed artifact identity

The configured `SEARCHER_RPC_URL` returned the official mainnet-beta genesis
hash. Program `RoroSC7cukdtr1WFantguWKcZ9KTwqjnMRJYo9EcL51` is executable and
owned by the upgradeable loader. Its ProgramData account is
`9ph6zJfk4WAKNq6it13UCKUbem2YpgN9RVTsaSKuqeS3`, read at confirmed context
slot **468063504**, with last deployment slot **451514604**.

After the official 45-byte loader metadata header, code capacity is 491904 bytes.
The first **482720** bytes have SHA-256
`60b39efeb2ca5398c17e742005272a404bd9e53fcafc30fe2cbf5e31c062337c`, exactly matching
`executor-version.lock`. All remaining **9184** capacity bytes are zero.
This uses the pinned artifact length, not arbitrary trailing-zero removal.
The vendored executor IDL also matches its locked SHA-256.

Thus deployed bytecode identity against the recorded artifact is now verified.
This supersedes earlier statements that this particular identity check was OPEN.
It does **not** establish a reproducible source build: the lock records a dirty
source worktree. Neither standard checkout had a local `.so` at its expected
`target/deploy` path. The verified public chain code and exact locked-length
artifact were saved outside Git. No new Program artifact was built.

Loader reference: [official deployment behavior](https://solana.com/docs/core/programs/program-deployment).
Cluster reference: [official genesis mapping](https://github.com/solana-labs/solana/blob/master/sdk/src/genesis_config.rs).

## Bounded pool-state sample

Select the 32 unique intersection anchors from the previous real Material Event
audit. The checkpoint at slot 468010045 supplies directory candidates only; it is
not current state evidence. Add at most one deterministic opposite-venue pool per
anchor for this diagnostic, independently of production route selection.

A single `getMultipleAccounts` call returned **61 unique pool accounts** at
confirmed context **468063510**. Offline replay through production directory
parsers verified all **32** sampled Pump/WSOL ↔ Meteora/WSOL mint relationships
against those current bytes. No market-wide snapshot or BinArray hydrate occurred.

| Check | Actual result | Meaning |
| --- | --- | --- |
| Pump full pool parser | 25 accepted, **6 rejected** | All six reject as `InvalidVirtualReserves` |
| Signed virtual quote reserves | Six negative | Observed values are valid signed i128 encodings |
| Meteora full Pair parser | 30 accepted | Does not establish Bin liquidity or execution readiness |
| Pump `is_holder_reward` | Nine true | Additional mode compatibility remains unverified |
| Pump `is_cashback_coin` | One true | Existing supported-mode checks still apply |
| Pump mayhem/custom creator fee/editable creator fee | Zero observed | Does not establish global market coverage |
| Pump nonzero pending protocol/creator fees | 25 pools | Pool parsing alone does not verify fee arithmetic parity |

For each negative pool, the signed value equals the negated sum of its observed
`protocol_fees` and `creator_fees`. This is consistent with the official retained-fee
model; it is not evidence of malformed bytes. Vault balances were not fetched,
so effective reserve nonnegativity and quote amounts were not independently checked.
Reference fields were inspected using the hash-checked official Pump IDL snapshot
commit `8cda1fa30ea658b20909d8aedf002047119388d2`, SHA-256
`b7d8c57a4d9c4dd0109a9ab893052352333252d4eedced10ac091d4d66cab89b`.
This observational reference does not replace the repository protocol pin or add
production support. [Official signed-reserve explanation](https://github.com/pump-fun/pump-public-docs/blob/main/docs/VIRTUAL_QUOTE_RESERVES_FEE_ADJUSTMENT.md).

`getSignaturesForAddress(limit=1)` returned one latest address activity per anchor:
28 successful transactions, four failed. At query completion, eight anchors had
address activity within 60 seconds, 12 within five minutes, 20 within ten minutes,
29 within an hour. These are coarse block-time activity markers, not proof of
successful Swaps or receive/execution latency. The 32 historical anchors must not
all be called currently active.

## Conclusions and remaining gates

The negative-reserve problem is now confirmed on real current pool bytes in the
sample; it is not only a hypothetical future Pump v2 interaction. Current Searcher
rejects those six pools. The previously inspected visible Program quote source
also converts signed reserves to u64. Binary identity alone cannot prove the exact
dirty source or replace a supported, no-fund simulation of deployed behavior.
No such simulation was run here, and no Program upgrade is inferred or authorized.

The remaining 25 Pump parser successes are **not a tradable allowlist**. Holder
reward, fee arithmetic, token extensions, current vaults, Bin coverage, wallet
READY and actual transaction simulation remain separate checks. Full supported
major Shred prediction → Trigger → client READY → build → simulation is still OPEN.
Deferring Pump v2 recognition does not resolve the observed pool-state issue.

Next work should establish a supported execution-state subset and diagnose the two
previous wallet-prewarm admission failures before a no-send end-to-end simulation.
Any protocol/Program compatibility implementation needs a separately agreed scope;
do not silently resume it or start a real Shred Smoke on the strength of this audit.

## Reproduction and evidence

Run directory:
`/root/mev/arb-runtime/runs/program-pool-audit-20261111T085042Z-92bd8d`

- `result.json`, `summary.json`: deployment and per-pool observations.
- `rpc-evidence.jsonl`, `query.log`: 37 successful read-only requests, zero RPC/HTTP
  errors, zero 429, zero retries; minimum one-second spacing, ten-second timeout.
- `pool-relationship-validation.json`: offline production-parser relationship proof.
- `chain-program-code-capacity.bin`, `chain-locked-artifact.so`: public chain code.
- `input.json`, `invocation.json`, `completion.json`: public input and initial tool hashes.
- `final-audit-source.rs`, `final-tool.json`, `offline-relationship-replay.log`:
  final diagnostic tool and offline follow-up; this follow-up made zero RPC calls.

New query-only example: `apps/searcher/examples/program-pool-audit.rs`.
It privately loads only `SEARCHER_RPC_URL`, never a wallet, with an explicit
read-only RPC method allowlist, response/request/input budgets and no retries or
redirects. Offline `--inspect-evidence` does not load runtime configuration.
Outputs use create-new semantics. Source and binary hashes distinguish the initial
network query from the final bounded-read/offline-replay additions.

Actual verification: Rust/Cargo **1.89.0**, four diagnostic unit tests passed,
workspace/all-target strict locked/offline Clippy passed, locked/offline Release
example build passed, format check passed. Full workspace business tests and
external Surfpool cases were not rerun. No production parser, dependency/IDL/ABI
lock, `.env.example`, fund setting, sibling repository, commit or push changed.

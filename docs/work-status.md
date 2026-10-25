# Current work status

## Active task — 2026-10-25

Implement the approved optional LocalShred Lite Entry signal path while retaining
Yellowstone as the authoritative account/recovery plane and the default signal
source. Work is authorized for local development and testing only. No mainnet
transaction, wallet access, live provider probe, deployment, or Program change is
authorized by this task.

Baseline: `cb297b9560c4253b23c899fe5d73cd2c0537de1e` (verify Git before continuing).
The worktree was clean when this implementation started.

## Approved boundaries

- Mutually exclusive `yellowstone`, `shred-shadow`, `shred-early` signal modes.
- Consume a proxy's Entry gRPC; do not implement UDP/FEC recovery in Searcher.
- Local protocol-level, bounded single-swap impact estimation, not a local full
  validator/SVM and not a cross-market profit engine.
- Isolate predicted evidence and state from executed observations and accounts.
- Reuse eligibility, event-scoped route preparation, Trigger Feed, Burst,
  transaction construction, signing, Sender and on-chain profit enforcement.
- Relax target-slot preparation fences only for explicitly predicted evidence;
  retain state freshness, relationship, liquidity and coverage validation.
- Deduplicate corresponding executed/predicted invocations without coalescing
  unrelated swaps. Missing evidence is not success, failure, or zero.
- Never read `.env`, credentials, wallet files or process environments.

## Progress

1. Repository/interface inspection: complete; proxy/Entry wire pin recorded.
2. Entry transport and parsing: implemented and locally validated; byte/count
   limits, legacy/v0, ALT activation checks, bounded lookup cache and reconnect
   dedup. Non-target transactions are filtered before lookup RPCs.
3. Prediction state/adapters: complete for the documented V1 subset. Complete
   coherent RPC cohorts, bounded two-version cache, tracked dependency/swap
   invalidation, reset on source epoch change and loss-safe invalidation delivery.
   Pump and Meteora use integer single-swap impact, not cross-pool profit quotes.
4. Admission/publication/evidence: implemented. Shadow never publishes predicted
   activations; early uses real baseline evidence without waiting for target-slot
   state. Executed fallback, cross-source identity and exact-target failure
   revocation preserve existing Burst/Sender/Program semantics. Trigger v3 and
   additive Monitor v5 require coordinated binary upgrades. Program ABI unchanged.
5. Local acceptance: final serial workspace run passes **370 tests**; **3 existing
   explicitly gated Surfpool tests remain ignored/unrun**. Includes the real Entry
   gRPC/parser/state-worker -> MaterialSignal loopback, protocol rounding/coverage,
   source ordering/cancellation, actual SQLite evidence persistence, existing
   Monitor pressure and real-process Replay recovery. An earlier overlapping
   build/test run was not treated as acceptance; the clean serial rerun passed.
6. Configuration/handoff: `.env.example`, ADR-077, design, parent/module AGENTS
   and remote/development entry points updated. All new options have meaning,
   units, bounds/defaults and usage warnings.

Strict all-target workspace Clippy and formatting checks pass. Fresh local
Searcher, Executor Client and Monitor binaries build. No operator `.env`, wallet
or credentials were inspected; no live provider, service deployment, account
creation, transaction submission or on-chain Program change was performed.

## External acceptance — deferred

The operator currently has no local live Entry endpoint or server recording.
Use constructed, version-pinned Entry fixtures, loopback gRPC and controlled
protocol fixtures locally. Actual LocalShred wire compatibility, coverage,
end-to-end lead time, reconnect behavior and server CPU/RAM require a separately
authorized remote `shred-shadow` acceptance. Mock results cannot close that gate.

## Next action

Local implementation is ready for the separately authorized server gate, NOT a
claim of production latency/coverage/profitability. First transfer an explicit
reviewed commit (changes are currently uncommitted; no push was performed), then
rebuild all three Linux binaries. Read `shred-integration.md` for exact V1 limits
and acceptance sequence. Begin with send-disabled shadow observation; do not
start Executor or ATA preparation without the required operator confirmation.
Preserve unrelated changes. Do not commit or push without approval.

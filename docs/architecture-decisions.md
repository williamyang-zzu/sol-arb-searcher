# Architecture decisions

This file records stable decisions that future conversations should inherit.
It intentionally omits proprietary candidate-selection and ranking logic.

## ADR-001: Keep the on-chain executor and off-chain searcher separate

- Status: accepted
- Decision: `sol-arb-executor` remains an independent Anchor repository;
  `sol-arb-searcher` is an independent Rust repository.
- Rationale: the Program has a narrow, auditable execution boundary, while the
  off-chain system can evolve its data ingestion and transaction transport
  without forcing Program upgrades.
- Consequence: compatibility is managed through the vendored IDL and
  `executor-version.lock`, not an implicit dependency on the executor's `main`
  branch.

## ADR-002: Keep search, state maintenance, and submission in one Rust workspace

- Status: accepted
- Decision: chain ingestion, pool-state maintenance, candidate evaluation,
  executor client construction, submission, and monitoring live in one Rust
  repository with typed crate boundaries.
- Rationale: shared types and in-process options reduce hot-path serialization
  overhead while a workspace still permits independent binaries/processes.
- Consequence: modules must not communicate through untyped global state.

## ADR-003: Rust is the production hot-path language

- Status: accepted
- Decision: implement latency-sensitive production components in Rust.
- Rationale: predictable performance, strong typing, and direct access to the
  Solana Rust ecosystem.
- Consequence: small auxiliary scripts may use another language only when they
  are outside the production hot path and do not become a second source of
  truth for transaction construction.

## ADR-004: Preserve both executor routing modes

- Status: accepted
- Decision: the client supports fixed-direction instructions and
  `execute_best_direction`.
- Rationale: fixed direction is the lower-CU fast path when direction is already
  known; on-chain direction selection reduces dependence on a stale client-side
  direction decision for small fixed-size attempts.
- Consequence: shared account construction must be identical across modes and
  both paths require regression coverage.

## ADR-005: Keep amount fixed for the initial on-chain selection path

- Status: superseded by ADR-062 for opt-in dynamic execution; retained as the
  default compatibility mode
- Decision: pass one `wsol_amount_in`; do not search for an optimal amount in
  the current Program/client contract.
- Rationale: dynamic amount optimization adds quote work, implementation risk,
  and compute cost that are not required to validate the initial pipeline.
- Consequence: dynamic sizing is deferred and must be introduced through a
  separately reviewed design.

## ADR-006: Use v0 transactions and reusable ALTs

- Status: accepted
- Decision: compile account-heavy executor calls as v0 transactions using
  pre-created, activated Address Lookup Tables.
- Rationale: the combined Pump and Meteora account set exceeds practical legacy
  message limits.
- Consequence: ALT lifecycle management is an explicit operational concern and
  must not occur automatically inside a latency-sensitive send loop.

## ADR-007: Decouple sender and outcome monitor

- Status: accepted
- Decision: construction/signing/broadcast scheduling proceeds independently
  from per-signature confirmation monitoring.
- Rationale: waiting for transaction N would introduce avoidable spacing before
  transaction N+1.
- Consequence: all jobs need unique identifiers, bounded in-flight work,
  idempotent handling of uncertain RPC acknowledgements, and durable terminal
  outcome records.

## ADR-008: Secrets remain outside source and observability data

- Status: accepted, mandatory
- Decision: `.env`, RPC credentials, API keys, wallet/keypair material, seed
  phrases, and private strategy configuration are never read into documentation
  or emitted in logs/reports.
- Rationale: exposure creates direct financial and operational risk.
- Consequence: configuration validation must operate on redacted metadata or
  explicit user confirmation; broadcaster nodes should not receive private key
  material when a signed-transaction distribution design is used.

## ADR-009: Keep alternative transports optional

- Status: deferred
- Decision: normal RPC/TPU submission is sufficient for the first pipeline.
  Jito bundles, durable nonce flows, and multi-machine rebroadcast may be added
  behind transport interfaces after separate measurement and review.
- Rationale: these mechanisms change fee, freshness, concurrency, and failure
  semantics and should not complicate the initial implementation.

## ADR-010: Select pool candidates off-chain and route direction per transaction

- Status: accepted
- Decision: the searcher may maintain many token and pool candidates, but each
  executor transaction supplies exactly one target token, one PumpSwap pool,
  and one Meteora pool. The client either selects a fixed direction or delegates
  only that pair's direction to `execute_best_direction`.
- Rationale: the existing Program is a bounded atomic executor, not a global
  pool scanner. Keeping candidate discovery off-chain avoids unbounded account
  inputs and compute cost.
- Consequence: pool selection and direction selection are separate interfaces;
  private pool-ranking logic is not documented in public architecture files.

## ADR-011: Pin public protocol schemas independently of the executor ABI

- Status: accepted
- Decision: vendor hash-verified PumpSwap and Meteora IDLs from fixed official
  commits and record them in `protocol-versions.lock`.
- Rationale: the executor IDL describes the wrapper ABI but cannot decode the
  external pools that the searcher must observe.
- Consequence: protocol adapter changes require schema-parity tests and a
  reviewed lock update. Unpinned upstream `main` content is not a production
  dependency.

## ADR-012: Treat observability records as a stable internal contract

- Status: accepted
- Decision: every signature is tracked independently with scheduling, signing,
  RPC acknowledgement, snapshot freshness, blockhash context, observed and
  landed slots, transaction index, terminal state, error, CU, and fee fields.
- Rationale: these fields are required to distinguish stale construction, slow
  broadcast, leader/queue delay, expiry, and on-chain rejection.
- Consequence: transport implementations must emit the same normalized record
  and redact endpoint credentials.

## ADR-013: Require layered regression gates

- Status: accepted
- Decision: use Rust unit tests, deterministic fixtures, controlled
  mainnet-state protocol integration, then explicitly authorized small mainnet
  smoke tests.
- Rationale: instruction construction alone cannot prove real CPI account
  compatibility, while mainnet should not be the first test environment.
- Consequence: fixed directions, best direction, both supported token-program
  families, cashback, partial quote availability, rollback, v0 + ALT, and
  terminal sender states must be represented in the regression matrix.

## ADR-014: Keep small-RPC and larger-Jito modes as a future hypothesis

- Status: proposed, deferred
- Decision: evaluate a small fixed-amount on-chain-direction path over normal
  RPC/TPU separately from a potential larger client-directed Jito path.
- Rationale: they have different failure-fee, tip, latency, sizing, and quote
  requirements.
- Consequence: do not bake this split into the first transport API or describe
  it as production policy before measurement.

## ADR-015: Run searcher and executor as independent processes

- Status: accepted
- Decision: provide separate `searcher` and off-chain `executor-client`
  binaries. The searcher owns observation, pool maintenance, and candidate
  preparation; the executor client owns Program-call construction, signing,
  scheduling, and broadcast.
- Rationale: the two workloads have different latency, fault, scaling, and
  secret-handling boundaries and may later run on separate hosts.
- Consequence: communication uses a small versioned contract that works both
  in-process and across machines. Transport selection was initially deferred;
  ADR-018 records the later acceptance of the first gRPC implementation.

## ADR-016: Keep monitoring outside the submission critical path

- Status: accepted
- Decision: provide an independently runnable monitor that consumes public
  attempt identifiers/signatures and tracks terminal outcomes.
- Rationale: confirmation polling must not delay construction or broadcast of
  the next transaction, and monitoring can scale independently.
- Consequence: the monitor cannot sign, select candidates, or initiate retries;
  storage and metrics backends remain replaceable.

## ADR-017: Share contracts and narrow client libraries, not business logic

- Status: accepted
- Decision: share only transport-neutral contracts, pinned protocol adapters,
  and the pinned executor Program client library. Keep search policy and
  submission policy in their owning processes.
- Rationale: this avoids duplication without coupling independent deployments
  through mutable state or an oversized common library.
- Consequence: future features such as new transports or candidate policies
  extend owner-local interfaces unless a true cross-process contract is needed.

## ADR-018: Use a replaceable latest-state gRPC candidate feed

- Status: superseded by ADR-031
- Decision: Searcher serves a versioned latest-candidate state over internal
  gRPC; Executor Client subscribes and controls its own send cadence.
- Rationale: a candidate is current state rather than a FIFO execution job, so
  reconnecting consumers should receive the newest full state immediately.
- Consequence: epoch/sequence/profile validation is mandatory, stale or replayed
  updates are ignored, and the transport remains replaceable if the processes
  later move to separate hosts.

## ADR-019: Keep account preparation outside the send path

- Status: superseded by ADR-020
- Decision: Executor Client asynchronously checks the trader's required token
  accounts and suppresses unprepared candidates; it does not automatically
  spend rent or create accounts.
- Rationale: ATA creation is an infrequent state mutation and must not add
  latency, hidden cost, or a new failure mode to each arbitrage attempt.
- Consequence: automatic/pre-warmed preparation may be added as a separately
  authorized control-plane feature. It cannot run implicitly in the hot path.

## ADR-020: Add a separately authorized bounded ATA preparation control plane

- Status: accepted
- Decision: Executor Client may asynchronously create missing idempotent ATAs
  only when a dedicated mutation switch and network acknowledgement are set.
  The send loop consumes only ready candidates. WSOL and shared cashback ATAs
  remain persistent; target ATAs use a hard 50-entry cache and safe LRU
  admission eviction.
- Rationale: candidate changes must not block transaction construction, while
  unbounded token accounts lock unnecessary rent. Searcher remains wallet- and
  signer-independent.
- Consequence: an LRU target ATA can be closed only after its idle window, with
  zero token balance, matching mint/program/authority metadata, and confirmed
  closure. If no entry is safely evictable, the new candidate is suppressed
  instead of exceeding the cap or forcing closure. Process-owned target ATAs
  and their last-use timestamps are stored in a git-ignored local catalog so
  the 50-entry limit survives restarts; deployments must preserve this file.

## ADR-021: Separate bounded live smoke runs from continuous operation

- Status: accepted
- Decision: live smoke testing is an explicit, default-off Executor Client
  mode with required runtime, broadcast-count, and per-run new-target-ATA
  limits. It cannot be combined with one-shot simulation. Continuous operation
  ignores the smoke-only limits while retaining the global target-ATA cap.
- Rationale: acceptance testing needs a deterministic stop condition and a
  bounded rent-spend envelope, but those controls must not accidentally stop a
  production process.
- Consequence: after the smoke sender reaches either stop condition, it stops
  creating new attempts and performs bounded, batched terminal-state
  collection. Its summary exposes only aggregate acknowledgement, success,
  rollback, expiry, unresolved, CU, and fee metrics. A mode-local atomic report
  stores public signatures and normalized error classes with private filesystem
  permissions; it excludes endpoints, wallet paths, account lists, raw logs,
  and candidate strategy metadata.

## ADR-022: Reconcile a complete pool directory behind a subscription-first fence

- Status: superseded by ADR-025
- Decision: Searcher must confirm its account/log subscriptions before an RPC
  cold-start or gap-recovery snapshot begins. Reconciliation enumerates Pump
  Pool and Meteora Pair accounts with pinned discriminator filters, joins them
  by WSOL target mint, and fetches token owners plus only matched pairs' active
  BinArray/Bitmap support accounts. WSS account updates received during the
  snapshot are coalesced in a bounded buffer and replayed afterward; the
  registry remains non-publishable until this completes.
- Rationale: subscriptions deliver changes, not a complete pre-existing market
  directory. Waiting for both sides of a route to change after startup makes
  discovery nondeterministic, while downloading every DLMM BinArray globally
  is unnecessarily expensive.
- Consequence: each snapshot is fenced by a minimum context slot, RPC snapshot
  records use sequence zero so same-slot WSS updates win, buffer overflow or a
  stream gap invalidates the generation, and recovery replaces rather than
  appends to the prior registry before replaying live updates. Directory reads
  may use an explicitly configured snapshot RPC; failure remains fail-closed
  and never causes an implicit provider switch.

## ADR-023: Separate new submissions from idempotent rebroadcasts

- Status: accepted
- Decision: every newly scheduled route transaction carries a process-session
  monotonic submission nonce in a terminal Memo instruction. Rebroadcast paths
  reuse the exact same serialized `PreparedTransaction`; they do not rebuild it.
  A bounded same-blockhash guard rejects an accidentally repeated signature
  before broadcast.
- Rationale: Solana signatures are deterministic for a message. Candidate,
  amount, compute budget, and recent blockhash can remain unchanged across
  adjacent scheduler ticks, so rebuilding without an explicit nonce can create
  the same signature and reduce the number of distinct on-chain attempts.
- Consequence: the executor instruction remains at index 2 for stable error
  classification. The Memo is last, so a route that rolls back before it does
  not execute the Memo; intentional multi-path delivery remains idempotent.

## ADR-024: Coalesce candidate freshness updates by readiness dependencies

- Status: accepted
- Decision: Executor Client verifies trader-side account readiness by target
  mint, token program, and cashback-account requirement. Successive candidate
  versions with the same readiness key reuse that result and immediately
  replace the ready candidate. If a check spans multiple feed updates, its
  result may release only the newest candidate with the same key.
- Rationale: Searcher freshness versions can advance every slot, faster than an
  RPC readiness check. Coupling readiness to the version can starve updates and
  leave an expired candidate in the send loop even while the feed is healthy.
- Consequence: a key change, feed clear, or disconnect clears the ready state
  before revalidation. Candidate expiry validation remains mandatory; this
  optimization never extends validity or treats a different account dependency
  as ready.

## ADR-025: Use Yellowstone gRPC as the primary real-time chain data plane

- Status: accepted; transaction-lane clauses superseded by ADR-028 and ADR-034
- Decision: use an external Yellowstone gRPC provider as Searcher's primary
  transaction, account, and slot stream. Keep HTTP RPC for filtered cold-start
  snapshots, point-in-time enrichment/calibration, simulation, submission, and
  status reads. The internal Searcher-to-Executor candidate feed remains a
  separate gRPC contract. WSS is retained only as an explicitly selected
  migration rollback transport; there is no silent or active-active failover.
- Rationale: transaction updates already include transaction/meta data, account
  updates carry authoritative write versions, and slot updates provide a common
  freshness/continuity clock. This removes per-transaction RPC hydration and
  avoids using WSS logs as the primary state source without conflating real-time
  delivery with complete historical directory construction.
- Consequence: provider support for filters, dynamic subscription replacement,
  unary slot reads, and replay must be measured before production wiring. The
  gRPC reader performs no RPC, persistence, decoding-heavy ranking, or signing;
  it writes normalized messages into bounded queues. Queue overflow, stream
  discontinuity, dead slots, or an unavailable required replay range mark the
  registry non-publishable and trigger fail-closed recovery.

  Startup and gap recovery use a subscription-first fence: open the external
  stream and record a fence slot, buffer updates, obtain a filtered HTTP RPC
  snapshot whose context is at least that fence, then replay buffered account
  writes ordered by `(slot, write_version)`. A persistent checkpoint may later
  resume with `from_slot`; a full snapshot is still required when the checkpoint
  is absent/incompatible, the provider cannot replay the required range, or a
  continuity gap is detected. Transaction filters are used for activity and
  discovery hints; account updates remain authoritative for pool state.

  Migration is capability-gated and proceeds through an isolated read-only
  probe, normalized ingestion parity, recovery/checkpoint tests, controlled
  snapshot parity, and read-only mainnet observation before WSS can be disabled.
  The operational stages and exit criteria are recorded in
  `docs/yellowstone-migration.md`.

## ADR-026: Narrow support subscriptions only from authoritative joined state

- Status: superseded by ADR-033
- Decision: open Yellowstone with broad discriminator filters for the small
  account prefixes needed during reconciliation, then replace Meteora support
  filters with a canonical, chunked exact-address set derived from the rebuilt
  Pump/WSOL-to-Meteora/WSOL registry. Subscription plans carry a generation.
  A dependency-set change that is not covered by the current exact filter
  clears publication and restarts subscription-first recovery.
- Rationale: transaction activity is not authoritative pool state, and a cold
  stream does not enumerate accounts that already exist. Broad coverage closes
  the snapshot race; exact filters reduce steady-state bandwidth. Restarting
  recovery on dependency expansion is deliberately conservative and prevents
  a pair update from being joined with missing bin-array or bitmap state.
- Consequence: expensive candidate work stays outside the gRPC reader. Account
  updates dirty only affected target mints and are coalesced before evaluation;
  unrelated ranked routes are preserved. Global/freshness changes and bounded
  dirty-set overflow use a full rebuild. WSS remains an explicit rollback and
  ignores Yellowstone-specific subscription plans. Program-wide transaction
  delivery remains disabled until it has a route-aware, independently bounded
  consumer; current activity observations come from authoritative pool writes.

## ADR-027: Resume only from a compatible public-state checkpoint and complete replay range

- Status: accepted
- Decision: persist a versioned checkpoint containing only normalized public
  protocol account state, supported token-program owners, the exact Meteora
  support dependency set, and a committed continuity slot. Validate its schema,
  pinned-protocol fingerprint, canonical ordering, decoded account ownership,
  size bound, and dependency self-consistency before use. On Yellowstone startup,
  request replay from an overlap before the checkpoint slot only when the
  provider's advertised range covers the entire bounded interval through its
  current slot.
- Rationale: a slot alone cannot reconstruct pools that existed before restart
  and did not change during the replay interval. Persisting public decoded input
  state makes replay sufficient while excluding private ranking and execution
  policy. An overlap tolerates delayed same-slot writes; a complete advertised
  range prevents optimistic recovery across an unknown hole.
- Consequence: the checkpoint writer is a bounded background task, is disabled
  during recovery, and atomically replaces a private-permission local file only
  after synchronization. Publication stays cleared until replay reaches the
  live boundary. Missing, malformed, incompatible, future, stale, unsupported,
  rejected, or dependency-changing replay falls back to subscription-first
  fenced reconciliation. Runtime dead slots, disconnects, and queue overflow
  also use the full recovery path.

## ADR-028: Keep the accepted Yellowstone state lane bounded and route-specific

- Status: accepted for authoritative state; transaction clauses superseded by ADR-034
- Decision: production Searcher subscribes to authoritative protocol account
  writes and a coalesced slot clock. Program-wide transaction delivery is
  disabled until it has a route-aware, independently bounded consumer. Reject
  provider account overdelivery unless owner and discriminator match a pinned
  schema. Use a 16,384-entry bounded state queue, compressed binary public-state
  checkpoints with bounded decompression, and non-blocking checkpoint version
  snapshots. Bounded replay uses discriminator filters and changes to exact
  support-address filters only after synchronization.
- Rationale: G4 observed that a program-wide transaction stream produced no
  route-specific ranking input but could saturate the state queue. It also
  exposed event-loop stalls from deep-copying and JSON/Base64-encoding the full
  Meteora directory, and showed that the selected provider supports replay and
  large exact filters separately but not reliably as one combined request.
- Consequence: continuity failures remain fail-closed, but normal checkpoint
  persistence and measured cold-start bursts no longer starve state ingestion.
  The checkpoint schema is version 2 and old JSON checkpoints are rejected and
  rebuilt safely. Reintroducing transaction discovery requires a separate
  capacity/load acceptance gate and cannot share the authoritative state queue.

## ADR-029: Reconcile large protocol directories in two bounded stages

- Status: accepted
- Decision: scan the Meteora/WSOL directory with only the pinned account prefix
  required to validate the pair discriminator and decode both mint addresses.
  Join those directory records with the Pump/WSOL directory, then fetch the
  complete pinned Meteora pair prefix only for matched addresses. Apply and
  checkpoint only those matched complete pairs and their derived support
  accounts as part of reconciliation; ordinary live-update handling is
  unchanged.
- Rationale: a complete DLMM pair prefix is substantially larger than the
  immutable mint relationship needed for the directory join. Transferring,
  decoding, applying, and checkpointing every complete WSOL pair caused the
  snapshot response to exceed a bounded five-minute read and could starve the
  live state queue during reconciliation.
- Consequence: context-slot fencing, owner/discriminator validation, and
  fail-closed relationship checks remain mandatory across both stages. A
  missing pair or a pair whose mint relationship differs during the fenced
  follow-up read rejects reconciliation. Ranking and execution semantics are
  unchanged; unmatched public directory rows are transient and are not
  materialized by the reconciliation snapshot.

## ADR-030: Refresh changing Meteora support dependencies incrementally

- Status: accepted; provider-subscription replacement superseded by ADR-033
- Decision: when an otherwise healthy Meteora pair write changes the exact
  BinArray/bitmap dependency set, replace the Yellowstone support filter with
  the new canonical generation, wait for a bounded two-slot subscription
  settle fence, and fetch only newly required support PDAs through a
  `minContextSlot`-fenced point read. Buffer and coalesce intervening account
  writes, prune support state no longer covered by the new exact set, and
  resume publication only after the dependency set is stable. If it changes
  again during refresh, repeat only this incremental path.
- Rationale: an active-bin movement is an ordinary dependency rotation, not a
  loss of stream continuity. Re-running both complete Pump and Meteora
  directory snapshots for that event introduced long fail-closed windows and
  avoidable snapshot-provider load. Subscription replacement plus a fenced
  point read closes the transition race without rebuilding unrelated markets.
- Consequence: true continuity failures—including a dead slot, disconnect,
  bounded-queue overflow, or an unbufferable event—still clear publication and
  require full subscription-first reconciliation. Incremental refresh retries
  with bounded backoff and remains fail-closed until complete. Missing derived
  PDAs are valid; returned accounts must still pass pinned Meteora owner and
  layout validation. Ranking and execution semantics are unchanged.

## ADR-031: Publish a bounded candidate set and cool incomplete quote shapes

- Status: accepted
- Decision: the internal latest-state feed carries an ordered, unique set of
  at most ten current candidates rather than only its first entry. Executor
  Client normally selects the first ready entry. When asynchronous terminal
  monitoring observes the pinned on-chain quote-incomplete error, it suppresses
  that candidate's current pool/support-account shape for five seconds and
  immediately selects the next entry. A changed support-account shape is
  eligible immediately; ordinary candidate-version churn does not bypass the
  cooldown.
- Rationale: a quote-incomplete result is deterministic for the submitted
  account shape, but the previous single-candidate feed gave Executor Client no
  safe fallback and caused repeated fee-paying failures. A bounded latest-state
  set preserves reconnect semantics without turning candidates into a FIFO job
  queue. Short in-memory suppression avoids persisting execution feedback or
  coupling Searcher's ranking implementation to wallet-owned outcomes.
- Consequence: the internal feed schema advances to version 3 and Searcher and
  Executor Client must be deployed compatibly. Feedback monitoring remains
  asynchronous and outside the construction/broadcast cadence. If every entry
  is suppressed or unprepared, sending pauses fail-closed until a support shape
  changes, a cooldown expires, or a new candidate set arrives. No feedback,
  candidate identity, or ranking data is persisted by this mechanism; the
  on-chain executor ABI and final profit checks are unchanged.

## ADR-032: Plan bounded BinArray account coverage without off-chain quoting

- Status: accepted
- Decision: Searcher computes a conservative Meteora BinArray account superset
  from the observed active id, both possible quote directions, the pinned
  Executor traversal window, the pair bitmap and optional bitmap extension,
  and a bounded active-id drift allowance. It publishes a candidate only when
  every currently initialized array in that envelope is present and the full
  non-truncated superset fits both the deployed Executor capability and the V1
  policy budget. The V1 policy budget is four arrays; this is not treated as a
  Meteora protocol limit. Coverage failures are aggregated without market
  identities or ranking inputs.
- Rationale: transaction account addresses are fixed when signed while their
  contents are read at execution time. Keeping price, direction, fill, and
  profitability decisions on-chain preserves one execution truth, but the
  transaction still needs enough predeclared BinArray addresses to tolerate a
  bounded state race. The previous fixed offset order silently discarded one
  side when more than four known arrays were present and did not express a
  measurable drift or coverage guarantee.
- Consequence: Searcher remains an account-coverage planner rather than a quote
  engine. It over-provisions existing arrays inside the bounded envelope,
  rejects missing bitmap dependencies and over-budget plans before send, and
  records required-count buckets for later policy review. The deployed Program
  remains unchanged and continues to quote against current account contents,
  select the runtime subset and CPI order, require full fill, enforce profit,
  and abort safely outside coverage. Its combined quote-incomplete error remains
  coarse until a future Program observability upgrade.

## ADR-033: Keep provider filters stable and narrow support accounts locally

- Status: superseded by ADR-036 for cold-start and dynamic-support ownership
- Decision: keep one Yellowstone wire subscription containing the five pinned
  Pump/Meteora discriminator filters for the lifetime of each connection. Use
  the canonical support dependency set as an in-process allow-list for BinArray
  and bitmap-extension writes instead of replacing the provider subscription
  with thousands of exact addresses. Pump pool/global and Meteora pair writes
  remain unconditionally forwarded after pinned owner/discriminator validation.
  Full-snapshot reconciliation starts with a broad local filter. Compatible
  checkpoint replay starts immediately from the checkpoint's exact hash-based
  support set to avoid admitting an unrelated historical burst; after either
  path synchronizes, the rebuilt canonical set replaces it. Dependency changes
  still clear publication, widen the local set as required, and run the existing
  slot-fenced incremental RPC refresh before publication resumes.
- Rationale: controlled provider tests showed the five-filter subscription and
  the pinned account-data slice remained stable, while a synchronized request
  containing roughly 3,300 exact support addresses across many filter entries
  was repeatedly closed after about 18 seconds with a non-specific gRPC
  `Unknown` status. The provider does not document which exact-address quota was
  exceeded. Local filtering removes that undocumented limit and eliminates
  dynamic-subscription gaps while retaining O(1) route-specific admission.
- Consequence: Searcher receives more public Meteora support-account writes,
  increasing ingress bandwidth, but unrelated support writes are rejected in
  the stream task before the bounded state queue. Aggregate received/forwarded/
  dropped counters make the cost observable without recording addresses.
  Disconnects, dead slots and queue overflow remain continuity failures. Exact
  provider filtering may be reconsidered only behind measured, independently
  recoverable sharded streams; it is not required for correctness.

## ADR-034: Rank a rolling Pump activity window from a separate successful-swap lane

- Status: superseded by ADR-037
- Decision: cold-start and recovery snapshots continue to discover the complete
  PumpSwap/WSOL-to-Meteora/WSOL universe. Yellowstone successful-transaction
  metadata feeds a separately bounded observation lane that decodes pinned
  Anchor log events and self-CPI inner-instruction events. The Searcher keeps a
  true trailing 60-second Pump price/activity window, requires a fresh warm-up
  after startup or continuity loss, incrementally reevaluates only affected
  target mints, and publishes at most ten unique targets with one executable
  Meteora route each. A low-frequency full pass is a reconciliation safeguard,
  not the normal ranking mechanism.
- Rationale: account writes establish authoritative pool state but do not prove
  a successful swap and cannot reconstruct real rolling trade counts. Standard
  WSS logs also omit some Anchor self-CPI event payloads. Yellowstone transaction
  metadata supplies the required successful event identity and post-swap Pump
  reserves without adding per-transaction RPC hydration or moving price/profit
  quoting off-chain.
- Consequence: the production candidate ranker requires Yellowstone transaction
  metadata and fails closed under the legacy WSS transport. Failed transactions,
  duplicate signatures, queue overflow, reconnects, and recovery gaps cannot
  contribute metrics. Rolling samples and private ranking state are memory-only
  and are not checkpointed, published in the candidate contract, or logged.
  Meteora activity may break a same-fee pool tie, but Pump observations own the
  token-level movement and activity gates. The on-chain Program still selects
  direction, quotes current accounts, checks full fill, and enforces profit.

## ADR-035: Discover append-compatible Pump pools by pinned prefix

- Status: accepted
- Decision: the Pump WSOL directory snapshot filters by the pinned account
  discriminator and quote mint, and requests only the pinned prefix through an
  RPC data slice. It does not require the complete account length to equal the
  prefix length. The checkpoint schema is advanced whenever an earlier schema
  may contain a directory built with the obsolete exact-size filter.
- Rationale: Pump pool accounts may append extension fields while retaining a
  compatible execution prefix. An exact `dataSize` filter excluded newer pools
  before protocol decoding, causing the cold-start universe and successful-swap
  stream to describe disjoint pool sets even though the required fields were
  still compatible.
- Consequence: appended fields do not enter Searcher state and cannot affect
  execution-account derivation unless they are explicitly pinned later. Every
  returned prefix still passes owner, discriminator, field and relationship
  validation. Legacy or otherwise incompatible prefixes are excluded with an
  aggregate count; an entirely incompatible directory fails closed. Removing
  the exact-size filter can increase snapshot response volume, but restores
  complete discovery without weakening layout checks.

## ADR-036: Separate the complete market directory from bounded execution materialization

- Status: accepted
- Decision: cold start builds a compact `PumpSwap ∩ Meteora` relationship
  universe containing only target mints and pool addresses. It does not fetch
  every matched mint owner, complete pair account, reserve account, `BinArray`,
  or bitmap extension. The rolling observation lane ranks this cheap universe;
  only a bounded warm set is asynchronously materialized into execution-ready
  routes. A materialization generation makes stale worker results inapplicable,
  concurrency and retries are bounded, and cached dynamic routes may be reused
  only while their slot freshness remains valid. The published candidate set
  and its internal gRPC contract remain unchanged.
- Decision (route-selection clause superseded by ADR-037): one warm Token may reference several Meteora pools. Materialization
  validates every fetched relationship, reads both reserve token accounts, and
  removes only a pool whose two reserve balances are both zero. A zero-liquidity
  pool does not remove the Token or its other pools. Among remaining compatible
  pools, fee is the primary route selector, with recent activity and address as
  deterministic tie-breakers. Missing/malformed reserve state fails that pool
  closed. Complete bidirectional drift-aware account coverage is then planned
  only for the selected pool; over-budget or incomplete coverage is not sent.
- Decision (schema number superseded by ADR-037): checkpoint schema 4 stores the compact cross-DEX directory, Pump
  global state, and committed slot. Execution materialization, reserve balances,
  token owners, rolling metrics, and support accounts are not checkpointed.
  Static protocol accounts continue through the real-time stream while the
  local support allow-list contains only currently materialized routes.
- Rationale: full-scale observation measured tens of thousands of joined routes,
  while eagerly hydrating execution accounts required hundreds of thousands of
  derived reads, delayed startup, and exceeded the checkpoint bound. Directory
  discovery answers what markets exist; only currently active markets justify
  execution-level RPC and memory cost.
- Consequence: startup and gap recovery can synchronize the complete directory
  without making the entire market immediately executable. Candidate
  publication waits for both the rolling warm-up and a fresh, fully materialized
  route. Materializer delay or failure cannot block Yellowstone ingestion and
  causes route backfill or fail-closed suppression. This remains account
  coverage—not off-chain price, direction, fill, profit, signing, or broadcast
  logic; the Program retains those execution decisions.

## ADR-037: Derive ephemeral route relevance from executed cross-venue trades

- Status: accepted; the direction-pairing clause is superseded by ADR-040
- Decision: the successful-transaction lane preserves every distinct pinned
  PumpSwap and Meteora swap event instead of coalescing a transaction to one
  event per pool. Normalized observations carry a stable transaction/event
  identity, source slot, transaction index, ingress time, protocol direction,
  actual executed input/output and any protocol-reported unconsumed input.
  Anchor self-CPI events are preferred per protocol; text logs are a fallback
  only when that protocol supplied no self-CPI event.
- Decision: protocol adapters convert pinned event fields into user-effective,
  integer-rational trade prices. Searcher keeps buy and sell observations
  separate, requires bounded freshness and comparable trade notional before
  relating two venues, and maintains a rolling hysteretic route state entirely
  in memory. Stale observations suspend rather than fabricate market history;
  recovery or continuity loss clears this state and requires a fresh warm-up.
  The concrete admission thresholds and ordering policy remain private
  Searcher implementation details and are not added to the shared feed.
- Decision: warm preparation, retries, generations and caches use the complete
  route identity `(target mint, Pump pool, Meteora pair)`. One mint still
  publishes at most one route. The selected route alone is materialized; a
  route-local failure may fall back to another compatible pair without banning
  the mint. The compact universe now preserves whether the target is token X
  or token Y in each Meteora pair. Checkpoint schema 5 records that relationship
  and rejects older checkpoints that cannot prove it.
- Rationale: reserve-only Pump movement and fee-first Meteora selection did not
  describe whether both venues had recently produced comparable executable
  trades. Pool-level transaction coalescing also lost legitimate multiple swaps,
  while mint-keyed materialization could reuse a stale route after a pool switch.
  Preserving executed event semantics fixes those correctness boundaries without
  hydrating the complete universe or introducing an off-chain quote engine.
- Consequence: Searcher observations remain advisory target-selection input.
  The on-chain Program continues to read execution-time state, quote both
  directions, choose direction, require complete coverage/fill and enforce final
  profit. Candidate feed schema and the Program ABI are unchanged. Dynamic
  opportunity state is deliberately absent from checkpoints, routine logs and
  cross-process contracts.

## ADR-038: Classify Yellowstone continuity failures without logging provider details

- Status: accepted
- Decision: every Yellowstone connection failure is tagged at the point where
  it crosses one of the controlled ingestion stages: connection, replay
  capability lookup, subscription establishment, subscription control,
  keepalive/ping send, stream receive, protocol decoding, or a bounded local
  queue. The reconnect supervisor emits only a stable reason category, a
  normalized gRPC status code when one exists, connection uptime, and aggregate
  queue capacity. It never emits the raw error, status message, endpoint,
  authorization metadata, account address, or transaction signature.
- Decision: local queue overflow remains a distinct continuity failure and is
  never grouped with remote transport errors. Remote stream completion,
  resource exhaustion, unavailability, cancellation, authentication failure,
  deadline expiry, HTTP/2 transport shape, keepalive send failure and generic
  transport failure are separate operational categories. Unrecognized cases
  fail closed as an unknown disconnect.
- Rationale: a single `transport_or_protocol` label could not distinguish a
  provider-side status from an HTTP/2 connection problem or a saturated local
  consumer. Typed stage and capacity evidence permits that diagnosis while
  preserving the repository's credential and strategy-redaction boundary.
- Consequence: a disconnect still invalidates continuity and triggers the same
  recovery fence. Diagnostics improve observability only; they do not weaken
  replay, warm-up, or candidate-publication safety.

## ADR-039: Treat Meteora Swap2 executed input and unfilled request as separate amounts

- Status: accepted
- Decision: decode the pinned `Swap2Evt.amount_in` field as the amount actually
  transferred out by the user for the executed swap. Preserve `amount_left` as
  the unfilled part of the request for public provenance, but never subtract it
  from `amount_in` when deriving the observed trade price. A zero executed input
  or zero output remains a fail-closed protocol error.
- Rationale: the pinned official IDL describes `amount_in` as the total user
  transfer out and `amount_left` as leftover amount. A partial fill can therefore
  legitimately report `amount_left > amount_in`. Redacted live diagnostics
  confirmed that such an event arrived through Anchor self-CPI with the exact
  pinned event length, ruling out log-frame confusion and byte-layout drift.
- Consequence: valid partial-fill events no longer reset Yellowstone continuity,
  and their observed price uses executed input divided by executed output. The
  protocol IDL and version lock remain unchanged because the correction is in
  local field interpretation, not the pinned wire schema.

## ADR-040: Rank observed cross-venue gaps without requiring opposite-direction trades

- Status: accepted
- Decision: each venue records its most recently processed successful trade as
  `WSOL per target token`, regardless of whether that trade bought or sold the
  target token. Opportunity telemetry compares the latest Pump trade with the
  latest Meteora trade after the existing freshness and notional-comparability
  checks. It computes the absolute relative price gap and records which venue
  observed the lower price only as telemetry. Per-direction observations may be
  retained for diagnostics, but Searcher admission must not require a Pump buy
  to pair with a Meteora sell, or the reverse.
- Rationale: Searcher selects active routes with recurring observed market
  dislocations; it is not an off-chain quote engine and must not discard a route
  merely because the two latest successful swaps happened in the same direction.
  Requiring opposite-direction observations made the Warm Set materially sparser
  than the agreed direction-neutral selection model.
- Consequence: same-direction successful trades can establish or update an
  observed Opportunity when all other gates pass. The telemetry direction does
  not instruct execution. The on-chain Program remains the sole authority for
  quoting both directions against execution-time state, selecting the actual
  direction, checking account coverage and enforcing profit. Candidate contracts
  and the Program ABI remain unchanged.

## ADR-041: Start rolling warm-up only after a usable universe is reconciled

- Status: accepted
- Decision: a full Snapshot reconciliation resets all rolling Swap and
  Opportunity state after the compact Pump/Meteora universe has been applied.
  The complete rolling warm-up window starts at that reset, not when the process
  first connects to Yellowstone or begins the potentially long RPC directory
  scan. Swap-funnel counters share the same continuity epoch and are reset with
  the rolling state.
- Decision: periodic diagnostics expose an address-free cumulative funnel for
  successful Pump and Meteora events, universe mapping, Pump activity, observed
  price presence, freshness, notional comparability, current gap, Opportunity
  quality, Warm Set selection and materialization state. Mint-level and
  route-level counts are named separately. The diagnostics never include an RPC
  endpoint, credential, signature, account address, trade amount or raw payload.
- Rationale: metrics collected before the cross-DEX universe exists cannot form
  complete route observations, so counting Snapshot time as market warm-up made
  readiness premature. Aggregate stage counts are required to distinguish real
  market scarcity from an event-mapping or policy-gate bottleneck without
  weakening the Searcher confidentiality boundary.
- Consequence: a cold start takes the full rolling window after reconciliation
  before candidates can be published. This deliberately adds bounded startup
  latency in exchange for complete evidence. The funnel is observability only;
  it does not change ranking thresholds, candidate contracts, executor behavior
  or the on-chain Program.

## ADR-042: Separate observed-price freshness from short candidate retention

- Status: accepted
- Decision: fresh, comparable Pump/Meteora trades remain mandatory for
  starting, resuming or extending observed Opportunity state. When those
  prices become stale, the route is marked as not currently opportunistic and
  therefore ranks below an otherwise equivalent fresh route, but an already
  qualified route may remain eligible for a bounded configurable hold period.
- Decision: retention never fabricates a price, starts an Opportunity, adds
  occupied time or bypasses rolling activity and quality gates. A route still
  leaves the Warm Set when its Pump activity, rolling Opportunity evidence,
  hold deadline, fee policy or execution-account requirements fail. Runtime
  recovery and continuity loss continue to clear dynamic state immediately.
- Rationale: the on-chain Program is the execution-time quote, direction and
  profitability authority. Requiring both venues to trade within a very short
  interval for every publication caused otherwise useful high-frequency
  targets to oscillate between present and absent, even though recent repeated
  dislocations remained valid target-selection evidence.
- Consequence: candidate publication is less sensitive to brief venue silence,
  while fresh candidates still outrank held candidates. This is a Searcher-only
  policy change; candidate contracts, executor behavior and the Program ABI are
  unchanged.

## ADR-043: Separate warm-route retention from execution publication and feedback

- Status: superseded by ADR-044
- Decision: the bounded Warm Set may retain a recently qualified route so its
  execution accounts stay materialized, but the candidate feed publishes that
  route only while its cross-venue observations are currently fresh and its
  Opportunity state is currently active. Publication also requires the
  direction-neutral observed gap to cover both venues' observed fee rates, the
  configured minimum-profit ratio and a configurable conservative margin.
- Decision: this observed-gap check is a cheap admission signal, not an
  off-chain quote. It never selects direction or replaces execution-time quote,
  coverage, full-fill and final-profit checks in the Program.
- Decision: an on-chain quote-coverage failure cools the affected support-account
  shape for a bounded interval. An on-chain no-profitable-direction result
  suppresses only the exact candidate revision that failed; a newer Searcher
  revision is immediately eligible again. Operational reports use symbolic,
  redacted error classes for both outcomes.
- Rationale: retained stale candidates are useful for avoiding repeated route
  hydration, but repeatedly broadcasting them wastes fees. Likewise, retrying
  an unchanged candidate revision after the Program has rejected both directions
  cannot create new information. The two failure classes have different recovery
  conditions and must not share one cooldown key.
- Consequence: brief venue silence no longer discards warm execution state, while
  the sender receives only current, conservatively viable signals. Candidate
  contracts and the on-chain Program ABI remain unchanged. Private production
  thresholds remain runtime configuration and are not recorded here.

## ADR-044: Publish historically qualified routes for probabilistic on-chain execution

- Status: superseded as the default scheduling path by ADR-045; retained as an
  explicitly selected compatibility mode
- Decision: Searcher admission is driven by rolling Opportunity evidence,
  recent Pump activity, average Opportunity duration, structural venue-fee
  policy and execution-account readiness. A route that remains qualified under
  the bounded historical retention policy may be published even when the latest
  direction-neutral observed gap is stale, inactive or below an estimated
  break-even threshold.
- Decision: current observed gap and current Opportunity remain telemetry and
  deterministic soft-ranking inputs. They are not a pre-send profit oracle and
  do not select execution direction. The Program remains the sole authority for
  execution-time bidirectional quote, direction selection, coverage, full fill
  and final profit enforcement.
- Decision: quote-account incompleteness continues to cool the affected support
  shape because retrying the same incomplete account set cannot execute safely.
  A no-profitable-direction result remains a symbolic operational outcome but
  does not reject or cool the candidate; subsequent scheduled attempts remain
  eligible.
- Rationale: the intended execution model selects routes that repeatedly exhibit
  short-lived dislocations and samples them at a fixed cadence. A latest-trade
  hard gate reduces recall because off-chain observations can be stale before
  landing, while a currently quiet route can become profitable before a later
  transaction executes. This design explicitly accepts more no-profit rollbacks
  in exchange for broader temporal opportunity coverage.
- Consequence: Searcher no longer consumes execution amount or minimum-profit
  settings for candidate admission. Structural fee caps and account-safety gates
  remain fail closed. Candidate contracts and the Program ABI are unchanged.

## ADR-045: Make one-shot Material Events the default execution scheduler

- Status: superseded by ADR-052
- Decision: the default Searcher path starts from a deduplicated successful
  PumpSwap or Meteora Swap that already maps through the compact
  `Pump WSOL mint ∩ Meteora WSOL mint` universe. A bounded detector compares
  like-for-like observations for the affected pool and admits only a materially
  sized event that moved that pool enough to warrant a cross-venue check. It
  does not infer the on-chain execution direction or perform a swap quote.
- Decision: a material event may create at most one short-lived execution
  trigger. The selected route must have fresh, comparable Pump and Meteora
  observed prices whose direction-neutral gap covers both known venue fees,
  a configured safety allowance and any configured minimum net allowance.
  When execution-account materialization is required, the same freshness and
  fee-aware gap gate is checked again after materialization; stale or incomplete
  events are dropped before signing.
- Decision: execution preparation is keyed by the exact route and happens only
  after an event passes the cheap gates. The default mode neither waits for the
  legacy rolling warm-up nor hydrates the legacy Top-10/Warm Set. Existing route
  cache, bounded concurrency, generation fencing, zero-TVL pool filtering,
  bitmap handling and BinArray coverage limits remain in force.
- Decision: one-shot events use a separate versioned Trigger Feed with
  non-durable event-stream semantics. It does not reuse the Candidate Feed's
  latest-state/watch semantics. Executor Client consumes the feed through a
  tiny bounded FIFO; overflow discards the oldest pending event, disconnect
  clears pending events, expiry is checked before and after account readiness,
  and a trigger identity can build at most one transaction. A different event
  for the same token remains independently eligible.
- Decision: `material-event` is the default Searcher and Executor scheduling
  mode. `historical-spam` remains explicit compatibility behavior so existing
  experiments can be reproduced without mixing the two scheduling contracts.
  Candidate Feed schema and the on-chain Program ABI are unchanged.
- Rationale: a continuously ranked target can outlive the market event that
  made it interesting and causes repeated fee-bearing attempts. The new model
  preserves market-state observation but spends transaction capacity only once
  per sufficiently informative event. Separating the event feed also prevents
  an event burst from being silently coalesced into a latest-value update.
- Consequence: cold start still discovers the complete eligible universe, but
  the default transaction path is `mapped Swap -> material filter -> fresh
  cross-venue fee gate -> exact route preparation -> recheck -> send once`.
  Burst handling is bounded and favors freshness. Production strategy values
  remain private runtime configuration and are intentionally omitted here. The
  Program remains the sole authority for execution-time bidirectional quote,
  direction selection, complete fill/coverage and final profit enforcement.
- Verification: the gated Surfpool harness now exercises the deterministic
  boundary from universe-mapped `SwapObservation` values through the production
  Material Event detector, cross-venue fee/freshness validation, Trigger Feed,
  Executor freshness queue and `simulateTransaction`. It verifies duplicate
  envelope suppression and the 300,000-CU ceiling. Live Yellowstone transport
  remains independently covered by read-only observation rather than a local
  transport mock.

## ADR-046: Persist replayable operations through a non-blocking local Monitor

- Status: accepted
- Decision: Searcher and Executor Client emit only versioned, bounded public
  lifecycle events through an in-process `try_send` queue. Serialization,
  reconnects and Unix-socket I/O run on a background worker; SQLite and RPC
  work never execute on a transaction hot-path task.
- Decision: the same-host Monitor owns a private Unix socket, an independently
  bounded receive queue and one SQLite WAL writer. Events are append-only and
  deduplicated by `(producer, boot_id, sequence)`. A query-oriented attempt row
  is updated in the same transaction, so exact replay and fast summaries remain
  consistent after restarts or duplicate delivery.
- Decision: Monitor acknowledges an event only after SQLite commit. The
  producer worker retains and retries the current unacknowledged event after a
  disconnect. Queue saturation is visible through a dropped-event counter but
  never blocks Searcher or Executor.
- Decision: Monitor schema v2 also journals pre-execution Material Event detection,
  concrete cross-venue route selection and structured route rejection. Records
  include the public target, trigger identity/venue/pool, trigger slot, public
  observation values and the concrete PumpSwap/Meteora pool pair when one was
  evaluated. Policy thresholds and private ranking inputs remain excluded. These
  rows stay in the append-only event journal and never create an execution
  `attempts` row.
- Decision: broadcast-submitted signatures are independently polled until a
  confirmed success, revert, or blockhash expiry is established. Landed slot,
  transaction index, CU and fee are retained when RPC metadata is available.
  Errors are stored only as bounded normalized classes; raw logs, RPC URLs,
  wallet paths, transactions and private selection inputs are forbidden.
- Decision: SQLite uses one writer, WAL mode, `synchronous=NORMAL`, bounded
  batches and private filesystem permissions. This is the accepted single-host
  backend; a multi-host deployment may replace the storage/transport without
  changing `arb-contracts` monitor events.
- Rationale: infrequent but valuable execution attempts must be reviewable
  hours later without requiring an operator to watch logs. A local append-only
  journal provides this with materially less operational complexity than a
  network database or message broker and with negligible hot-path overhead.
- Verification: contract round trips, unknown-schema rejection, burst enqueue,
  bounded frame rejection, duplicate event idempotency, pre-execution/attempt
  isolation, schema migration, terminal replay,
  SQLite permission/WAL behavior and CLI duration parsing are covered by Rust
  tests. Mainnet broadcasting remains separately authorized.

## ADR-047: Operate the same-host processes through ordered systemd services

- Status: accepted
- Decision: the first production topology uses three independent systemd
  services under one unprivileged account. Startup order is Monitor, Searcher,
  then Executor Client; shutdown uses the reverse order. The unit dependency
  graph is retained even though the management script also enforces the order.
- Decision: process activation alone is insufficient readiness. Searcher starts
  only after the Monitor Unix socket exists. Executor Client starts only after
  Searcher is active and its loopback gRPC Feed accepts a connection. Executor
  must remain active for a short bounded stability interval before deployment
  is reported successful.
- Decision: release binaries are installed under `/opt`, runtime configuration
  and wallet material stay outside Git, and writable state remains in systemd
  state/runtime directories. Deployment scripts check file presence and modes
  but never print or parse secret configuration.
- Decision: the orchestration script fails closed at the first unavailable
  dependency. It does not weaken the Executor's existing simulation/live-send
  gates, and it does not inspect or modify transaction policy.
- Rationale: `Type=simple` establishes process order but cannot prove that the
  local Socket or Feed is ready. Explicit endpoint checks prevent normal cold
  starts and upgrades from racing downstream connection attempts while keeping
  the deployment model understandable without a container orchestrator.
- Verification: Bash syntax checks cover every script. A command-substitution
  fixture runs the complete start and stop flows offline and asserts exact
  forward and reverse dependency order without invoking systemd or networking.

## ADR-048: Isolate Material Event observations from historical Warm Set metrics

- Status: accepted; the Material Event route-price admission clauses are
  superseded by ADR-050
- Decision: the default Material Event runtime maintains a bounded recent-trade
  book for successful-event deduplication and the latest directional PumpSwap
  and Meteora observations. It does not allocate or update minute-level Pump
  activity, Opportunity episodes, candidate hold state or Warm Set ranking.
  Those structures are constructed only in explicit `historical-spam` mode.
- Decision: route freshness and cross-venue notional-comparability limits belong
  to the Material Event policy. Historical candidate policy is parsed and
  validated only in `historical-spam`; an irrelevant historical setting cannot
  prevent the default runtime from starting.
- Decision: route selection remains causally anchored to the event. A
  Pump-triggered event fixes its Pump pool and compares eligible Meteora pools;
  a Meteora-triggered event fixes its Meteora pool and compares eligible Pump
  pools. Passing routes are ordered by current observed gap, lower Meteora fee
  and a deterministic route key. Account materialization and the post-
  materialization freshness/fee recheck remain unchanged.
- Decision: the default main loop does not evaluate or rank the legacy Candidate
  Feed and does not emit the Warm Set funnel. It emits event, route,
  materialization and Trigger diagnostics instead. The Candidate Feed, rolling
  warm-up and historical ranking remain available without semantic changes in
  compatibility mode.
- Rationale: minute-level ranking evidence was designed for repeated historical
  candidate scheduling. Maintaining it on the one-shot path added work to the
  latency-sensitive Swap handler and allowed past Pump activity to influence a
  current Meteora-triggered route. Separating the state preserves fail-closed
  current-price admission without allowing legacy ranking policy to shape the
  accepted default.
- Verification: Searcher unit tests cover recent-trade deduplication, immediate
  pre-warm-up route admission, trigger-pool anchoring, absence of Opportunity
  state in Material Event mode, and retained historical Warm Set behavior.

## ADR-049: Do not gate Material Event routes on cross-venue trade notional

- Status: superseded by ADR-050
- Decision: `material-event` route admission compares the latest present and
  fresh PumpSwap and Meteora observed prices without requiring the two observed
  trades to have comparable WSOL notionals. The detector's same-pool baseline
  comparability check remains unchanged because it guards whether two
  observations can establish a material move in the triggering pool.
- Decision: `historical-spam` retains its existing cross-venue notional gate and
  rolling Opportunity semantics. The structured `notional-mismatch` Monitor
  value remains in the versioned contract for compatibility, although the
  default Material Event route path no longer emits it.
- Rationale: a materially sized Swap can itself move the triggering pool and
  create the short-lived dislocation that the event path is intended to catch.
  Requiring the other venue's latest trade to have a similar notional can reject
  that event before execution-time state is checked. Observed prices remain a
  route-admission signal rather than an off-chain executable quote.
- Consequence: the default path may prepare more routes whose execution-time
  quote is not profitable. Account readiness, simulation and the on-chain
  Program's bidirectional quote, complete-fill, coverage and profit checks stay
  fail closed and authoritative. No shared feed or executor ABI changes.
- Verification: unit coverage proves that Material Event route evaluation
  accepts fresh cross-venue prices with mismatched observed notionals while the
  historical direction-neutral evaluator continues to reject the same input.

## ADR-050: Admit Material Event routes from synchronized structure, not opposite trades

- Status: accepted; the event-TTL clause is superseded by ADR-051
- Decision: `material-event` route admission does not require an
  opposite-venue trade and does not use cross-venue trade age, notional or an
  observed price-gap/fee proxy. The triggering venue pool remains fixed. The
  Searcher deterministically selects one exact PumpSwap/Meteora route from the
  compact relationship universe without hydrating the whole universe or
  treating the selection step as an off-chain swap quote.
- Decision: the selected exact route enters the existing bounded on-demand
  materializer. A Trigger may be published only after current synchronized
  accounts pass relationship and token-ownership checks, Meteora reserves show
  non-zero TVL, public fee state is valid, and the bounded BinArray/bitmap
  account coverage is complete. Existing TTL, minimum-context-slot, stream
  continuity, generation fencing and one-trigger/one-build checks remain fail
  closed. The Program remains the sole authority for executable quotes,
  direction, complete fill and profit.
- Decision: `historical-spam` retains observed-trade presence, freshness,
  notional, Opportunity and ranking semantics. Existing structured rejection
  values remain versioned compatibility values. Trigger observed-route gap and
  fee evidence becomes optional: existing protobuf field numbers and schema
  version are retained, with an explicit presence bit so mixed Searcher and
  Executor versions continue to decode safely.
- Rationale: under continuous account ingestion, an idle Meteora pool can have
  current executable state even when it has no recent trade. Its stale last
  trade price may be the very reason an execution-time dislocation exists, so a
  trade-presence or trade-age prerequisite rejects useful events before current
  accounts and the Program can evaluate them.
- Consequence: the default path may materialize and simulate more routes that
  are ultimately unprofitable. That is intentional: account readiness,
  simulation and Program invariants remain the safety gates. One event still
  selects at most one route; exhaustive multi-pool execution-time comparison is
  deferred. Material route-age, route safety-buffer and minimum observed-gap
  runtime settings are removed from the default configuration surface.
- Verification: Searcher unit coverage proves no opposite trade history is
  required and trigger-pool anchoring is preserved; historical tests retain
  missing/stale/notional behavior; contract and Trigger Feed tests cover absent
  and compatibility observed-route telemetry; the gated Surfpool path no
  longer injects an opposite-venue reference trade before route preparation.

## ADR-051: Do not expire Material Event preparation by activating-event age

- Status: superseded by ADR-052
- Decision: in `material-event` mode, the activating Swap timestamp and slot
  are retained as observable event identity and diagnostics but do not expire
  pending route preparation or Executor intake. The
  `MATERIAL_EVENT_TTL_MS` and `MATERIAL_EVENT_TTL_SLOTS` configuration surface
  is removed. Trigger validity is derived from the current materialized route
  snapshot and remains bounded by `valid_until_slot`.
- Decision: pending work is coalesced by exact route. A newer distinct event
  for that route replaces the retained event metadata without cancelling an
  in-flight materialization. Duplicate trigger identities are rejected through
  a bounded insertion-order set, and the bounded route queue evicts its oldest
  distinct route under pressure.
- Decision: removing event-age expiry does not authorize periodic retries after
  execution. Each retained distinct Material Event can publish at most one
  Trigger; another execution attempt requires another event. Account
  relationships, token ownership, non-zero TVL, fee validity, BinArray/bitmap
  coverage, candidate snapshot validity, current blockhash, readiness,
  stream-epoch checks and one-trigger/one-build behavior remain fail closed.
- Rationale: Material Events identify volatile targets and exact structural
  routes; they are not off-chain executable quotes. The Program quotes current
  accounts, chooses direction, requires complete fill and enforces profit.
  Expiring preparation by the activating Swap age prevented current accounts
  from reaching that authority and repeatedly cancelled slow first-time
  materialization.
- Consequence: an event can keep one bounded route preparation alive until it
  succeeds, is structurally rejected, is superseded on the same route or is
  evicted by bounded queue pressure. An old event cannot make an old account
  snapshot executable: stale snapshots are refreshed, and Executor still
  rejects a Trigger after its snapshot-derived `valid_until_slot`. Program
  rollback protects execution invariants but not transaction fees, so
  simulation, bounded concurrency and event-driven one-shot behavior remain
  operationally important.
- Verification: Searcher tests cover duplicate identity rejection, latest-event
  route coalescing and oldest-route eviction; Surfpool derives Trigger validity
  only from the candidate snapshot; Executor tests and strict linting cover the
  retained snapshot-slot validation path.

## ADR-052: Turn Material Events into single-active bounded bursts

- Status: accepted
- Decision: the default `material-event` path treats one qualifying successful
  Swap as a burst activation rather than a one-shot transaction instruction.
  Searcher still requires membership in the compact PumpSwap/Meteora WSOL
  intersection, applies independent minimum-size and same-pool price-move
  gates, anchors one structural route, and performs bounded on-demand execution
  account materialization. It does not require a fresh opposite trade or an
  observed cross-pool profit proxy.
- Decision (superseded by ADR-056 for Meteora and ADR-057 for Pump): Pump price movement is
  measured against the immediately preceding successful trade in the same pool.
  Buy and sell observations share one baseline; baseline age, trade-side, and
  notional-ratio comparison are not V1 gates. These observations select a
  volatile regime only. The Program remains
  the sole executable quote, direction, complete-fill, coverage, and profit
  authority for every burst attempt.
- Decision: Executor owns exactly one active burst and one pending activation.
  A burst attempts immediately and then follows an absolute configured cadence
  until its duration, transaction count, snapshot validity, or execution
  context ends it. Each attempt has a distinct identity, nonce, message, and
  signature and never waits for a prior confirmation. Already submitted
  transactions are not cancelled by preemption.
- Decision: pending replacement and preemption compare price movement only,
  with event recency used solely as a deterministic tie-breaker. Preemption
  requires the configured movement margin. V1 deliberately omits amount ratios,
  composite scores, a long pending queue, concurrent bursts, and same-target
  burst extension.
- Decision: Trigger contract v2 represents burst activation semantics without
  changing the public route fields or the on-chain Program ABI. Monitor schema
  v3 journals burst start, replacement, preemption, end, skipped ticks, and
  individually keyed attempts. Its SQLite projection can report burst outcomes
  and derives trader WSOL delta from public token-balance metadata without
  reading or persisting wallet key material.
- Consequence: `historical-spam` retains the old Top-10 scheduler as an explicit
  compatibility mode. Default scheduling no longer depends on it. Event age and
  candidate snapshot expiry remain fail-closed because the strategy targets a
  newly entered high-volatility regime rather than indefinite target reuse.
- Verification: the original unit tests covered AND admission and shared per-pool baselines;
  both venues, immediate/absolute burst scheduling, one-active/one-pending
  bounds, price-only replacement, margin-based preemption, termination reasons,
  unique attempt projection, and WSOL profit derivation. The existing Surfpool
  suite remains the deterministic real-protocol boundary.

## ADR-053: Preflight event-relevant Meteora liquidity before route hydration

- Status: accepted
- Decision: a Pump-triggered Material Event fixes its Pump pool but carries a
  bounded materialization scope containing every compatible Meteora pool for
  that Token. The materializer fetches the scoped Pair and reserve accounts
  first, excludes pools whose two reserve balances are zero, and selects one
  remaining pool by valid fee, observed activity and stable address ordering.
  Only that selected pool proceeds to Pump/mint-owner and BinArray/bitmap
  hydration. A Meteora-triggered event remains an exact scope and cannot switch
  away from its triggering Meteora pool.
- Decision: reserve balances remain dynamic on-demand state. They are not added
  to the cold-start universe or checkpoint, and zero liquidity excludes only
  the affected pool rather than its Token or sibling pools. Complete-route
  caching and the existing bounded retry interval prevent repeated hot-path
  hydration without turning a zero-liquidity observation into a permanent
  exclusion.
- Rationale: exact structural route selection introduced by ADR-050 could pick
  a zero-TVL Meteora pool before reserve state was known and then repeatedly
  fail even when another compatible pool was live. Restoring pool-scoped
  liquidity choice at the materialization boundary preserves event anchoring,
  avoids an all-market reserve preload, and rejects dead pools before expensive
  support-account reads.
- Consequence: one Pump event may read several lightweight Pair/reserve records
  but still materializes and publishes at most one route. RPC work remains
  bounded to event-relevant Tokens; the Executor contract and on-chain Program
  ABI do not change.
- Verification: unit tests cover Pump-scoped multi-pool requests, exact
  Meteora-trigger anchoring, pool-scoped zero-TVL fallback, fee-first selection,
  and scope acceptance. Workspace lint and tests remain release gates.

## Reserve-preflight clarification — 2026-09-10

- Supersedes the earlier reserve admission predicate in the pool-preflight
  decision; event anchoring, sibling-pool fallback, bounded hydration and the
  on-chain ABI remain unchanged.
- Reserve eligibility is an off-chain admission policy, not a measurement of
  USD TVL or proof that a Bin can fill a swap. Diagnostics now use
  `AllMeteoraPoolsHaveEmptyReserve` and `empty_reserve_*` instead of zero-TVL
  labels. Historical records retain their original labels.
- Deterministic regression coverage includes rejected reserve states, an
  eligible sibling pool, and unchanged fee-first selection. No mainnet action
  is required for this change.
- Verification: all 120 Searcher unit tests passed; Searcher all-targets
  Clippy with warnings denied, workspace formatting and diff checks passed.
  No live observation, simulation or transaction was performed in this change.

## ADR-054: Keep confirmed trader-account readiness off the repeated trigger path

- Status: accepted
- Decision: Executor Client validates or creates shared and target token
  accounts on first use in a process, then serves later triggers for the same
  prerequisites from a bounded process-local readiness cache. Entries restored
  from disk are never trusted blindly: the first use after restart performs a
  live validation before entering the process-local fast path.
- Decision: a first event may be consumed preparing a missing ATA. The original
  event is still subject to the unchanged age and slot deadlines after
  preparation; account creation never grants a stale event permission to send.
  A later independent event can reuse the prepared account without repeated
  RPC reads. LRU removal invalidates the matching readiness entry.
- Rationale: ATA creation includes blockhash acquisition, submission,
  confirmation and post-confirmation validation, which cannot reliably fit a
  short Material Event activation lifetime. Revalidating immutable-in-session
  prerequisites on every event also spent avoidable RPC round trips.
- Consequence: externally closing a cached ATA during an Executor process may
  cause the next attempted transaction to fail; restart or LRU invalidation
  restores live validation. Operators must not mutate managed ATAs concurrently
  with the running Executor. Expiry telemetry distinguishes age versus slot and
  before- versus after-readiness rejection without storing raw RPC errors.
- Verification: deterministic tests cover first-use preparation, repeated
  zero-RPC reuse, restart revalidation, feed-clear reuse, cashback prerequisite
  reuse, LRU invalidation and sanitized failure classification. Mainnet behavior
  still requires the normal simulate-only and separately authorized smoke gates.

## ADR-055: Refresh active-burst execution context without renewing its event

- Status: accepted
- Supersedes: ADR-052 only where it ignored every later same-target context,
  and earlier text that described Candidate Feed as compatibility-only.
- Decision: Trigger Feed remains the sole authority for starting, pending, or
  preempting a Material Event burst. Searcher keeps a bounded lease for recently
  triggered routes, re-materializes their public execution accounts at the
  existing bounded cadence, and publishes complete newer `CandidateUpdate`
  snapshots through Candidate Feed. Candidate Feed revisions cannot activate a
  burst by themselves.
- Decision: Executor applies a revision only when it is valid, belongs to the
  active Token, and is strictly newer by source slot/version. Replacement is
  atomic in the single-owner burst state machine and changes only the context
  cloned by future transaction builds. Original trigger identity, event
  strength, deadline, cadence and submitted count remain unchanged; already
  built or submitted transactions remain immutable.
- Decision: a Material Event for an already warm route is held until its
  materialization is fenced at or after the event slot. Stale, unrelated and
  out-of-order revisions are ignored. If known context expires or produces the
  quote-incomplete class before replacement arrives, the corresponding send
  ticks are skipped rather than using stale accounts or extending the burst.
- Rationale: a time-bounded burst can outlive one snapshot's BinArray coverage.
  Extending only the slot TTL hides staleness; rebuilding every transaction
  wastes RPC and latency. A latest-state revision plane keeps the Trigger/Event
  contract intact while refreshing only routes already authorized by a recent
  event.
- Consequence: Searcher and Executor deployments must run compatible Candidate
  Feed behavior even in Material Event mode. The on-chain Program ABI and
  Trigger wire schema do not change. Refresh improves bounded coverage but is
  not a guarantee against movement beyond the account cap or refresh latency.
- Verification: deterministic tests cover same-target atomic replacement,
  preservation of burst identity/cadence/deadline/count, stale-context tick
  skipping and resumption, unrelated/stale revision rejection, event-slot
  materialization fencing, and bounded lease expiry. External simulation and
  live smoke remain separately authorized gates.

## ADR-056: Derive Meteora material movement from the executed bin range

- Status: accepted
- Supersedes: ADR-052 only for Meteora material-move measurement. Pump retains
  its preceding same-pool user-effective trade baseline.
- Decision: the Meteora adapter preserves the pinned event's start/end bin IDs
  and fee provenance. Searcher derives direction-neutral material movement from
  the price range crossed by the current Swap using the Pair's bin step. It does
  not compare fee-bearing user input/output averages from opposite directions,
  because that can convert the same pool price plus fees into a false move.
- Decision: when one concrete Meteora invocation emits both legacy `Swap` and
  richer `Swap2Evt`, ingestion retains `Swap2Evt`. Normalization is scoped to
  the invocation, not the transaction or pool, so two real swaps remain two
  observations. Legacy `Swap` remains a fallback when no matching `Swap2Evt`
  exists.
- Decision: compact Pair-directory state now includes bin step. Checkpoint
  schema 6 persists both target X/Y orientation and bin step; older checkpoints
  fail closed and rebuild from the public snapshot. No BinArray, bitmap, quote,
  direction, execution contract, or on-chain Program behavior moves off-chain.
- Rationale: a public regression pair of opposite-direction swaps stayed within
  one bin while the old fee-bearing average-price comparison reported a large
  move. The emitted bin range represents the pool-price path of each concrete
  swap and excludes this fee-direction artifact.
- Verification: decoder tests cover both pinned event layouts and fee fields;
  normalization tests cover Swap2 preference and two distinct calls in one
  transaction; material-event tests cover direction-neutral bin math and the
  one-bin public regression, which now produces zero movement and no signal.

## ADR-057: Derive Pump material movement from one Swap's reserve transition

- Status: superseded by ADR-059 for the event reserve-state interpretation;
  the single-event reserve-transition design remains accepted
- Supersedes: ADR-052 only for Pump material-move measurement. Historical
  rolling price/activity compatibility behavior is unchanged.
- Decision: the Pump adapter preserves the event's user-side quote amount for
  the independent material-size gate, and separately preserves the raw quote
  vault delta plus the appended signed virtual quote reserve. Searcher
  reconstructs the pre-swap raw base/quote reserves from the event's post-swap
  reserves and side-specific pool delta, then compares the pre/post marginal
  prices using `effective_quote = raw_quote + virtual_quote`.
- Decision: Buy reconstruction adds `base_amount_out` to the post-swap base
  reserve and subtracts `quote_amount_in_with_lp_fee` from the post-swap quote
  reserve. Sell reconstruction subtracts `base_amount_in` from the post-swap
  base reserve and adds `quote_amount_out_without_lp_fee` to the post-swap quote
  reserve. The resulting movement is direction-neutral and belongs to one
  concrete Swap; it never depends on another transaction's trade side, size,
  fee schedule, or arrival time.
- Decision: an older Pump event envelope without the appended virtual reserve,
  a non-positive effective reserve, or any checked-arithmetic failure cannot
  produce a material-move signal. No zero default is fabricated for an unknown
  virtual reserve.
- Rationale: comparing consecutive user-effective averages can turn the
  buy/sell fee wedge into apparent pool movement. The reserve transition
  measures the state actually presented to the next swap while retaining the
  existing on-chain Program as quote and profit authority.
- Verification: adapter tests cover the legacy prefix plus current Buy/Sell
  virtual-reserve extensions, including the Buy event's variable-length
  instruction name. Material-event tests cover a first-event trigger,
  direction neutrality, non-zero virtual reserves, fee-wedge rejection,
  independent amount/move gates, missing-extension fail-closed behavior, and
  distinct trigger identities.

## ADR-058: Isolate malformed protocol events from Yellowstone continuity

- Status: accepted
- Decision: Yellowstone decodes each Pump/Meteora Anchor event independently.
  A malformed event payload is classified with redacted source/shape/detail
  metadata, rejected locally, and cannot close or reconnect an otherwise healthy
  Yellowstone stream. Other valid events in the same successful transaction are
  preserved, including protocol-local log fallback when a self-CPI event is bad.
- Decision: this tolerance is limited to a recognized protocol event boundary.
  Missing transaction structure, malformed account updates, stream/transport
  failure, subscription-control failure, dead slots, and bounded-queue overflow
  retain their existing fail-closed continuity recovery behavior. The legacy WSS
  strict log decoder also remains fail-closed.
- Rationale: one successful mainnet transaction contained a Pump event whose
  amounts violated the pinned decoder invariants. Propagating that local payload
  error through `normalize_transaction` incorrectly converted one unusable event
  into a full connection discontinuity, discarding unrelated valid observations
  and forcing snapshot/replay recovery.
- Verification: deterministic tests cover malformed Pump self-CPI followed by a
  valid Pump event in the same transaction, the equivalent isolated log path,
  stable event ordinals, redacted classification, and the unchanged strict log
  path. Workspace tests, warnings-denied Clippy, formatting, and diff checks are
  required before live observation.

## ADR-059: Treat Pump Swap event pool reserves as pre-swap state

- Status: accepted
- Supersedes: ADR-057 only for the interpretation and reconstruction direction
  of the event's `pool_base_token_reserves` and
  `pool_quote_token_reserves` fields.
- Decision: the Pump event's emitted pool reserves are the state immediately
  before that concrete Swap. For a Buy, Searcher reconstructs post-state by
  subtracting `base_amount_out` from base reserves and adding
  `quote_amount_in_with_lp_fee` to quote reserves. For a Sell, it adds
  `base_amount_in` to base reserves and subtracts
  `quote_amount_out_without_lp_fee` from quote reserves. Pre/post marginal
  prices continue to use `effective_quote = raw_quote + virtual_quote` and
  checked integer arithmetic.
- Rationale: in a public mainnet regression transaction, both event reserve
  fields exactly matched the transaction's pre-token balances, while applying
  the event deltas exactly reproduced its post-token balances. Treating the
  emitted fields as post-state reversed the reconstruction and overstated the
  measured move. The correction does not change the independent amount gate,
  Trigger contract, route materialization, or on-chain quote/profit authority.
- Verification: deterministic Buy/Sell symmetry coverage remains, and the
  public Buy regression fixes the expected direction-neutral move at 3,618
  basis points rather than the previous 3,723. Formatting, warnings-denied
  Clippy and workspace tests remain release gates.

## ADR-060: Reject execution-dead DLMM quote windows before route publication

- Status: accepted
- Decision: non-zero Meteora reserve vault balances remain a cheap first-stage
  pool filter, but they are not treated as proof of executable Bin liquidity.
  Before selecting a Pair by fee/activity, Searcher rejects a Pair when the
  deployed Program's current bidirectional quote window lies wholly in the
  default bitmap and none of those BinArray bits is initialized. A
  Pump-anchored event may continue with an eligible sibling Pair; an exact
  Meteora-triggered route fails closed.
- Decision: coverage planning repeats the initialized-window requirement after
  optional bitmap-extension hydration. Existing BinArray accounts whose bitmap
  bits are clear may still be included as bounded drift coverage, but they can
  no longer be the sole reason a route is considered executable. This remains
  structural coverage validation, not an off-chain price, direction, profit or
  full-fill quote.
- Rationale: two bounded mainnet smoke routes had non-zero reserve vaults and
  existing nearby BinArray accounts, while the Pair bitmap contained no
  initialized arrays in either Program quote direction. Every submitted attempt
  therefore exhausted the bounded quote scan without consuming input and
  returned the same quote-incomplete error. Rejecting that state before publish
  avoids deterministic fee-only retries and preserves the Program as final
  execution authority.
- Verification: coverage tests reproduce both observed negative active-ID
  boundaries, materializer tests prove fallback from a cheaper dead Pair to a
  live sibling, and failure classification remains address-free.

## ADR-061: Suppress stale replay events at Material Event admission

- Status: accepted
- Decision: Material Event admission compares each successful Swap's original
  chain slot with the latest independently observed ingestion-head slot. An
  event outside the configured bounded slot lag may still update lightweight
  market state, but it cannot enter Material Event detection, route
  materialization, Trigger Feed publication, or burst scheduling.
- Decision: this is an ingress/replay fence, not a preparation deadline. An
  event admitted while fresh retains the existing bounded materialization and
  snapshot-validity semantics; slow account preparation is not reclassified as
  replay merely because wall-clock time advances.
- Rationale: after continuity recovery, queued historical Swap observations can
  be consumed after the live slot head has advanced substantially. Their local
  processing timestamp is fresh even though their chain event is old, so
  wall-clock candidate age alone cannot distinguish replay from a live event.
- Verification: deterministic tests reject the observed multi-thousand-slot
  replay gap, accept the configured boundary, and tolerate an event arriving
  just ahead of the slot watch. Workspace tests, warnings-denied Clippy, and
  formatting remain release gates.

## ADR-062: Add opt-in bounded dynamic sizing without changing Searcher policy

- Status: accepted
- Date: 2026-09-22
- Supersedes: ADR-005 only for the new opt-in execution mode. Fixed amount
  remains the default and all prior fixed-direction/best-direction paths remain
  supported.
- Decision: Executor Client exposes `AMOUNT_SELECTION_MODE=fixed|dynamic`.
  Fixed mode constructs the unchanged pinned instructions with one
  `WSOL_AMOUNT_IN`. Dynamic mode is valid only with
  `EXECUTION_MODE=best-direction` and constructs the separately pinned
  `execute_best_direction_dynamic` instruction with explicit minimum, maximum,
  and minimum-profit arguments.
- Decision: Searcher Material Event admission, Trigger/Candidate Feed schemas,
  burst scheduling, target/pool selection, and account-coverage planning are
  unchanged. Searcher continues to supply a direction-neutral one-to-four
  BinArray superset; the Program remains the execution-time quote, direction,
  amount, full-fill, and final-profit authority.
- Decision: the Program's dynamic range is bounded first by the user's WSOL
  token-account balance and then independently by complete quote coverage. A
  larger incomplete amount does not erase a smaller complete candidate. The
  winning candidate maximizes absolute gross WSOL profit with deterministic
  lower-amount and direction tie-breaks.
- Rationale: fixed 0.005-SOL attempts can leave material absolute profit unused
  during larger dislocations. Keeping the optimizer behind a new ABI preserves
  the established fast path and allows direct CU/behavior comparison.
- Consequence: `executor-version.lock`, the vendored IDL, Program Client, and
  client configuration form one compatibility update. A 300,000-CU controlled
  forward/reverse acceptance is the optimization target; exceeding it requires
  explicit review and may justify up to 350,000 CU, but must not be hidden by
  weakening coverage, quote accuracy, or post-trade safety. Deterministic tests
  alone do not authorize mainnet deployment or sending.
- Verification update (2026-09-26): after strict minimum enforcement and
  monotonic boundary-inversion optimization, the hash-pinned full Searcher
  candidate/ATA/Trigger Feed harness completed an active Token-2022 fixture at
  298,860 CU forward and 260,051 CU reverse. Fixed forward/reverse regressions
  completed at 181,724 and 169,910 CU. All remained under the 300,000-CU target.

## ADR-063: Bound quote-incomplete recovery to one newer context per burst

- Status: accepted
- Date: 2026-09-26
- Decision: the first quote-incomplete result for an active Material Event
  burst invalidates its current execution context and pauses later send ticks.
  One strictly newer Candidate Feed context may resume that same burst without
  changing its trigger identity, deadline, cadence or submitted count. If the
  refreshed context also returns quote-incomplete, the burst ends with
  `ExecutionContextFailure`.
- Decision: duplicate terminal outcomes from transactions already in flight on
  the same invalidated context do not consume the retry. Ordinary
  `NoProfitableDirection` remains a probability-path result and does not pause
  or terminate a burst.
- Rationale: context refresh is necessary for a short active-id/account race,
  but an unbounded sequence of newer versions with the same unusable coverage
  can repeatedly pay fees without changing the structural result. One bounded
  retry separates a recoverable stale snapshot from a route shape that should
  wait for an independent later Material Event.
- Consequence: Searcher publication and feed schemas are unchanged. Already
  built/submitted transactions are never cancelled, and a pending stronger
  trigger may start after the failed burst ends.

## ADR-064: Page large directory snapshots without weakening discovery filters

- Status: accepted
- Date: 2026-09-28
- Decision: Searcher supports an explicit snapshot RPC mode. `helius-v2` uses
  cursor-paginated `getProgramAccountsV2` for the Pump and Meteora directories;
  `standard` preserves the ordinary Solana `getProgramAccounts` compatibility
  path. The selected mode and endpoint fail closed and never trigger a silent
  provider fallback.
- Decision: every page retains the pinned discriminator, WSOL relationship
  memcmp and prefix-only data slice. Exact account-size filtering remains
  forbidden for these append-compatible pool layouts. Pagination continues
  until the provider returns no continuation key, even when an intermediate
  page is empty or smaller than the configured limit.
- Decision: each page must satisfy the startup slot fence. Accounts are merged
  deterministically by address, continuation keys may not repeat, the total
  page count is bounded, and a page failure invalidates the complete snapshot.
  The existing subscription-first recovery buffer continues to replay writes
  received while pagination is in progress.
- Decision: after all pages and the cross-DEX join complete, the relationship
  directory is retained as an in-process baseline even if a concurrent
  Yellowstone discontinuity invalidates that recovery generation. A subsequent
  recovery overlaps the baseline context by one slot, requests V2
  `changedSinceSlot` pages, merges changed accounts by address and repeats the
  complete join. The baseline is never published without the new generation's
  normal source-readiness, buffer and continuity acceptance.
- Rationale: full standard GPA responses for large pool programs exceeded the
  practical response policy of tested providers. Truncating the directory,
  restoring a fixed `dataSize`, or silently accepting partial pages would hide
  viable markets and violate recovery completeness; provider pagination solves
  the transport scale problem without changing target selection or on-chain
  execution authority.
- Verification: deterministic tests cover request filters, cursor propagation,
  terminal and empty continuation pages, malformed cursors and context fences.
  Incremental merge tests cover deterministic replacement and insertion for
  both protocol directories.
  A secret-safe one-page provider contract probe confirmed the expected nested
  context/accounts/pagination response shape. Workspace quality gates and a
  separately authorized read-only cold-start observation remain required.

## ADR-065: Bound asynchronous quote-incomplete feedback by account shape

- Status: accepted
- Date: 2026-09-28
- Decision: quote-incomplete feedback applies to the active Burst when its
  Trigger identity and execution-account shape still match, even if Searcher
  published a newer source slot/version before the older transaction outcome
  arrived. The already-installed newer context counts as the Burst's one
  permitted retry. A quote-incomplete result from a later distinct context
  terminates the Burst with `ExecutionContextFailure`.
- Decision: duplicate or out-of-order feedback from the same/older context is
  ignored. Feedback for an inactive Trigger or a genuinely replaced account
  shape remains stale and cannot terminate the active Burst.
- Rationale: at high send frequency, asynchronous confirmation can lag behind
  periodic same-shape context refresh. Requiring an exact source version made
  every failure appear stale and allowed a structurally unquotable route to run
  until timeout, defeating ADR-063's one-retry bound.
- Consequence: Trigger/Candidate Feed schemas, chain instruction contracts and
  profitability behavior do not change. Already submitted transactions are
  not cancelled; the change only bounds subsequent scheduling after distinct
  execution contexts return the same structural quote failure.
- Verification: Burst Controller tests cover proactive refresh before the
  first failure, duplicate failure delivery, one newer retry, continued refresh
  and deterministic termination after the next distinct failed context.

## ADR-066: Prefer consumer-fenced runtime replay and discard stale activations

- Status: accepted
- Date: 2026-10-07
- Decision: ordinary runtime Yellowstone transport failures prefer retained
  full in-process relationship directories plus provider-verified bounded
  replay. This supersedes unconditional snapshot recovery for that case only;
  startup checkpoint handling and the existing snapshot fallback remain.
- Decision: a runtime cursor is a consumer acknowledgement of a completed-slot
  marker on the FIFO account lane, belonging to the failed connection and
  advanced only in synchronized state with a complete baseline. Latest observed
  slots, transaction timestamps, and blockhash contexts are not recovery cursors.
  Connection epoch checks additionally fence the independent Swap/readiness lanes.
- Decision: replay must cover the full overlap interval and complete within a
  configured finite deadline. Missing capability, retention gaps, replay
  failures, queue overflow, dead slots, or absence of a complete baseline select
  the existing fail-closed snapshot path. A compact checkpoint does not replace
  the full runtime directory; optimizing that disk format is deferred.
- Decision: replayed transactions repair state only and cannot generate burst
  activations. Recovery drops pending activations, invalidates old materializer
  generations and execution state, retains cheap market relationships, and
  publishes nothing until synchronized. New execution contexts are hydrated on
  demand after recovery; old BinArray contents are not treated as fresh.
- Decision: rebuilding the intersection merges the retained full directory with
  replay-applied relationships, preserving unchanged previously unjoined pools.
  Newly observed unjoined pools are retained in the refreshed full baseline too,
  so future recoveries can join them when the other venue appears. This is a
  local merge, not another full RPC scan.
- Decision: Searcher prunes expired pending work before preparation and again
  before publication with the existing shared activation-age setting. Executor
  retains its independent deadline validation. Process-level overrides must
  agree. An expired pending event is journaled as `TriggerExpired` with the
  redacted reason `searcher-pending-age-expired`.
- Rationale: a transport interruption should not force minutes of directory
  pagination when continuity can be repaired safely. Recovery latency must never
  turn historical market events into fresh triggers.
- Consequence: no chain Program, ABI, Trigger/Candidate wire format, signing,
  amount selection, burst policy, or wallet permissions change. Tests use local
  controlled gRPC failures; provider capability acceptance is read-only.
- Verification (2026-10-07): controlled transport tests cover ordinary
  disconnect/replay, unavailable capability, insufficient retention, rejected
  replay subscription, timeout and dead-slot fallback. Pending-age boundaries,
  account FIFO fences and two-stage joins across recoveries are deterministic
  regressions. The configured provider's read-only probe observed all core
  streams, historical replay and completed-slot catch-up; its optional health
  RPC was unavailable. No wallet operation or transaction was performed.

## ADR-067: Preserve mixed-layout slices and fence snapshot completion on consumption

- Status: accepted
- Date: 2026-10-10
- Scope: minimal off-chain ingestion/recovery repair; supplements ADR-066.
- Evidence: a single support-sized prefix slice returned empty payloads for
  smaller Pool/Pair accounts. The pinned Yellowstone slicing implementation
  skips an out-of-range slice instead of truncating it. Separately, snapshot
  completion could precede the account consumer's completed-slot fence, leaving
  runtime Replay without a qualified cursor.
- Decision: keep the stable account/transaction/slot subscription and use
  adjacent, layout-derived prefix slices. Their concatenation preserves field
  offsets for supported small accounts; large accounts remain prefix-bounded.
  Known provider-labelled account integrity failures invalidate continuity and
  select snapshot recovery, never silently acknowledge lost required state.
- Decision: record FIFO consumer Completed-slot progress while Recovering, but
  do not authorize publication merely because a snapshot or live slot watch is
  ahead. Snapshot/dependency completion stays Recovering until current-connection
  consumption reaches its required context. Commit Synced and the eligible
  baseline-backed runtime cursor together. Stale epochs and overflow cannot
  authorize this transition. A compact checkpoint alone is still not a full
  runtime directory baseline.
- Decision: add bounded, secret-safe recovery evidence: required/baseline and
  consumed slots, connection epochs, cursor eligibility, recovery elapsed time
  and explicit fallback categories. Do not add provider migration or reconnect
  tuning without evidence about the remaining transport failure.
- Consequence: no chain Program/ABI change, no signing/broadcast change, no
  strategy/amount change and no disk checkpoint schema change. No new production
  configuration or dependency is required. `SEARCHER_GRPC_PROBE_PRODUCTION` is
  an opt-in read-only probe mode, not a new production strategy switch.
- Verification: unit fixtures reproduce pinned slicing semantics and preserve
  current Pool execution fields. Controlled gRPC tests cover empty known
  payload fallback as well as ordinary Replay, retention/capability failures,
  rejected subscriptions, timeout and dead slots. The real Searcher subprocess
  test with loopback RPC/Geyser proves no early Synced when the snapshot is
  ahead, and successful consumer-fenced Replay without another directory scan.
  External provider observations must be reported separately from this
  deterministic runtime acceptance.
- External verification (2026-10-10): a bounded read-only probe using the actual
  production subscription observed 10,531 labelled static Pool/Pair updates;
  all passed required-prefix/owner/discriminator validation, with zero invalid
  payloads. Core streams, historical Replay and Completed-slot catch-up passed;
  the ending stream/head gap was zero. Optional health RPC remained unavailable.
  These aggregate counts do not establish the cause of earlier transport drops
  or guarantee later provider/network availability. No Executor or wallet ran.
- Runtime verification (2026-10-10): an isolated, bounded Searcher-only mainnet
  cold start completed despite one pre-synchronization disconnect. It loaded
  the full configured directory, waited for the current connection's consumer
  fence, marked Synced and established a baseline-backed runtime cursor. At
  commit the consumer was 44 slots beyond the required snapshot context; the
  final consumer/live-watch gap was one slot. The run stopped after a further
  45-second observation, with no ERROR log, Executor, wallet or transaction.
  No post-Synced disconnect occurred, so this live run does not independently
  prove runtime Replay recovery latency. That assembly is covered by the
  loopback real-process test; the external probe separately proves provider
  Replay capability. Cold-start pagination remains a separate latency concern.
- Quality verification: workspace fmt and strict Clippy passed; all 281 normal
  tests passed, three explicitly gated Surfpool cases were not started. All
  workspace binaries were rebuilt. Transaction/Program code was unchanged.
- Remaining live gate: the capability probe is not a full Searcher reconnect
  soak test. Measure actual directory/dependency recovery latency and stale
  activation counts in a follow-up read-only production observation before
  claiming long-running operational acceptance.

## ADR-068: Isolate checkpoint market-domain admission

- Date: 2026-10-10
- Status: accepted
- Scope: Searcher checkpoint persistence only; no Program, ABI, strategy,
  provider, configuration, or checkpoint schema change.
- Evidence: incremental account ingestion admitted non-WSOL Pump pools. A
  non-WSOL pool sharing a target mint with a WSOL Meteora Pair survived the
  target-mint intersection and caused strict validation to reject the entire
  save. Runtime directory eligibility and the disk accumulator were not aligned.
- Decision: admit only Pump pools quoted in WSOL and Meteora Pairs containing
  WSOL into the checkpoint accumulator, including replacement baselines. Keep
  unmatched WSOL markets in memory so a later opposite-venue update can complete
  a relationship. Exclude out-of-domain markets again before the save-time
  intersection as a defensive boundary. If a tracked address is decoded outside
  the domain, remove it and repair the moved vector entry's index.
- Safety: retain strict state, cross-DEX, schema and protocol validation, bounded
  decoding, Synced/Recovering save eligibility, file permissions and atomic
  replacement. Invalid remaining state cannot overwrite the last valid file.
  Do not treat filtering irrelevant markets as permission to ignore malformed
  in-domain state or to advance runtime Replay continuity.
- Verification: deterministic mixed-market fixtures cover incremental admission,
  baseline replacement, both WSOL sides, delayed cross-DEX discovery, indexed
  removal/reinsertion, save/load round trips, and the real asynchronous writer
  persisting successive synchronized updates. Invalid-state tests preserve the
  previous file. Runtime recovery is checked separately against loopback mocks;
  no operator configuration, wallet or mainnet transaction is required.
- Limitation: this repairs checkpoint save poisoning, not transport disconnections,
  upstream stream lag, Replay retention, or compact-checkpoint baseline limits.
- Quality verification: all 11 checkpoint tests and all 287 normal workspace
  tests passed, including the loopback real-Searcher recovery test. Three gated
  Surfpool cases were not started. Workspace formatting and strict Clippy passed;
  all workspace binaries were rebuilt. No live observation or transaction ran.

## ADR-069: Opt-in arbitrage submission and atomic Sender tip

- Date: 2026-10-13
- Status: accepted; request-start pacing detail superseded by ADR-073.
  Real-provider acceptance is a separate live gate.
- Scope: Executor envelope/broadcast and Monitor telemetry only. No Program
  source/artifact, protocol pin, strategy, execution request or feed ABI change.
- Decision: ordinary RPC remains default and the sole read/simulation/ATA
  control plane. An explicit arbitrage-only adapter may select SWQoS-only.
  Reuse Rust HTTP, unique signed v0 envelopes, bounded asynchronous submission
  and independent monitoring. Require authenticated official HTTPS, explicit
  SWQoS routing and sufficient tip/priority configuration; reject unsupported Max.
- Safety: allowlisted tip is atomic and after the Program. No separate payment,
  fallback, fan-out or automatic replacement on uncertain ACK. Disable redirects
  and redact raw URL/provider/nested HTTP errors.
- Telemetry: Monitor schema 4 adds mode, configured/chain-paid tip, ACK latency
  and complete net costs, preserving prior field meanings. Old schemas remain
  readable; SQLite migration is additive. Missing evidence is unknown. A bounded
  slot-signature cache reduces duplicate reads. Upgrade all binaries together.
- Extension: Max reuses this boundary only after explicit tier/fee validation
  and separate tests; no bundle or automatic bidding mechanism is introduced.
- Verification: deterministic routing/error/slow-ACK/cadence fixtures,
  fixed/dynamic/token/cashback envelope regressions, schema/storage idempotency,
  and gated Surfpool success/rollback. No live transaction is authorized by this
  decision; provider acceptance and profitability must be measured separately.
- Isolated acceptance (2026-10-13): all six direction/amount scenarios passed
  readiness, Material Event to simulation and atomic success/rollback with tip.
  Executed CU ranged from 170,825 to 242,072 on the public test route. Successful
  tips were 5,000 lamports and failed tips zero. The Program artifact was unchanged.
  Loopback 10-TPS/slow-ACK and ordinary control-plane routing tests also passed.
  These results do not establish real Sender landing performance.
- Final quality gates: 297 normal workspace tests, strict Clippy, formatting,
  TypeScript typecheck and rebuilt workspace binaries passed. The gated Surfpool
  functions were separately executed in all six scenarios. No operator runtime
  configuration was edited and no real Sender/mainnet transaction was submitted.

## ADR-070: Bounded outcome collection and single-owner Smoke reporting

- Date: 2026-10-14
- Status: accepted; verification evidence recorded below after acceptance.
- Scope: off-chain Monitor, Executor shutdown/reporting and local Smoke export.
  No Program, protocol pin, trade request, Feed ABI or selection-policy change.
- Decision: record batch signature terminal states immediately, enrich metadata
  with bounded query concurrency, and resolve canonical indexes separately with
  slot single-flight/cache. All queries share a non-bursting start-rate budget
  and request timeout. Database retries are deferred and restartable. A slow
  oldest signature must not starve newer work.
- Storage: preserve the single SQLite writer and additive migration. Collection
  updates carry only decoded public metrics and are journaled separately.
  Enrichment/replayed terminal observations cannot duplicate transaction or Burst
  terminal counts/costs. Late acknowledgements cannot regress terminal state.
- Ownership: Monitor is the full-outcome authority when enabled. Executor keeps
  status-only runtime safety feedback, writes an atomic public-signature manifest
  and explicitly provisional submission report, and avoids a second full RPC
  collection. Exact-manifest CLI reports read the database without new IPC or
  hidden query fallback. Standalone Executor retains bounded fallback collection.
- Deadline: a run ending cancels readiness before reporting and forbids new
  ATA-control submission after its deadline. Already submitted transactions are
  not cancelled. Standalone collection deadlines cover every query/rate wait;
  report expiry preserves known terminal states and unknown financial fields.
- Reporting: financial completeness and index completeness are distinct. Unknown
  values/totals are not zero, and index unavailability does not delay a financially
  complete report. Monitor continues enrichment after a bounded export expires.
- Verification: deterministic query-budget tests, full-collector pressure,
  transient metadata/index failures, migrations/enrichment idempotency, shutdown
  guards and exact-manifest export. Provider acceptance uses copied local journals
  and read-only public-signature queries, never signing or submitting transactions.
- Acceptance (2026-10-14): the four-thousand-attempt collector test uses explicit
  tenfold time compression with real SQLite/timers; it completes every terminal,
  fee and index record under bounded concurrency and a single shared-slot query.
  Separate virtual-clock tests verify the unscaled query budget and hard deadline.
  Fault injection verifies metadata backoff and financial completion despite
  unavailable indexes. Parallel full-workspace testing exposed cross-producer
  timestamp inversion; authoritative terminal stages now outrank wall-clock
  ordering, with an additive repair and regression test.
- Read-only provider acceptance: a copied incomplete journal of 3,911 public
  signatures reached complete terminal state by the 30-second progress sample,
  and all financial metadata by about 213 seconds at eight workers / 20 query
  requests per second. Counts and fees matched the independent prior verification.
  Index enrichment remained explicitly partial and did not block the report.
  This was historical-backlog catch-up, not a live-send or profitability test.
- Restart continuation: a separate bounded index-only observation reduced missing
  indexes from 2,209 to 585 while retaining exactly the same terminal/financial
  totals. Remaining indexes were explicitly unknown at the stop boundary.
- Quality gates: 308 normal workspace tests passed, including the pressure and
  injected-failure scenarios; the three externally gated Surfpool cases were not
  run because no Program/transaction ABI changed. Formatting, strict workspace
  Clippy and offline operations orchestration passed. Operator configuration and
  wallet contents were not inspected or changed, and no transaction was sent.

## ADR-071: Explicit larger client submission-count bounds

- Date: 2026-10-15
- Status: accepted; the Smoke total ceiling is superseded by ADR-078. Other
  decisions below remain unchanged.
- Scope: configuration validation only; no Program, amount-search, wire-format,
  selection, scheduling or fee-policy change.
- Decision: permit explicitly configured per-Burst counts up to 3,000 and Smoke
  totals up to 15,000. Existing defaults remain unchanged. The old smaller
  validation ceilings rejected an operator-approved higher-cadence envelope.
- Safety: preserve the independent duration, interval, global in-flight,
  activation-validity and new-target-ATA limits, explicit mainnet acknowledgements,
  and single-active-Burst scheduling. Larger accepted count ceilings neither
  enable broadcasting nor raise a runtime setting automatically.
- Verification: pure boundary tests cover exact ceilings, one-over rejection,
  unchanged duration and ATA-count guards. Virtual-clock controller regression
  covers both existing cadence and the larger supported Burst, including one
  send per interval and termination at the exact count. Mainnet acceptance
  remains a separate explicitly authorized operator action.
- Preparation gate (2026-10-15): count/cadence regressions, formatting and strict
  Clippy passed. Full workspace acceptance remains open: the existing Monitor
  pressure fixture repeatedly failed its physical inter-query-start spacing
  assertion, including isolated serial execution. Its completion/concurrency
  assertions passed, but the timing failure was not waived; live Smoke startup
  was withheld pending separate investigation.

## ADR-072: Fence query admission through the initial request poll

- Date: 2026-10-15
- Status: accepted.
- Scope: shared query-only RPC budget used by Monitor and standalone outcome
  collection. No transaction submission/cadence, Program, ABI, fee, configuration
  default or selection change.
- Evidence: a controlled slow-initial-poll fixture reproduced compressed RPC
  starts in the old implementation: a nominal 50-ms spacing became approximately
  7 ms. The old gate advanced its next-start clock before the first request poll,
  so preparation or scheduling delay consumed the reserved spacing.
- Decision: keep the async admission lock only through one initial poll of the
  timeout-wrapped request; anchor the next-start clock after that poll and release
  the lock before awaiting the response. Preserve bounded concurrent network
  requests and hard deadlines covering rate/queue/network waits. This fences the
  application's request-start boundary, not remote server arrival time.
- Verification: preserve strict existing timing assertions. Add a controlled
  multi-thread setup-delay regression and explicitly check that query RTTs still
  overlap. Pressure diagnostics report the minimum observed interval on failure;
  no tolerance was added and no failing case was skipped.
- Resolution of ADR-071's preparation gate depends on the complete pressure and
  workspace regression results; live Smoke remains separately operator-gated.
- Acceptance (2026-10-15): all 310 normal workspace tests passed, including the
  unchanged strict four-thousand-attempt pressure gate and controlled-delay
  regression. The three externally gated Surfpool cases remain ignored because
  no Program or transaction ABI changed. Strict all-target Clippy and formatting
  passed; the query-only fix resolves the previously recorded preparation gate.
- Isolated confirmation: the formerly failing pressure fixture also passed in
  serial execution while live read-only dependencies were starting. Four thousand
  attempts completed in approximately 61 seconds under the explicit tenfold
  time compression, with peak query concurrency seven and one shared-slot lookup.
  The original strict minimum-spacing assertion remained unchanged.

## ADR-073: Pace Sender from actual request starts, not time buckets

- Date: 2026-10-15
- Status: accepted; supersedes ADR-069's interval-bucket pacing detail only.
- Scope: off-chain Sender-enabled submission paths and their next-wake alignment.
  No Program, ABI, envelope, fee policy, runtime setting/default, selection or
  Monitor schema change. Ordinary RPC and simulate-only scheduling are unchanged.
- Evidence: a late request can occupy the end of one fixed interval bucket and
  the next request the beginning of the following bucket, compressing their
  actual start spacing. Fixed-second counts do not prove rolling-window compliance.
  The provider publishes a per-key/per-region quota, not its limiter algorithm.
- Decision: retain one process-owned monotonic minimum-spacing clock across
  activation/preemption. Admit non-blockingly, first-poll the request on its
  scheduling owner, then set the next eligible time after that initial poll.
  Move only completion/ACK waiting to a concurrent worker. Denied work is dropped
  without first polling, recording a submitted attempt or starting a network call.
- Wake alignment: re-anchor Sender's next eligible tick to the actual start
  boundary, avoiding alternating early/denied absolute ticks and accidental
  rate halving. Preserve the original lifetime, count, pending/expiry and in-flight
  guards. Idle/late work does not accumulate burst credit or a transaction queue.
- Compatibility: apply the same mechanism to retained historical Sender paths;
  no new configuration, pacing dependency, sliding-log buffer or retry is added.
  Independent ACKs/outcome monitoring remain concurrent. A synchronous submission
  error still consumes its interval; it cannot immediately retry around the gate.
- Boundary: this is one application's initial-request-poll guarantee, not socket
  wire timing, server arrival spacing, a cross-process/shared-key limit or a
  promise of zero 429s. Provider acceptance remains a separate authorized test.
- Verification: deterministic delayed-start, no-catch-up, non-polled rejection,
  rolling-count and preemption/deadline cases; slow-initial-poll regression and
  persistent-client loopback HTTP with overlapping ACKs and unique attempts.
- Acceptance (2026-10-15): 319 normal workspace tests passed, including the
  unchanged strict four-thousand-attempt Monitor pressure gate. Nine new cases
  cover pacing/admission/wake behavior; the virtual-clock run submits 120
  attempts with no sub-interval starts or excess rolling-second count, and the
  loopback HTTP case acknowledges all 60 unique attempts while ACKs overlap.
  Strict all-target Clippy, formatting and fresh workspace binary builds passed.
  Three gated Surfpool cases were not run: Program/envelope/account order are
  unchanged. No real endpoint, wallet, operator configuration or live process
  was used or changed. Actual provider 429 reduction remains unverified.

## ADR-074: Require live-source evidence independently of snapshot consistency

- Status: accepted (2026-10-16).
- Problem: crossing a snapshot's FIFO fence establishes consistency at that
  fence, not proximity to the current chain head. A Synced registry can still
  be far behind; route TTL and fresh recent blockhash alone do not prove that
  its triggering data is live.
- Decision: retain ADR-067's account-consumer/Replay fences unchanged. Separately
  compare strictly advancing current-connection FIFO consumer progress with a
  recent `getSlot(processed)` sample from `SEARCHER_RPC_URL`. Probe in a bounded
  side task, one request at a time, with at most a two-second request timeout;
  never use the snapshot endpoint, registry materialization slot or source's
  ahead-of-consumer slot watch as liveness evidence. Timestamp RPC evidence at
  request start. Missing, failed, stale or excessively lagging evidence blocks
  new Material admission, materialization scheduling and Trigger publication.
- Lease: Candidate Feed schema **4** adds source-ready and FIFO-source-slot
  metadata. Publish a full latest Set/Clear approximately once per second and
  immediately on ready/unready transitions; a lease refresh must not replace
  the full reconnect snapshot with a standalone heartbeat. Clear visible routes
  on degradation and discard pending activations, retaining only bounded cached
  execution contexts for possible refresh. Trigger schema 2, Monitor schema 4
  and the on-chain request/Program remain unchanged. Upgrade Searcher and
  Executor together; old Candidate Feed schemas are rejected.
- Executor: locally timestamp only accepted, non-replayed envelopes. Disconnect,
  invalid schema/data, unavailable evidence, lease expiry, excessive distance
  from its ordinary-RPC blockhash context, or an expired blockhash fails closed.
  Check before Material account preparation, before activation, and every send;
  legacy continuous/Smoke paths use the same send guard. No per-attempt RPC is
  added. An unhealthy active Burst skips future attempts and discards pending
  activation; it retains its original deadline/count and cannot accumulate
  catch-up credit. Already-started preparation/submission and outcome collection
  are not cancelled. Recovery within the original Burst deadline may resume it.
- Configuration: shared operational `SOURCE_FRESHNESS_MAX_LAG_SLOTS` and
  `SOURCE_FRESHNESS_MAX_AGE_MS` (see `.env.example`); independent of event age,
  route coverage TTL, opportunity criteria, fee policy and submission cadence.
  This safety guard does not repair or diagnose the underlying ingestion lag,
  authenticate a remote feed, or independently prove a provider's own RPC head
  is correct. Health diagnostics contain only classifications/slots, not URLs.
- Verification: deterministic boundary/lease tests, duplicate-frame and legacy
  schema rejection over loopback, full-state health refresh/revocation,
  Burst deadline/count preservation, and the actual Searcher process against
  separate loopback snapshot/head RPCs (Synced while 1,490 slots behind,
  catch-up, stalled consumer, then unchanged cached Replay).
- Acceptance (2026-10-16): 326 normal workspace tests passed, including the
  unchanged strict 4,000-attempt Monitor gate and existing Sender pacing cases.
  Seven new tests cover health boundaries, full-state lease preservation,
  duplicate-frame lease expiry/schema rejection, pre-readiness and per-send
  fail-closed decisions, and unchanged Burst lifetime/count. The real-process
  recovery test additionally verifies Synced-versus-live separation, consumer
  stall revocation and cached Replay without a new directory scan. Strict
  all-target Clippy, formatting, fresh workspace binary builds and whitespace
  checks passed. Three gated Surfpool tests remain unrun: no Program, account
  order, instruction or transaction envelope change. No operator `.env`, wallet
  or real endpoint was used; no mainnet services/trades were started. The
  underlying provider/network/consumer lag cause remains a separate diagnosis.

## ADR-075: Preserve submitted evidence across bounded Smoke shutdown

- Status: accepted (2026-10-16); off-chain lifecycle/reporting fix only.
- Problem: readiness and the scheduling loop share a Smoke deadline. Normal
  readiness-channel closure could win a simultaneous select and be mistaken for
  a fatal early exit, dropping pending ACK tasks and skipping manifest/report
  export. This is not a strategy, fee, CU or Program failure.
- Decision: check the deadline before scheduling/build-to-send transitions and
  prioritize it when receiving readiness. Treat readiness closure before the
  deadline as a real failure. Capture fallible Material scheduling outcomes
  outside ownership of submitted attempts, then use the shared finalizer on
  normal and error exits. An error report uses `execution-error` and preserves
  a non-zero process exit.
- Retain only public submission identity/status, independently of worker
  completion, in the bounded Smoke sender. Drain existing ACK tasks for at most
  10 seconds; on timeout/panic retain the signature with unknown ACK. Do not
  retry, resend, cancel on-chain transactions, infer terminal failure or count
  unknown as an RPC rejection. Additive `rpc_ack_received` and
  `rpc_ack_unknown` reporting leaves the existing manifest-reader shape valid.
  Continuous operation does not accumulate this bounded-run identity ledger.
- Operations: run exact-manifest Monitor export even after Executor failure;
  preserve either phase's failure and leave Monitor alive through export. A
  finished marker is not proof of success. Hard kills/filesystem failures may
  prevent export and must remain explicitly incomplete.
- Scope: no new dependencies/configuration, no on-chain/IDL/pin/feed-schema
  changes, no changes to strategy admission, fees, pacing, freshness, Burst
  limits or transaction construction. Only shutdown waits for ACK completion;
  ordinary sending still does not wait for prior ACK/confirmation.
- Verification: virtual-clock deadline/closed-channel and buffered-trigger
  boundaries, early-error report/manifest persistence with error propagation,
  reordered ACKs, panic/timeout identity retention, and offline wrapper status
  propagation. These tests do not authorize or perform real trades.
- Acceptance (2026-10-16): 330 normal workspace tests passed, including the
  unchanged strict 4,000-attempt Monitor pressure gate and Sender cadence tests;
  three explicitly gated Surfpool tests remain ignored. Four new Rust cases
  cover early-failure export, deadline/closure, buffered events at cutoff and
  bounded ACK drain (including late/reordered ACKs and worker panic). The four
  offline shell exit-status combinations and existing operations orchestration
  tests pass. Strict all-target Clippy, formatting and fresh workspace binary
  builds pass. No private runtime configuration/wallet or mainnet service was
  used. Real-run shutdown observation remains a separately authorized gate.

## ADR-076: Event-scoped directional output-presence preflight

- Status: accepted (2026-10-17); off-chain structural admission only.
- Problem: non-zero vaults and initialized BinArray bitmap bits do not establish
  that the pinned Program's bounded current-active window contains exchangeable
  output assets. A supplied array may contain assets outside that window.
- Decision: for a pending Material activation, read the preferred Pair together
  with its bounded full BinArray/bitmap accounts in one small ordinary RPC batch.
  Interpret the pinned Bin layout in the protocol adapter, including directional
  MM output and function/reward-gated, side-correct limit orders. Empty bins count
  toward the pinned visit budget. Never substitute a total-vault balance or a
  full-array sum for this directional window.
- Reject a pool only when both windows are definitely empty. Pump-anchored work
  tries the next eligible Meteora Pair in existing deterministic order; an exact
  Meteora-triggered scope cannot silently switch its triggering Pair. If no
  eligible pool remains, discard only the requesting event. Missing accounts,
  truncated layouts, relationship changes and unknown function modes are account
  preparation failures, not evidence of empty liquidity. Positive output assets
  are conservative presence evidence, not proof of complete fill, executable
  capacity after rounding, or profitability.
- Bind successful admission to the concrete Trigger identity. Cached execution
  state or a background revision cannot authorize a new unchecked activation.
  A late failed check cannot discard a newer queued event. Event dedup remains;
  no mint cooldown/blacklist, waiting-for-liquidity state or event deadline reset
  is introduced. Existing activated context leases, background prefix-only
  revisions and Executor Burst scheduling/failure feedback remain unchanged.
  A background revision refreshes the concrete admitted Pair, rather than
  reintroducing an excluded cheap pool by rerunning activation pool selection;
  an independent new event may select a different Pair after a fresh preflight.
- Monitor uses existing `account-readiness-failed` with normalized reason
  `empty-reachable-bin-window`, not an invented route-rejection enum or a
  misleading age-expiry label. Success logs count excluded quote-window pools;
  pipeline diagnostics count discarded events. No Monitor wire change.
- Full payloads are transient and restricted to on-demand admission/fallback;
  compact directory discovery, Yellowstone slicing and stored route headers do
  not expand. No off-chain quote engine, policy threshold, transaction/Feed
  schema, dependency, Program/IDL/pin or operator configuration change.
- Verification: directional boundary/negative-index/bitmap-extension/limit-order
  decoder fixtures; actual materializer against a loopback RPC with non-zero
  vaults but empty local bins, a viable alternate pool, single-sided output,
  malformed data, same-batch active drift, independent later requests and
  unchanged background preparation; event-identity publication/dedup tests.
- Acceptance (2026-10-17): 341 normal workspace tests pass, including five new
  protocol-window fixtures, five new loopback materializer tests, an additional
  event-identity/dedup case, unchanged Monitor pressure and real-process Replay
  acceptance. Existing lease tests additionally check that rejecting a new
  activation cannot remove or extend an activated lease. Strict all-target
  Clippy, formatting and fresh workspace binary builds pass. Three explicitly
  gated Surfpool scenarios remain unrun; no Program/instruction/account-order
  change was made. No runtime credentials/wallet were inspected and no mainnet
  process, simulation or transaction was started. Historical transactions lack
  saved full Bin bodies, so these are deterministic behavioral regressions,
  not a claim of exact historical account-state replay or fewer live failures.

## ADR-077: Optional Entry intent signals with authoritative executed fallback

- Status: accepted for local implementation (2026-10-25); live provider and
  server acceptance OPEN. See `shred-integration.md` and `work-status.md`.
- Keep Yellowstone as the account/recovery/executed plane. Consume an existing
  private LocalShred Lite Entry gRPC, not UDP/FEC. Pin the protobuf and upstream
  EntryBatch layout; use existing legacy/v0 SDK types rather than importing a
  validator/ledger dependency tree with a different Rust/SDK requirement.
- Mutually exclusive signal modes preserve default executed behavior, offer a
  comparison-only shadow lane, and explicitly opt into predicted early signals.
  Transport selection never grants permission to send or create accounts.
- V1 predicts one supported direct Swap against a complete immutable coherent
  RPC cohort, strictly prior to the target slot, bounded by fetch age and slot
  lag. Two versions/hot-account budgets are finite. Executed events and tracked
  account changes invalidate relevant state for bounded full-cohort refresh;
  sliced account fields are never stitched into fake complete state. No
  cumulative speculative bank or unbounded historical store is introduced.
- Protocol adapters own instruction/amount/fee/reserve/bin interpretation.
  Unsupported CPI, multi-swap, extensions, absent state, excessive work and
  incomplete target fill are Unknown and retain normal executed fallback.
  Predicting an instruction is not proving the entire transaction succeeds.
- Normalize at MaterialSignal, NOT successful SwapObservation. Reuse universe,
  common gates, event-anchored scope, bounded on-demand materialization, actual
  account-slot evidence and existing Burst/Sender/Program semantics. Relax only
  prediction-specific target-slot preparation fences; keep general readiness,
  empty-window, coverage, blockhash and final on-chain profit boundaries.
- Same supported invocation is deduplicated across sources. A successful result
  can replace an unpublished prediction or confirm a published one. Known failed
  targets revoke only their pending/future scheduling; already submitted work is
  not undone. No token blacklist/cooldown or Top-N ranking is added.
- Trigger schema v3 explicitly carries origin/baseline/instruction evidence and
  target-failure notifications over the existing v2 service path (strict schema
  negotiation rejects mixed binaries). Monitor v5 persists additive evidence,
  local lead times and lane counters. No Program/IDL/request instruction change.
- Acceptance distinguishes local generated-wire/loopback regressions from
  actual proxy compatibility, full-protocol replay, real lead time, coverage and
  resource profiling on the server. No local fixture establishes those claims.
- Diagnostic clarification (2026-11-08): prediction-command queue admission must
  count rejected full/closed sends in existing Monitor v5 `queue_dropped` and
  emit a sanitized stage/failure label. Never wait, retry or replay that event,
  expose its identity in diagnostics, or reset authoritative state for this
  failure. Aggregate counts cover decoded intents, prediction commands and
  predicted signals; raw Entry transport loss remains separately logged. No
  wire, strategy, freshness, dependency or proxy change follows from this fix.

## ADR-078: Explicit extended Smoke submission-count ceiling

- Date: 2026-10-27
- Status: accepted.
- Scope: client Smoke configuration validation only. Supersedes the 15,000
  Smoke ceiling in ADR-071 with 30,000; per-Burst ceiling remains 3,000.
- Rationale: an explicitly authorized longer-duration acceptance must not end
  early merely because its total count ceiling still reflects a shorter run.
  Operators must set the runtime count explicitly; the existing example/default
  of 60 is unchanged. Duration and count remain independent stop conditions.
- Preserve real-send acknowledgements, amount and fee configuration, cadence,
  in-flight limits, source freshness, activation/coverage guards, ATA limits and
  finalization. No Program, account, instruction, Feed or Monitor schema change;
  no new dependency or automatic increase in runtime send frequency.
- Verification: boundary acceptance at 30,000 and rejection at 30,001; existing
  15,000 configuration still accepted; independent duration and ATA guards tested
  at the enlarged ceiling. Mainnet sending remains a separate operator action.

## ADR-079: Pin the native build baseline separately from protocol tooling

- Date: 2026-10-29
- Status: accepted.
- Decision: select native Rust/Cargo 1.88.0, rustfmt and Clippy through a root
  `rust-toolchain.toml`, matching the already validated Mac baseline. Centralize
  native, optional TS/Surfpool and system prerequisites in `build-environment.md`
  and link it from developer and deployment entry points.
- Preserve the manifest's existing minimum Rust declaration, Cargo/npm lockfiles,
  dependency versions, runtime configuration, Program/IDL pins and wire formats.
  Node/npm keep their existing major-version ranges; no new exact patch is
  implied. The separately built LocalShred proxy and Program SBF compiler retain
  their own toolchains. No global rustup default is changed by this task.
- Rationale: a fresh server must not confuse a minimum Rust declaration, protocol
  SDK version or SBF compiler with the intended native build compiler. Linux and
  real-provider acceptance remain separate from local compiler selection.
- Verification: check actual toolchain resolution and run the applicable local
  formatting, locked tests, strict Clippy and binary-build gates. Record actual
  results in `work-status.md`, not assumed server compatibility.

## ADR-080: Keep a bounded full-account stream and certify local executed preparation

- Status: accepted for implementation, 2026-11-01; real-provider acceptance OPEN.
- Enabled executed-event RPC fallback/retry clauses are superseded by ADR-085;
  other accepted boundaries below retain their stated scope.

- Preserve the stable primary sliced Yellowstone stream and compact directory.
  An opt-in second stream retains its Subscribe request sink; membership changes
  replace full filters on that stream, never reconnect it. Account dedup,
  coalescing, generation witnesses and bounded retry own its lifecycle.
- Require service-observed generation labels, complete confirmed RPC cohorts,
  continuous account FIFO and consumed Completed fences before local use.
  Sink/Pong acknowledgements do not establish account readiness. Preserve actual
  write slots, explicit absence and immutable common-context views; do not
  stitch same-slot processed RPC bytes into guessed state.
- Reuse the existing Materializer checks with a local reader that has no RPC
  handle. Complete current local views may prepare executed events and context
  revisions without event-path RPC. Existing-pool misses retain ordinary bounded
  fallback. Never change route selection to prefer whichever route is cached.
- Newly discovered pools remain registered and may warm, but cannot activate
  through their creation/unprepared event or retroactive publication. A later
  independent event must follow a proven readiness boundary. Check final selected
  pools as well as the trigger pool. This does not add a permanent blacklist or
  arbitrary pool-age threshold.
- Bounds cover scopes, accounts, bytes, versions, queues and cohort reads.
  Disconnect/late-write/overflow/dead-state failures revoke local proofs;
  prewarm recovery cannot reset the primary source cursor. First implementation
  uses fresh small baselines after reconnect, not account-stream Replay.
- Supersedes ADR-076's RPC-only source requirement for executed-event full
  liquidity checks when local state has these proofs; all its protocol and
  event-identity checks remain. Supersedes ADR-055's ordinary-RPC refresh source
  only for qualified local revisions; Burst timing, feedback and authority stay.
  ADR-036's compact market and bounded execution scope remain. ADR-067/074 primary
  recovery/live-health boundaries remain. No Program, ABI/pin, Sender, amount,
  fee, strategy or shared Feed/Monitor schema change.
- Shred retains ADR-077 RPC cohorts and prior-target rules; the compacting local
  execution cache is not yet a historical prediction source. Real Shred testing
  is deferred. See `yellowstone-prewarm.md` for configuration and acceptance.

## ADR-081: Preserve installed-account progress under changing prewarm membership

- Status: accepted repair, 2026-11-02; real-provider acceptance remains tracked
  separately in `work-status.md`.
- Enabled executed-event RPC fallback/retry clauses are superseded by ADR-085;
  other accepted boundaries below retain their stated scope.

- The first read-only attempt never reached READY: membership changed every
  update interval while no baseline started. ADR-080's global generation guard
  could starve previously installed cohorts. Require installation evidence for
  every requested key, retaining that evidence across unrelated replacements;
  newly added/re-added keys and disconnected epochs still require new witnesses.
  This refines ADR-080 without weakening baseline, FIFO or event freshness gates.
- Bound ordinary hint churn with a short minimum residence for admitted scopes,
  capped by idle retention. Pending/active work retains priority over ordinary
  preparation. Baseline dispatch gives the least recently attempted eligible
  cohort a turn, with the same one-in-flight and rate limits. No strategy,
  opportunity selection, send envelope or unbounded queue is introduced.
- Classify state-repair causes separately; aggregate repair counts cannot
  establish provider ordering failure or cache pressure. Preserve fail-closed
  behavior for behind-fence/conflicting writes and resource overflow.
- Real repair diagnostics then showed same-slot account writes after raw
  `SlotCompleted`, both with and without a baseline. That status means all
  shreds received, not execution finished. Replace ADR-080's raw Completed
  prewarm witness with the full-account stream's generation-labelled
  `SlotProcessed` execution fence. Ignore raw SlotCompleted for installation,
  compaction and readiness. Continue rejecting any writes behind the actual
  execution fence; do not add a timing guess or accept a late write silently.
  [Agave v2.2.1 interface](https://github.com/anza-xyz/agave/blob/v2.2.1/geyser-plugin-interface/src/geyser_plugin_interface.rs)
  defines these distinct statuses. No primary-stream recovery change is part
  of this repair; its existing fence semantics require a separate review.
- Regression evidence must include a target cohort completing while unrelated
  membership continues changing on one Subscribe, removed/re-added witness
  invalidation, bounded retention/pin priority and existing reconnect recovery.
  Loopback success is not real-provider hot-hit acceptance. Shred remains under
  ADR-077/080's separate prior-target cohort boundary.

## ADR-082: Join warmed account families to executed-event preparation

- Status: accepted repair, 2026-11-02; real-source acceptance is recorded
  separately in `work-status.md`.
- Enabled executed-event RPC fallback/retry clauses are superseded by ADR-085;
  other accepted boundaries below retain their stated scope.

- The first stable ten-minute run had READY scopes but no successful local
  preparation. READY is scoped, not a global promise for any new event. Do not
  accept an initial-key-only recipe as a ready execution cohort. Share certified
  account bytes across compatible scopes in the same mint/Pump family, bounded
  to one 100-key immutable view. Preserve request-time pool selection and checks.
- Preserve dependencies when only selection metadata changes; revoke readiness
  when the actual Pair membership changes. Missing local dependencies schedule
  bounded background repair, never appear as known absence or trigger an
  unbounded speculative fetch. Record every local validation failure's category.
- A complete healthy READY cohort may briefly await the full-account stream's
  execution fence after the transaction stream delivers an event. Bound the
  asynchronous wait to 500 ms and the existing activation-age budget. Never wait
  for cold state, hold the RPC semaphore, extend event TTL, weaken account proof
  or introduce this executed-state behavior into Shred predictions. On timeout
  or invalidation, retain existing fail-closed fallback/publication checks.
- Retain recently pending/active scopes against ordinary hints for the existing
  bounded idle interval, independent of Feed delivery. This is cache retention
  only; it cannot activate/replay a discarded event or override new-pool gates.
- Regression must cover cross-scope reuse, transaction-before-account timing
  with RPC stuck at the earlier slot, timeout/epoch-loss closure, metadata versus
  membership changes and retention priority. No shared schema, Program, amount,
  fee, strategy, main source recovery or transport lifecycle change.

## ADR-083: Separate prewarm retention and admit complete cohorts within account budgets

- Status: accepted, 2026-11-02, operator-approved development and read-only gate.
- Enabled executed-event RPC fallback/retry clauses are superseded by ADR-085;
  other accepted boundaries below retain their stated scope.

- Increase the default scope ceiling to 64, retaining 512 deduplicated account
  keys, 64 MiB stored payloads, one background RPC in flight and existing request
  pacing. The scope ceiling is not a promise that all scopes fit or reach READY.
- Split ADR-081/082's shared idle parameter: READY has no default idle expiry
  but retains capacity eviction; unpinned unready/recovery work has a finite
  preparation deadline; recent-event protection is separately finite. READY
  loss starts recovery timing anew without extending event deadlines. Repeated
  activity/errors cannot indefinitely renew an unfinished preparation deadline.
  Preserve explicit finite legacy configuration as a documented fallback; only
  the new READY timer supports zero. No actual private configuration migration.
- Replace whole-plan over-budget rejection with deterministic complete-cohort
  admission: pins, recent events, admitted preparation residence, then ordinary
  recent use. Keep existing protected cohorts before new same-tier demands.
  Deduplicate actual keys, defer sets that do not fit and continue fitting other
  sets. Dependency growth may release lower-priority sets. Never truncate state,
  relabel budget admission as READY or lose proof for unrelated retained keys.
- Polling RPC is for missing baselines, not an intact baseline awaiting consumed
  execution progress. Preserve generation, epoch, age, event and main-head gates.
- Prefer a complete single certified view before combining relevant same-family
  sources; unrelated sibling scopes cannot exhaust a small request's key budget.
- Regression must cover 64 shared scopes, 512-key pressure with smaller tasks
  progressing, dependency growth, protected retention, timeout/recovery timing,
  explicit legacy migration and an ahead-of-stream baseline without RPC polling.
  Defaults do not authorize sending, full-market hydration, new subscriptions per
  membership change, strategy/fee/amount edits or Shred prediction-bank reuse.

## ADR-084: Preserve established prewarm cohorts and attribute event fallback

- Status: accepted, 2026-11-02, operator requested diagnosis and minimal repair.
- Enabled executed-event RPC fallback/retry clauses are superseded by ADR-085;
  other accepted boundaries below retain their stated scope.

- ADR-083's ordinary preparation residence could outrank an older READY cohort
  at the account boundary. Regression reproduces this loss. Within unchanged
  budgets, pins and recent events still lead; already admitted established
  cohorts precede cold preparation residence. A previously successful cohort
  recovering dependencies retains this priority only within its existing finite
  unready lifetime. Current higher-priority work can still evict it.
- At the scope boundary, release unfinished ordinary scopes before established
  ones within the existing protection rules. LRU remains the final tie-breaker;
  the finite scope ceiling, deadlines and the ability to admit new work remain.
  If cold minimum residence leaves only established victims, defer a new ordinary
  hint instead of sacrificing established state. Current pins can still preempt;
  an entirely established set still permits capacity LRU replacement.
  Priority is resource placement, never permission to use an invalid view.
- Replace the ambiguous unavailable-dependencies diagnostic with typed miss
  reasons and exact-scope snapshots. Record each preparation attempt's existing
  public Trigger identity so retries can be counted per event. No new Monitor
  or Feed schema; no account addresses, endpoints, raw errors or private policy.
- Keep at most 256 diagnostic retirement records; eviction from this history
  means unknown history, never proof of a first-ever scope. Current-instance
  preparation history cannot prove readiness before an earlier eviction.
- Distinguish subscription installation, missing baseline, baseline ahead of
  consumed progress, failed validation, candidate coverage and event/head fences.
  Periodic last-failure counts describe retained scopes, not individual events.
  Historical logs without per-attempt identity cannot gain exact attribution.
- The actual-worker 64-scope regression also exposed staged baseline starvation:
  unattempted unrelated cohorts always preceded a successful cohort's discovered
  dependencies. Within pin/recent/established priority, continue a successfully
  baselined finite cohort before opening cold first reads, then use least recent
  attempt order. Failed first reads earn no continuation priority; retry delays,
  deadlines, one RPC in flight and minimum start spacing remain unchanged.
  Connection loss and account eviction clear that scheduling hint. It is not
  evidence of complete state or permission to publish.
- All original event age, execution fences, immutable views, new-pool gates,
  RPC retry/expiration, filter pacing and stream lifetimes remain in force.
  Verify regression before another fixed read-only observation; no sending.

## ADR-085: Local-only executed preparation and permanent cold-event skip

- Status: accepted, 2026-11-02, operator explicitly selected skipping the current
  cold event and repairing in the background for later independent events.
- Supersedes only the enabled executed-event RPC fallback/retry clauses in
  ADR-080 through ADR-084. Prewarm-disabled compatibility retains ordinary RPC.
  Snapshot, background baselines/recovery, source-health probes, Executor and
  Monitor RPC responsibilities remain. This is not an entirely RPC-free system.
- A complete coherent immutable account view runs the existing Materializer,
  even if its retained recipe has never passed background validation. Success
  and known failure are evaluated locally on current bytes. Never substitute a
  cached historical error, cached route choice or incomplete liquidity evidence.
- Unknown, stale, missing dependency, budget/installation gap, disconnect or
  invalid proof skips only the associated event ID. Do not retry that same
  event after asynchronous repair, add a token blacklist/cooldown, revoke
  broadcast transactions or interrupt/extend an active context lease. A later
  independent event can qualify normally. Existing dedup remains in force.
- Each required key must have acquired its initial baseline before the actual
  signal receipt instant in its uninterrupted retained epoch. Re-addition or
  repair clears the witness; refresh/compaction preserves it. This prevents a
  cold event waiting in a queue from indirectly depending on later baseline RPC.
- Already baselined state may retain the existing bounded FIFO catchup to the
  event slot, never extending activation age. Current epoch/context/age proof is
  rechecked for positive AND negative asynchronous results before consumption.
  Missing dependency hints schedule background work only for future events.
- Preserve one stable primary and one stable full-account stream, bounded
  filter updates, cohorts, baseline spacing, resource budgets, maturity gates,
  execution fences and all original Materializer coverage/relationship checks.
  No ABI/Feed/Monitor schema, fee, amount, TPS, concurrency or strategy change.
- Predicted Shred materialization retains its separate real pre-target RPC path;
  executed fallback follows the local-only rule when enabled. No historical
  compacting-cache bank or real Shred acceptance is claimed. Verify offline
  regression before a fixed Yellowstone-only read-only observation; no sending.
- Monitor rejection labels use the existing lowercase/digit/hyphen contract;
  validate new failure labels against that contract. Debug enum formatting alone
  cannot be used as a normalized label. No schema change or historical DB rewrite.

## ADR-086: Executor background wallet proofs and bounded ATA ownership

- Status: accepted, 2026-11-03. Operator approved implementation and selected
  read-only acceptance first. Real account operations and funding budgets are
  not authorized by this decision.
- Supersedes only Trigger-driven account preparation for the opt-in
  `EXECUTOR_ACCOUNT_PREWARM_ENABLED` material-event path. Disabled compatibility
  retains ADR-054 behavior. Searcher local-only materialization (ADR-085),
  source/blockhash guards and Sender scheduling remain unchanged.
- Searcher publishes a separate schema-1 latest-full-state preparation directory
  on the existing local tonic server. Bounded retained scope/mint membership is
  separate from known token-program/cashback hints; missing metadata and lost
  authority never imply deletion. No additional external Yellowstone stream.
  Existing Candidate v4, Trigger v3 and Monitor v5 are unchanged; deploy all
  binaries from the same source.
- Executor owns batched, rate-limited wallet reads, finite local certificates,
  background control operations and a network/signer journal. Trigger admission,
  construction and submission do not wait for account RPC, disk writes or ATA
  confirmation. Preserve actual first ingress and continuous readiness evidence;
  a cold event stays skipped even after background recovery or duplicate delivery.
- Local permits cover queue, readiness channel, Active/Pending and submitting
  work. Submission records a conservative account blockheight watermark before
  initial polling. Draining and acquisition exclude each other; removal alone
  never closes an account still referenced or possibly usable by submitted work.
- Creation and closing default independently off. Enabling either requires the
  existing ATA acknowledgement plus explicit durable fee/creation/rent budgets
  as applicable. Keep 50 target slots, rolling 24-hour creation accounting,
  a monotonic operator budget epoch and restart-preserved Smoke creation counts.
  Unknown operations reserve their slot and funds; never blindly retry/refund.
- Only confirmed-created managed accounts with zero balance, no references,
  idle grace and safe drain evidence may close. External/shared and unproven
  legacy accounts are protected. Persist protection before exposing readiness;
  recovered protected records require the durable expiry barrier below;records
  without historical bounds stay held. Journal and immutable control
  receipts separate rent/maintenance fees from arbitrage financial results.
- Same-wallet ownership is exclusive within a shared temporary filesystem
  namespace on one host;cross-PrivateTmp/container ownership is not covered. Stale ownership locks fail
  closed; no blind lock removal or multi-host ownership claim. Finite local
  proofs are invalidated when their actor exits. Smoke separates bounded startup
  from its trading window; all account tasks stop before final reporting.
- Before exposing a send-capable proof, the background actor durably reserves
  an upper last-valid-blockheight bound (latest observed validity plus512 block
  heights). The send loop only compares its cached blockhash to that bound;
  exceeding it skips the tick until a background extension,without hot-path RPC
  or disk I/O. Shutdown atomically revokes control permission before aborting
  tasks. A restarted actor may release its prior crash hold only after finalized
  height strictly exceeds the recovered durable bound. Current-process permits,
  expiry watermarks,ownership,zero balance and idle grace still apply. Never
  infer an old bound from a fresh blockhash when historical evidence is absent.
- Yellowstone is the current acceptance priority. No Program/ABI/IDL,
  dependency pin, strategy, amount, fee, TPS or concurrency change. Real Shred,
  account fund lifecycles and crash-hold release require their own evidence.

## ADR-087: Isolated official Entry wire decoding and native Rust 1.89 baseline

- Status: accepted, 2026-11-09; operator authorizes necessary native toolchain
  adjustment and staged development/read-only acceptance, not trading.
- Updates ADR-077's decoder/build portion only. First native shadow observation
  demonstrated mixed legacy/v0/v1 batches and zero-padded payloads at the pinned
  proxy. Rejecting these entire batches loses supported legacy/v0 transactions.
- Use exact official transaction4.3.0/message4.6.0/wincode0.6.2 codecs inside the
  wire adapter, without ledger/runtime/RocksDB. Decode known v1 completely and
  skip it. Convert only consumed legacy/v0 bytes to unchanged 2.x business types.
  Unknown formats, malformed content and budget exhaustion reject atomically;
  do not guess version lengths, scan for boundaries or emit partial results.
- The v1 business skip is superseded by ADR-093; the official codec isolation,
  bounds and atomic wire acceptance rules remain in force.
- Validate all declared content before allowing all-zero trailing padding within
  the raw limit. Preserve raw2MiB, Entry4096 and transaction4096 caps; retain
  legacy/v0 1232 bytes, apply official v1 4096 bytes and64KiB sequence allocation
  limits. One cumulative reader covers each complete transaction.
- Official dependencies require Rust1.89.0. An isolated dual-SDK probe compiled
  on that version before updating the project pin and manifest minimum1.89.
  Preserve the prior global default, the proxy's independent1.97.1 selection,
  existing business dependency versions, Program ABI and protocol IDLs.
- Monitor v5 gains optional `shred_counters.wire` JSON counters. Old records
  without it remain Unknown; existing readers ignore the additive field. No DB
  rewrite, schema bump or Trigger change. Upgrade all three binaries together.
  Version counts describe complete accepted batches, before business age/dedup/
  intent filtering; old `transactions` remains traversed supported transactions.
- No change to prior-slot baseline proof, authoritative Yellowstone state,
  business eligibility, fees, amount, rate or Executor behavior. Wire acceptance
  does not establish prediction parity, real lead or permission for early sends.

## Decision update rule

When a decision changes, do not silently rewrite its history. Mark the old ADR
as superseded, add the replacement decision, update the executor pin if needed,
and add regression evidence. Do not record private strategy parameters in ADRs.


## ADR-088: Share complete account ingestion and seal bounded pre-target views

- Status: accepted implementation, 2026-11-10; real-provider verification tracked
  separately in work-status.md. Operator approved local-only Shred prewarm design.
- The real matched sample lost its receipt lead while awaiting a cohort refresh.
  Shred prediction now consumes already sealed, immutable prior-slot views from
  the existing full-account plane. A dirty/current write advances later versions,
  not a synchronous RPC refresh of the prediction's state. A cold event skips;
  background baseline/ALT repair only prepares later independent events.
- Supersedes ADR-077/080/085's RPC-only Shred state/preparation source clauses.
  Their strict prior-slot, Unknown, epoch/freshness, supported-call, executed
  fallback, dedup, failed-target and Program authority boundaries remain.
  ADR-085 executed preparation keeps its independent post-event context fence.
- Preserve both original streams and primary recovery; use retained-sink filter
  updates. Extra pricing cohorts use remaining account capacity after original
  execution admission. Latest execution views and prior-slot views have separate
  proofs; compaction cannot overwrite sealed versions or fabricate write slots.
- Require prewarm explicitly in Shred modes. At most4 slot views, the unchanged
  Shred account-version budget and shared conservative prewarm byte limit. History
  yields before execution-state repair under byte pressure. Optional dependencies
  remain bounded per retained scope/pool; no full-universe hydrate/speculative bank.
- Estimation and predicted materialization have local readers only. The original
  Entry ingress bounds both historical sealing and ALT acquisition. No waiting
  for target-slot RPC/progress, no cold-event rescue, no latest-view substitution.
- No new dependency/toolchain, shared wire/schema, ABI/IDL, amount/fee/Sender or
  strategy change. V1 business parsing is a separate unimplemented support gate.
- See shred-history-prewarm.md for exact bounds and acceptance. A single identity
  match is not numerical parity or a demonstrated actionable early advantage.

## ADR-089: Slot-coalesced full-account writes and isolated cold-key repair

Date: 2026-11-11. Status: accepted implementation; targeted regressions and partial
real-provider observations passed; major prediction/client acceptance OPEN.

The first send-disabled Early diagnosis after ADR-088 observed six full prewarm
epoch resets classified VersionCapacity. The prior bound kept128 payloads per
account, so both many writes within one slot and a cold account awaiting its first
baseline could invalidate otherwise established routes. The logs did not retain
which of those two cases caused each reset; do not invent a causal split.

- Consumers certify slot-end state with the existing SlotProcessed FIFO fence,
  not arbitrary intra-slot execution order. Keep only the highest write-version
  payload for each account/slot, at most128 unconsumed slots per account. Preserve
  up to4096 SHA-256 write-identity fingerprints per account to detect conflicting
  same-slot/version updates even after older payloads coalesce. Older out-of-order
  versions cannot replace a newer payload; deletion identities remain explicit.
- Fingerprint identities charge48 bytes each to SEARCHER_PREWARM_MAX_BYTES;
  allocator/map overhead remains outside this accounting and it is not an RSS cap.
  Consume fingerprints with their slot or confirmed RPC baseline. No account,
  route, history-reference or configured byte-budget expansion.
- An account without a baseline cannot have authorized any local view. On its
  write pressure, discard only its uncertified writes and require the next RPC
  baseline to cover the maximum of ALL discarded slots, including future writes
  relative to the incoming update. An older in-flight snapshot must reject. The
  account stays unknown until baseline acquisition AND FIFO coverage; acquisition
  after event receipt still cannot rescue that event. Preserve other keys' epoch,
  baselines and historical witnesses.
- Under byte pressure evict historical views first, then discard unknown-key
  writes using the same mandatory baseline floor, before resetting established
  state. Established-account slot/fingerprint exhaustion, late/conflicting writes
  and irreducible byte pressure retain the original fail-closed epoch repair.
- Fixed scope pricing seeds and replaceable per-pool dynamic hints are independent
  bounded sets; neither removes the other. Complete union admission and execution
  priority from ADR-088 remain unchanged.
- Optional diagnostics also join supported non-material estimates with successful
  executed observations by signature/slot/pool. Fixed8192 records/5s/128 exports,
  nonblocking locks/exports and explicit loss counters. No extra RPC, eligibility,
  Trigger, schema or spending change. Estimate-ready lead is not Trigger readiness
  or landing time; unmatched/unknown numeric evidence remains Unknown. Real major
  predictions and full client acceptance remain separate gates.

Supersedes only the payload-retention/cold-pressure implementation of ADR-080/088;
does not relax their continuity, baseline, ingress, freshness or prior-slot proofs.

The renewed fixed-window Shadow observed same-slot coalescing without another
VersionCapacity reset and invalidated/recovered proofs across a real full-account
transport gap. Ordinary supported estimate comparisons were obtained; none was
material. These bounded observations do not prove zero future resets, cold-repair
coverage under every load, or major prediction→Trigger→client readiness. Exact
run boundaries, exclusions and evidence are retained in work-status.md.

## ADR-090: Preserve retained priority for pricing admission and original miss evidence

Date:2026-11-11. Status: accepted implementation; bounded provider survey separate.

ADR-088 gives execution cohorts first claim on account capacity. Keep that rule,
then admit whole extra pricing cohorts in the same retained-scope priority order
used by execution admission. Address ordering must not allocate the remaining
budget ahead of already protected scopes. No new ranking, eligibility, budget
default, global hydration or automatic eviction of wallet ownership is introduced.

Diagnose prediction misses under the original nonblocking state guard. Bounded
public-key evidence may describe an eligible historical view and current gaps;
never infer an old missing-key set from a later repaired bank. Preserve first
failure in best-effort material-event traces and independent atomic totals.
Unavailable/expired diagnostic context remains Unknown. No RPC, awaited lock,
event retry or change to strict pre-slot/pre-ingress proofs is permitted.

Expose deduplicated execution/combined subscription demand separately from
historical account-reference demand. Per-run resource experiments may size both
within explicit bounds without changing defaults. Four-slot history, byte bounds,
execution-first admission and epoch recovery remain independent safeguards.
Evidence and limitations:shred-cohort-wallet-repair-2026-11-11.md.

## ADR-091: Evidence-backed omitted tail for old Pump exact-quote buys

Date:2026-11-11. Status:accepted bounded implementation after operator-authorized
fixed-deployment/same-bank local execution. See pump-legacy24-svm-2026-11-11.md
for exact deployment slot,code hash,snapshot,local overrides and limitations.

The public IDL's one-bool wrapper alone did not establish omission semantics.
Loaded actual Pump bytecode and dependent programs execute saved old exact-quote
instructions with24bytes identically to explicit25-byte false in eight paired
tests:post-account bytes,events and simulated fees agree. No historical universal
compatibility or full pool-mode claim follows from this current controlled state.

Accept exactly24or25bytes only for old `buy_exact_quote_in`;validate the explicit
Boolean0/1 when present. Preserve original bytes and complete u64 arguments;the
flag does not become a quote input. Retain old `buy`25bytes and other layouts.
Do not accept arbitrary tails just because the captured Program tolerates one
extra-zero form. Existing state/extension/relationship/coverage/age/profit guards,
CPI/multi-Swap/v1/v2 exclusions and local-only prediction proofs remain unchanged.

This is an empirically identified existing deployment encoding,not a new official
IDL definition. Preserve protocol/Executor pins,Program and SDK/toolchain baselines.
The isolated engine is test tooling only. No new RPC on event paths,spending,
real send,fees,amounts,concurrency or strategy change. Numeric/major/client/live
acceptance still require their own evidence;this ADR does not authorize Smoke.

## ADR-092: Explicit wallet catalog headroom for additional Smoke accounts

Date:2026-11-11. Status:accepted for the operator-authorized bounded live trial.

The operator explicitly authorized up to30new target ATAs excluding existing
accounts. The current journal retains50records;the previous configurable maximum
of50would defer new targets despite the independent Smoke creation allowance.
Permit an explicit directory capacity up to80 while retaining default50. Set80
only for this run;this counts all ownership descriptors and is not30guaranteed
creations. Preserve journal records,ownership proofs,finite readiness,rolling24h
creation counts,cumulative maintenance fees,rent reservations and the independent
Smoke30 limit. A fresh monotonic run epoch resets only the per-run creation count.
No record deletion,automatic closure,spending permission or send follows from
capacity alone. Existing separate mutation/budget/acknowledgement guards apply.

The operator also explicitly elected a10-minute exploratory shred-early live
Smoke despite the remaining real major-prediction/client acceptance gap. Record
that gap unchanged;this changes the authorized test stage,not its evidence or
the fail-closed runtime checks. Executor remains an operator manual launch.

The [completed trial](shred-early-live-2026-11-11.md) retained80catalog descriptors,
confirmed17newATAs within20creation reservations and performed no closures.
Exact-manifest results are complete;the one matched major prediction produced
no predicted Trigger. Live execution success does not supersede that remaining
prediction-activation acceptance limitation or authorize another live run.

## ADR-093: Read-only v1 transaction view for the existing Shred prediction subset

- Status: accepted implementation, 2026-11-12; operator authorized development
  and staged acceptance. Actual checks and provider evidence are in work-status.md.
- Supersedes ADR-087/088's v1 business exclusion only. The completed trial's
  five v1 Burst targets were skipped before estimation; this is a coverage gap,
  not evidence of estimator arithmetic failure. Message v1 and Pump instruction
  `_v2` are independent versions; protocol-v2/state expansion remains deferred.
- Reuse the pinned official transaction/message/wincode codec. Keep modern SDK
  types inside wire.rs. Export a separate owned read-only v1 view, retaining
  original signatures, account/instruction order, data, official writability,
  sanitization result and inline budget/lifetime metadata. Never forge an older
  envelope or sign/serialize that view. Original Legacy/v0 business types and
  ALT validation remain unchanged; v1 has no ALT reads.
- Extract only the same supported direct single Swap. Unknown programs, CPI,
  multiple Swaps, invalid headers/indices/configuration, dependency writes,
  unsupported protocol instructions or Token extensions cannot authorize an
  estimate. An estimate is not proof of transaction success or profitability;
  inline budget/lifetime metadata does not turn the predictor into a local SVM.
- Preserve local-only immutable pre-target history, original-ingress proof,
  bounded queues/cache/decoding, executed fallback, cross-source deduplication,
  failure cancellation and all route/wallet/publication checks. No event-time
  RPC, new subscription, Program/IDL/ABI, dependency/toolchain or Sender change.
- Keep Monitor v5/Trigger v3 fields unchanged. Wire v1 totals remain all decoded
  messages; historical skipped-v1 remains readable, with zero wire skips in this
  implementation. Business rejects retain their actual parser stages and message
  version. Traversed transaction totals now include v1; do not compare old totals
  as if the supported-version scope were identical.
- Extend bounded observational diagnostics to route admission, pending selection,
  executed replacement, local rejection, publication and no-subscriber outcome.
  These diagnostics cannot change scheduling, rescue cold events or activate a
  Burst; absent/contended traces remain Unknown. Shadow deliberately cannot
  publish predictions, so absence of predicted Triggers is expected there.
- Verify mixed versions, padding/truncation/budgets, original identity/permissions,
  Pump/Meteora direct extraction, CPI/multi-Swap rejection, local-history estimate
  with no event RPC, and existing dedup/scheduler/Monitor regressions. Follow with
  bounded real Shadow version coverage/parity/resource observation. Neither
  generated acceptance nor a historical profitable fallback closes the real
  predicted-major→Trigger→client gate or grants live-send permission.

## ADR-094: Typed Entry amount intents with bounded known-router attribution

Date:2026-11-12. Status:accepted implementation scope; verification status is in
work-status.md. Operator reviewed the plan and explicitly accepted local nominal
Token valuation, executed movement fallback, same-event known-below suppression
in Early, and no amount/cross-kind preemption.

Entry admission now measures a declared/locally valued nominal trade, rather than
requiring a complete impact estimate. This does not establish target success,
full fill, realized output or arbitrage profitability. Yellowstone-only retains
its existing successful-event movement behavior. Shadow observes Entry amounts
without activating them or changing executed admission. Early can activate a
qualified Entry amount intent; unsupported/cold evidence retains the old executed
movement fallback. A qualified below-threshold decision already processed before
execution blocks that exact signature+pool+slot fallback in Early only. Never
retroactively cancel an executed admission or blacklist a token. The bounded
negative ledger retires ambiguous old slots under capacity overflow, fails closed
for those slots and clears with the source epoch; later independent events remain
eligible. Eviction is observable, not a fabricated negative valuation.

Keep reason independent of evidence: PriceMovement has positive measured bps;
LargeTradeIntent has an explicit valuation basis and no price-movement value.
Use checked integer lamports, inclusive comparison and conservative floor for
local Token mark valuations. Exact-base output is valued as output quantity;
maximum spend/minimum output are not actual inputs. State, mint/vault relations,
Token extension, strictly-prior slot, pre-ingress acquisition, epoch and age
checks remain mandatory. Pool-state compatibility is not expanded by observing
a newer router instruction.

The same existing full-account stream maintains minimal valuation cohorts.
Pump seeds need pool/mints/vaults, not a full target fee/quote cohort. DLMM Token
inputs additionally read just the active price Bin from the identical sealed
version, without a fill traversal. A missing price key can hint background repair
for later events, never rescue the current event with RPC/newer state. Our own
execution route still undergoes all existing structural/liquidity/Bin checks.
A qualified Entry enqueue requests bounded local preparation immediately instead
of waiting for the periodic scan tick; source/readiness checks still gate it.

Router acceptance is format-specific, not Program allowlisting. Pin the public
on-chain Jupiter IDL and official dex-interface schema together with the adapter.
Initially admit only proven/supported single-hop, unsplit exact-input route_v2
shapes with attributable fees and account relationships. Unknown enums, ledger,
ExactOut, multi-hop/multi-Swap, unaccounted platform fees and custom programs stay
unsupported. Pump V4 router forwarding only supplies nominal input/identity;
it does not enable direct Pump instruction-v2 decoding or impact simulation.
The on-chain IDL pin proves schema identity, not a deployed executable hash.

Trigger schema4 rejects mixed peers; upgrade Searcher and Executor together.
Monitor schema6 adds nullable reason/amount/receive-vs-ready lead fields, keeps
historical unknowns null and migrates SQLite additively. Existing predicted stage
labels describe pre-execution evidence; reason distinguishes amount from impact.
Amount pending work compares nominal amounts, movement work retains its bps rule;
use a total kind ordering for mixed pending work. Amount and mixed-kind work do
not preempt Active; old movement-to-movement preemption and same-token context
refresh deadlines remain unchanged. One Active/one Pending, cross-source dedup,
known-target-failure unsent cancellation, wallet readiness and send protections
remain intact. No Program/ABI, transaction construction, fees, spending budget,
Sender, concurrency or dependency/toolchain change follows from this ADR.

Verify parser/valuation/schema/dedup/scheduler plus old Yellowstone regressions,
then bounded real Shadow and an independently no-send/no-ATA client observation.
Historical routed captures do not supply prior account state or positive live
activation evidence. Any real Smoke requires separate exact authorization.

## ADR-095: Explicit plaintext Sender permission restricted to official AMS

2026-11-13 naming update:the operator requested only renaming the opt-in to
`HELIUS_SENDER_ALLOW_REGIONAL_HTTP` and synchronizing comments. The former
`HELIUS_SENDER_ALLOW_AMS_HTTP` name is retired without an alias. Current origin
permissions stay AMS-only;the regional name alone grants no additional hosts.

Date:2026-11-12. Status:accepted minimal implementation scope. The operator
explicitly accepted transmitting the API key and signed transaction over official
AMS HTTP and authorized development/offline tests,not another real-send run.
This supersedes ADR-069's unconditional HTTPS requirement only for that origin.

Keep existing HTTPS validation as the default. The optional strict bool
`HELIUS_SENDER_ALLOW_REGIONAL_HTTP` defaults false when unset; empty/invalid values
fail Sender configuration. With it true,add only HTTP origin
`ams-sender.helius-rpc.com:80` and retain exact `/fast`,nonempty single API key,
single `swqos_only=true`,no userinfo/fragment,tip/priority fee and cadence guards.
Other plaintext origins,including global/FRA,and nondefault ports stay rejected.
Ordinary RPC ignores the opt-in. The original public parser stays HTTPS-only;
the runtime explicitly invokes the policy-aware parser. No URL rewrite,
automatic downgrade,redirect,retry or fanout follows from accepting plaintext.

Retain the persistent client and credential-free same-origin5s `/ping` warmer.
Read/control RPC,simulation,ATA permissions,budgets,real-send acknowledgments,
Program/ABI,Trigger/Monitor schemas,amounts,fees and concurrency are unchanged.
Private configuration must be changed by the operator;never inspect/copy the
real key or wallet as part of compatibility verification.

Rationale:official Helius backend guidance lists regional HTTP,and read-only
small-sample probes from this AMS host found a faster local `/ping` response.
This is evidence for an endpoint experiment,not proof of faster authenticated
`/fast`,ACK-to-Leader propagation or same-slot landing. Do not broaden to every
regional HTTP endpoint or silently drop authentication to evade plaintext risk.
Test default rejection,explicit admission,origin/path/port/query attacks,
redacted errors,unchanged HTTPS/fee guards and loopback redirect non-forwarding.
Actual regional authenticated/live acceptance requires separate authorization.


## ADR-096: Entry predicted pool movement with an inherited amount floor

Date:2026-11-13. Status:accepted implementation scope; exact verification is
tracked in work-status.md. Supersedes ADR-094's amount-only Entry admission,
negative amount veto of executed fallback,and amount-based pending behavior
for newly produced Entry signals. Retains wire decoding,normalization,known
router attribution,immutable prior-slot history,local-only preparation and
legacy journal readability. It does not alter the on-chain ABI or profit checks.

An optional Entry amount override and optional movement override inherit the
executed MaterialEventPolicy when absent. Explicit invalid/empty values fail
closed in Shred modes; pure Yellowstone ignores Entry-only overrides. A
qualified single-pool estimate must meet both inclusive integer gates. Use the
same protocol price definition/rounding as the executed detector. Nominal marks,
maximum budgets,market capitalization and a cross-pool gap are not substitutes
for estimated target-pool fill/price movement. All user-order constraints and
supported fee/Token semantics remain checked. No profit search or trader sizing
is added. Current-event misses never wait for RPC,new subscriptions or new views.

The existing full-account plane prepares complete fee/target coverage cohorts
within execution-first budgets. Target Bin traversal has its own finite limit;
the Program's smaller arbitrage quote window is not modified. Checked fee-free,
one-hop ExactIn router plans may project verified identities into the same pure
pool estimator;that projection is not a serialized direct instruction or proof
of whole-transaction success. Unmodelled positive-slippage output fees remain
Unknown for impact even if nominal recognition succeeds. Unknown CPI,multi-hop,
unsupported pool modes and Token extensions remain executed fallback.

Low/zero valid estimates remain observable. Amount/movement rejection and Unknown
must not veto later executed admission. Already-published cross-source events
remain deduplicated; late predictions cannot undo execution admission,and known
target failures cancel only related unsent work. Predicted PriceMovement uses
existing bps-based pending/preemption rules without changing their margins,
Active/Pending count,cadence,deadline,same-token refresh or account permissions.

Reuse Trigger4/Monitor6: predicted and executed evidence remain distinct,and
existing price/amount/parity fields describe observations. Monitor can record a
true zero-bps estimate;zero cannot become a valid execution Trigger. Fine-grained
normal rejection counters use existing bounded diagnostic exports,not fake
positive values or a new generic wire map. All3binaries are rebuilt together.
A historical amount-only mainnet result is not predicted-movement acceptance.


## ADR-097: Explicit bounded Smoke admission for sixty new target ATA attempts

Date:2026-11-13. Status:accepted for the operator-authorized20minute mainnet
Smoke. The preceding real10minute run allowed30new target ATA attempts;the
operator requests twice that allowance. Raise only the Smoke parser ceiling
from50to60;the value remains required only in Smoke mode,0is allowed,and
existing lower limits remain valid.61must reject. Default-off send/account
permissions,30000total broadcasts,3600second maximum run,80maximum wallet
directory,rolling creation/rent/maintenance budgets and ownership protections
remain independent. No directory expansion or default permission change.

The run explicitly selects1200seconds,1second/50attempt Bursts and1000ms
activation age. The operator separately confirmed a300second idle grace for
this run so safe managed-account reclamation can occur within the window;
the code default3600seconds is unchanged. Creation/closing are both explicitly
authorized for this run within the prior durable budgets. Actual closure still
requires managed provenance,zero balance/no references,drain/finality checks
and verified receipt before the slot/rent is released. No automatic legacy
ownership promotion,record deletion,current-event rescue or Program change.
The [completed run](shred-impact-live-2026-11-13.md) records14confirmed creates/
45closes with no pending operation and221reverted arbitrage broadcasts. All6
Bursts use executed fallback;new-policy predicted activation remains unverified.
Reclamation proves safe capacity release in this trial,not stable readiness:
wallet certificate-missing/expired skips and repeated zero-READY samples require
a separate renewal/control-scheduling fix. No further live run is authorized.

## ADR-098: Narrow evidenced Shred wrapper profiles with independent rollout

Date: 2026-11-14. Status: accepted development scope; remote evidence and gates
are tracked in work-status.md. Extends ADR-096's input attribution only. Existing
Yellowstone normalization, direct/older Jupiter decoding, impact arithmetic,
Trigger4/Monitor6, Executor and on-chain Program semantics remain unchanged.

Use a shared bounded instruction envelope and protocol-specific profiles for
the evidenced Pump App sell, Axiom setup + Pump sell, and compact Jupiter
route_v2 Pump buy. This is not generic CPI reconstruction. Exact opcode/length,
route flags, account ordering/aliases, canonical global/fee identities, one-hop
input attribution and supported Token/state guards must hold. Unknown branches,
fees affecting attributed input, extra business calls, split/ExactOut routes,
and auxiliary pricing writes reject to existing executed fallback. Preserve
original signature, main instruction index, receipt time and epoch. No event-time
RPC or another account subscription stream is introduced.

Neither Pump App nor Axiom had an available standard Anchor IDL at capture,
and the operator has no official SDK/source to supply. Do not invent an official
ABI. The three new `*_supported.json` files explicitly describe narrow evidence
profiles and are atomically hash-pinned in protocol-versions.lock. They record
fixed deployments/SBF hashes and input-only original transactions. Full fixed
bank images stay in private runtime evidence, outside Git. Compact pricing/log
fixtures remain in Git. Deployment acceptance must be repeated if a deployment,
account layout or route flags change; a matching Program ID alone is insufficient.
The read-only `verify_router_deployments` example checks the captured upgradeable
deployment pointers/slots before and after a bounded observation. It is not a
continuous runtime upgrade watcher or a security audit.

Controlled local execution preserves original v1 messages and uses the captured
deployed images and one atomic current account bank per target. Explicit local
payer/input funding and lowered output/reference constraints allow two input
sizes per target. These are counterfactual current-state tests, not historical
prestate replay or proof that the original transaction would succeed now. The
unchanged Yellowstone event decoder supplies the comparison. Axiom v2 effective
quote movement includes both real and virtual quote changes; physical vault
balance alone is not its comparison field. For the new Jupiter buy profile only,
normalize fee-inclusive raw input to the curve quote in BuyEvent using existing
integer fee/quote primitives. Do not change old estimator outputs or invent a
second arithmetic engine. Wrapper post-Swap conditions/whole-transaction success
remain outside the estimator's proof.

`SEARCHER_SHRED_ROUTER_EARLY_ALLOWLIST` is a default-empty, profile-specific
rollout permission. New profiles can be decoded/compared in Shadow and Early
without permission, but cannot activate predicted work. Existing paths are
unaffected. Each new profile needs same-input/state/executed evidence before
explicit enablement; enablement does not imply mainnet-send/ATA authorization.
The initial remote phase starts only Monitor and Searcher in Shadow. No lowering
thresholds, forced readiness or replaying a skipped current event to obtain a
pass. Unknown/missing coverage is reported explicitly. New compatibility cannot
promise that all six historical events would publish a Trigger: their prior-slot
cohorts, policy, route readiness and timing remain independent requirements.

### ADR-098 follow-up: finite original router evidence

2026-11-14 closeout: aggregate recognition and Material-only traces cannot
explain supported non-material/router misses, and a quote cannot be numerically
replayed without its original pricing accounts. Under the existing opt-in Shred
diagnostics flag, export only recognized new-wrapper lifecycle stages and
successful immutable protocol pricing dependencies. Keep exact signature/slot/
instruction/profile, original ingress, epoch, context/version and actual account
write slots. No trader accounts, runtime thresholds, additional RPC/stream,
awaited lock/export, state mutation or admission change. Encoding/I/O belongs to
the worker. Fixed process/profile limits: 2048 records and 512 cohorts; 16 queued
records, 32 accounts/65536 raw bytes per cohort. Queue/budget/missing/oversize
loss is explicit and cannot imply zero failures. Historical missing cohorts stay
missing; replaying executed reserves proves arithmetic at that state, not which
prior account changed. Test-only early permissions with independent no-send/
no-create/no-close flags do not enable a production rollout.


## ADR-099: Exact Axiom Pump buy branch; retain multi-hop rejection

Date:2026-11-14. Status:accepted narrow implementation scope;real provider and
client gates tracked separately. Extends ADR-098 without changing earlier
profiles,Yellowstone admission,Trigger/Monitor wire,Executor or Program ABI.

A directed audit shows three executed Triggers share one absent wallet ATA and
also use unsupported Entry inputs. Fixed-deployment public CPI identifies two
Pump App70-byte inputs as USDC/WSOL/Token multi-hop. Their outer amount is not
a direct Pump SOL input. Keep these outside the accepted one-Swap estimator;
do not guess embedded routes or use full outer notional as target-pool impact.
Supporting an isolated leg of a multi-hop transaction would need its own scope,
causal input/state proof and review;this decision does not add it.

The third input is a specifically evidenced Axiom exact-quote Pump buy. Add
`axiom-pump-buy` as an independent default-off profile,not a widening of
`axiom-pump-sell`. Validate complete setup/main sequence,amount equality,exact
parameter suffix,account count/programs/aliases and supported Token programs.
Derive the canonical fee PDA for the existing immutable six-account pricing
cohort;its omission from the compact CPI cannot remove state evidence. Reuse
existing buy math and normalize only this new profile's reported quote with
the existing curve-quote helper. Whole-wrapper postconditions/fees and successful
execution remain unproven by an Entry estimate. Unknown branches retain fallback.

The new supported spec is explicitly not an official ABI. Pin fixed deployment
and full code hashes with original v1 inputs/CPI and same-bank controlled SBF
fixtures. Four successful cases include original input/reference and smaller
amounts;local payer funding,sigverify/blockhash bypass and current-bank versus
historical-prestate limits are explicit. Expected events come from unchanged
Yellowstone decoding. No modern wire SDK type leaks outside the wire module:
a bounded fixture-only edit helper uses official V1 serialization and retains
unverifiable original signatures;never use its counterfactuals as live sends.

No event RPC,new stream,cohort relaxation,predicted state write or wallet operation
is added. Router evidence gets a fourth bounded per-profile counter slot,with
old slots unchanged and the same per-profile/queue/byte limits. Shadow
comparisons and later independent client simulation remain required;no live
send or ATA authority follows from a decoded input or default-off profile.

2026-11-14 acceptance: four controlled same-bank SBF cases and27 real new-buy
input/CPI/curve-quote/original-cohort replays pass. Full base/reserve parity is
17/27,with10 execution-prestate changes reproduced separately; do not call a
fixed-input quote match proof of identical Token output. No qualifying material
prediction in the600s Shadow,so real predicted-source client acceptance remains
open and independent early permission stays disabled. See
[branch evidence](axiom-buy-compat-2026-11-14.md) for losses and exact boundaries.

## ADR-100: Attributed parallel Pump leg and constrained Stbot preparation

Date: 2026-11-14. Status: accepted narrow repair requested against two original
Smoke targets. Extends ADR-098/099 input coverage only; does not add general
multi-hop/split execution, cross-pool quotes or change Yellowstone, Trigger,
Executor, Program ABI, pricing math, admission policy or fund permissions.

The first target uses route_v2 with two parallel same-input/same-output legs,
Pump V4 buy then DLMM SwapV2, and an input-side platform fee. Its Pump input is
independently attributable from original outer parameters. Add a strict profile
for this exact instruction/account/fee/flag shape, including the sibling's fixed
layout, mint/user/program identities and non-aliasing of selected pricing state.
Restrict the fee account to the independently captured canonical legacy-WSOL
ATA, with pinned public mint/authority/derivation proof. A nonzero rate alone
cannot establish input-fee denomination; different/output-fee accounts reject.
Use checked bounded integer allocation, never the full outer notional. Predict
only that Pump component with the existing complete prior-slot cohort. Do not
emit another Entry signal for the sibling, predict its fill, check combined
output or assert whole-plan success. Executed sibling observations keep existing
per-pool identities; no detector/dedup identity is rewritten. This explicit
parallel-leg exception does not admit the serial multi-hop cases rejected by
ADR-099. Unknown fees, flags, plan shapes or auxiliary pricing writes fail closed.

The second target is a direct outer Pump sell, preceded by a Stbot instruction
that prepares its temporary WSOL output. Permit only the evidenced opcode/data,
seed/address derivation and adjacent setup/sell/close sequence. Check identical
payer/authority/output, required writability/signing and no pricing-dependency
overlap. Do not add Stbot to the generic benign-program list. Other seeds/opcodes,
duplicate swaps and unknown programs retain executed fallback. Original direct
sell math/output remains unchanged; metadata uses a new profile for rollout.

Add independent default-off `jupiter-pump-split-buy` and `stbot-pump-sell`
permissions to the existing allowlist. Existing `jupiter-pump-v2` cannot grant the
new split permission. Shadow remains observation-only. Keep all cohort/epoch/
original-ingress/freshness checks, bounded queues and local-only event path.
Evidence counters gain two fixed profile slots with unchanged per-profile and
export budgets. No new stream, event RPC, schema version or production dependency.

The new supported-profile spec is explicitly nonofficial. Pin original v0/v1
messages, original executed CPI/log attribution, fixed deployed images and
controlled fixtures together. No historical pre-Entry pricing cohorts were
retained for these two targets. Current-bank controlled execution verifies three
Jupiter Pump components (then whole-route rollback at stale sibling coverage)
and two complete funded Stbot sells, with exact existing predictor/event-decoder
base/quote/reserve parity. Component parity is not successful whole-route replay.
Local funding, changed fixture limits/inputs and invalid counterfactual signatures
are explicit; none may enter a real-send workflow. Separate real Shadow/client
acceptance and renewed fund authorization remain necessary for live rollout.

See [two-target repair evidence](split-prep-compat-2026-11-14.md).

## ADR-101 — Bounded sell_v2, output-fee sell and isolated outer Pump input

Status: accepted for implementation 2026-11-14; real rollout acceptance is
separate. Partially supersedes the earlier instruction-v2 deferral for official
sell_v2 only. ADR-098/100's old profiles, local-only immutable state and default-off
early permissions remain in force. No generic CPI reconstruction or SVM hot path.

The latest five executed-fallback targets justify three narrow additions:
`pump-sell-v2`, `jupiter-pump-fee-sell`, `pump-isolated-buy`. The old decoder runs
first. Sell_v2 has a separately pinned official17-account/24-byte schema;
existing pool-state and executor ABI pins stay unchanged. The evidenced Jupiter
single-hop SellV4 transfers its platform fee out of WSOL output after Pump, so
the declared Token input is preserved. Only the fixed fee destination and tested
route/flag/fee bounds are accepted; other fees/accounts/structures remain Unknown.

An explicit outer Pump input may be attributed within the one evidenced adjacent
Raydium/DLMM/Pump/DLMM shape only when every other instruction cannot write any
selected pricing dependency at message level. This is account-access isolation,
not a quote of the siblings or a whole-route success claim. Complete cohort,
signer, original ingress, epoch and freshness guards still apply. Normalize the
new buy profile's curve-quote observation with the existing helper only; no old
direct/router arithmetic or output changes. Do not admit a DynamicV2 predecessor
whose unknown output determines the Pump input; executed fallback is retained.

All additions have independent default-off permissions. Allowlist input is bounded
at256bytes to accommodate9known names. Optional diagnostic counters gain3fixed
profile slots, with unchanged16export queue/2048records/512cohorts per profile and
unchanged per-record account/byte budgets. No stream, event RPC, wire version,
dependency, wallet operation, sending or Program change accompanies this adapter.

Hash-pin local evidence specs (explicitly not official IDLs), original messages,
fixed deployed SBF and controlled same-current-bank fixtures. Nine complete local
sell executions and three isolated buy components have exact existing predictor/
executed-decoder parity. Two original minimum failures are retained/excluded;
component success and locally funded current banks never become historical or
whole-route success evidence. Real provider parity, new qualifying prediction
through Trigger/client and separate renewed fund authorization remain gates.
See [sample scope and verification](shred-fallback-compat-2026-11-14.md).

## ADR-102 — Attribute one evidenced OKX split-sell Pump component

Accepted 2026-11-15 for bounded input compatibility; real early/client acceptance
is separate. Extends ADR-098/101 without changing executed ingestion, estimator
arithmetic, Trigger, wallet management, Sender or Program semantics.

Use the current `proVF4...` deployment's on-chain Anchor IDL, hash-pinned separately
from a local supported-profile specification. The old OKX Labs public source
declares another Program and a different argument layout; community decoders are
not authorities for this deployment. Pin captured SBF and account-bank provenance.

Support only one complete finite SwapTob envelope: a first-stage Token split
across three DLMM legs and one Pump sell_v2, followed by the evidenced two-candidate
WSOL/USDC dynamic branch. Attribute only the Pump first-stage weighted exact input
with checked integer floor rounding. No predecessor output, downstream JIT quote,
sibling movement, combined success or profitability is inferred. Unknown fees,
layouts, candidate types, route count/indexing, account roles or incomplete local
state fail closed. Entire-message auxiliary guards and complete selected-pricing
dependency isolation remain mandatory; shared pricing mints must be read-only.

Add independent default-off `okx-pump-split-sell` permission and one fixed optional
diagnostic slot (10 total); retain per-profile record/cohort/export bounds,256byte
allowlist limit, local immutable pre-target cohorts and original receipt rules.
No additional subscription, event RPC, production dependency or wire change.

Historical successful execution metadata is a test oracle, never Entry input.
In a current atomic bank, the original whole message and four unsigned amount/
weight variants reach a successful Pump CPI, then revert in a later DLMM branch.
Record those as five exact component comparisons and five whole-message failures,
not five successful routes. Explicit local funding/current snapshots do not prove
historical pre-Entry state. Fresh Shadow comparison and a qualifying new-profile
prediction through Trigger/client simulation remain distinct gates. No real send
or account operation is authorized by enabling the parsing profile.


ADR-102 deployment follow-up (2026-11-15): the next Smoke preflight rejected
Kipseli's changed deployment469615968. User requested revalidation before keeping
OKX enabled. Renewed atomic bank469645117 gives5exact selected Pump comparisons;
all whole messages still fail later and never invoke Kipseli. Same-bank old/new
Kipseli image controls have identical logs/error/CU, not proof of that candidate's
execution. Preserve historical fixture, add separately hashed renewed fixture,
update current evidence/lock together; retain component-only scope, write
isolation and open real-provider gates. User-authorized exploratory Smoke is
separate from compatibility acceptance. See the OKX evidence document.

## ADR-103 — DFlow input recognition with an unproven-amount boundary (2026-11-15)

Status: accepted conservative boundary; DFlow predictive compatibility NOT passed.
Extends the input evidence discipline of ADR-098/102; no replacement of existing
Yellowstone, prediction arithmetic, Trigger, Executor, Monitor or Program roles.

The current canonical on-chain DFlow IDL contains PumpFunAmmBuyV2, unlike the
older inspected community decoder. Pin this IDL separately from local evidence.
The observed8-action envelope includes upstream dynamic Bison/Pump selection,
Whirlpool, an explicit Pump budget and downstream DLMM. Current-bank original
execution fails upstream15999 and is not a successful historical replay.

Eight fixed-SBF single-action controls prove a stated budget is clamped to the
available WSOL balance, under both observed flag controls. Five ample-balance
component executions do not prove the original future amount. Its intermediate
balance depends on upstream execution outside our qualified pricing cohort.
Therefore recognize the bounded envelope and emit route-balance-dependent-input,
retaining Unknown/executed fallback. Do not add an unusable early permission,
trader-account fanout, event-time RPC, heuristic input amount or whole-route SVM.
A naive old exact-quote projection also differs in base-output rounding; leave
existing math unchanged rather than masking the difference with tolerance.

Rejected alternative: map the declared cap directly to an exact-in prediction.
It overstates impact when the source balance is lower; post-execution metadata
cannot repair pre-Entry evidence. Full upstream dependency execution or another
validated input-proof design would be a separate scope decision. Read-only
provider observation is regression evidence, never DFlow prediction acceptance.
See [DFlow evidence](dflow-shred-compat-2026-11-15.md).

## ADR-104 — Separate bounded Jupiter plan syntax, binding and impact eligibility

Date: 2026-11-15. Status: accepted implementation scope; numerical/remote gates
remain separate in work-status.md. Extends ADR-098/100 input attribution, without
replacing old supported decoders, Yellowstone interpretation, signal policy,
Trigger/Executor contracts or on-chain execution semantics.

Decode RouteV2 from the hash-pinned on-chain IDL using generated typed Rust,
not community tutorial offsets or executed CPI metadata. Production has no JSON
schema interpreter/new dependency. All211Swap variants have typed payloads;
unknown variants and malformed Boolean/option/trailing data reject. Explicit
byte/step/nested-collection budgets bound allocation. Syntax success is distinct
from a valid logical-token DAG, account binding, exact input, complete prior-slot
state, prediction and early permission. Logical input/output indices are token
registers, never transaction account indices. A target's minimal predecessor
closure cannot substitute total route input for an intermediate amount.

Bind only evidenced DEX forwarding roles using a bounded cursor, exact program/
mint/user identities and complete tail consumption. Unknown DEX/fees/extensions
remain unsupported; no plausible-pool scans, event RPC, arbitrary CPI emulation,
whole-market hydration or second full-account stream. Predict only an isolated
selected component with unchanged protocol math. New shapes must pass fixed
same-bank image/amount/rounding/isolation controls and get independent default-off
early permission; old permissions do not silently expand to arbitrary routes.
Repeated-pool or unproved predecessor output remains Unknown until a correct
bounded transient overlay/propagation model is verified. Predicted state never
mutates authoritative caches. Original signature/instruction/pool identity and
cross-source dedup remain unchanged.

The five latest Smoke originals are input-only regression evidence. Four contain
RouteV2 (serial3, serial3, parallel2, parallel3); one calls a different wrapper
with no Jupiter account. No claim that a generic RouteV2 parser can predict all
five, reconstruct historical prestate or prove whole-transaction success.

## ADR-105 — Isolated Pump App limit-order first-leg attribution

Date: 2026-11-15. Status: accepted narrow implementation; live activation/client
gates are separate. Extends ADR-098/104 only for the evidenced ExecuteLimitOrder
envelope; does not replace Yellowstone, prediction math, policy, Trigger,
Executor, on-chain ABI or final execution authority.

The supplied Burst9 is a Pump App wrapper, not top-level Jupiter. Decode its
bounded embedded RouteV2 with the existing typed parser. Accept only its exact
74-byte/86-role Token2022 sell structure: first parallel Pump and DLMM branches,
then the evidenced ZeroFi terminal block. Fixed deployment scope, exact role
cursor, canonical config/authority PDAs and ATAs, keeper signature, read-only
shared mints and full-message pricing-write isolation are required. Ordinary
Jupiter binding and all older profile permissions retain their previous behavior.

Same-bank fixed deployed Program controls recreate the closed order via its
actual public CreateLimitOrder instruction. They prove first-Pump input rounding
and reject insufficient escrow before Pump; no observed balance clamping is
accepted. The order ID/balance is not a new pricing dependency. No event RPC,
new subscription, trader-account hydration or whole-route emulation is added.
Only the Pump component is estimated with the unchanged predictor. Downstream
failure remains possible and is not suppressed or relabelled successful.

Use independent default-off `pump-app-limit-sell`; old pump-app-sell/Jupiter
permissions cannot enable it. Keep finite diagnostic budgets with a twelfth
profile slot, preserving old indices; no Trigger/Monitor schema change. The
supported-profile spec is explicitly nonofficial and hash-pinned with original
wire, public creation and controlled output evidence. No official Pump App IDL
was found at the canonical address. Broader weights/fees/sides/layouts require
separate evidence, not permissive fallback. See
[limit-order evidence](pump-app-limit-compat-2026-11-15.md).

## ADR-106 — Independent Axiom extended buy input profile

Date: 2026-11-15. Status: accepted narrow implementation; real acceptance gates
are separate. Extends ADR-099 with an independently default-off profile; old
Yellowstone, Axiom branches, prediction math, admission, Trigger, Executor and
on-chain execution ABI remain unchanged.

Burst8 uses the same router but a different exact setup/main/account envelope.
Add only the evidenced setup255, buy-tail60, Token2022 layout with fixed SOL
distribution destinations. Require matching setup/main input, exact aliases,
actual wallet signer, canonical Pump volume/global/fee/event identities,
read-only pricing mints and complete pricing dependency isolation. Do not make
unknown flags, optional accounts or arbitrary fee destinations permissive.

Fixed deployed SBF with one atomic current bank executes the unchanged original
and five unsigned amount/reference controls completely. Declared input equals
the actual Pump budget; separate router SOL distribution does not reduce it.
Reuse only the existing buy quote-observation normalization for this new profile.
Original/controlled state and executed event outputs are independent evidence,
not production decoding inputs or historical prestate. Setup254 fails before
Pump; tail0/61 changes destination allocations, so these values cannot simply
be ignored. Their broader ABI is not inferred from these controls.

`axiom-pump-extended-buy` is not implied by old buy/sell permissions. Preserve
all old audit indices and add index12 under the same finite per-profile budgets;
no contract/wire version change. No event RPC, extra stream, trader-account cache,
new dependencies or Program upgrade. See
[extended-buy evidence](axiom-extended-buy-compat-2026-11-15.md).

## ADR-107 — Standalone compact Pump exact-quote buy

Date:2026-11-16. Status:accepted bounded implementation; live profile gates are
separate. Burst7 directly invokes official buy_exact_quote_in_v2 with17accounts/
24bytes. Existing legacy direct buy and router-contained compact buy do not
cover that standalone instruction, so add only this exact-input branch after
the old decoder. Exact-base buy_v2 and multi_hop_swap remain unsupported.

Reuse the existing typed Pump projection and integer predictor, including the
already established compact-buy curve-quote observation normalization. Preserve
declared input and minimum output, actual user signer, canonical global/fee/
volume/event roles, read-only shared mints and full auxiliary pricing isolation.
Keep exactly one Pump call and existing extension/cohort/freshness guards. No
trader-state hydration, event RPC, new stream or speculative state writes.

Independent default-off pump-buy-exact-quote-v2 permission is not implied by old
direct/sell/router-buy permissions. Add only index13 to14fixed audit slots with
all previous indices and budgets retained. The256byte allowlist bound remains;
not every supported name necessarily fits together. No Trigger/Monitor schema,
Executor,Yellowstone policy or on-chain ABI change.

Capture and verify only this profile's five dependencies against the newly
observed Pump deployment; do not silently refresh older profiles' evidence pins.
An all-profile fence cannot certify mutually different historical deployment
pins. Original Legacy input and six complete current-bank SBF comparisons are
separate from historical replay, live early admission and client acceptance.
See [direct compact buy evidence](pump-direct-buy-compat-2026-11-16.md).

## ADR-108 — Separate OKX outer syntax and predecessor execution amounts

Date:2026-11-16. Status:accepted bounded syntax/dependency implementation;
upstream production quote and activation remain unimplemented/unaccepted.

The next OKX specimen has an explicit outer dynamic USDC→WSOL hop followed by
parallel Pump/Meteora buys. Decode the complete existing hash-pinned on-chain
schema in bounded generated Rust, then bind only evidenced routing/account
semantics. Represent declared input and predecessor output dependencies
separately. Do not interpret route bytes as account indices or scan CPI metadata
to construct a live plan. Historical CPI remains independent validation only.

Preserve the old171byte split-sell path. The new83role topology has no early
profile, new permission, TargetIntent or production account hydration; classify
missing upstream execution output explicitly and retain executed fallback.
No Yellowstone, Trigger, Executor, Program/ABI, fee/scheduling policy, event RPC
or stream change. Separate new evidence hashes from old deployment pins.

Fixed-image controls show selection quotes can differ from actual upstream
outputs, even with the same amount and Kipseli CPI payload. Clock expiry and
candidate execution failures also matter. Therefore selection quote, declared
budget, approximate conversion and historical execution output cannot substitute
for a version-specific upstream execution-output adapter on the qualified
immutable cohort. Final allocation floors the nonfinal Pump share and gives
DLMM the remainder; valid allocation alone is not valid upstream evidence.

Seven successful whole-message controls verify downstream allocation/Pump
numeric/DLMM movement parity conditionally on independently executed upstream
output; they do not implement its live calculation. User explicitly selected
pure Rust protocol quoting and executed fallback for incomplete upstream
adapters. Production SBF quote components/runtime dependencies are outside this
extension; the existing local SBF engine is an offline validation oracle only.
Pure Rust adapters require independently established schemas/math/context.
See [controlled evidence and open gates](okx-predecessor-2026-11-16.md).

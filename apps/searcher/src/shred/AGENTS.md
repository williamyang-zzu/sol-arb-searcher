# Entry signal adapter

Read `docs/shred-integration.md` and `docs/work-status.md` before changing this
module. The default signal source remains Yellowstone. Shadow is a comparison
mode, not permission to send; prediction cannot become an executed observation.

- Modern official wire SDK types stay inside `wire.rs`; only original legacy/v0
  bytes cross into the existing business SDK. V1 crosses as a read-only projection
  retaining official validation, original signatures, account order, instruction
  bytes, writability and budget/lifetime metadata (ADR-093). Never serialize that
  projection as a legacy/v0 transaction. Apply the same conservative direct single
  Swap support guards across all three versions. Validate all declared content before accepting
  bounded zero padding; never trim zeros or publish partial rejected batches.
- Pin the proxy protobuf and Entry serialization together. Unknown versions,
  missing ALT entries and truncated accounts are Unknown, never guessed.
- Keep UDP/FEC, wallet/signing and cross-pool profit search out of this module.
- Protocol instruction layouts/arithmetic belong in `arb-protocol-adapters`.
- Keep queues, byte counts, lookup tables, account cohorts and traversals bounded.
- Count and classify rejected prediction-command admission without awaiting,
  retrying or logging raw intent identities. Raw Entry loss remains a separate
  transport-log concern; aggregate queue_dropped is not a lossless-stream proof.
- Do not use same-slot/unattributed writes as proof of pre-target ordering, or
  mutate the authoritative account registry with predicted state.
- Keep executed ingestion/recovery independent. Losing the Entry lane must not
  reset the authoritative Replay cursor or block executed fallback.
- Test via loopback/generated fixtures without reading operator configuration.
- Real proxy compatibility and latency remain explicit remote acceptance gates.

- Monitor v5 wire diagnostics are an optional extension. Missing historical wire
  counters are Unknown, not zero. Count versions only for wholly accepted batches
  before business filtering; preserve the old traversed-transactions semantics.
  Real wire acceptance does not close prediction, queue-loss or lead-time gates.

- Optional pipeline diagnostics must remain observational and bounded. Preserve
  first ingress, signature+slot identity and atomic wire evidence. No per-all-tx
  logs, receiver-side decoding of dropped batches, diagnostic RPC/retry, awaited
  export/lock or inferred zero/missing-stage attribution. Join only public
  Material Event identities; record diagnostic eviction/contention/export loss.

- ADR-088 runtime requires prewarm and reads immutable prior-slot history only.
  The estimator has no RPC handle. ALT misses enqueue bounded background hints;
  values loaded after original Entry ingress cannot rescue that event. Predicted
  materialization must use the exact evidence version and local reader. Legacy
  RPC helper tests are not evidence that production can issue event-time RPC.
- Independent atomic state hit/miss-reason and ALT job totals remain authoritative
  when best-effort trace mutex contention drops diagnostic updates.
- Supported-estimate parity diagnostics may include non-material swaps without altering admission. Keep counterpart identity, original receipt, signed estimate-ready lead and bounded loss counters separate from material/Trigger readiness; unknown numeric evidence is not zero.

- ADR-096 Entry runtime admits complete local predicted movement AND an inherited amount floor. Keep valid low/zero observations distinct from Unknown;amount-only helpers are diagnostic,not an activation fallback. Known router
  attribution lives in protocol-adapters with pinned schemas; arbitrary CPI,
  ledger/ExactOut and unknown fees stay unsupported. ADR-100 adds only an
  explicitly attributed Pump leg of one known parallel split/fee shape, not
  arbitrary split simulation. No fake movement bps.
- Trigger v4 / Monitor v6 must be upgraded together. Rejected/Unknown Entry evidence must never veto executed movement fallback;already published events retain cross-source dedup.
- ADR-098 adds only schema-pinned wrapper input profiles. Preserve the original
  decoder first and keep new-profile early permission separate from observation.
  Empty allowlist blocks new predicted activation even in Early; it cannot block
  executed fallback or silently authorize sends/account operations. Unknown
  auxiliary writes/route flags/fees remain unsupported.

- Opt-in router evidence may export finite recognized-wrapper lifecycle records
  and exact successful immutable public pricing cohorts even without a Material
  join (ADR-098 follow-up). No trader accounts/thresholds, event RPC, awaited
  encoding/I/O or unbounded per-transaction logging. Preserve fixed per-profile
  queue/record/account/byte budgets and loss counters; absent old cohorts cannot
  be reconstructed by substituting a later state.
- ADR-101 input extensions retain independent default-off permissions and9fixed
  diagnostic profile slots. Do not bypass whole-message pricing-write guards for
  an isolated outer Pump leg. Dynamic predecessor output remains Unknown, never
  the outer gross input; no additional event-time RPC or stream is permitted.
- ADR-102 adds one default-off OKX split-sell component profile and a tenth fixed
  diagnostic slot. Use the separately pinned current on-chain IDL, not the old
  public source's deployment. Only first-stage Pump input is attributed; sibling
  pools/bins/JIT accounts cannot alias complete pricing dependencies and shared
  pricing mints must be read-only. Full-route failures stay failures even when
  a successful Pump CPI supplies numerical component evidence.

- ADR-103 recognizes a pinned DFlow envelope but rejects balance-dependent Pump
  budgets with route-balance-dependent-input. This is NOT an enabled prediction
  profile. Never substitute its declared cap or historical CPI for input proof;
  do not hydrate arbitrary trader accounts or add event RPC to bypass this gate.

- ADR-104 separates the full hash-pinned RouteV2 syntax/DAG from prediction
  eligibility. Unsupported serial/DEX plans must be classified before ALT hints;
  decoding more syntax is not permission for whole-chain account hydration.
  Only fully bound evidenced parallel shapes extend runtime admission. New
  `jupiter-pump-parallel-buy` is independently default-off (11fixed profile slots),
  never implied by old split permission. Preserve signer/read-only shared-mint/
  full-message pricing-write guards and final-branch allocation remainder.
  Serial/predecessor/repeated-pool and unknown wrapper inputs remain Unknown
  until separately proven; no signature-wide CPI/account guessing or event RPC.

- ADR-105 adds an independent default-off `pump-app-limit-sell` profile and
  twelfth fixed diagnostic slot. Keep actual keeper signature, complete outer
  envelope, read-only shared mints and pricing-write guards; do not read order
  balances or add RPC to the prediction path. Local component parity is not
  whole-order success, live predicted Trigger or client acceptance.

- ADR-106 adds independently default-off `axiom-pump-extended-buy` and a
  thirteenth audit slot, preserving previous indices/budgets. Keep actual wallet
  signer at outer role1, shared pricing mints read-only and full-message pricing
  write guards. No new RPC, stream, trader-account hydration or executable ABI.

- ADR-107 adds independently default-off pump-buy-exact-quote-v2 only for one
  direct17-account/24-byte exact-quote buy. Exact-base buy_v2 is a different
  instruction and stays unsupported. Preserve actual user signer, readonly
  shared mints, complete auxiliary pricing isolation and all old dispatch paths.
  Add audit index13/14slots without changing old indices, queues or wire schema.

- ADR-108 OKX outer-plan decoding does not add an early profile. Keep
  `route-upstream-quote-unavailable` distinct from malformed plans; selection
  quotes and historical CPI cannot supply missing live inputs. No target intent,
  new state subscription/event RPC or runtime SVM is added. Offline conditional
  Pump/DLMM parity is not upstream quote, predicted Trigger or client acceptance.

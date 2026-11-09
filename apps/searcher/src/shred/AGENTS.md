# Entry signal adapter

Read `docs/shred-integration.md` and `docs/work-status.md` before changing this
module. The default signal source remains Yellowstone. Shadow is a comparison
mode, not permission to send; prediction cannot become an executed observation.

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

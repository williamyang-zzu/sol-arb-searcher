# Wallet preparation control plane

- Trigger admission and submission read only local state and use nonblocking leases.
- Never hold a readiness-state lock during RPC, file I/O or confirmation waits.
- Preserve original Trigger ingress, continuous readiness evidence and cold-event skip.
- Directory disconnect means unknown references, never permission to close accounts.
- Creation and closing are independently disabled by default and require durable budgets.
- Unknown operations reserve ownership, slots and funds; no blind retry or early refund.
- Send-capable proofs require a durably reserved expiry bound; sends compare locally.
- Release a recovered hold only after finalized height exceeds the recovered bound,
  preserving current references/in-flight guards. Missing historical bounds stay unknown.
- Only proven managed, zero-balance, unreferenced, drained accounts may close.
- Current legacy catalogs do not prove management provenance; migrate conservatively.
- Use bounded actor state and account-level expiry watermarks, not unbounded transaction lists.
- Preserve typed local miss reasons at original Trigger ingress. Background account-prerequisite validity is not certificate publication or retroactive READY proof.
- Keep diagnostic transition state bounded by admitted records; remove it on safe descriptor eviction/confirmed closure. Admission retry counts are not distinct targets or RPC counts.
- Keep query/control RPC separate from the Sender submission interface and budget.

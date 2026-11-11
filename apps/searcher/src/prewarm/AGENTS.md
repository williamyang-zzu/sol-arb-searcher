# Bounded Yellowstone execution-state prewarm

- Keep the primary Yellowstone subscription, recovery cursor and sliced directory unchanged.
- Membership changes update the existing full-account stream; only transport failure reconnects.
- Subscribe sends and pongs are not installation acknowledgements. Require generation-labelled SlotProcessed evidence.
- SlotCompleted means all shreds received, not execution complete; it cannot install filters or certify account state.
- Full, confirmed RPC baselines plus continuous account FIFO execution progress authorize immutable local views.
- Preserve actual account write slots; context fences certify unchanged accounts, not invented writes.
- Bound accounts, routes, bytes, versions, queues and RPC work. Missing is not empty liquidity.
- READY idle retention, unfinished recovery deadlines and recent-event protection are independent.
- Admit complete deduplicated cohorts within the account budget; defer individual scopes without stalling valid filter updates.
- Account admission is not generation installation or READY. Never truncate a cohort to fit a budget.
- Within the same pin/recent protections, established account cohorts precede cold preparation residence; finite recovery deadlines still apply.
- Attribute local deferrals with typed miss reasons and bounded diagnostic history, never infer event identity from temporal proximity.
- New live discoveries cannot activate until a prior readiness boundary; never replay their first event.
- No wallet, signing, sending, new strategy, full-market hydration or automatic endpoint fallback.
- Loopback fixtures do not establish PublicNode capacity or real hot-path acceptance.

- Enabled executed-event preparation must not fall back to RPC or retry that cold event after background repair.
- Run current Materializer checks on coherent full state for positive and known negative results; historical failures are diagnostic only.
- Required keys need pre-receipt baseline acquisition in the retained epoch. Repair/re-add resets that witness.
- Revalidate epoch/context/age proof for positive and negative asynchronous results. A skip affects only its event ID, not later events or existing leases.
- ADR-088 seals bounded immutable historical views before compaction in Shred modes.
- Executed views keep their at/after-event fence; predictions require strictly-prior context sealed before original Entry ingress. Never relabel account write slots.
- Extra pricing dependencies use remaining account budget after execution admission; whole sets only. History yields before execution repair under byte pressure.
- Keep fixed scope pricing seeds separate from replaceable per-pool Entry hints; neither may erase the other's dependencies. Admit only their complete bounded union.
- Slot-end consumers may coalesce intra-slot payloads only while retaining bounded duplicate/conflict evidence. Unknown-key pressure must require a baseline covering all discarded slots, never certify a gap or reset unrelated ready keys merely for a cold backlog (ADR-089).
- Prediction and predicted materialization are local-only. No cold-event rescue, newer-view substitution or event-time RPC. Read docs/shred-history-prewarm.md.
- After execution-first admission, retain the same existing scope priority for extra pricing cohorts. Diagnose original misses under the original nonblocking guard; absent eligible context stays Unknown, never inferred from later repair (ADR-090).

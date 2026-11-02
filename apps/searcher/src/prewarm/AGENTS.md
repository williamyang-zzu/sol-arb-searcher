# Bounded Yellowstone execution-state prewarm

- Keep the primary Yellowstone subscription, recovery cursor and sliced directory unchanged.
- Membership changes update the existing full-account stream; only transport failure reconnects.
- Subscribe sends and pongs are not installation acknowledgements. Require generation-labelled SlotProcessed evidence.
- SlotCompleted means all shreds received, not execution complete; it cannot install filters or certify account state.
- Full, confirmed RPC baselines plus continuous account FIFO execution progress authorize immutable local views.
- Preserve actual account write slots; context fences certify unchanged accounts, not invented writes.
- Bound accounts, routes, bytes, versions, queues and RPC work. Missing is not empty liquidity.
- New live discoveries cannot activate until a prior readiness boundary; never replay their first event.
- No wallet, signing, sending, new strategy, full-market hydration or automatic endpoint fallback.
- Loopback fixtures do not establish PublicNode capacity or real hot-path acceptance.

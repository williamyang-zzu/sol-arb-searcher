# Monitor client instructions

## Scope

This crate is the non-blocking producer-side boundary for operational events.
It must never perform database, RPC, or socket I/O on a Searcher or Executor
hot-path task.

## Rules

- Accept only versioned `arb-contracts` monitor payloads.
- Hot-path emission must use bounded `try_send` and return immediately.
- Perform serialization, reconnect, retry, and Unix-socket I/O only on the
  dedicated background worker.
- Never carry secrets, raw RPC responses, serialized transactions, or private
  selection inputs.
- Preserve producer boot identity and monotonic sequence across reconnects so
  the Monitor can make duplicate delivery idempotent.


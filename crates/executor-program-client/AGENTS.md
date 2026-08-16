# Executor client library instructions

## Scope

This crate is the sole typed construction boundary for calls to the deployed
`sol-arb-executor` Program. It derives and orders accounts and encodes fixed-
direction and best-direction instructions. It does not choose target pools,
hold private keys, schedule attempts, or perform network I/O.

## Rules

- Treat `executor-version.lock` plus `idl/sol_arb_executor.json` as the ABI
  authority; never infer an ABI from an unpinned sibling checkout.
- Centralize all account ordering, optional/sentinel handling, discriminators,
  instruction encoding, and remaining-account validation here.
- Preserve both fixed directions and `execute_best_direction`.
- Keep WSOL amount and minimum profit as explicit integer Program arguments.
- Keep compute budget, blockhash, ALT, signing, transport, and monitoring out of
  the Program instruction model.
- Do not weaken Program-side validation or duplicate private search policy.

## Verification

Use deterministic Rust golden tests against the pinned IDL for instruction
bytes, signer/writable flags, account order, remaining Bin Arrays, legacy SPL,
supported Token-2022, cashback, and v0-message inputs. TypeScript is allowed
only as auxiliary parity against official SDK behavior.


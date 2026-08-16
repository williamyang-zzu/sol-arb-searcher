# Shared contracts instructions

## Scope

This crate contains the smallest versioned data contract needed between the
searcher, executor, and monitor processes. Types must remain usable for both
in-process channels and future cross-machine transports.

## Rules

- Keep this crate transport-, RPC-, storage-, and protocol-SDK-neutral.
- Use explicit integer base units, slots, timestamps, versions, and identifiers.
- Distinguish candidate/request identity, execution-attempt identity, and
  transaction signature.
- Design schema evolution explicitly; reject unsupported versions rather than
  silently interpreting them.
- Do not include private scoring inputs, signing secrets, RPC URLs, key paths,
  SDK account objects, or arbitrary unredacted error payloads.
- Avoid a generic catch-all context map in the initial contract.
- Adding a dependency or wire-visible field requires compatibility review.

## Verification

Add Rust round-trip and compatibility tests when serialization is introduced,
including unknown-version and checked-arithmetic cases.


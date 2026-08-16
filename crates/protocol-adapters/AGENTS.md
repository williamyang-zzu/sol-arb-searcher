# Protocol adapters instructions

## Scope

This crate decodes and validates public PumpSwap, Meteora DLMM, SPL Token, and
supported Token-2022 state for the searcher. It does not rank pools, choose
targets, sign transactions, or broadcast.

## Rules

- Use only the IDLs and versions pinned by `protocol-versions.lock`.
- Keep protocol discriminators, byte layouts, fee interpretation, bitmap/bin
  traversal, cashback fields, and token-extension checks inside this crate.
- Validate Program ownership, discriminators, mint/vault relationships, and
  source slot before producing a typed snapshot.
- Use checked integer arithmetic and protocol-accurate rounding; no floating
  point for amounts or fees.
- Preserve raw public provenance needed for parity without leaking private
  candidate policy into snapshots.
- TypeScript may verify official-SDK parity but must not become the production
  decoder or quote source of truth.

## Verification

Require deterministic Rust fixtures and parity tests for every decoder or quote
change. Any IDL update must be atomic with `protocol-versions.lock` and its
fixture review.


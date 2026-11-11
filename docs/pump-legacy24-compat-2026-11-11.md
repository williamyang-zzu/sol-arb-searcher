# PumpSwap legacy 24-byte instruction audit — 2026-11-11

Subsequent verification:the operator-authorized [fixed-deployment local execution
comparison](pump-legacy24-svm-2026-11-11.md) resolves the tested current-deployment
old exact-quote omission behavior and adds a bounded adapter repair (ADR-091).
The uncertainty recorded below remains the historical outcome of this earlier
source/parser-only audit,not the latest implementation status.

Base HEAD `27d04dffb01e935aa69689aebf3a1592d48c847e`, initially clean. The user
paused the proxy and requested compatibility verification. No proxy or application
was started. No operator configuration, signing wallet, RPC credential or wallet
journal was read. No new mainnet RPC call, simulation, account operation or send.

**Result: the observed successful 24-byte old instruction is outside the current
strict Searcher parser. Its omitted trailing-field semantics and version boundary
are not established by the checked public specifications. Production acceptance
was not relaxed.** This is distinct from Pump instruction-v2 and message-v1.

Evidence directory:

```text
/root/mev/arb-runtime/runs/pump24-compat-20261111T143736Z-76765e
```

## Saved transaction and local parser evidence

The four provider-returned transactions were fetched in the preceding round;
this round reused their original saved serialized bytes. Their recorded execution
metadata reports success. This round did not independently refetch or authenticate
their chain inclusion. They are all Legacy transactions with one direct old
PumpSwap `buy_exact_quote_in` at instruction index6 and26 instruction accounts.
The discriminator is `[198,46,21,82,180,217,232,112]`.

| Signature | Slot |
| --- | ---: |
| `2eaCPvE7sYUMTVFh2mhNRpZ1UFWcWUF2xedrTt6Rp32MT5ky37rumGtinda4dTLH6g4tdWsxv5rQ594TQg7sS1Ji` | 468152944 |
| `5XpPwMjjVBTTkyiAL9kRg7QuDxScvEddrHYqxK4WGYzErgZtX98DQ3WzgiD8jZFwohWkB2rLuUHuMA865rh1Tx5T` | 468152984 |
| `62UpUiJbkFyNdwrJpFPa6NHPrsqfErsfcFjE4NuCP3ma9W5W7zUpwXX6W5d5cLVHotUhMssMW3HgM33hjh7KqN8R` | 468153151 |
| `81ssrJssohb9c4wmRgMADN18bPsyTv5xJfC6DZRu7pnRzY8fPWGuDcjJqj2Rrp2zoAUBsW1J2AXsqUMZ3dMq5Mu` | 468153105 |

The new offline-only Rust example `pump-wire-compat-audit` decodes saved Legacy
transactions with the existing business SDK and production key resolver. It
checks the saved signature identity, sanitization, one direct Pump instruction,
known discriminator and exact input length. It does not load dotenv, network,
wallet, runtime state or operator configuration.

For each transaction, six controlled in-memory variants exercise the production
`SwapIntent::decode` and whole-transaction `extract` functions:

| Variant | Length | Protocol decode | Transaction extraction |
| --- | ---: | --- | --- |
| Original | 24 | Unsupported | Unsupported |
| Append Boolean0 | 25 | Supported | Supported |
| Append Boolean1 | 25 | Supported | Supported |
| Append invalid Boolean2 | 25 | Unsupported | Unsupported |
| Truncate the second u64 | 23 | Unsupported | Unsupported |
| Append two zero bytes | 26 | Unsupported | Unsupported |

All4×6 outcomes agree. The current extraction rejection is therefore isolated to
the trailing-field format guard in these samples; account count or an additional
transaction-extraction guard is not the immediate rejection. This does not prove
that later state, token, cohort, coverage, slippage or readiness checks would pass.

Modified messages retain their original invalid-for-modification signatures.
They are never serialized, signed or submitted. Appending0/1 is a diagnostic
counterfactual, not evidence that either value equals omission on chain.
Structured results: `parser-audit.json`. Input provenance and SHA256:
`verification.json`; original input remains in the preceding survey directory.

## Public specification and client check

The pinned `idl/pump_amm.json` hash remains
`6b5c7ec4e5ef9742fa99dc57b0d75b1031b379bba02a7e1b3c5a4cad68d77e56`.
The freshly downloaded [upstream IDL](https://github.com/pump-fun/pump-public-docs/blob/main/idl/pump_amm.json)
has SHA256 `b7d8c57a4d9c4dd0109a9ab893052352333252d4eedced10ac091d4d66cab89b`.
Both specify two u64 arguments followed by `track_volume: OptionBool`; that
defined type is a tuple struct containing one Boolean. This is not a declaration
of Borsh `Option<bool>` or an explicit permission to omit its serialized byte.
Consequently swapping to the newer IDL alone does not define the 24-byte rule.
No vendored IDL or protocol pin was changed.

The [official README](https://github.com/pump-fun/pump-public-docs#sdks) recommends
Rust client0.4.1. Its downloaded source archive checksum was checked against the
crates.io version metadata:
`7179a636f9c52b2447a39b13216b9832141a8557c958f27e66b78582b9efbe19`.
The client uses Anchor `declare_program!` against embedded IDLs; the inspected
legacy Buy helper explicitly passes `AmmOptionBool(true)`. Its embedded old
exact-quote instruction has the same three argument declarations. These client
definitions do not supply the deployed Program's custom omission/default rule.
The client package was inspected only; it was not installed, built or added as
a workspace dependency. Selected source files and checksums are archived.

[Issue57](https://github.com/pump-fun/pump-public-docs/issues/57) in the official
repository reports a similar old24-byte Buy observation and asks for exactly
this missing serialization/version contract. At inspection, the public page was
open with no displayed replies. Its body is a third-party report, **not a
maintainer specification**. Bonding-curve examples, general optional-field
conventions and SDK-generated serializers cannot fill the PumpSwap contract gap.
No issue, message or external request was submitted by this audit.

## Outcome and smallest supported next step

The evidence supports calling this an observed legacy-encoding compatibility gap
in Searcher. It does not support unconditionally treating missing bytes asfalse,
zero padding or Borsh `None`. Unknown encodings remain on executed fallback.

Before enabling predictions for this form, obtain a version-backed PumpSwap
deserializer/default definition, or establish the relevant behavior with a
reviewed controlled execution comparison against an identified deployed artifact
and identical pre-state. That comparison must distinguish24bytes from explicit
0/1, verify amounts, fees, volume effects and supported pool modes, and retain
malformed/overlong/unsupported-state rejection. It cannot be replaced by the
local counterfactual parser test above. No live funding or Program upgrade is
required merely to investigate this wire encoding.

If established, the focused implementation belongs in the protocol adapter and
Searcher extraction tests. It does not require changing our executor ABI,
submission envelope, event-time RPC policy or deferred v2/v1 business scope.
Numeric parity and real qualifying major prediction/client simulation remain
separate gates. No broader compatibility or live-Smoke readiness is claimed.

## Verification scope

Actual project-selected Rust/Cargo1.89.0. Locked/offline Release build of the new
diagnostic example, strict workspace/all-target Clippy, format/diff checks and
12 existing impact tests passed. The24 saved-input parser probes also matched
all expected outcomes. No full-workspace or external Surfpool run was performed
this round; the earlier512-test result is historical. Production parser and the
three application binaries' source behavior are unchanged; no commit/push.

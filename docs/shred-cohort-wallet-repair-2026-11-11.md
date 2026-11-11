# Shred cohort and wallet follow-up — 2026-11-11

Base HEAD `f4ce7f56ca4681fdabfcd7eba5f9e617f55f46ff`. This round repairs bounded
prediction admission and adds original-guard evidence plus a controlled client
regression. It does not authorize account operations or a real Smoke. Pump
instruction-v2, message-v1 business support and negative virtual-reserve
compatibility remain deferred. No Program, ABI, protocol pin, dependency,
toolchain, fee, amount, Sender or strategy-threshold change.

Evidence directory:

```text
/root/mev/arb-runtime/runs/shred-cohort-wallet-repair-20261111T105328Z-2c6020
```

## Prediction dependencies

The preceding ten-minute observation had one historical-dependency miss among
the supported intersection major-event candidates. Its signature was
`nDrj8SVjCChdjMSjnibkZtf8t9Efx3Ke1Y9JxLcNmXdzr8VcR6qTh7XaaQdRNEo9YRNXevayP5KYK223vWFf8gD`,
slot468089116, Pump pool `myzP6FAyDC9vN92HRXqykHdMg9fQFFZVPy4a262Uses`.
The bounded transaction audit confirms a direct, supported v0 instruction and
six required pricing accounts. The original historical account membership and
bytes were not retained, so their exact missing-key cause cannot be reconstructed.

A deterministic allocator defect was found: execution admission used retained
scope priority, but extra prediction keys consumed remaining capacity in address
order. Prediction admission now follows the same existing retention priority.
All execution cohorts retain first claim; pricing cohorts remain whole or
deferred. This is not proof that address ordering caused that historical event.

Failure diagnostics now capture the original local selection guard, rather than
reacquiring state later to infer its cause. A material-event trace can include
the selected prior context/version, requested and missing counts, at most eight
public missing keys, omitted count, current per-key gap and subscription limit.
If no eligible view remains during diagnostic collection, key evidence stays
Unknown. Atomic miss totals are independent of best-effort trace/export loss.
No RPC, lock wait, retry, newer-view substitution or cold-event rescue was added.

Periodic budget diagnostics expose deduplicated execution/combined keys,
subscribed keys, deferred pricing scopes and history reference capacity. Account
subscription capacity and historical reference capacity are separate limits:
one retained view withN accounts chargesN references; multiple views need more.
The four-slot and shared byte bounds remain independent. Defaults are unchanged.

## Wallet prerequisites and proposed account operation

`wallet-public-audit` made11 bounded read-only calls through `EXECUTOR_RPC_URL`.
It checked mainnet genesis, canonical derivations and production account
validation, then requested rent and unsigned-message fee estimates. It did not
load a signing wallet, start the wallet actor or submit an account transaction.
Current-account evidence is not historical ingress or continuous READY proof.

Public signer: `DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`.

| Target mint | Current target ATA | Disposition |
| --- | --- | --- |
| `7cin51XTpSkesiZMLJvEGNXqd5DFFqSBixcvn7Ppump` | Missing | One-account preparation proposal below |
| `nxPqZ4F7ux8Vph5NFu25rEP6Kx9Gr1U6Fmj36Rjpump` | Missing | Excluded: current Pump parser returns `InvalidVirtualReserves` |
| `2Srf6mhufzWJKZ5nniVXgwamLmDJWXPQBmddJ1MMpump` | Present and valid | Reuse; no creation proposed |

The current confirmed bank for the historical nx target is468101752. Its parser
rejection does not prove the same state or cause at historical slot468089116.

For7cin, a separate same-bank production Materializer check at468102970 passed
relationship, selected fee-input, two-BinArray coverage and output-window checks:
Pump `B7HidbATz8Ckraf9fWRx8mJKSsSQYLyurHZLTeXtbzCe`, Meteora
`6PyVrQCYJWrHj9WN7qsKRkUFT9ZpBkZhNfZ1K6CxMqHS`. This is current RPC
state, not Yellowstone continuity, a historical prediction, profit or Swap-CPI
proof. Its actual pool cashback flag is false; the wallet audit conservatively
also checked shared volume/cashback prerequisites and found them valid.

Only the following account operation is proposed, **not yet authorized**:

- Network: mainnet-beta; one canonical Token-2022 target ATA.
- Mint: `7cin51XTpSkesiZMLJvEGNXqd5DFFqSBixcvn7Ppump`.
- ATA: `FSvaJzLnBjDQrumTt4KXsNyCTgQiF1qYfq1a8eFTU6NH`.
- Account size170 bytes; quoted rent1,513,840 lamports (0.00151384SOL).
- Unsigned-message fee estimate5,000 lamports (0.000005SOL), context468099037.
- Quoted combined cost0.00151884SOL; this is an estimate, not a paid expense or
  authorization limit. Fresh account/rent/fee/ownership/budget validation is
  required before any separately authorized operation. Do not blindly retry an
  uncertain submission. Arbitrage sending and ATA closing remain disabled.

The existing public management journal has50 records:28 managed,15 unverified
legacy and7 external. A missing target is not admitted by simply creating its
account. Directory admission, safe external-descriptor replacement, complete
background checks and a fresh local certificate are still required. Do not
delete ownership records, enlarge the catalog or close accounts to force READY.
The persisted catalog's absence of a target cannot establish its exact prior
in-memory admission state.

Public account/rent/fee evidence: `wallet-current-prerequisites.json` and
`wallet-rpc-evidence.jsonl`. Current route evidence:
`wallet-route-current/route-state-result.json`. Historical/current dependency
evidence: `historical-event.jsonl`, `current-dependencies.jsonl`.

## Controlled client regression and build evidence

Actual selected Rust/Cargo1.89.0; locked/offline dependencies. The full workspace
run passed512 tests,0 failed,3 external Surfpool scenarios explicitly ignored.
Strict workspace/all-target Clippy and all three Release binaries plus diagnostic
examples passed. The subsequent diagnostic-expiry refinement reran the focused
55 prewarm tests, strict Clippy and Release builds. Final check artifacts are
retained with this run; the external Surfpool scenarios were not run here.

The new controlled regression exercises real tonic Trigger Feed/intake, original
wallet ingress and local lease, the production Burst controller, normal v0+ALT
build/sign and production RPC simulation transport. It verifies a predicted
event can traverse those seams, while a missing-ATA event remains cold after
later repair. A loopback RPC asserts only `simulateTransaction` with signature
verification enabled and recent-blockhash replacement disabled. No event-time
account query or mutation is allowed. The fixture returns a no-profit failure.

This uses controlled state and a fixture signing key. It is not a real provider,
real Program execution or the entire production main-loop/Monitor acceptance.
It cannot replace a qualifying live major prediction and normal client READY.

## Bounded provider resource survey

The prepared survey starts Monitor then Searcher only. There is no Executor,
signing-wallet load or account operation. It uses the actual restarted proxy,
`shred-early` signal policy and authoritative Yellowstone state. After source and
nonzero prewarm readiness stabilize for60 seconds, its effective window is180
seconds. Startup has a900-second deadline. The observer stops only its own
Searcher/Monitor, leaving the manually started proxy under operator control.

Per-run diagnostic overrides are1,024 subscribed accounts and4,096 historical
account references, with64 retained scopes and64MiB accounted bytes. These are
temporary bounded measurement settings, not new code defaults or an RSS cap.
They test joint resource sizing; they do not enlarge supported protocol scope.
Source startup is excluded from the effective window. With no Feed subscriber,
an unpublished Trigger is not evidence of broken IPC.

Effective window **22:12:41.870–22:15:41.958 Asia/Shanghai**,180.1 seconds;
startup began22:09:40. Monitor/Searcher stopped by22:15:42.160. No Executor was
started; no simulation, broadcast, creation or closure occurred. The manually
started proxy remains under operator control. The management journal SHA256 is
unchanged:`25a3e2c82d4dc0ba41fa2a0d367627e1f90b0c9f432b0c3bafb8e6ce7eb55f36`.

The37 observer samples show13..30 execution READY scopes,4 sampled historical
views and630..1,414 historical references. Known combined demand375..489 keys,
actual subscriptions404..496,pricing scopes absent from the plan0 at sampled
diagnostic boundaries. Accounted bytes1,734,799..3,868,106. This profile did not
hit account capacity. Demand stayed below512 in these samples, so the short run
does **not** prove that1,024 subscribed accounts are necessary; multi-view history
does require its own larger reference budget. No default was changed. Sixty-second
diagnostic snapshots cannot prove absence of shorter transient gaps/zero states.

One primary and one full-account stream disconnected nearly simultaneously at
22:13:10.528/10.549. Primary classification:`http2_transport`,gRPC`internal`,with
queues empty and replay cursor eligible. Source readiness recovered at22:13:12.167,
about1.639s after disconnect; subsequent full-account history was rebuilt. Cause
cannot be distinguished between provider and network from these normalized logs.
The full-account stream opened twice over the whole process lifetime:startup and
actual recovery. No membership-driven stream recreation was observed. The window
was not prolonged or restarted and is not a continuous-stability pass.

| Exact effective-window business evidence | Count |
| --- | ---: |
| Material Events | 34 |
| Outside current intersection | 23 |
| Searcher cold/local-unready skips | 8 |
| Searcher locally checked all-pairs-empty rejections | 3 |
| Major prediction / Trigger / client Burst | 0 / 0 / 0 |

Those11 Searcher readiness rows are **not wallet failures**; no client was running.
The whole-run SQLite`bursts`table contains42 event aggregate rows,all without a
start time and with0scheduled/submitted counts. These placeholders are not42
activated Bursts;the `attempts`table is empty.
Same-signature traces for the11 intersection Material Events classify4v1 skips,
2not-direct calls,4unsupported extractions and1local-ALT-unavailable. There was
no supported major prediction reaching historical selection in these traces,
so this round does not supply a new major original-failure key set.

The4unsupported extractions were separately audited with exactly4read-only
`getTransaction` calls viaSEARCHER_RPC_URL,allsuccessful,no retry. All are Legacy,
same observed Pump pool `FjvzGjUd1zdjcFWDswvz7oF61LATn9bVwKXpCohgaGG4`,same old
`buy_exact_quote_in` discriminator `[198,46,21,82,180,217,232,112]`,26accounts,
**24-byte instruction data**;all executed successfully. The pinned IDL describes
two u64 arguments plus`track_volume:OptionBool`;the current decoder requires25
bytes and a valid final bool byte. This exact length guard rejects these samples.
These are not instruction-v2 discriminators. Missing trailing-field semantics
are not established by IDL shape or executed success alone. No byte was guessed,
no adapter/IDL/pin changed. A focused, version-backed compatibility investigation
is a concrete remaining item,distinct from deferred Pumpv2/messagev1 support.
Raw public audit evidence:`budget-survey/unsupported-input.json` and
`unsupported-audit.jsonl`;do not use post-execution keys as pre-Entry ALT proof.

The cumulative counter subtraction window is **22:12:40.931–22:15:40.962**,about
0.939s before the effective start;it must not be labelled exact business traffic.

| Counter-window delta | Count |
| --- | ---: |
| Accepted Entry batches / wire transactions | 10,511 / 336,603 |
| Legacy / v0 / decoded-and-skipped v1 | 74,435 / 128,055 / 134,113 |
| Intents / batch decode rejections | 24,021 / 0 |
| Unknown state / impact failures | 76 / 29 |
| Non-material / material predictions | 42 / 0 |
| Background baseline reads / minimum-slot failures | 315 / 12 |
| Background ALT jobs successful / failed | 185 / 0 |
| Event-path RPC fallback | 0 |

State misses:73dependencies+3busy. Original dependency classification:
53outside retained scopes,13plan pending,3execution unadmitted,2installation,
2baseline;0account-budget miss. These remain cold/Unknown without rescuing the
event. Impact failures:16PumpQuote arithmetic,13PumpPool state;atomic totals do
not identify which major event or exact pool caused each failure.

Exact effective transport logs show16intent queue rejections,all in one brief
22:13:37.110 burst;full-run total91includes75startup rejections. Raw-entry-full,
Entry disconnect,recognized HTTP429 and compression/frame messages:0observed.
Monitor's counter is not a complete raw-drop proof. The intent burst occurred
after source recovery;temporal proximity alone does not establish its cause.
Best-effort trace contention increased10,643,exports dropped0;do not fill missing
per-signature stages from aggregate counters. Parser sampled unread backlog0.

31ordinary numeric pairs across9pools:28exact,2off1bps,1off2bps;absolute-error
P95=1bps. All31estimate-ready leads positive:min7.587ms,P50=30.967ms,
P95=254.191ms,max275.584ms. These are receipt/estimate observations,not material
Trigger/client or chain execution timing. Different market samples prevent a
causal performance comparison with the previous run.

Sampled maximum RSS:Searcher364.43MiB,Monitor9.31MiB,proxy906.40MiB. Mean effective
window CPU as percentage of one logical core:19.16%,1.35%,19.50% respectively;
host has2logical CPUs. Conservative account-byte accounting is not process RSS.
Structured results:`budget-survey/analysis.json`;samples:`resources.jsonl`;
logs:`monitor.log`,`searcher.log`;DB:`monitor.sqlite3`;stop evidence:`stopped.json`.
No Smoke transaction manifest exists because no transaction was submitted.

## Remaining gates

The allocator and original diagnostics repair is verified offline;the real
survey demonstrates bounded state/history and recovery,not useful major-client
acceptance or long-term provider capacity. The latest missed major samples have
concrete scope/format/ALT reasons,not a demonstrated subscription-budget failure.
Investigate the24-byte old instruction against version-bound official semantics
before deciding a minimal adapter compatibility change. Deferred v2/v1 and
negative-reserve behavior remain fail closed.

The one-ATA proposal is ready for separate review,not a remedy for unsupported
instruction encoding and not an execution authorization. Fresh ownership/catalog
admission and continuous local proof remain required even after account creation.
A qualifying supported live major prediction must still traverse the normal Feed,
wallet READY and production client build/simulation without spending. No repeated
observation, fabricated event, weaker threshold or real Smoke was auto-started.

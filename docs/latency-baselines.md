# Transaction latency comparison baselines

Keep reproducible samples here for later ingestion, preparation and submission
optimizations. Public transaction signatures below are recorded at the operator's
explicit request. Do not add credentials, wallet files or private selection rules.
Measured local times, chain positions and unavailable measurements are separate
evidence. A single sample is not a latency guarantee or profitability result.

## Yellowstone with route and wallet prewarm — 2026-11-03, Burst 1

Sample ID: `ys-wallet-prewarm-20261103-burst-1`.
Recorded on 2026-11-04 from the completed run's saved evidence; no new trade.

| Context | Frozen value |
| --- | --- |
| Network / signal | Mainnet / `yellowstone` |
| Tested code HEAD | `2c1c05e52d4f675578af2daadf861efdd3e60b43` |
| Native build | Rust/Cargo 1.88.0; all three Release binaries rebuilt with `--locked --offline --jobs 1` |
| Effective Smoke window | 2026-11-03 16:18:03.542–16:28:03.542, Asia/Shanghai (UTC+08:00) |
| Preparation | Searcher route prewarm and Executor wallet prewarm enabled; strict local event admission |
| Route-cache limits | 64 scopes / 512 account keys / 64 MiB |
| Submission | `helius-swqos`; 20ms configured request spacing |
| Execution envelope | `best-direction`, dynamic 5,000,000–250,000,000 lamports |
| Compute budget | CU limit 350,000; CU price 300 micro-lamports/CU |
| Configured Sender tip | 5,000 lamports |
| Burst / Smoke caps | 20s / 3,000 attempts; 600s / 30,000 broadcasts; at most 20 new target ATAs |
| Canonical Trigger ID | `696xKpE3Etr3Cxm4YwRyD4smjKjTjJ6rd3n11qnScrDb` |

### Transaction identities and chain positions

Triggering target transaction:

```text
2ig6P1JFJCstmaUdixCAwqyWxodLsdgmQEczTzbT2BkNbrpUiHBZJedNCkDq1A8yioMDKB8Sah6kiJhAv2vmeRB1
```

First transaction actually submitted by this Burst:

```text
5Rq2ZP7E1UirTVqhPUHhud4Z21cRFAwdqrfWHmKNAEzdSg5yQiuiEXQfZTnnQxM8nvAeoA2BLsp7RmEETHADzX3S
```

| Transaction | Slot | Transaction index, zero-based | Evidence |
| --- | ---: | ---: | --- |
| Triggering target | 464830847 | 125 | Executed event identity; subsequent read-only `getBlock/signatures` lookup |
| Burst first submission | 464830849 | 16 | Exact broadcast manifest, Monitor attempt details and the same read-only lookup |

These numbers are **slots**, not RPC `blockHeight`. The confirmed chain-position
gap is **2 slots**. The first Burst transaction reverted with
`instruction-2-no-profitable-direction`; it consumed 69,773 CU, paid 5,105 lamports
in network/priority fees and paid zero Sender tip because the transaction reverted.

### Local event timeline

All times below are on **2026-11-03 in Asia/Shanghai (UTC+08:00)**. UTC is eight
hours earlier. Monitor `observed_at_ms` is the original producing process's event
timestamp, not the later SQLite insertion time.

| Event | Local time | Unix timestamp, ms | Producer / event |
| --- | --- | ---: | --- |
| Material event detected | 16:25:35.459 | 1793694335459 | Searcher / `material-event-detected` |
| Trigger published | 16:25:35.531 | 1793694335531 | Searcher / `trigger-published` |
| Trigger received | 16:25:35.531 | 1793694335531 | Executor / `trigger-received` |
| Burst started | 16:25:35.531 | 1793694335531 | Executor / `burst-started` |
| First transaction built | 16:25:35.531 | 1793694335531 | Executor / `build-succeeded` |
| First transaction submission started | 16:25:35.531 | 1793694335531 | Executor / `broadcast-submitted` |
| Successful Sender response processed | 16:25:35.543 | 1793694335543 | Executor / `broadcast-acknowledged` |
| First local terminal-result observation | 16:25:36.983 | 1793694336983 | Monitor / `transaction-reverted` |

| Interval | Recorded duration |
| --- | ---: |
| Detection → Trigger publication | 72ms |
| Publication → reception | 0ms at timestamp resolution |
| Reception → Burst start | 0ms at timestamp resolution |
| Burst start → first submission | 0ms at timestamp resolution |
| Detection → first submission | 72ms |
| First submission → Sender ACK | 12ms |
| Detection → Sender ACK | 84ms |
| First submission → first local terminal observation | 1452ms |
| Detection → first local terminal observation | 1524ms |

The separate local wallet-admission log reports `ready=true`,
`readiness_elapsed_ms=0` and `ingress_to_check_ms=0`. A recorded 0ms is finite
measurement resolution, not proof that the operation took no time.

### What these measurements establish

- The first eligible Trigger used the already-ready local wallet proof and
  reached construction/submission without event-path account RPC or ATA creation.
  Background account validation, blockhash refresh and result RPC still exist.
- `broadcast-acknowledged` is emitted after the Sender HTTP response body is
  parsed, RPC errors are excluded and its returned signature matches this signed
  transaction. The timestamp therefore includes response parsing/scheduling. It
  is neither Helius's internal receipt timestamp nor validator receipt/execution
  time. The 12ms field also measures elapsed local request time independently.
- For this database, submission is event ID 428 / Executor sequence 5; ACK is
  ID 429 / sequence 6 with `broadcast_ack_latency_ms=12`. Detection is ID 421;
  the first terminal event is ID 515. Use stage/signature identities when
  comparing different databases; row IDs are local evidence locators only.
- Current recording sites are `apps/executor-client/src/main.rs` (the
  `BroadcastSubmitted` / `BroadcastAcknowledged` branch),
  `apps/executor-client/src/sender.rs` (response/signature validation),
  `crates/monitor-client/src/lib.rs::try_emit` (producer timestamp), and
  `apps/monitor/src/store.rs` (preservation of that timestamp).

### Unknown intervals and interpretation limits

The following remain **unknown**, not zero:

- Target transaction's exact execution time and its elapsed time to local
  Yellowstone receipt, decoding and Material Event detection.
- Original raw transport-receipt timestamp for this target in the saved journal.
- Helius's internal acceptance/forwarding time, arrival at the leader, and the
  exact execution timestamp of the first Burst transaction.
- The active leader's actual slot boundaries at the local detection/submission
  timestamps. This capture cannot independently split the observed two-slot gap
  into exactly one slot of detection delay plus one slot of submission delay.

Accordingly, **84ms is detection-to-ACK, not target-to-arbitrage execution
latency**. ACK return can overlap transaction forwarding/execution; it is not an
additional serial stage to add on top of a complete submission-to-execution
measurement. The 1524ms terminal-observation interval includes collection,
commitment visibility, polling and processing; it is not exact chain execution
latency either. Do not attribute the unknown remainder to Sender, ingestion or
fees without further evidence.

Mainnet had completed the nominal 200ms slot-time rollout before this sample
(2026-10-09; [official rollout record](https://solana.com/upgrades/reduced-slot-times)).
Nominal duration does not align slots to each wall-clock second's `.000/.200/…`
boundaries. Even under strictly uniform 200ms slots, a two-slot transaction gap
is `400ms + later transaction's within-slot offset - earlier transaction's
within-slot offset`, approximately 200–600ms depending on those offsets. This
is an illustrative model, not a measured bound for these two transactions.
Transaction index is not a within-slot timestamp; RPC block time is only an
estimated seconds-resolution block timestamp.

### Sample scope and health context

The run had one Trigger, one started Burst and 930 unique broadcasts, all ACKed
and ultimately reverted with NoProfitableDirection. Terminal, metadata,
financial and block-index coverage were complete. One later tick was skipped
with `wallet-account-not-ready`. No profitable execution or sustained 50 TPS
claim follows from this sample.

The full-account stream disconnected at 16:23:02.067 and reopened at
16:23:04.281; the main Yellowstone stream did not disconnect. The positive
Burst occurred after recovery. No explicit 429 or frame-error log was observed;
background minimum-slot failures persisted, while executed-event RPC fallback
remained zero. Monitor producer-event ingestion lag reached approximately 76s
at one sampled point during the Burst and subsequently drained. Do not add that
queue-lag sample to the first transaction's original producer timestamps, or
claim the entire capture was continuously ready or lossless.

### Evidence and future comparisons

Server-only run directory (not automatically included in a Git clone):

```text
/root/mev/arb-runtime/runs/ys-wallet-live-10m-20261103T081020Z-62c460
```

It contains `monitor.sqlite3`, `monitor.log`, `searcher.log`, `executor.log`,
`latency-report.json`, `first-burst-block-index-lookup.json`,
`smoke-report.broadcasts.json`, `smoke-report.monitor.json`, `final-analysis.json`,
`resources.jsonl`, `binaries.sha256` and `stopped.json`. Original reports remain
unchanged. `smoke-report.json` is an Executor `monitor-pending` placeholder, not
the final chain-result authority.

| Saved evidence file | SHA-256 |
| --- | --- |
| `latency-report.json` | `e211a9d96d35643cfdad18db4c61a6eabe83b5632e355a55187a881939d08373` |
| `first-burst-block-index-lookup.json` | `a0337514bb4352d6f7ee3b9704d988dd7dcf2d19c24edc0ef42e808b4f0a19d3` |
| `smoke-report.broadcasts.json` | `ab344c5aec5089c1bfc69b8eb7f8b8dc6629acf8eb158fbb138837c079c4f07d` |

For a later sample, retain its own commit/build/configuration, signal evidence
type, target and first-submitted signatures, slots/indexes, the same local
stages, terminal completeness and health context. Select the first **actual
submission** from the exact manifest and cross-check its event, not merely the
first scheduled/build attempt. Smoke manifests encode Trigger IDs using the
`TriggerId(base58)` debug representation; SQLite stores canonical base58.

Compare detection→publication, reception→readiness, submission→ACK and
terminal-observation intervals separately, together with target→first-transaction
slot gap. Report matched coverage and distributions as more samples accumulate;
do not generalize this single pair or compare an ACK endpoint with a terminal
endpoint. For future Shred acceptance, measure matched Entry and Yellowstone
**local receipt** times within the same run; this historical capture lacks an
Entry counterpart. Separate predicted/shadow/executed paths and preserve
Unknown/fallback. This baseline does not authorize another live run or fee change.

## Yellowstone with one-second Bursts — 2026-11-05, Bursts 1–3

Sample IDs: `ys-wallet-prewarm-20261105-burst-1` through `-3`.
Tested HEAD `ddf831282355bfc447941b12de0e1f8a1056db2c`;same verified business
implementation as the previous sample,three Release binaries rebuilt with the
pinned Rust/Cargo1.88.0 andlocked dependencies. Signal/prewarm/SWQoS-only,
amounts,CU,price,tip andwallet directory capacity remain as above.

Changed envelope:Smoke1200s/max30000 broadcasts;Burst1000ms/max50 attempts;
shared Searcher/Executor activation max age1000ms;max40 new target ATAs.
The first manual attempt failed configuration validation before signer/transport
initialization because activation age exceeded the shorter Burst. It had no
broadcast/account operation and is excluded. After an explicit age override,
native parser preflight andowned Searcher restart,the corrected operator launch
completed the effective12:24:52.002–12:44:52.002 window (Asia/Shanghai).
No automatic retry orwindow extension occurred.

### Confirmed pairs

Burst1 triggering target:

```text
5dYim34tpmu9oLtFifPdS17E5y1wXgFnyDD1g7SFquQZfWaCNmw5DUpbL2bg31iAnzma6x9W6AQ3qduqhD2tcYQp
```

Burst1 first actual submission:

```text
5Q4bG5BHJ4u8dBFzZDVWcvytgf4mvExQPjM8nYoWdY7G3nJHERQHYwF5FVokKkFQ5xW9fpc7aqMp4ejBVByM9uy8
```

Burst2 triggering target:

```text
3dTbXPc2fo3mYAMRF3wv5rSgd67ssAbN1tsHn5vhEha7BCFNbMBjbiA2pDaZRzdDwT2R9RnbrNF4BCvDcr6mXJwK
```

Burst2 first actual submission:

```text
33wxRmDhKjsSpupBd3qq5tcenGtRabffPrX3896eXQ7eFvkaDiRLmHGh6ghDcCkHMvkXJpXvNeM2ynpap4N7A84o
```

Burst3 triggering target:

```text
NxzFWbRWdXEa9mjMPAoLY5fbeKfcJG8M6dUCY4GUPoufKkGGEQpx1NY5UThXEjRKCLEWhui9owhShLX3KR3hZ8G
```

Burst3 first actual submission:

```text
3G2KYMy8uKDB6g2hCtaKeckUtByVLUbBPYYe6SrGCU9AgYzjAJknc49LoNFZFdSwqKhzppz1asTgPby8QjR68Jre
```

All indexes below are zero-based. All six signature positions were matched by
subsequent bounded read-only `getBlock/signatures` queries through configured
`MONITOR_RPC_URL`;no wallet loading/signing orsubmission in that supplement.

| Burst | Target slot / index | First transaction slot / index | Slot gap | Actual broadcasts | Recorded Burst lifetime |
| --- | --- | --- | ---: | ---: | ---: |
| 1 | 465569891 / 94 | 465569892 / 236 | 1 | 46 | 973ms |
| 2 | 465570851 / 400 | 465570853 / 91 | 2 | 46 | 963ms |
| 3 | 465571830 / 91 | 465571831 / 144 | 1 | 32 | 957ms |

### Local timeline and intervals

All times are on2026-11-05 inAsia/Shanghai. They retain the original event-emission
and terminal-observation definitions above;0ms is recorded resolution.

| Burst | Detection | Trigger published | Received / Burst started / first build | First submission | ACK | First local terminal observation |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 12:26:26.202 | 12:26:26.231 | 12:26:26.231 | 12:26:26.232 | 12:26:26.238 | 12:26:27.796 |
| 2 | 12:29:50.443 | 12:29:50.480 | 12:29:50.481 | 12:29:50.481 | 12:29:50.487 | 12:29:51.925 |
| 3 | 12:33:19.839 | 12:33:19.881 | 12:33:19.882 | 12:33:19.882 | 12:33:19.909 | 12:33:21.674 |

| Burst | Detect → publish | Publish → receive | Receive → Burst | Burst → submit | Detect → submit | Submit → ACK | Detect → local terminal observation |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 29ms | 0ms | 0ms | 1ms | 30ms | 6ms | 1594ms |
| 2 | 37ms | 1ms | 0ms | 0ms | 38ms | 6ms | 1482ms |
| 3 | 42ms | 1ms | 0ms | 0ms | 43ms | 27ms | 1835ms |

### Scope, completeness and comparison limits

281 Material Events,16 published/received Triggers,3 started Bursts/2 Tokens.
12 Triggers failed local wallet readiness;1 only refreshed same-target context
without starting/extending a Burst.124 unique broadcasts/all ACK/all landed
reverts:92 NoProfitableDirection(Bursts1–2),32 QuoteIncomplete(Burst3),0 other
terminal errors/success/expired/unknown.14 unsent ticks waited for refreshed
execution context. Terminal/details/financial/index completeness is100% for the
exact manifest. Arbitrage fees633020lamports,actual paid tip0,net WSOL delta
after fees-633020lamports.12 new ATA creates,0 closes;new rent18140680lamports
andmaintenance fees60000lamports are separate,andprior run receipts are excluded.

Wallet READY samples39–50,0 batch errors;full-account andprimary stream
disconnects0,explicit429/frame errors0,event RPC fallback0. Background minimum-
slot errors persisted. Capacity deferrals andcold skips remain relevant;these
results are not universal token coverage orproof of lossless raw transport.

Do not attribute lower local times orslot gaps solely to a software optimization:
these are different market events/times,andthe Burst/activation-age envelope
changed. There isno matched Entry observation. Exact raw receipt,leader receipt
andchain execution timestamps are still unknown;neither ACK norterminal
observation is an execution timestamp. Inparticular,the1/2/1 slot gaps do not
establish a fixed one-slot detection lag plusone-slot sending lag.

Server-only evidence directory:

```text
/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261105T040823Z-f43958
```

Canonical pair data:`burst-pair-comparison.json`,SHA-256
`b90955c98b8fe8c443825c8a81541a1148bc469ba7bebb4eb989f0837837bd50`.
Also retain `burst-pair-block-index-lookup.json`,`latency-report.json`,exact
`smoke-report.broadcasts.json`,final `smoke-report.monitor.json`,SQLite/logs,
resource samples,new control receipts and`stopped.json`. The failed pre-window
launch remains in `attempts/launch-1-config-rejected/`. All own processes stopped
at12:46:19 after collection. No Shred acceptance ornew trading authorization
follows from this record.

## Shred-early exploratory run, executed-fallback samples — 2026-11-11/12

Completed operator-manual10-minute mainnet run;all6activated Bursts carry executed evidence. One matched major Shred prediction did not publish a predicted Trigger. Do not attribute these submission timings to prediction activation. Full original/first-submission signatures,zero-based chain indexes,configuration and evidence paths are retained in [the detailed report](shred-early-live-2026-11-11.md#public-signature-pairs).

| Burst | Detect→publish ms | Detect→first submit ms | First submit→ACK ms | Target slot/index | First tx slot/index |
| --- | ---: | ---: | ---: | --- | --- |
|1|187|188|17|468182311/151|468182312/340|
|2|189|190|11|468183749/34|468183750/162|
|3|127|128|13|468183816/243|468183817/206|
|4|63|64|14|468183957/325|468183958/249|
|5|211|213|15|468184084/142|468184086/326|
|6|211|212|12|468184102/11|468184103/185|

Base4507f7186d89b303179e83689f5ce8e214a8279c plus the bounded wallet-capacity patch,ReleaseRust1.89.0. Actual window2026-11-11 23:56:57.395–2026-11-12 00:06:57.395Asia/Shanghai. Configured50TPS;1169totalbroadcasts over600s. ACK is not execution. Exact chain execution milliseconds remain Unknown;Monitor terminal-observation delays must not be used as landing latency. Read-only original-target indexes matched in6getBlock queries.

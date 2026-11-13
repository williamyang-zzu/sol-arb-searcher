# AMS HTTP Sender bounded live Smoke — 2026-11-13

## Status

Completed; final measured results and limitations are below.
Times below use Asia/Shanghai unless explicitly marked UTC.

User requested the same last 10-minute mainnet profile after privately configuring
official AMS HTTP. This changes the arbitrage submission endpoint; ordinary
account/blockhash reads and Monitor outcome queries retain their separately
configured RPCs. Existing explicit plaintext-transport consent applies. No
private configuration, signer file, credentials or endpoint URL is reproduced.

## Reproducible boundary

Pinned code: `2f14c5bdacbf86a0030ae33ea49fde1172ae86d3`, initially clean.
Actual selected Rust/Cargo1.89.0; all three native Release binaries rebuilt with
`--locked --offline`. Trigger4/Monitor6 processes are upgraded together.

Run directory:
`/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb`.

Profile retains shred-early/material-event, executed movement fallback and both
Searcher/account prewarm. Mainnet SWQoS-only; best-direction dynamic input
0.005–0.25WSOL; CU350000, price300micro-lamports, tip5000lamports; interval20ms;
each Burst10seconds/500attempts. Window600seconds or30000broadcasts, whichever
comes first. At most30new targetATAs excluding existing accounts, catalog80;
rent cap0.2SOL, rolling24h creation cap100, maintenance fee cap0.2SOL, close=false.
Durable accounting is reused; a new run epoch does not reset rolling budgets.

Public signer: `DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`.

## Preparation evidence

No conflicting applications/services; Feed50171 was free; NTP synchronized.
Operator manually restarted the pinned proxy. Checkout/binary and existing
network guard were verified before Monitor→Searcher startup at11:20:20.
Monitor database/socket were ready before starting Searcher. Dependencies have
real-send and ATA-operation switches explicitly disabled; only the operator's
single-use Executor launcher enables the separately authorized permissions.

Native config-only preflight confirms actual AMS HTTP plus explicit regional
HTTP opt-in and the complete authorized numeric bounds. It internally loads
configuration without opening the signer, connecting to RPC or sending.
Four isolated launcher fixture cases passed: visible tee output, captured exit
codes, error precedence and duplicate-launch rejection. Bash syntax passed.
Repository zsh fixture was not run; no software was installed. Previous full
workspace regression records are in work-status; they were not rerun for this
operational preparation, which changes no production code.

Artifacts under the run directory include `authorization.json`,
`public-settings.json`, `binaries.sha256`, `verified-hashes.json`,
`native-config-preflight.log`, `preparation.json`, `started.json`,
`verification/shred-ams-http-live-release.log`,
`verification/shred-ams-http-live-wrapper-test.json`, `resources.jsonl`,
`observation-status.json`, `monitor.log` and `searcher.log`.

## Execution plan and interpretation

At11:23:20 the explicit check accepted Synced/source-ready,Entry/history ready,
9READY scopes and60.2seconds continuous route/source stability. The manual
launcher rechecks these conditions immediately before starting Executor.
Cold start is excluded from
the trading window; the native wallet-startup-complete marker anchors its start.
Operator manually started Executor at11:24:51; its actual signer and explicit
Send/create=true/close=false boundary match authorization. Wallet startup took
23.109seconds; the600second trading window began11:25:14.963699 and ended
at11:35:14.963699. Initial wallet readiness was76targets. Final outcome and
completeness are recorded below.
Executor foreground output is tee'd into this run's `executor.log`; no automatic
restart or window extension is permitted even if there are no eligible events.

After sending stops, Release Monitor exports the exact broadcast manifest with
this run's database and a300second collection deadline. The owned applications
stop in reverse order; the user-managed proxy is left running. All artifacts
are retained, and unknown evidence remains unknown.

Measured items below include authenticated AMS ACKs, chain outcomes, account-operation receipts,
trigger-to-first-submit timing and slot/index pairs, complete financial/index
coverage, resource/error/queue/freshness diagnostics. Compare measured ACKs
against the preceding run's10ms P50/18ms P95 with market/leader differences
explicitly acknowledged. Neither `/ping`, Sender ACK nor block timestamps prove
millisecond-precise chain execution or guarantee same-slot inclusion. Prior
amount-origin complete quote/fill and real routed/v1 activation remain open.


## Final measured result

Actual trading window 11:25:14.963–11:35:14.963,600seconds. Final completeness: `True`. Application/tee/export/completeness exits: `{'executor.exit-code': 0, 'tee.exit-code': 0, 'report.exit-code': 0, 'report-completeness.exit-code': 0}`.

| Metric | Result |
| --- | --- |
| Executed Material Events | 406 |
| Trigger published / received | 6 / 6 |
| Real Burst starts / participating tokens | 6 / 1 |
| Exact manifest entries / unique signatures | 754 / 754 |
| Client ACK | {"attempted": 754, "rpc_acknowledged": 754, "rpc_ack_errors": 0, "rpc_ack_unknown": 0, "stop_reason": "duration-limit"} |
| Success / revert / expired / unresolved | 0 / 754 / 0 / 0 |
| CU distribution / mean | {"count": 754, "p50": 68822, "p95": 136205, "min": 68794, "max": 136205} / 94575 |
| Arbitrage transaction fees,lamports | 3849170 |
| Actual chain-paid tip,lamports | 0 |
| Gross WSOL delta,lamports | 0 |
| Net WSOL after transaction fees and tip,lamports | -3849170 |
| Missing details / indexes / all fee metrics | 0 / 0 / 0 |
| Confirmed ATA creates / closes | 2 / 0 |
| Account maintenance fees,lamports | 10000 |
| Account rent paid / returned,lamports | 3027680 / 0 |
| Pending account operation | False |

Account maintenance fees and refundable rent are separate from arbitrage costs/profit. Catalog capacity and durable rolling budgets were retained; the per-run creation allowance does not imply that many accounts were needed or admitted. Configured50TPS is an interval ceiling,not a measured sustained rate.

Activation sources: `{"trigger-published": {"large-trade-intent": 6}, "trigger-received": {"large-trade-intent": 6}, "burst-started": {"large-trade-intent": 6}}`. Normalized transaction errors: `{"instruction-2-no-profitable-direction": 467, "instruction-2-best-direction-quote-incomplete": 287}`.

## Sender request latency comparison

| Run | ACK count | P50 ms | P95 ms | Min ms | Max ms |
| --- | --- | --- | --- | --- | --- |
| Previous global HTTPS | 982 | 10 | 18 | 6 | 157 |
| This official AMS HTTP | 754 | 0 | 0 | 0 | 1 |

These are client-measured request-to-ACK durations at millisecond granularity;0ms means less than the recorded resolution. ACK is not leader reception or execution. This is a comparison of two live runs,not a simultaneous controlled experiment; market,leader and source timing differ. Same-slot/next-slot evidence below does not identify an exact execution timestamp or isolate Sender as the cause.

The ACK distribution uses the native transport duration. Per-Burst stage deltas
below subtract independently emitted Monitor event timestamps; they may differ
by1ms through instrumentation/rounding. Neither is a precise leader timestamp.

All6targets were confirmed as direct Legacy transactions for the same Token.
Post-window attribution used6getTransaction queries;block-index supplementation
used7unique slots for12role/signature pairs. All12indexes matched. First own
slot deltas were1,0,0,0,0,0;in the5same-slot samples,the own transaction's index
was greater than the target's index. This is evidence of block order,not a
guarantee of profitability or proof of the cause of inclusion timing.

## Burst origin and first-broadcast samples

Transaction indexes are zero-based,confirmed getBlock/signatures evidence. Missing evidence remains Unknown. Event times are local Monitor stage-emission timestamps; Entry receipt-to-Yellowstone lead comes from the dedicated correlation fields,not block time.

`shred-predicted` is the retained journal stage name;in this run the typed reason
is `large-trade-intent`,not the earlier price-impact trigger policy. An absent
`material-event-detected` record for this Trigger does not mean its transaction
was missed by Yellowstone;the matching `shred-confirmed` stage is shown separately.

### Burst 1

Source: `large-trade-intent` / `local-token-output`; nominal quote `9958678338`lamports; Trigger `6CN3vsuTuSmDDQoDveQDTjXkbWST816GYgktePnH9XUf`. Broadcasts `467`, end `timeout`.

Target signature: `3b8ffBa7yZcL24WMgAuTH8eK1YGE5orC88Na1trqBJtmYs9GUw26aC8YuLiU2LTt2wHaQHnrFY8JFiFhJwzNCWH`; slot `468775343`, index `321`.

First Burst signature: `CyUtPL9QAtQzenoFqZ35DRXY6s3yx9ofneCYXPdZvDKv6wsJZhPELim1hyvN6Sm7ij3zj4ZbofBpedg4rVy8ByX`; slot `468775344`, index `175`.

| Local core stage | Time Asia/Shanghai |
| --- | --- |
| material-event-detected | Unknown |
| shred-predicted | 11:26:14.604 |
| shred-confirmed | 11:26:14.618 |
| trigger-published | 11:26:14.610 |
| trigger-received | 11:26:14.613 |
| burst-started | 11:26:14.613 |
| build-succeeded | 11:26:14.613 |
| broadcast-submitted | 11:26:14.613 |
| broadcast-acknowledged | 11:26:14.614 |

| Stage delta | Milliseconds |
| --- | --- |
| source_observation_to_publish | 6 |
| publish_to_received | 3 |
| received_to_burst | 0 |
| burst_to_submit | 0 |
| submit_to_ack | 1 |
| source_observation_to_submit | 9 |
| submit_to_first_terminal_observation | 962 |

Entry receipt / intent-ready lead relative to Yellowstone local receipt: `11681` / `10060`microseconds. `submit_to_first_terminal_observation` is delayed Monitor observation,not precise chain execution time.

### Burst 2

Source: `large-trade-intent` / `local-token-input`; nominal quote `11386967956`lamports; Trigger `Eq7ePBvRcfD7STiKqxTsK8xGSCrMNbuqHUG7qbtEaaP6`. Broadcasts `52`, end `execution-context-failure`.

Target signature: `4n7xdFL643D1mQSqBdyhjUpiz5oKUdHxKJnrSqmsd5q5pEWUdJfU3sCnrfJaS1WnDZbdNvZZMsAgrtU7Dr9dxqUS`; slot `468775947`, index `67`.

First Burst signature: `rQKeg58NRoiSkznpVaqhAFNX6m6ZyKdbSVv45ywdtigZCdhnKaFgcnofDH2ZieVjtanbXxU9vm4UVH3wbbfwkBc`; slot `468775947`, index `122`.

| Local core stage | Time Asia/Shanghai |
| --- | --- |
| material-event-detected | Unknown |
| shred-predicted | 11:28:23.961 |
| shred-confirmed | 11:28:23.976 |
| trigger-published | 11:28:23.962 |
| trigger-received | 11:28:23.963 |
| burst-started | 11:28:23.963 |
| build-succeeded | 11:28:23.964 |
| broadcast-submitted | 11:28:23.964 |
| broadcast-acknowledged | 11:28:23.964 |

| Stage delta | Milliseconds |
| --- | --- |
| source_observation_to_publish | 1 |
| publish_to_received | 1 |
| received_to_burst | 0 |
| burst_to_submit | 1 |
| submit_to_ack | 0 |
| source_observation_to_submit | 3 |
| submit_to_first_terminal_observation | 1562 |

Entry receipt / intent-ready lead relative to Yellowstone local receipt: `15384` / `14919`microseconds. `submit_to_first_terminal_observation` is delayed Monitor observation,not precise chain execution time.

### Burst 3

Source: `large-trade-intent` / `local-token-input`; nominal quote `6961708533`lamports; Trigger `HM7ohHfkuqxVCnpySzQg4npsbAijZqceNtdYX4Eonk4B`. Broadcasts `68`, end `execution-context-failure`.

Target signature: `3f7Ag5P6EGsiRQ8D2ZEYsBCxceztgENRFBSR6LwNtuuZqi29vbsJjPKK7C6m1Dr6xGT5LWCznGCkLzecdDHj9RyP`; slot `468776549`, index `106`.

First Burst signature: `2tQdgwQ3cdpd4hHyks35ovqwq5E8v9PvXF9cBN3zhpQF5vpCC1sEPN1v6nRH7U5pyFb1h1zB2tATWrKGH1ngvrL5`; slot `468776549`, index `275`.

| Local core stage | Time Asia/Shanghai |
| --- | --- |
| material-event-detected | Unknown |
| shred-predicted | 11:30:31.783 |
| shred-confirmed | 11:30:31.794 |
| trigger-published | 11:30:31.790 |
| trigger-received | 11:30:31.790 |
| burst-started | 11:30:31.790 |
| build-succeeded | 11:30:31.791 |
| broadcast-submitted | 11:30:31.791 |
| broadcast-acknowledged | 11:30:31.791 |

| Stage delta | Milliseconds |
| --- | --- |
| source_observation_to_publish | 7 |
| publish_to_received | 0 |
| received_to_burst | 0 |
| burst_to_submit | 1 |
| submit_to_ack | 0 |
| source_observation_to_submit | 8 |
| submit_to_first_terminal_observation | 1025 |

Entry receipt / intent-ready lead relative to Yellowstone local receipt: `12030` / `11562`microseconds. `submit_to_first_terminal_observation` is delayed Monitor observation,not precise chain execution time.

### Burst 4

Source: `large-trade-intent` / `local-token-output`; nominal quote `9958891818`lamports; Trigger `2VcayNDjWp9KVDWCxsfYVFMkWTMdQn98961vQY2KH6sL`. Broadcasts `56`, end `execution-context-failure`.

Target signature: `PBLHHBvfg7BcGEKDHTaqptPcCcnoW57MUyxTXAAhjFSbfs6nNfEYAYZke4f22EoD5bxTCtoyAmobACQvW9fTYoB`; slot `468776998`, index `53`.

First Burst signature: `2CFN98buywfwh58MY2C72Yd5WgJ7S9ZK4q2eRHbUU684JLcoSFQGLXxDtbFB7W78aj2G5rgGDR7mJEQ7UkTFKdfj`; slot `468776998`, index `128`.

| Local core stage | Time Asia/Shanghai |
| --- | --- |
| material-event-detected | Unknown |
| shred-predicted | 11:32:09.136 |
| shred-confirmed | 11:32:09.144 |
| trigger-published | 11:32:09.138 |
| trigger-received | 11:32:09.138 |
| burst-started | 11:32:09.139 |
| build-succeeded | 11:32:09.139 |
| broadcast-submitted | 11:32:09.139 |
| broadcast-acknowledged | 11:32:09.139 |

| Stage delta | Milliseconds |
| --- | --- |
| source_observation_to_publish | 2 |
| publish_to_received | 0 |
| received_to_burst | 1 |
| burst_to_submit | 0 |
| submit_to_ack | 0 |
| source_observation_to_submit | 3 |
| submit_to_first_terminal_observation | 1744 |

Entry receipt / intent-ready lead relative to Yellowstone local receipt: `8091` / `7606`microseconds. `submit_to_first_terminal_observation` is delayed Monitor observation,not precise chain execution time.

### Burst 5

Source: `large-trade-intent` / `local-token-input`; nominal quote `7183406078`lamports; Trigger `6FyYLATDq8uffFvhVnthKyGDYXcMF615Xwy9udc6FA4`. Broadcasts `50`, end `execution-context-failure`.

Target signature: `3ovd9pwpbWZvqeaR7j1fmsdt8CJWkuQbKEFaicxiyYxMAorKhiW8Q4MqxmKi29mikxJuoswWc92ystWTxFP52YRQ`; slot `468777057`, index `337`.

First Burst signature: `2Q93aFqaaCrqiqzH1xbgxyqWoR3EAU79bzXV8RuPzHw7SAH9aE3945TwNmhvY5WDU1zXshyz1n7YFL11kZVQQvjE`; slot `468777057`, index `436`.

| Local core stage | Time Asia/Shanghai |
| --- | --- |
| material-event-detected | Unknown |
| shred-predicted | 11:32:22.233 |
| shred-confirmed | 11:32:22.237 |
| trigger-published | 11:32:22.234 |
| trigger-received | 11:32:22.234 |
| burst-started | 11:32:22.234 |
| build-succeeded | 11:32:22.235 |
| broadcast-submitted | 11:32:22.235 |
| broadcast-acknowledged | 11:32:22.235 |

| Stage delta | Milliseconds |
| --- | --- |
| source_observation_to_publish | 1 |
| publish_to_received | 0 |
| received_to_burst | 0 |
| burst_to_submit | 1 |
| submit_to_ack | 0 |
| source_observation_to_submit | 2 |
| submit_to_first_terminal_observation | 1341 |

Entry receipt / intent-ready lead relative to Yellowstone local receipt: `4998` / `4209`microseconds. `submit_to_first_terminal_observation` is delayed Monitor observation,not precise chain execution time.

### Burst 6

Source: `large-trade-intent` / `local-token-input`; nominal quote `13190287681`lamports; Trigger `6CgWyfg1foja3JNpzdgidNgwFKr8HSe1trPkniBzqCH3`. Broadcasts `61`, end `execution-context-failure`.

Target signature: `3VGREr4rqghjvNiECZCZUbDJhBCuEX7F2izQajTCk3aHsY2p9mmy4GAY2tVCKXXsNE6vgwEuggn14hpmTFD9QjYA`; slot `468777565`, index `146`.

First Burst signature: `4JGB4kD5oHpsiY38nsEzkttukpS3JqRV1fczjz3YkPjDeFSYtnXcrQQ1TKTaVMnDtGFyNbRQpnVWb7rNFnhEB17G`; slot `468777565`, index `293`.

| Local core stage | Time Asia/Shanghai |
| --- | --- |
| material-event-detected | Unknown |
| shred-predicted | 11:34:11.372 |
| shred-confirmed | 11:34:11.387 |
| trigger-published | 11:34:11.380 |
| trigger-received | 11:34:11.381 |
| burst-started | 11:34:11.381 |
| build-succeeded | 11:34:11.382 |
| broadcast-submitted | 11:34:11.382 |
| broadcast-acknowledged | 11:34:11.383 |

| Stage delta | Milliseconds |
| --- | --- |
| source_observation_to_publish | 8 |
| publish_to_received | 1 |
| received_to_burst | 0 |
| burst_to_submit | 1 |
| submit_to_ack | 1 |
| source_observation_to_submit | 10 |
| submit_to_first_terminal_observation | 1676 |

Entry receipt / intent-ready lead relative to Yellowstone local receipt: `17246` / `15277`microseconds. `submit_to_first_terminal_observation` is delayed Monitor observation,not precise chain execution time.

## Detailed six-Burst receive-to-submit follow-up

Existing evidence only;no new RPC,service startup or trading. Original Entry
wall timestamps are not independently persisted per signature. Approximate
receipt times below are reconstructed from the client ready-log timestamp minus
candidate_age_ms,then cross-checked across all ready-log samples. Yellowstone
approximate receipt adds the separately recorded monotonic receipt lead. These
are estimates,not microsecond-precise wall timestamps or a strict error bound.

Six receipt anchors use467/52/68/56/50/61samples,respectively. Bursts1and2have
one sample1ms above their modal anchor;the remaining anchor samples agree.

| Node / Asia/Shanghai | Burst1 | Burst2 | Burst3 | Burst4 | Burst5 | Burst6 |
| --- | --- | --- | --- | --- | --- | --- |
| Entry receipt (estimated) | ~11:26:14.603 | ~11:28:23.961 | ~11:30:31.782 | ~11:32:09.136 | ~11:32:22.231 | ~11:34:11.370 |
| Yellowstone receipt (estimated) | ~11:26:14.615 | ~11:28:23.976 | ~11:30:31.794 | ~11:32:09.144 | ~11:32:22.236 | ~11:34:11.387 |
| Nominal valuation main-loop record | 11:26:14.604 | 11:28:23.961 | 11:30:31.783 | 11:32:09.136 | 11:32:22.233 | 11:34:11.372 |
| Trigger published | 11:26:14.610 | 11:28:23.962 | 11:30:31.790 | 11:32:09.138 | 11:32:22.234 | 11:34:11.380 |
| Trigger received | 11:26:14.613 | 11:28:23.963 | 11:30:31.790 | 11:32:09.138 | 11:32:22.234 | 11:34:11.381 |
| Burst started | 11:26:14.613 | 11:28:23.963 | 11:30:31.790 | 11:32:09.139 | 11:32:22.234 | 11:34:11.381 |
| Build completed | 11:26:14.613 | 11:28:23.964 | 11:30:31.791 | 11:32:09.139 | 11:32:22.235 | 11:34:11.382 |
| First submit started | 11:26:14.613 | 11:28:23.964 | 11:30:31.791 | 11:32:09.139 | 11:32:22.235 | 11:34:11.382 |
| First ACK event | 11:26:14.614 | 11:28:23.964 | 11:30:31.791 | 11:32:09.139 | 11:32:22.235 | 11:34:11.383 |
| Yellowstone execution comparison recorded | 11:26:14.618 | 11:28:23.976 | 11:30:31.794 | 11:32:09.144 | 11:32:22.237 | 11:34:11.387 |

| Node / Asia/Shanghai | Burst1 | Burst2 | Burst3 | Burst4 | Burst5 | Burst6 |
| --- | --- | --- | --- | --- | --- | --- |
| Entry receipt lead vs Yellowstone,ms | 11.681 | 15.384 | 12.030 | 8.091 | 4.998 | 17.246 |
| Entry receipt to valuation ready,ms (derived) | 1.621 | 0.465 | 0.468 | 0.485 | 0.789 | 1.969 |
| Valuation record to publish,ms | 6 | 1 | 7 | 2 | 1 | 8 |
| Publish to receive,ms | 3 | 1 | 0 | 0 | 0 | 1 |
| Receive to Burst start,ms | 0 | 0 | 0 | 1 | 0 | 0 |
| Burst start to submit,ms | 0 | 1 | 1 | 0 | 1 | 1 |
| Entry receipt to submit,ms (estimated) | 10 | 3 | 9 | 3 | 4 | 12 |
| Valuation record to submit,ms | 9 | 3 | 8 | 3 | 2 | 10 |
| Submit to ACK,Monitor event delta ms | 1 | 0 | 0 | 0 | 0 | 1 |
| Submit to ACK,native duration ms | 0 | 0 | 0 | 0 | 0 | 1 |
| First own slot minus target slot | 1 | 0 | 0 | 0 | 0 | 0 |

The <1ms native ACKs for Bursts1–5 are recorded0;Burst6 is1ms. Burst1's
Monitor event difference is1ms despite native0ms because independent wall
millisecond boundaries and a truncated duration need not agree. Sender ACK is
not execution. The known2–10ms interval previously reported starts at the
valuation's main-loop record;starting instead at estimated Entry receipt gives
10/3/9/3/4/12ms. This adds the earlier receive/parse/valuation/queue work rather
than redefining the original measurement.

The1–8ms valuation-record-to-publish segment includes main-loop/pending/local
route-preparation work. Existing records do not split this segment precisely;
it must not be attributed to a specific RPC call. Yellowstone receipt is also
distinct from the later execution-comparison record. No exact leader execution
millisecond timestamp is available.

Artifacts:`/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/burst-timing-analysis.json`,`/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/burst-timing-summary.csv`. Full signature/slot/index pairs are in the six individual Burst sections above.

## Coverage,resources and remaining limits

The exact trading window has120resource samples;all120are Synced/source-ready,
with15–57READY scopes. The periodic lane/prewarm/pipeline counter interval is
**11:24:20.348–11:34:20.367**,about600seconds;it is shifted relative to the
actual11:25:14.964–11:35:14.964trading window. Counter deltas below are not
presented as exact trading-window totals.

| Periodic observation | Count |
| --- | ---: |
| Entry batches / transactions | 38940 / 1354137 |
| Legacy / v0 / v1 transactions | 322346 / 334332 / 697459 |
| Parsed intents / routed intents | 80928 / 56 |
| Valued / below threshold / amount pass | 418 / 411 / 7 |
| Unknown state / valuation unsupported-state failures | 439 / 11 |
| Padded batches / accepted padding bytes | 3848 / 20491382 |
| Decode / budget / unsupported-wire / malformed rejection | 0 / 0 / 0 / 0 |
| Background baseline reads / minimum-slot failures | 908 / 162 |
| Event-path RPC fallback | 0 |
| ALT background RPC started / completed OK / failed | 953 / 957 / 0 |
| ALT background hint drops | 289 |

ALT task completions may belong to work started before this counter interval;
these are activity counters,not a cache-hit-rate denominator. True ALT/cache-hit
coverage is Unknown here. `predicted_material` retains the former impact-policy
meaning and is not the new amount-trigger count.

Inside the exact trading window,401positive nominal observations have strict
prior-slot/version proof:204match successful execution of the **original target**,
197match known target failures,0remain unmatched in this already-valued cohort.
This does not classify unparsed/missing-state transactions as failures or zeros.
Seven nominal observations exceed the configured amount criterion;all7targets
execute successfully,6publish amount Triggers and1is permanently skipped because
its local route is not ready. All6activations are direct Legacy calls for1Token;real routed/v1
activation and amount-origin profitable execution remain unverified.

Across204successful-target matches,Entry receipt lead versus Yellowstone has
P50/P95=12.220/36.177ms(range−8.699…56.224ms);intent-ready lead has
P50/P95=11.218/35.305ms(range−12.687…55.298ms). Receipt-to-valuation
P50/P95=0.790/1.788ms. Negative leads are retained. Nominal valuations are budgets
or local price marks,not predicted actual fill amounts;per-sample valuation and
execution differences remain in`nominal-correlations.json`.

Executed-event decisions include376outside-universe rejections,24permanently
skipped cold events and6empty-quote-window rejections. The additional Entry
cold-route skip makes25cold skips overall. No event is
rescued by background RPC. This should not be confused with the287later Program
QuoteIncomplete reverts after a route was admitted.

The first Burst broadcasts467transactions and ends on timeout. The other5
broadcast52/68/56/50/61transactions and stop through execution-context-failure
feedback.1125ticks wait for refreshed execution context;their Monitor reason
fields are null and are attributed only through the explicit matching log
marker. No Sender-capacity or stale-blockhash skip is observed. Skips are not
broadcasts;754/600≈1.257transactions/second is the whole-window rate,not50TPS.

Exact-window logs contain21intent-queue rejection messages. No raw-Entry-full,
explicit HTTP429,frame/compression error or disconnect is observed in that
window. The separately sampled Monitor/lane queue-drop delta is5;it does not
supersede the21log messages. Diagnostic try-lock misses35110,export drops0;
per-signature diagnostics and upstream/raw coverage remain lossy/Unknown.
Cold startup separately recorded2raw-full and20intent-rejection messages.

Wallet native startup readiness was76targets;the final resource-sample
snapshot is80catalog/80READY/35required,480RPCquery admissions,0RPCerrors,
0cold Trigger skips,2creations/0closures,no control pending.32152capacity-deferred
occurrences are background admission/retry counts,not distinct tokens or RPC
calls. The first resource snapshot lacks wallet diagnostics;it is Unknown,
not an initial zero. Durable management fees310000lamports are cumulative;
this run paid only10000lamports.

| Process | Peak RSS MiB | Mean CPU,one core % |
| --- | ---: | ---: |
| Searcher | 353.19 | 19.30 |
| Executor Client | 16.53 | 0.45 |
| Monitor | 19.55 | 2.61 |
| User-managed proxy | 942.31 | 18.08 |

All754landed records have terminal/detail/financial/index evidence. The12pair
indexes also matched. SQLite quick_check is`ok`,internal producer sequence gaps0,
source/binary hash mismatches0. This does not prove zero raw-feed loss. All4
exit checks are0;the owned applications stopped at11:35:16.097in reverse order.
The user-managed proxy remains running. No automatic restart,window extension,
fee/strategy/Program change,commit or push was made. Exact leader execution
milliseconds,complete routed/v1 coverage and future profitability are not
established by this run.

## Retained evidence

All paths below share this run directory; no former run is overwritten.

- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/monitor.log`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/searcher.log`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/executor.log`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/monitor.sqlite3`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/smoke-report.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/smoke-report.broadcasts.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/smoke-report.monitor.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/actual-trading-window.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/final-analysis.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/amount-acceptance-analysis.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/burst-pair-indexes.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/activated-target-versions.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/resources.jsonl`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/observation-ended.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/stopped.json`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/native-config-preflight.log`
- `/root/mev/arb-runtime/runs/shred-ams-http-live-10m-20261113T031926Z-6e19cb/report-export.log`

# Thirteen-profile Shred exploratory Smoke — 2026-11-16

User authorized this funded exploratory run after privately updating all13permissions. New-profile real qualification remains separate from permission to test.

- Source: main `d89a6b95e36201b8a7d17c796b86170f9b86fcf8`; clean before preparation. Actual project Rust/Cargo1.89.0. Three Linux Release applications rebuilt with `--locked --offline`; no dependency or Program change.
- Effective trading window: **2026-11-16T08:53:43.913+00:00–2026-11-16T09:13:43.913+00:00**, exactly1200seconds. Asia/Shanghai: **2026-11-16T16:53:43.913+08:00–2026-11-16T17:13:43.913+08:00**.
- Native wallet startup22.098seconds is outside that window. User launched Executor manually. Stop reason `duration-limit`; no window extension or automatic repeat.
- Runtime directory: `/root/mev/arb-runtime/runs/shred-thirteen-live-20m-20261116T083529Z-8558c0`.

## Actual envelope and deployment scope

- `shred-early`, Yellowstone ingestion, material-event selection/scheduling; strict local pool/wallet readiness and executed fallback retained.
- Official AMS HTTP Helius SWQoS-only Sender, explicit regional-HTTP opt-in; best-direction/dynamic0.005–0.25WSOL, CU350000, price300micro-lamports/CU, tip5000lamports.
- Interval20ms; Burst1000ms/50attempts; activation1000ms; total broadcasts30000; new-target ATA attempts60.
- ATA create/guarded-close enabled, catalog80,idle300seconds; rent cap0.2SOL,rolling24h100creations,cumulative maintenance budget0.2SOL. Existing ownership/draining/expiry/fund protections retained.
- Signer public key: `DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`.
- Native configuration parser accepts all13requested permissions. New independent profiles: `pump-app-limit-sell`, `axiom-pump-extended-buy`, `pump-buy-exact-quote-v2`; real full-client gates were unpassed before this exploratory run.
- Final pre-launch fence initially detects Kipseli469687506→470068239. Three bounded native configured MONITOR_RPC_URL reads capture atomic bank470070325/73accounts. Five same-bank old/new-code controls have identical logs/errors/CU; original fails before Pump, four controlled Pump components exactly match unchanged production prediction/executed numeric fields. No Kipseli invocation or successful whole route. OKX canonical IDL and other7code images unchanged; Pump469811067 was reviewed separately.
- Run-local operational fence checks these separately controlled current headers; historical specs/locks are NOT refreshed. All15headers match at handoff and after shutdown. This is limited component/version evidence, not all-profile acceptance.

## Exact-manifest outcome

| Metric | Result |
| --- | ---: |
| Material Event / Trigger / Burst | 144 / 7 / 3 |
| Participating Burst tokens | 2 |
| Submitted / ACK | 136 / 136 |
| Successful / reverted / expired / unknown | 0 / 136 / 0 / 0 |
| NoProfitableDirection / QuoteIncomplete / other chain error | 136 / 0 / 0 |
| Terminal / details / financial / block-index completeness | complete / complete / complete / complete |
| Missing details / indexes / unresolved / all-fee metrics | 0 / 0 / 0 / 0 |
| Network + priority fee | 694280lamports = 0.00069428SOL |
| Chain-verified paid Sender tip | 0lamports, rolled-back transfers |
| Gross WSOL delta / net after arbitrage transaction fees and tip | 0 / -694280lamports |
| CU P50 / P95 / min / max | 71133 / 72327 / 69269 / 72327 |
| Local submit→ACK P50 / P95 / max | 0 / 1 / 2ms |

ACK measurements are integer milliseconds;0means sub-millisecond/truncated resolution, not zero network time. ACK is provider reception, not inclusion. ATA fees/rent are separate and excluded from the arbitrage net figure. Client `smoke-report.json` contains monitor-pending placeholders: final chain authority here is `smoke-report.monitor.json`, exported by the Release Monitor with this database and exact `smoke-report.broadcasts.json` manifest.

All7Triggers were received and all were executed evidence. Three start Bursts; three fail local wallet readiness; the remaining same-target Trigger refreshes Burst3context without restarting/extending it (explicit09:06:19.625974UTC log). No freshness/capacity/blockhash tick-skip record or corresponding known marker observed.50TPS is configured spacing, not sustained market-wide throughput; actual Burst broadcasts44/46/46.

## Burst samples

All three sources are Yellowstone executed fallback. Block identifier below is slot; indexes are zero-based, confirmed `getBlock/signatures` matches. Exact chain millisecond execution time is Unknown; local Monitor terminal observation includes collection delay.

| Burst | Broadcasts | Trigger slot/index | First transaction slot/index | Detection→publish | Detection→submit | Submit→ACK |
| --- | ---: | --- | --- | ---: | ---: | ---: |
| 1 | 44 | 470071907/139 | 470071908/170 | 74ms | 75ms | 0ms |
| 2 | 46 | 470072667/129 | 470072669/197 | 18ms | 18ms | 1ms |
| 3 | 46 | 470075103/365 | 470075105/194 | 27ms | 29ms | 1ms |

### Burst1

- Trigger signature: `5oQnmiy2k7GSsGUtmjLzEPAFMtZvtpu6NcxzaMip5kiQD5Bw6ZRiuxLvgzSJk7pSwD6pGBThcRv4MCkUx6XRdaDD`.
- First submitted signature: `3UG7KP7gJuEsMr6KCZTWaKhbzFx5FLKdCqwqGSt4PZWbhkpdKaK7Q1V9ww6ykFGao6bPaMp1MkPh1A2AXsXb7amW`.
- Shred fallback reason: Live Entry ALT lookup unavailable at+302us; retrospective execution-loaded keys still do not make this DFlow call supported. Do not substitute later ALT for original ingress.
- Local event-emission timestamps (UTC):
  - material-event-detected: `2026-11-16T08:54:55.024+00:00`.
  - trigger-published: `2026-11-16T08:54:55.098+00:00`.
  - trigger-received: `2026-11-16T08:54:55.098+00:00`.
  - burst-started: `2026-11-16T08:54:55.098+00:00`.
  - build-succeeded: `2026-11-16T08:54:55.099+00:00`.
  - broadcast-submitted: `2026-11-16T08:54:55.099+00:00`.
  - broadcast-acknowledged: `2026-11-16T08:54:55.099+00:00`.
- Entry receipt precedes executed-material ingress by 93.137ms in the monotonic same-signature trace. Wall-clock emission timestamps and ingress offsets are distinct measurements; no absolute Entry wall-clock time is invented.

### Burst2

- Trigger signature: `26YQD4xPnHfZFyg7K9b2jQdfyM3eaP2NQ2jeBB6RLYBtNeDcBANQDtJ2T68mUQ1XQLzgEHScLpd6C5zzrwTnheLz`.
- First submitted signature: `3gzKvsvsLSq6kcAdaxWSk9zHzodPaP1MKx2sZCiwbBjgy5TcTHkmdMuA3pq2W4atqcsg7cKpsr26R1Q9bQ24xb5j`.
- Shred fallback reason: No supported target program at+1374us. Outer programs sa12qbQyuQqEaDcEqEPKmZEGTdzSMaqj87nKRYbE3QE and va1t8sdGkReA6XFgAeZGXmdQoiEtMirwy4ifLv7yGdH are unadapted; no platform name inferred.
- Local event-emission timestamps (UTC):
  - material-event-detected: `2026-11-16T08:57:38.503+00:00`.
  - trigger-published: `2026-11-16T08:57:38.521+00:00`.
  - trigger-received: `2026-11-16T08:57:38.521+00:00`.
  - burst-started: `2026-11-16T08:57:38.521+00:00`.
  - build-succeeded: `2026-11-16T08:57:38.521+00:00`.
  - broadcast-submitted: `2026-11-16T08:57:38.521+00:00`.
  - broadcast-acknowledged: `2026-11-16T08:57:38.522+00:00`.
- Entry receipt precedes executed-material ingress by 152.340ms in the monotonic same-signature trace. Wall-clock emission timestamps and ingress offsets are distinct measurements; no absolute Entry wall-clock time is invented.

### Burst3

- Trigger signature: `2y11dLEF7yozWj3BM2Xt8x8FE5qRWMXYLhqr5gkBW1xhCijn4sr1va5tXgTSQ3ifCiyjcJZrAKo5ewWywvSwZRo3`.
- First submitted signature: `2djS2NYUyXfhSXcxgF3ArJWEhqkWwef9ymoorGTj9Pp6jKKyf41ffNtEMmYiqXGoiKd9r2hTCeH1gXyWajM132Tu`.
- Shred fallback reason: ALT ready+964us; OKX route-instruction-unsupported+983us. This envelope does not match the current attributed OKX branch; setting its profile permission does not authorize arbitrary OKX routes.
- Local event-emission timestamps (UTC):
  - material-event-detected: `2026-11-16T09:06:19.596+00:00`.
  - trigger-published: `2026-11-16T09:06:19.623+00:00`.
  - trigger-received: `2026-11-16T09:06:19.625+00:00`.
  - burst-started: `2026-11-16T09:06:19.625+00:00`.
  - build-succeeded: `2026-11-16T09:06:19.625+00:00`.
  - broadcast-submitted: `2026-11-16T09:06:19.625+00:00`.
  - broadcast-acknowledged: `2026-11-16T09:06:19.626+00:00`.
- Entry receipt precedes executed-material ingress by 236.597ms in the monotonic same-signature trace. Wall-clock emission timestamps and ingress offsets are distinct measurements; no absolute Entry wall-clock time is invented.

## Shred and new-profile observation

- Exact journal window:7397positive prediction observations;6536successful counterparts,861known target failures,0unmatched. These are mostly non-material observations, NOT7397major signals. All recorded prediction evidence uses strictly prior-slot state.4552/6536rounded movements equal; other quote/movement differences are not all attributed or declared acceptable.
- Local receipt lead P50/P95133.116/249.314ms; estimate-ready lead131.574/247.811ms for6536successful counterparts. Signed negative leads remain retained. Broader diagnostic comparisons6719are a separate population.
- Exactly1major prediction and0predicted Triggers/Bursts. Signature `4AmCcLySVVsdJoQYmpWskogQ22iTcSM7n3yF6KwATLtcQqeRmGgbJmkJ88fMGqz1ksZCnLZLQjHukbMLURzU6bjb`,slot470073291,cohort470073289. Entry estimate+846us; main observation+1393us; local route rejection+1570us; executed-material+104867us. Monitor records `prewarm-current-event-skipped`; later executed local validation rejects all Meteora quote windows as empty. No Trigger/client/send. Successful target counterpart does not prove an executable/profitable arbitrage route.
- Bounded router audit: new `pump-buy-exact-quote-v2`622recognized/188prediction-start/80estimated;434outside intersection,101history unavailable,7unsupported impact. Of80retained cohorts,78have unique successful Monitor counterparts:77exact quote and76exact rounded movement;2unmatched/ambiguous remain Unknown,1quote/2movement differences remain open. New limit/extended profiles have0recorded identities; absence is Unknown, not zero chain traffic. None of the three new profiles closes the qualified Trigger/client real gate.
- Nearest periodic counter delta:46581decoded batches/1536976transactions,Legacy411591/v0474012/v1651373,157079intents;1190unknown-state/38unsupported-impact/7595nonmaterial/1material;0decode-budget/unsupported/malformed rejects. Counter endpoints differ from the exact1200s event window; these are not exact packet totals.
- Exact-window transport logs:354intent-queue rejections; no observed raw-Entry-full,primary/Entry/full-account reconnect,429or frame/compression warning. Diagnostic contention delta62853/export drops0,ALT background-hint drops10016(best effort). Monitor queue_dropped alone cannot prove zero raw loss. Background ALT successes2386(atomic-counter delta); diagnostic lookup-ready227444/local-unavailable14580 are lossy observations, not a certified cache hit ratio.

## Readiness, RPC, accounts and resources

- Source-ready240/240samples; Searcher READY59–62. Event-path RPC fallback0; local-hit counter delta200/local misses16. Background baseline reads1356,failures373all minimum-slot,rate-limit0. This does not mean the whole system performs no RPC.
- Wallet native lifecycle counts:27confirmed creations/23closures, including startup/ending scope. These are diagnostic confirmations, not a receipt-by-receipt financial audit. Budget epoch resets only this run creation allowance; rolling24h and cumulative fee/rent limits remain binding. No wallet/journal/receipt file inspected.
- Wallet diagnostic READY0–68,8zero samples: first08:59:06.319UTC,last09:02:55.629UTC,first later nonzero09:03:32.618UTC. This is a sampled interval, not proof of uninterrupted zero availability. Three client `wallet-prewarm-not-ready` skips;17Searcher current-event skips and1local empty-window rejection. Subsequent wallets recover; underlying zero-READY cause remains to be isolated, not attributed solely to control_pending.
- Final wallet budget diagnostics show78643480known rent subtotal and1675000reserved-or-paid maintenance lamports. The latter includes historical reservations/payments and is NOT this run paid fees. Exact maintenance fees, rent paid/returned remain Unknown; never add them to arbitrage fee totals or replace Unknown with0.
- Peak RSS MiB:Searcher294.03/Monitor14.50/Executor16.12/proxy897.87. Mean CPU as one-core percent30.33/2.14/0.32/9.58. Periodic sampling is not an isolated benchmark.
- SQLite quick_checkOK; internal producer sequence gaps0; source/release hashes unchanged; all four Executor/tee/report/completeness exits0. Owned Executor exited normally; Searcher/Monitor stopped09:13:47.573UTC. User proxy left running.

## Evidence and follow-up

All runtime files are under `/root/mev/arb-runtime/runs/shred-thirteen-live-20m-20261116T083529Z-8558c0`:

- `monitor.log`, `searcher.log`, `executor.log`, `monitor.sqlite3`.
- `smoke-report.broadcasts.json` (exact manifest), `smoke-report.monitor.json` (final chain/financial report), `smoke-report.json` (client ACK/placeholders).
- `final-analysis.json`, `impact-acceptance-analysis.json`, `latency-report.json`, `burst-pair-indexes.json`, `burst-and-eligible-traces.json`, `activated-target-attribution.json`.
- `wallet-readiness-timeline.json`, `router-profile-observation.json`, `resources.jsonl`, `stopped.json`, `build-proof.json`, `native-preflight.json`, `deployment-handoff-reviewed.json`, `deployment-after.json`, `okx-recheck/`.

Transaction terminal/detail/financial/index collection is complete; no background result repair is currently required. A later read-only snapshot export can use the existing `finish-report.sh` with the same explicit database/manifest and the Release Monitor; preserve the existing report before choosing a different output. Any new funded run needs its own authorization and directory.

Next investigation:wallet certificate availability during maintenance,original Entry ALT coverage,unadapted wrappers/OKX envelope,and the eligible prediction route-window rejection. New parsing or readiness changes require a separate scoped task; this run did not change production code,dependencies,Program,strategy thresholds or actual private configuration. These results are neither an audit nor a profit guarantee.

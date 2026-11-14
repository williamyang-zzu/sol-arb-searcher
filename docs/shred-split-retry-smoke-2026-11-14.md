# 2026-11-14 Shred20-minute Smoke retry

Base `7bb8a61b0343657dfa81858265046212b1f963d0`; committed wallet pending-record fix. User manually launched the sole real Executor. No automatic retry, Program/ABI/dependency/strategy change, systemd/deploy, or account-state inspection by tooling.

Effective window **13:38:41.856514–13:58:41.856514 UTC**,1200seconds, native `duration-limit`;27147ms wallet startup excluded. Same authorized bounds:30000total broadcasts,1s/50attempt Burst,20ms spacing, dynamic0.005–0.25WSOL/best-direction,CU350000/price300micro-lamports,configured tip5000lamports, official AMS HTTP SWQoS-only. Up to60NEW ATA attempts, guarded creation/close,80catalog,idle300s,rent0.2SOL,rolling24h100creations,cumulative maintenance fee0.2SOL. No guard was relaxed.

## Exact-run result

- 171Material Events;8Triggers published/received;6Bursts across4Tokens.7Triggers/5Bursts executed fallback;1Trigger/1Burst predicted movement.
- 254unique manifest broadcasts,254ACK,254landed/reverted,0success,0expired,0unknown. All254errors are `NoProfitableDirection`;0`QuoteIncomplete` and0other classified errors.
- Terminal/details/index/financial evidence complete; missing each0. Native Executor,tee,Release Monitor export and completeness exit0; Monitor SQLite quick-check ok; no internal producer sequence gaps observed.
- Arbitrage transaction fees1296670lamports (0.00129667SOL),paid tip0,gross WSOL delta0,net after transaction fee+actual tip **-1296670lamports**. Reverted tip transfers do not establish payment of the configured5000lamports. Account maintenance fees/rent are excluded.
- Average74384CU;P50=83858,P95=86937,range60239–86938. ACK elapsed P50/P95 recorded0ms,max2ms; zero is integer-millisecond quantization, not zero physical latency. ACK is receipt, not inclusion.
- No explicit context-refresh,Sender-capacity or stale-blockhash tick-skip event/log was observed. Broadcasts per1s Burst are43/39/47/37/43/45: configured50TPS is not achieved50TPS.
- Of two non-activated Triggers,one failed the original-ingress wallet certificate-expired gate;one same-target activation merged into the existing Burst without restart/extension.

## First-transaction timing samples

Times below are local event emission/observation deltas in milliseconds, not exact on-chain execution times. Predicted source means estimate arrival in the main signal flow; it is later than raw Entry receipt. Same-ms deltas retain timestamp resolution limits. Only our first transaction index is stored here; original target indices and relative same-slot ordering were not independently queried.

| Burst | Source | Broadcasts | Observe→publish | Publish→receive | Receive→Burst | Burst→submit | Submit→ACK | Observe→submit | Target slot→first slot | First index |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| 1 | executed | 43 | 95 | 0 | 0 | 0 | 1 | 95 | 469348533→469348534 | 140 |
| 2 | executed | 39 | 178 | 0 | 0 | 0 | 1 | 178 | 469348741→469348742 | 131 |
| 3 | predicted | 47 | 2 | 0 | 1 | 0 | 1 | 3 | 469348775→469348775 | 193 |
| 4 | executed | 37 | 199 | 1 | 0 | 1 | 0 | 201 | 469350166→469350172 | 274 |
| 5 | executed | 43 | 105 | 0 | 1 | 0 | 0 | 106 | 469351400→469351402 | 205 |
| 6 | executed | 45 | 45 | 0 | 0 | 0 | 1 | 45 | 469352301→469352303 | 144 |

Burst3 is the predicted full-chain sample. Entry local receipt leads its successful Yellowstone counterpart by6468µs; estimate-ready leads by5617µs. Predicted and executed quote/movement agree exactly. Baseline slot469348774 is strictly earlier than target469348775. Local estimate observation13:43:21.937UTC→Trigger publication.939→Burst/first submit.940→ACK.941. First landed in the target slot469348775 at index193; this alone does not establish ordering against the original target. The47attempts all reverted without profit.

Paired public signatures (full operational samples):

- Burst1 target: `2TJxfCQV3XiKUvcpSL6BDmmuTXymV4KsLaqmRynf9Xq9xBxM1uf1BUD5WUZG2LTBhQydVd12WSJ1kAZxxrHfMDvP`;slot469348533.
  First: `3gqAutPf5j4o1n2ZQ3QG2hd2G83k57fSZ7v5ypvxnDYw3xwGgyMm4DguWmxNnY38UgWbYDysRSemHDut4L9KBTeE`;slot469348534,index140.
- Burst2 target: `3vT3AimxFiyy2iinEfecN3kfJFHvTVR4wgWQyqvCJoz1bTEE33dRYB96xdc9aWEVw97ky2aNs7ycSnz52HCpYbYN`;slot469348741.
  First: `4ZFFeadtodxHR5j1gw2WDnF9se1UgZbp5GoGtcVupnsa3LsmbhkBf6cPXtfXw1Q1Z1MzvQXbdNL4bAT7mJmNMCFU`;slot469348742,index131.
- Burst3 target: `5P5LxnhPb88Ea1nonPNU5owuGbnWMNVqRwUYYVcU7XVbfUxcW6fK3EhtGaY8MT4fn1wHYPKwi4YKg3385HTNDeZd`;slot469348775.
  First: `35mLRpA6cQkAkqRkRX1hH22x8PwhoHXLiHzzdF3PAzpUrjGegPe9BEbMPV8Zpf8KYAsbqq3AgaduoKg5b38C8hU`;slot469348775,index193.
- Burst4 target: `2CXtrA5srsnVfRw3G617wKdnvKyTJyTsQMkw2AdogL5Se35DUqwe4URQkD61Erh3G4JKKCmZYwwLeTboTWnSnEFA`;slot469350166.
  First: `3NvUdHxrd5sBFdqdAtWp94hPG4s1Aaq1yRi9k4GF2zAj2bydpP2QT8m4sT3VxeJQn91Mx2zCyMg6FXpFAQL1MQVu`;slot469350172,index274.
- Burst5 target: `eMHmtvrKRuggS6PHECy3HDwQDjhnkwMMA9nVpNsfJJ3RhFa7kZVkeP2xXm6jgqtjydPJVumqZ2jwaiKC76hRzH6`;slot469351400.
  First: `2KHmFCKVQsBkJQabVNTBJe9TkZ6RU7LqzAW9eciTL6FXy4jSnFEQGngny9r1tPhmuEgW9prj8JL3ujgAHzajJh6Y`;slot469351402,index205.
- Burst6 target: `fqFQ3CrcPwY5fAcktQ1mwSrsyzt9nFo5ZbpCmEBbP8xva9KYNLzXNt8iNgqAff8577UEozJA6oW3t8Vjq3Ygxqf`;slot469352301.
  First: `5yfePSYMUEP2kCxq4uTEM7QowQRoMWJQByg59smCkp1BXJifD3rdAz3fcSbBHNHQEUj39MHwrGgBY1WYVyCciWoL`;slot469352303,index144.

## Operational limits and unfinished acceptance

Wallet recovery no longer panicked; final periodic native diagnostics show69catalog entries,55READY,20Create reconciliations and29Close reconciliations,0capacity deferrals,0wallet RPC errors. Counts may include pre-run pending recovery and are not an exact new-operation manifest. Exact maintenance fees/rent remain **Unknown**; runtime wallet manager files/receipts were not inspected or edited by tooling. The cumulative reserved-or-paid ledger is not a per-run paid-fee total.

Wallet READY is still unstable:10of38diagnostic samples show0,maximum71. These samples do not establish continuous downtime. One client Trigger was skipped for an expired certificate. Background/control scheduling versus certificate renewal needs separate analysis; this Smoke does not certify stable wallet readiness.

Source readiness240/240five-second samples;Searcher READY25–62. No observed live HTTP429,compression/frame failure or stream reconnect. Sampled event RPC fallbacks0. Background prewarm baseline1724reads/293failures,including290minimum-slot rejections;this is separate from local event preparation. No real endpoint is copied into evidence.

Entry counters sampled over1200.000966seconds:53067batches,1724258transactions (483615Legacy/581978v0/658665v1),0decode rejection;periodic predicted_material1. Queue evidence remains incomplete:sampled intent queue drops442,exact-window transport logs443intent drops;raw-batch trace received/enqueued mismatch5. Diagnostic busy67275 means traces can be lost. These counters have different collection boundaries and must not be summed or represented as zero overall loss.

Exact305estimated observations:301successful-execution matches,4known failed targets,0unmatched among that selected set.292/301movement values exact;9differ by -5..+4bps and need attribution. All selected matches retain the same pass/fail admission classification;this is not universal accuracy. Supported matched receipt lead P50=11.564ms/P95=34.705ms;estimate-ready P50=10.593ms/P95=33.532ms. Broader diagnostics include304numeric comparisons/295exact and use a different boundary. New split/Stbot profiles are not individually accepted merely because this exploratory run completed.

Peak RSS/meanCPU as percent of one core:Monitor15.20MiB/1.49%,Searcher345.86MiB/28.49%,Executor16.25MiB/0.32%,proxy886.96MiB/14.79%. Best-effort samples exclude unrelated processes.

Observer stopped Searcher then Monitor by13:58:44.215581UTC after native Executor exit;manually managed proxy remains running. Deployment-after fence matches. No automatic subsequent test/account operation. All files preserved. Profitability, unsupported transactions and per-new-profile parity remain separate from successful run completion.

## Follow-up: why five Bursts used executed fallback

Same-head production-parser replay uses six bounded `getTransaction` calls via
internally selected `SEARCHER_RPC_URL`,1s pacing,0current-account probes,no
fallback/retry/redirect or wallet/signing/account operation. Original signature,
slot and executed lookup-key counts validate. Runtime trace and replay are
separate evidence: replay cannot recreate an absent historical local cache.
All five fallback signatures have successful Entry wire-decoding witnesses.

| Burst | Message | Entry→local executed observation | Specific support boundary |
| --- | --- | ---: | --- |
|1|Legacy|10.082ms|Direct Pump `sell_v2`,17accounts/24bytes,discriminator `[93,246,130,60,231,233,64,178]`. Current pinned decoder does not accept this instruction/schema;runtime `extract-unsupported`.|
|2|v1|12.959ms|Jupiter `route_v2`,single-hop `PumpSwapSellV4`,31accounts/40bytes,platform fee85bps. Generic plan requires fee0;runtime prefilter `no-supported-target-program` rejects before allowlist/cohort.|
|3|v1|6.468ms|Recognized `pump-app-sell`,qualified prior-slot state and exact estimate;predicted Trigger/Burst passed.|
|4|v1|16.968ms|Four outer swaps:Raydium AMM→DLMM→Pump→DLMM. Unknown Raydium program plus multiple known swaps is outside single-swap extraction. Individual Pump and DLMM instructions replay-decode successfully;whole envelope `extract-unsupported`.|
|5|v1|8.382ms|Jupiter `route_v2`,first step `DynamicV2`,3steps,platform fee50bps,86accounts. Outside single-hop and the exact two-leg split profile. Same-code replay prefilter false/extraction unsupported. Live trace ends after wire-decode;its missing rejection-stage witness remains Unknown.|
|6|Legacy|13.846ms|Same unsupported direct Pump `sell_v2`17account/24byte layout as Burst1;runtime `extract-unsupported`.|

The two new Jupiter profiles are exact shapes, not permission to predict all
Jupiter transactions. Changing allowlist alone cannot remove these earlier
parser guards. Pump instruction `_v2` is independent of Solana message `v1`;
Burst3 itself proves successful v1 prediction. The sell_v2 rejection is distinct
from the previously fixed old buy24/25byte optional-volume compatibility.
These five had no qualifying extracted prediction reaching cohort estimation;
no per-event slow RPC or missing wallet ATA is established as their fallback
cause. The separate one expired-wallet Trigger skip remains a different event.
Yellowstone can decode successful program logs/CPI execution evidence afterward;
Entry prediction must identify the supported effect before execution.

Evidence: `fallback-audit-input.json`, `fallback-audit-transactions.jsonl`,
`fallback-attribution.json`, captured runtime traces and temporary offline
wire-decoder helper under `verification/`. No production code/settings, Program,
strategy threshold, stream lifecycle, account state or running service changed.
The five reasons are diagnosed; these unsupported protocol/route capabilities
were not implemented by this follow-up. Future scope: separately evaluate Pump
sell_v2 first (two cases),fee-bearing single-hop next,then dynamic/multi-swap
routes with explicit attribution proofs;do not relax guards as a workaround.

## Evidence and read-only re-export

Run directory:

`/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a`

Logs: `monitor.log`, `searcher.log`, `executor.log`. Database: `monitor.sqlite3`. Exact public-signature manifest: `smoke-report.broadcasts.json`. Native/client and Release Monitor reports: `smoke-report.json`, `smoke-report.monitor.json`. Analysis: `final-analysis.json`, `impact-acceptance-analysis.json`, `impact-correlations.json`, `latency-report.json`, `postrun-review.json`. Shutdown/deployment: `stopped.json`, `deployment-after-status.json`, `deployment-after.json`.

Absolute artifact links:

- [monitor.log](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/monitor.log)
- [searcher.log](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/searcher.log)
- [executor.log](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/executor.log)
- [monitor.sqlite3](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/monitor.sqlite3)
- [smoke-report.broadcasts.json](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/smoke-report.broadcasts.json)
- [smoke-report.monitor.json](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/smoke-report.monitor.json)
- [final-analysis.json](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/final-analysis.json)
- [postrun-review.json](/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/postrun-review.json)

No arbitrage record currently needs a follow-up query. Re-export existing SQLite+manifest without network/signing or funds operations, choosing a new output name:

```bash
cd /root/mev/sol-arb-searcher
MONITOR_DATABASE_PATH=/root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/monitor.sqlite3 \
  target/release/sol-arb-monitor smoke-report \
  --manifest /root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/smoke-report.broadcasts.json \
  --output /root/mev/arb-runtime/runs/shred-split-retry-live-20m-20261114T133401Z-516d1a/smoke-report.monitor.recheck.json \
  --wait-ms 0
```

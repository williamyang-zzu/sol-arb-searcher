# Nine-profile exploratory mainnet Smoke — 2026-11-15

Completed funded experiment, not a security audit, profitability guarantee or
acceptance of all new-profile behavior. The user explicitly enabled nine early
permissions despite previously open profile/client gates. DFlow stays unsupported.
Executor was launched manually by the operator; no automatic funded retry.

## Code, preparation and bounds

Base main HEAD `218f8039bc6ead48a82b9c0b12393c2a5eb94e6f` plus the documented
uncommitted OKX evidence/lock/test renewal. Production hot-path Rust, Program ABI,
fees, strategy policy and dependencies were unchanged. No commit/push.
The first preparation expired without an Executor or trading window; its old
artifacts remain separate. Renewed preparation rejected the changed Kipseli
image. User chose revalidation before keeping nine permissions. See
[bounded new-deployment verification](okx-shred-compat-2026-11-15.md).
Five renewed Pump component comparisons passed; all whole messages failed later
and did not invoke Kipseli. This is not Kipseli/whole-route acceptance.

Rust/Cargo1.89.0 selected by project pin. Fresh locked/offline three Release
binaries and deployment example built. Five OKX wire/evidence tests, four adapter
tests, strict workspace/all-target Clippy, format and four no-network Bash wrapper
cases passed. Full workspace was not rerun for the evidence-only change; previous
620passed/3external ignored is historical. Repository zsh fixture not run: zsh
unavailable. No installation or dependency upgrade.

Monitor->Searcher started07:30:01UTC; Entry/history/Synced/source/prewarm readiness
accepted07:33:02.644696UTC after60.9stable seconds. User started the client at
07:36:57UTC. Native wallet-ready marker07:37:20.428UTC starts the exact1200second
trading window, ending07:57:20.428UTC by duration limit. Beijing time is
**15:37:20.428–15:57:20.428**. Startup23289ms is excluded.

Runtime: shred-early/material-event, Yellowstone authoritative account/executed
fallback, strict local pool and wallet prewarm. Official AMS HTTP SWQoS-only
Sender, operator-authorized plaintext endpoint use. Best-direction/dynamic
0.005–0.25WSOL; CU350000,price300micro-lamports,tip5000lamports;20ms spacing;
Burst1second/max50attempts,activation maximum1000ms;total cap30000broadcasts.
Nine permissions: pump-app-sell,axiom-pump-sell,axiom-pump-buy,
jupiter-pump-split-buy,stbot-pump-sell,pump-sell-v2,jupiter-pump-fee-sell,
pump-isolated-buy,okx-pump-split-sell.
Operator-confirmed signer `DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`.
Account bounds:60NEW ATA attempts,catalog80,create/guarded-close enabled,
idle300seconds,rent cap0.2SOL,rolling24h100creations,cumulative maintenance cap0.2SOL.
Existing durable budgets/state were reused. Tools did not inspect actual .env,
wallet,journal,operation-receipt files,process arguments or environments.

## Exact trading results

| Measurement | Result |
| --- | ---: |
| Material Events | 168 |
| Trigger published / received | 12 / 11 |
| Burst / participating Tokens | 5 / 3 |
| Predicted / executed Burst sources | 0 / 5 |
| Built / broadcast / ACK | 167 / 167 / 167 |
| Successful / reverted / expired / unknown | 0 / 167 / 0 / 0 |
| NoProfitableDirection / QuoteIncomplete / other chain errors | 149 / 18 / 0 |
| Missing terminal / details / financials / block indexes | 0 / 0 / 0 / 0 |
| Arbitrage transaction fees | 852535lamports (0.000852535SOL) |
| Actual chain-paid Sender tip | 0lamports |
| Gross arbitrage WSOL delta | 0lamports |
| Net after arbitrage transaction fees and paid tips | −852535lamports |

All failed transactions still paid transaction fees. Configured tips are not
assumed paid: Monitor chain metrics show zero paid tips for these rollbacks.
The financial completeness above covers the167manifest arbitrage transactions,
NOT separate account maintenance or total wallet balance change.
CU min/P50/P95/max:63891/67375/109289/109325;mean70900.
ACK latency min/P50/P95/max:0/0/1/2ms at integer-millisecond resolution;
zero is not zero physical latency. ACK is reception, not chain execution.
50TPS was a configured maximum cadence, not sustained observed throughput.

One queued Trigger was evicted to preserve freshness before client receipt.
Of11received,2failed wallet certificates,2updated same-target context without
restarting a Burst,2recorded same-target activation without restart,and5started
Bursts. No missing internal Monitor producer sequences were found; this does not
prove complete raw Entry ingestion.133route rejects were target-not-in-universe;
20Searcher cold/local-unavailable events were skipped,4local route checks found
all eligible Meteora quote windows empty. No event was rescued by later RPC.

## Burst latency and retained identities

Times below are local event/submit timestamps, not exact chain execution time.
Index is zero-based. The trigger's historical block index was not additionally
queried. Full signatures and timing stamps are retained here and in JSON.

| Burst | Broadcasts | Detect→publish ms | Detect→first submit ms | First submit→ACK ms | Trigger slot→first landed slot / first index |
| --- | ---: | ---: | ---: | ---: | --- |
| 1 | 37 | 216 | 217 | 0 | 469650926→469650928 / 73 |
| 2 | 18 | 29 | 30 | 0 | 469651769→469651770 / 481 |
| 3 | 38 | 199 | 200 | 1 | 469651837→469651839 / 26 |
| 4 | 45 | 43 | 43 | 1 | 469652109→469652111 / 129 |
| 5 | 29 | 394 | 396 | 1 | 469652823→469652825 / 203 |

Each first transaction reverted. Publish→receive0–1ms,receive→Burst0–1ms and
Burst→first submit0ms at recorded precision. These are event emission stages,
not complete physical transport times. Slot differences are not converted to
an exact elapsed duration. Monitor's later terminal receipt is not landing time.
30ticks were skipped awaiting refreshed execution context, all in Burst2;
Sender-capacity and stale-blockhash skip markers were0. Burst counts were not
forced to50; original age/expiry and context protections remained enabled.

1. Trigger `FzuYdn8hTWFHtwkVQ1VHDLDNWgXyhwRyiXHGZAaShEWZNVscuxPEcaHrAXsQJbGu9gxzh1tY45Rvx4Dxm3u7mNn`.
   First `EXSJgWfUChLQtDymkNFKWUKA3uLVbQD1YWcnXfTcWA7nHQpohRYwGhZCWnyPBiSm1q6RicjXnUvYAaPpohCJ46h`.
2. Trigger `A3upqRJDezJefsaqfU7Xpk7nwZNLe9itVJm1cyTg65QDxPcw7sK5BMvfPpXTRtWEMg54VmX4U7gCw9Fu5ayoTEb`.
   First `4wkVcgvqogDNtzzCsSbw2u9zuyLSKN3nifkHNsXZVmZBtjhvMU2pvZX3N3bzBpkV11E8dSMDmvDdUbo1nqRf16x1`.
3. Trigger `4n3gUBrcuGWrXdfhat1RJCcHLHFEARqPy4Y4PeYis2PCTq4rFGi9wMe4GWP7k16Wx9cdt1Tso1Crd2XLvbTaP6M7`.
   First `2SC8KmCBZ6Eb9tugugdPbFJQNZJxTvhvrjJAUDDXvporcciSTuMG17dkeoVidaCFwB2jydyp6JgNL3jiNTbsyihE`.
4. Trigger `4z9JxdeAuP4Zu6iW9F5A6TPhtk5fmMgGruedEjDf6mRKHhf58SP3Gbs2LasngPZADHxhYqHawW7finp8JNBGrnAN`.
   First `4LwKFKwP5aTqkt2ftTK9fk3S8PQqBro1wjV7Ft9dCbZA26t1YiqTqtp2U5VwtZ59nnSnhWLpGc6wWt5UDR4CJrgL`.
5. Trigger `4LV2EyAJEzE2P5YLkSfzheCgRQcKipD8jwkyL3V2Hau9V6tHPCV46HgmmLr2BTFwTxMayzVgdnuYNNz8uUbD2RSW`.
   First `2vh3EEwN3YFAiRgQb5kXH1wLWAFQyHgT1onC4ruBfNbFK7ZW3hB5VNuPARRH8HwdYG7rTvQvakwfhnYTmWPr2tWD`.

## Shred evidence and remaining gaps

All5activated originals arrived through Entry and were v1. Native same-signature
traces show no-supported-target-program for Bursts1/2/4/5 and route-account-layout
forBurst3, rather than a v1 decoder rejection. Platform names were not inferred.
No new router implementation or permission was added during the live window.

887positive numeric observations reconcile to880successful target counterparts
and7known target failures,0unmatched within this observed subset. This is not
coverage of all Entry transactions. All887retain strictly prior-slot version
proofs. Movement is exactly equal in823/880;nominal quote equal in408/880.
Remaining differences are NOT individually attributed in this task and must not
be called all-parity passed. Receipt lead P50/P95=118.631/220.174ms;
estimate-ready lead P50/P95=116.953/219.265ms,using local receive comparisons.

One observed estimate passed both existing material gates:
`5W78QFVHPB7JoWTaLoMK54wtncJa3bM5gHJAmNAgXgJW5L42ZkJsirBsvg5wJ8FnQc3wAP4jnuoBBrg1u7Y59WRb`,
slot469653007,cohort469653006. It reached local route checking, then
AllMeteoraPoolsHaveEmptyQuoteWindow; no predicted Trigger/client activation.
Later execution comparison was successful. Do not infer missing BinArrays,
expand coverage bounds or change the Program from this error name alone.
Thus this run does NOT close predicted-source Trigger/client/landing gates.

Periodic lane deltas (slightly different from exact wall window):44718batches,
1508632transactions (Legacy431264/v0547893/v1529475),163865intents,
997unknown state,3586unknown impact,931nonmaterial,2material counter increments;
Monitor's exact-window positive/material observation counts above are separate.
Decode rejected0recorded.306effective intent-rejection warnings; no observed raw
Entry-full,429,frame or disconnect warning. No zero-loss claim: diagnostic
contention65228,export-drop0,and raw losses have separate limited instrumentation.

## Readiness, resources and account maintenance

240/240effective source-readiness samples were ready. Pool READY41–63;
event RPC fallback0sampled. Background baseline1392reads/143minimum-slot failures,
0rate-limit,not event RPC waits. These periodic deltas are not exact HTTP totals.
Wallet query errors0. Runtime diagnostics record20creates and15closes across the
client lifecycle, including startup preparation; this is not an independently
reconciled account-transaction manifest. ATA rent paid/returned and maintenance
fees remain Unknown, not zero. Existing rent and reserved-or-paid fee counters
include prior durable state and are not substituted for this run's paid costs.

Wallet READY has5zero samples07:42:42.659–07:44:57.765UTC; next positive sample
07:45:27.916UTC has52READY (Beijing15:42:42–15:45:27). These are periodic samples,
not exact outage endpoints. It coincides with maintenance without query errors;
root cause is NOT established. Preserve as an availability issue for subsequent
certificate-refresh/control scheduling analysis. Do not infer it caused every
Trigger rejection or weaken proof expiry to hide it.

Peak RSSMiB Monitor14.83/Searcher329.92/client16.34/proxy880.48;
mean CPU as percentage of one core1.38/26.40/0.32/12.29,respectively.
This is one experiment, not a general performance benchmark.

## Collection, files and next scope

Release Monitor `smoke-report` used this run's explicit database and exact native
`smoke-report.broadcasts.json`,not a time-range estimate. Collection completed
within the300second cap. Client/tee/export/completeness exits all0; SQLite quick
check and pinned source/binary/deployment-before+after checks pass. No new
business source changes occurred after the prepared evidence fence.
Owned client already exited;Searcher/Monitor stopped by07:57:23.035UTC
(15:57:23Beijing). Read-only final analysis completed07:57:26UTC. Manual proxy
PID1514932was retained; no other app process remained at final inventory.

Artifact root:
`/root/mev/arb-runtime/runs/shred-nine-resume-live-20m-20261115T072300Z-43b815`.
Exact filenames:monitor.log,searcher.log,executor.log,monitor.sqlite3,
smoke-report.json,smoke-report.broadcasts.json,smoke-report.monitor.json,
final-analysis.json,latency-report.json,supplemental-analysis.json,
impact-acceptance-analysis.json,resources.jsonl,verification/,okx-recheck/.
Arbitrage records have no unresolved financial/detail/index entries. Separate
maintenance costs are still unverified; future read-only reconciliation needs a
public maintenance-signature manifest or separately authorized safe exporter,
not direct wallet/journal inspection. No current fund authorization continues
past this completed run. Next tests require fresh explicit scope/authorization.

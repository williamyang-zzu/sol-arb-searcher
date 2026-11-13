# Optional Helius Sender submission

Sender is an Executor envelope/transport choice, not a Searcher strategy or
Program change. Default behavior remains ordinary RPC.

## Configuration

```ini
EXECUTOR_BROADCAST_MODE=helius-swqos
HELIUS_SENDER_URL=https://sender.helius-rpc.com/fast?api-key=YOUR_API_KEY&swqos_only=true
HELIUS_SENDER_TIP_LAMPORTS=5000
```

The key is a placeholder. Configure the real URL privately, never in Git,
commands or logs. Default validation requires an official Helius HTTPS host on
port443, `/fast`, one nonempty `api-key` and one `swqos_only=true`. Regional HTTPS
availability must be confirmed; do not infer it from regional HTTP examples.

ADR-095 adds one independently opt-in exception after the operator explicitly
accepted plaintext API-key/signed-transaction transport to official AMS:

```ini
# Illustrative only; privately replace the placeholder. Does not enable sending.
HELIUS_SENDER_ALLOW_REGIONAL_HTTP=true
HELIUS_SENDER_URL=http://ams-sender.helius-rpc.com/fast?api-key=YOUR_API_KEY&swqos_only=true
```

`HELIUS_SENDER_ALLOW_REGIONAL_HTTP` is optional, defaults to false when unset, and
accepts only `true`/`false`. Empty/malformed values fail startup in helius-swqos
mode; rpc ignores this setting. It additionally permits only the exact AMS host
over HTTP on default port80, with the same path/auth/routing/fee checks. Global,
FRA, other HTTP hosts and nondefault ports remain rejected. It does not choose
or rewrite the URL, disable HTTPS checks, follow redirects, downgrade on failure,
or grant real-send/account-operation permissions. Existing mainnet acknowledgments
and independent ATA budgets still apply. Simulation never uses this exception
to submit to Sender. No actual private configuration is changed by adding it.

On2026-11-13 the operator requested a name/comment-only migration. Rename the
former `HELIUS_SENDER_ALLOW_AMS_HTTP` setting to the name above;the old name is
no longer read. The generic name does not expand the current AMS-only HTTP
allowlist. Other regions still require a separate implementation change.

Official documentation lists regional HTTP for backends and global HTTPS with
automatic nearest-location routing. Public unauthenticated `/ping` probes from
the operator's AMS machine on2026-11-12 returned small-sample warm medians of
13.927ms(globalHTTPS),0.469ms(AMSHTTP),6.845ms(FRAHTTP);AMS/FRA HTTPS connections
were refused in that probe. These are only three warm requests per endpoint,
not `/fast` authentication,50TPS,forwarding or landing acceptance. Separate
operator curl results included cold connections and must not be compared as if
they measured the same path. Source:
[official endpoints](https://www.helius.dev/docs/sending-transactions/sender#endpoints).

`rpc` ignores Sender settings and adds no tip. `helius-swqos` requires at least
5,000 lamports tip and a nonzero CU price. Current provider limits are 50
requests/second/key/region with authentication, or one request/second without
it. Initial adapter cadence must be at least 20 ms. This is a submission
allowance, not a guaranteed landing rate.

`EXECUTOR_RPC_URL` still supplies reads, blockhash, simulation, status and ATA
creation/cleanup. Only `broadcast_arbitrage` selects Sender; `broadcast` always
uses ordinary RPC. Monitor uses its separate `MONITOR_RPC_URL`. There is no
implicit fallback, fan-out or automatic replacement on uncertain ACK.

## Cadence and costs

Reuse existing interval, in-flight, burst and smoke controls. Ten TPS means
`TRANSACTION_INTERVAL_MS=100`; a 20-second burst needs a 200-attempt cap to run
its full duration. In-flight capacity bounds outstanding submission requests,
not unconfirmed on-chain transactions. Capacity/stale ticks are skipped rather
than queued for catch-up. Measure actual cadence and ACK latency.
Sender submission uses one process-owned minimum-spacing gate across burst
preemption. The configured interval is measured after the initial poll of the
previous submission request, not from a fixed time bucket or a worker reservation.
The owner task starts the request once and hands only its ACK/completion future
to a concurrent worker. A late start shifts the next eligible wake; it cannot
compress the following interval, accumulate idle credit or queue catch-up work.
Early work is skipped without polling/submitting it. The Burst deadline/count
limits are unchanged, and ACKs/confirmations never gate the next request.

Material Event and compatibility-mode Sender entry points share this mechanism;
ordinary RPC and simulate-only retain their prior scheduling. The gate follows
`TRANSACTION_INTERVAL_MS` (20 ms at 50 TPS); no new setting is required. It is
process-local, not a distributed per-key quota. It bounds application request
starts, not remote arrival times: network jitter, shared-key traffic and provider
limiter behavior may still cause 429 responses at the quota boundary.

Sender adds an allowlisted System SOL transfer after Program/memo instructions,
before signing. Existing Program instruction bytes/index remain unchanged.
The existing fee payer signs once. Success pays the tip; rollback reverses it;
unlanded attempts transfer nothing. Landed failures still pay network/priority
fees. Native SOL funds fees/tip; trading capital remains in the WSOL ATA.

Program minimum WSOL profit does not include external tip/network fees. This
adapter does not change profit policy. Monitor schema 4 adds mode, configured
tip, ACK latency, chain-verified paid tip and
`net_wsol_delta_after_all_fees_lamports`. The previous
`net_wsol_delta_after_tx_fee_lamports` keeps its previous meaning. Missing chain
evidence remains unknown, not zero; summary reports incomplete fee metrics.

SQLite migration is additive and old schema 1-3 events remain readable. Upgrade
all process binaries together: an older Monitor rejects schema 4. A bounded
128-slot signature cache reduces duplicate block reads. Sender's credit-free
submissions do not make ordinary RPC monitoring reads credit-free.

## Safety and extension

- Persistent Rust HTTP client, no redirects, base64 submission,
  `skipPreflight=true`, `maxRetries=0`; no new SDK dependency.
- HTTPS-only by default; the independently acknowledged AMS HTTP exception is
  narrowly allowlisted under ADR-095 and never selected automatically.
- Reduce errors to HTTP status/RPC code/timeout labels; never retain raw
  response bodies or nested credential-bearing errors.
- Preserve the original signed signature on uncertain ACK and monitor it.
- Background `/ping` warming uses the same client without credentials, only
  in send-enabled runs; dropping the run stops warming.
- `simulate-only` includes the normal tip envelope but calls ordinary RPC
  simulation only. It neither submits to Sender nor transfers funds.
- Sender Max remains disabled. It can reuse this boundary later with explicit
  tier, tip/priority-fee validation and separate acceptance. No bundle,
  multi-endpoint fan-out or automatic fee bidding is implemented.

Official references (checked 2026-10-13):
[limits](https://www.helius.dev/docs/sending-transactions/sender#rate-limits-and-scaling),
[SWQoS-only](https://www.helius.dev/docs/sending-transactions/sender-swqos-only),
[Max](https://www.helius.dev/docs/sending-transactions/sender-max).

Minimum-spacing correction (2026-10-15): see ADR-073. Local acceptance covers
the former late-start/cross-bucket compression, non-queued admission, one-second
start-count bounds at the configured maximum cadence, slow initial polls,
concurrent delayed ACKs over loopback HTTP, preemption and deadline preservation.
This is not evidence that real-provider 429 responses are eliminated.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
npm run typecheck
SURFPOOL_E2E_ENABLED=true SURFPOOL_E2E_WITH_SENDER_TIP=true \
  SURFPOOL_SCENARIO=best-forward ./scripts/run-surfpool-e2e.sh
```

The optional Surfpool flag adds a deliberately rejected transaction after the
local success, verifying tip/token rollback and retained network fees. All Rust
RPC/signing uses ephemeral loopback state. Run the four fixed-amount direction
scenarios and both dynamic scenarios for envelope acceptance. Surfpool and
loopback tests do not prove real Sender acceptance/latency; live smoke remains
a separately authorized gate.

## Acceptance evidence — 2026-10-13

All six isolated scenarios passed the ATA readiness, Material Event/Trigger/
burst-to-simulation and actual atomic execution checks with the tip enabled.
Every success paid 5,000 lamports; every deliberately rejected transaction
paid zero tip, left token balances unchanged and retained a nonzero network fee.

| Scenario | Executed CU, including tip |
| --- | ---: |
| fixed-forward | 185,577 |
| fixed-reverse | 170,825 |
| best-forward | 212,437 |
| best-reverse | 201,284 |
| best-dynamic-forward | 242,072 |
| best-dynamic-reverse | 233,363 |

The controlled fixture used the pinned, unchanged 482,720-byte executor artifact
and public A13 market account layouts. Profitability was manufactured inside
Surfnet, not inferred from current or historical mainnet opportunities. This is
one route's CU result, not a universal bound on dense dynamic routes. Surfnet's
fee behavior is not used to infer a provider's production priority-fee policy.

Loopback HTTP acceptance additionally verified independent 100-ms submissions
with 450-ms ACK delay, correct ordinary-RPC read/control routing, unique
submission identities, no retry on 429/RPC rejection, signature mismatch
rejection, and credential-free errors. No real Sender endpoint or mainnet
wallet was used. Real-provider acceptance remains open.
Final local quality gates passed: 297 normal workspace tests, strict all-target
Clippy, workspace formatting, TypeScript typecheck and fresh workspace binary
builds. The three gated Surfpool test functions were separately executed in
each of the six scenarios above; they remain ignored in ordinary workspace runs.

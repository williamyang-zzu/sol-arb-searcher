# Monitor operations

The Monitor is a same-host, replayable operational journal. It never selects a
target, signs a transaction, broadcasts a transaction, or changes retry policy.
All examples use placeholders and must never be committed with credentials.

## Runtime files and permissions

Recommended production locations:

```text
/etc/sol-arb-searcher/runtime.env              mode 0600
/etc/sol-arb-searcher/wallet.json              mode 0640 root:solarb
/run/sol-arb-monitor/monitor.sock              mode 0600
/var/lib/sol-arb-monitor/monitor.sqlite3       mode 0600
/var/lib/sol-arb-searcher/searcher-checkpoint.bin
```

The service account owns these paths. Do not put the environment file, wallet,
SQLite database, reports, or socket into the Git checkout.

## Build and install

```bash
cargo build --release --locked \
  -p sol-arb-monitor \
  -p sol-arb-searcher \
  -p sol-arb-executor-client
```

The recommended path is the one-command deployment in
[`server-operations.md`](server-operations.md). For a manual installation,
install the three binaries under `/opt/sol-arb-searcher/bin/`, install the unit
files from `ops/systemd/`, and create the dedicated account and configuration
directory:

```bash
sudo useradd --system --home /var/lib/sol-arb-searcher --shell /usr/sbin/nologin solarb
sudo install -d -o root -g solarb -m 0750 /etc/sol-arb-searcher
sudo install -o root -g solarb -m 0600 /path/to/runtime.env /etc/sol-arb-searcher/runtime.env
sudo install -o root -g solarb -m 0640 /path/to/wallet.json /etc/sol-arb-searcher/wallet.json
sudo systemctl daemon-reload
sudo systemctl enable --now sol-arb-monitor sol-arb-searcher sol-arb-executor-client
```

Never paste an RPC credential, wallet content or seed phrase into a command,
service file, Git commit, support message, or monitoring report.

## Safe rollout

Begin with transaction sending disabled:

```text
MONITOR_ENABLED=true
EXECUTOR_SEND_ENABLED=false
EXECUTOR_SIMULATE_ONLY=true
```

Check service state without printing the environment file:

```bash
systemctl status sol-arb-monitor --no-pager
systemctl status sol-arb-searcher --no-pager
systemctl status sol-arb-executor-client --no-pager
journalctl -u sol-arb-monitor --since "30 minutes ago" --no-pager
```

Real sending remains governed by the Executor's existing explicit mainnet
acknowledgement and should be enabled only for a separately authorized bounded
acceptance run.

With the hardened systemd units, all writable runtime paths must point into the
service state directories rather than the read-only application checkout:

```text
MONITOR_DATABASE_PATH=/var/lib/sol-arb-monitor/monitor.sqlite3
SEARCHER_CHECKPOINT_PATH=/var/lib/sol-arb-searcher/searcher-checkpoint.bin
ATA_PREPARER_STATE_FILE=/var/lib/sol-arb-executor-client/ata-cache-state.json
SMOKE_REPORT_FILE=/var/lib/sol-arb-executor-client/executor-smoke-report.json
```

## Replay and summaries

### Bounded collection and exact-run Smoke reports

Monitor collection has three independent completion levels: signature terminal
state, decoded transaction metrics, and block transaction index. A confirmed
success/revert is recorded before metadata is fetched. Missing metrics/indexes
remain unknown and do not turn a known terminal state back into pending.
Metadata/index enrichment is journaled locally and does not count a transaction
or its costs twice. Additive database migration preserves existing records;
restart resumes incomplete work with bounded backoff.

Query-only controls (not transaction TPS) are:

```ini
MONITOR_RPC_MAX_IN_FLIGHT=8
MONITOR_RPC_REQUESTS_PER_SECOND=20
```

Status, metadata and slot-index RPCs share both limits. Match them to the query
provider's allowance. Concurrent Sender sends do not increase that allowance.
The rate gate covers initial request polling, then releases before awaiting the
network response; query RTTs remain concurrent. This bounds application request
starts rather than guaranteeing their arrival spacing at the remote provider.
Slot lookups are single-flight and cached; indexes are lower priority than
terminal state and financial metrics. Transient failures are classified without
printing endpoints or provider error bodies. Persistent failures remain visible
and deferred rather than entering a tight retry loop.

With Monitor enabled, Executor's runtime status-only quote-incomplete feedback
remains active, but its Smoke finalizer does not duplicate full metadata reads.
It writes the submission summary and a sibling `*.broadcasts.json` manifest.
The summary is explicitly `monitor-pending`, not a complete financial result.
Executor standalone mode retains bounded collection with a hard 90-second
deadline covering rate waits, network calls and retries.

Keep Monitor running while exporting the exact manifest, not an approximate time
window. The export command reads SQLite only and does not query RPC, load a
wallet, sign, send or create an account:

```bash
sol-arb-monitor smoke-report \
  --manifest /path/to/smoke-report.broadcasts.json \
  --output /path/to/smoke-report.monitor.json \
  --wait-ms 90000

# Local debug binaries; optional second argument overrides only the DB path.
bash ops/scripts/finish-smoke.sh target/smoke-report.json /path/to/monitor.sqlite3
```

The checked-in local `run-executor.sh` calls the helper after Executor exits,
including a non-zero exit, without changing its existing trading settings. It
preserves an Executor failure and also fails when export fails. Other launchers
must call the helper explicitly and preserve both exit statuses. Keep Monitor
running until the bounded export finishes; a completion marker or a returned
shell prompt alone is not acceptance. `--wait-ms 0` takes one available snapshot without waiting
for further enrichment (the local read itself is bounded to five seconds);
the same command can be rerun as Monitor fills missing fields. Waits above
600,000 ms are rejected. Output is atomically published with mode 0600.

Reports separately expose `terminal_states_complete`, `missing_details`,
`missing_indexes`, and `financial_totals_complete`. `complete` means terminal
states and financial/details coverage are complete; it does not require all
indexes. Incomplete totals are JSON null, with clearly named known subtotals.
Missing manifest records remain unresolved; reporting never silently queries a
different provider or invents missing observations.

Smoke exit cancels account-readiness workers before final reporting. The ATA
control backend also checks the run deadline immediately before submission.
Transactions submitted before that boundary can still land afterwards; stopping
preparation does not cancel already submitted transactions.

Under ADR-075, readiness-channel closure at the run deadline is normal. An
unexpected earlier scheduling failure stops new submissions, but still reaches
report finalization with `stop_reason=execution-error` and a non-zero exit.
Executor retains every started submission identity independently of ACK tasks,
waits at most 10 seconds for outstanding acknowledgements, then writes the
manifest and sending summary. Cleanup never retries a transaction. A task panic
or ACK timeout leaves `rpc_ack_received=false` in the manifest/attempt report
and increases `rpc_ack_unknown`, not `rpc_ack_errors`. The compatibility field
`rpc_acknowledged=false` alone is not a rejection or an unlanded result. Monitor
must determine the actual chain outcome for all submitted signatures, including
unknown ACKs. No Trigger/Candidate/Monitor wire-schema or Program upgrade is
required. Hard process kills and unwritable disks cannot guarantee these files;
their absence must remain a failed/incomplete run, never an empty success.

Offline shutdown and wrapper regression commands (no wallet or network use):

```bash
cargo test --locked -p sol-arb-executor-client --bin sol-arb-executor-client
bash ops/scripts/test-smoke-wrapper.sh
```

The query commands read only the local SQLite journal. Their default window is
12 hours and may be changed with `--since` using `m`, `h`, or `d`.

```bash
sol-arb-monitor summary --since 12h
sol-arb-monitor material-events --since 12h --limit 20
sol-arb-monitor bursts --since 12h
sol-arb-monitor attempts --since 12h
sol-arb-monitor successful --since 7d
sol-arb-monitor failures --since 12h
sol-arb-monitor show PUBLIC_SIGNATURE_OR_TRIGGER_ID
```

`material-events` lists recent detected events and their selected or rejected
PumpSwap/Meteora route records. It reports public chain identifiers and observed
values but never runtime policy thresholds. `bursts` reports each activation,
its public route, end reason, scheduled/submitted/landed counts, rejection
counts, and realized WSOL deltas when transaction metadata exposes them. Each
transaction inside one burst remains a distinct attempt keyed by Trigger ID and
burst send index. `show` reconstructs the ordered
Searcher/Executor/Monitor event timeline. The
database intentionally stores public route addresses and signatures so an
operator can investigate a specific attempt. It never stores raw RPC responses,
transaction bytes, credentials, wallet paths, key material or private ranking
inputs.

## Latency comparison samples

[Transaction latency baselines](latency-baselines.md) retains the2026-11-03
Yellowstone/prewarm first-Burst pair,public signatures,slots/indexes and exact
local stages. Use its measurement definitions for later comparisons. ACK records
local successful Sender-response processing,not execution;producer timestamps
survive delayed persistence. Keep terminal-observation delay separate from exact
chain execution time,and missing raw receipt/boundary measurements unknown.

## Backup, retention and recovery

`MONITOR_RETENTION_DAYS` defaults to 14. Startup removes expired event detail
and terminal attempts while retaining active attempts. For a consistent online
backup use SQLite's backup command rather than copying only the main file:

```bash
sqlite3 /var/lib/sol-arb-monitor/monitor.sqlite3 \
  ".backup '/secure/backup/monitor-$(date +%F).sqlite3'"
```

If the Monitor is restarted, systemd recreates its runtime directory and the
process safely replaces only a stale Unix socket. Producer delivery workers
reconnect automatically. Duplicate delivery is idempotent because the database
enforces the producer boot ID and monotonic sequence.

## Operational checks

```bash
sudo -u solarb test -S /run/sol-arb-monitor/monitor.sock
sudo -u solarb test -r /var/lib/sol-arb-monitor/monitor.sqlite3
sudo -u solarb sol-arb-monitor summary --since 1h
```

Monitor failures must be investigated, but the Monitor is deliberately outside
the latency-sensitive execution path. A queue saturation alarm is more useful
than blocking a transaction while waiting for storage.

## Entry wire diagnostics (ADR-087)

Monitor schema v5 status events optionally contain `shred_counters.wire`.
The existing SQLite `events.shred_counters` JSON column persists it without a
migration. Missing `wire` in historical records means Unknown, never zero.
Counters cover accepted batches, legacy/v0/v1 transaction counts, skipped v1,
padded batches/bytes, and budget/unsupported/malformed batch rejections. Version
counts are committed only after a whole batch validates, before age/dedup/intent
filtering; existing `transactions` counts traversed supported transactions and
is not their coverage denominator. `entry_batches` also includes age-expired
batches skipped before decoding. Read exact-run rows and compare recorded sample
boundaries; periodic counters are not exact-window totals. Combine transport and
queue logs: `queue_dropped=0` cannot prove lossless upstream/raw Entry ingestion.

## Entry nominal-intent records (Monitor v6)

ADR-094 / `shred-large-trade-intents.md` define current semantics. Upgrade all
three binaries together. SQLite migration adds nullable `trigger_reason`,
`executed_trade_quote_lamports`, `shred_receipt_lead_us` and
`shred_intent_ready_lead_us`; old records retain Unknown rather than zero.
LargeTradeIntent has no `trigger_price_move_bps`. Existing pre-execution stage
names remain; use the reason/basis to distinguish nominal intent from impact.
`shred_counters.large_trade` separately counts valued/below/amount-pass/routed
intents. Amount pass is not Trigger publication, readiness or profitable fill.
Signed leads compare original local monotonic ingress/evaluation instants with
the matched executed observation, never block time or precise landing time.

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
cargo build --release \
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

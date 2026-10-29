# Server deployment and service operations

For the first physical-server acceptance with a fresh Codex session, start with
[`remote-deployment-handoff.md`](remote-deployment-handoff.md). It records what
has and has not been verified and keeps service deployment separate from live
transaction authorization.

This runbook deploys the three same-host processes in their required order:

```text
Monitor ready
    -> Searcher process and local gRPC Feed ready
        -> Executor Client active and stable
```

The scripts never print or parse `runtime.env`. They only verify that the file
exists and install it with restrictive permissions when explicitly supplied.
They do not weaken the Executor's existing fail-closed live-send checks.

## Server prerequisites

- A systemd-based Linux server.
- The repository cloned on the server.
- Native Rust/Cargo 1.88.0 selected by `rust-toolchain.toml`, using the checked-in
  lockfile. Build/test dependencies are listed in [Build environment](build-environment.md).
- GNU `timeout`, `install`, `sudo`, `useradd`, and `getent`.
- A production `runtime.env` stored outside Git.
- A wallet file readable by the `solarb` service account, if signing is enabled.

Keep the runtime environment file `0600 root:root`, because systemd reads it
before launching the service. For a wallet owned by root, use `0640
root:solarb`; alternatively use `0600 solarb:solarb`. Never print either file.

## First deployment

The only positional argument is the source path of the production environment
file. Its contents are copied without being displayed:

```bash
chmod +x ops/scripts/deploy.sh ops/scripts/manage.sh
./ops/scripts/deploy.sh /secure/path/runtime.env
```

The deployment script performs these operations:

1. Builds the three release binaries with `--locked`.
2. Creates the unprivileged `solarb` system account when needed.
3. Stops an old deployment in reverse dependency order.
4. Installs binaries, systemd units, and the optional runtime file.
5. Enables all services at boot.
6. Starts Monitor, waits for its Unix Socket, starts Searcher, waits for its
   loopback gRPC Feed, then starts Executor Client and checks that it stays up.

The orchestration logic has an offline regression test that never calls real
systemd, reads runtime configuration, or opens a network connection. It checks
both dependency order and fail-closed behavior when the Searcher Feed is not
ready:

```bash
./ops/scripts/test-manage.sh
```

The script may prompt for `sudo`. It does not send transactions itself, but the
newly started Executor follows `runtime.env`. Keep `EXECUTOR_SEND_ENABLED=false`
for a safe first deployment; live mainnet operation still requires the existing
explicit acknowledgement.

## Later code-only deployments

When `/etc/sol-arb-searcher/runtime.env` is already present, omit the argument:

```bash
./ops/scripts/deploy.sh
```

To replace the runtime file during an upgrade, pass the new secure source path
again. Never pass a key, seed phrase, RPC URL, or environment value directly on
the command line.

## Daily service management

```bash
# Start in dependency order and run readiness checks.
./ops/scripts/manage.sh start

# Show process state plus Monitor Socket and Searcher Feed health.
./ops/scripts/manage.sh status

# Restart in reverse-stop/forward-start order.
./ops/scripts/manage.sh restart

# Stop Executor, then Searcher, then Monitor.
./ops/scripts/manage.sh stop

# Follow all three systemd journals; Ctrl+C only exits log viewing.
./ops/scripts/manage.sh logs
```

The defaults match the checked-in production units. If the public local
readiness endpoints were deliberately changed, override only their non-secret
addresses for the management command:

```bash
MONITOR_READY_SOCKET=/run/sol-arb-monitor/monitor.sock \
SEARCHER_READY_HOST=127.0.0.1 \
SEARCHER_READY_PORT=50051 \
SERVICE_READY_TIMEOUT_SECS=120 \
EXECUTOR_STABILITY_SECS=10 \
./ops/scripts/manage.sh restart
```

## Failure behavior

- Monitor failure prevents Searcher startup.
- Missing Monitor Socket prevents Searcher startup.
- Searcher process or Feed failure prevents Executor startup.
- Executor failure during the stability window makes deployment fail.
- systemd restarts an individual process on later failures.
- The Executor remains the authority for simulation/live-send gating.

The management script intentionally does not dump `runtime.env` or automatically
print unlimited logs on failure. Use the bounded Monitor replay commands in
[Monitor operations](monitor-operations.md) for transaction-level diagnosis.

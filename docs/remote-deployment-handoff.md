# Remote physical-server deployment handoff

## Purpose

This is the starting document for a fresh Codex session performing the first
physical Linux server deployment acceptance. Read this file together with the
repository root `AGENTS.md`, `ops/AGENTS.md`, and `server-operations.md` before
changing files or running services.

This handoff contains no credential, wallet path, private key, RPC endpoint, or
private target-selection configuration.

## Current acceptance status

For optional LocalShred integration, FIRST read `work-status.md` and
`shred-integration.md` (ADR-077). Their local/remote gates supersede any broad
historical readiness statement below for this new signal path. The Mac task has
no live Entry endpoint/recording. Begin remote acceptance with explicitly
send-disabled `shred-shadow`; mode selection alone is not a no-send safeguard.
Upgrade Searcher, Executor Client and Monitor together for Trigger v4 / Monitor
v6 (ADR-094); do not change the on-chain Program for this integration. Actual provider
wire, prediction parity, lead time and resources are NOT established by mocks.

The application code, deterministic tests, controlled Surfpool paths, read-only
Yellowstone observations, Monitor implementation, release builds, and
mainnet-capable fail-closed boundaries have already been developed locally.

The deployment scripts currently have these verified properties:

- Bash syntax passes.
- The complete start/status/stop orchestration passes an offline command-fixture
  test.
- Exact forward and reverse dependency order is asserted.
- A Searcher service whose gRPC Feed never becomes ready cannot start Executor.
- The scripts do not source or print runtime configuration.

The scripts have **not** yet completed a real systemd Linux acceptance. The
next milestone is therefore deployment infrastructure verification, not a
mainnet trading experiment. Do not report production readiness merely because
the offline orchestration test passes.

## Repository transfer requirement

Before the remote session begins, commit and push this handoff, `ops/AGENTS.md`,
the deployment scripts, and the systemd units. Give the remote operator/Codex
the expected public branch and commit hash. After cloning, the checked-out
`git rev-parse HEAD` must match that expected commit and `git status --short`
must be empty. Do not deploy an ambiguous branch tip or an uncommitted remote
worktree.

## Sources of truth

- Global security and mainnet rules: `AGENTS.md`.
- Operations-specific rules: `ops/AGENTS.md`.
- Build versions and prerequisites: `rust-toolchain.toml` and
  `docs/build-environment.md`.
- Exact deployment commands: `docs/server-operations.md`.
- System architecture and current implementation: `docs/context-handoff.md`.
- Current development modes and test ladder:
  `docs/development-testing-handoff.md`.
- Durable design decisions: `docs/architecture-decisions.md`.
- Runtime variable names and public examples: `.env.example`.
- Executor ABI pin: `executor-version.lock` and `idl/sol_arb_executor.json`.
- Protocol schema pins: `protocol-versions.lock` and `idl/`.

Do not replace these sources with remembered conversation context or a sibling
repository checkout.

## Remote Codex first actions

Run only public, non-secret checks first:

```bash
git status --short
git rev-parse --short HEAD
rustup show active-toolchain
rustc --version
cargo --version
bash --version
systemctl --version
```

Expected repository requirements:

- Git worktree is clean before deployment testing.
- Use native Rust/Cargo 1.89.0 selected by the checked-in `rust-toolchain.toml`,
  with rustfmt and Clippy. See `docs/build-environment.md`; install missing
  tooling only after authorization.
- `rust-version = 1.89` is the manifest's minimum declaration (ADR-087), not the
  selected toolchain or a substitute for checking actual rustc/Cargo versions.
- If actual versions differ, resolve rustup/PATH overrides or explicitly review
  the alternative toolchain before treating that build as the pinned baseline.
- The server uses systemd and provides `timeout`, `install`, `sudo`, `useradd`,
  and `getent`.

Do not install missing OS packages automatically. Report the missing command
and request authorization first.

Then run the offline checks:

```bash
bash -n ops/scripts/deploy.sh \
  ops/scripts/manage.sh \
  ops/scripts/test-command-fixture.sh \
  ops/scripts/test-manage.sh
./ops/scripts/test-manage.sh
cargo build --release --locked \
  -p sol-arb-monitor \
  -p sol-arb-searcher \
  -p sol-arb-executor-client
```

These commands do not authorize service startup or a transaction.

## Secret-safe preflight

The user prepares `runtime.env` and wallet material outside Git. Codex must not
open either file. Before starting services, ask the user to confirm all of the
following without revealing values:

1. The intended runtime file is complete.
2. `EXECUTOR_SEND_ENABLED=false` for the first infrastructure acceptance.
3. ATA preparation is disabled unless its rent-spending action is separately
   authorized.
4. The wallet is the intended test wallet and the `solarb` account can read it.
5. Runtime state paths point outside the read-only Git/application directory.
6. The configured RPC and Yellowstone providers are the intended providers.

Allowed checks include:

```bash
sudo test -f /secure/path/runtime.env
sudo stat -c '%a %U %G' /secure/path/runtime.env
sudo test -f /secure/path/wallet.json
sudo stat -c '%a %U %G' /secure/path/wallet.json
```

Do not run `cat`, `head`, `tail`, `grep`, `source`, `printenv`, `env`, shell
tracing, or commands that expose process environments against these files or
services.

## First physical-server acceptance

After the user confirms the safe preflight, use the documented installer:

```bash
./ops/scripts/deploy.sh /secure/path/runtime.env
./ops/scripts/manage.sh status
```

`deploy.sh` must finish its own ordered readiness checks before returning
success. Run `status` immediately, wait at least two minutes, and run it again:

```bash
./ops/scripts/manage.sh status
```

During the observation window, verify only bounded, redacted operational facts:

- all three services remain active;
- Monitor socket remains present;
- Searcher loopback gRPC Feed remains reachable;
- service restart counts do not increase;
- Monitor dropped-event counters do not grow unexpectedly;
- no transaction was broadcast in the send-disabled acceptance.

Use bounded logs and Monitor summaries when needed:

```bash
sudo journalctl -u sol-arb-monitor --since '10 minutes ago' --no-pager -n 200
sudo journalctl -u sol-arb-searcher --since '10 minutes ago' --no-pager -n 200
sudo journalctl -u sol-arb-executor-client --since '10 minutes ago' --no-pager -n 200
sudo systemctl show sol-arb-monitor sol-arb-searcher \
  sol-arb-executor-client -p Id -p ActiveState -p SubState -p NRestarts
sudo -u solarb /opt/sol-arb-searcher/bin/sol-arb-monitor summary --since 1h
sudo -u solarb /opt/sol-arb-searcher/bin/sol-arb-monitor material-events --since 1h --limit 20
```

Do not paste raw logs into a public issue. Review them for endpoint, wallet-path,
or strategy leakage before sharing excerpts.

## Acceptance ladder after stable startup

Advance one gate at a time and obtain user authorization at every external
mutation boundary:

1. Service-only acceptance with sending disabled.
2. Read-only Searcher observation long enough to confirm cold start and event
   ingestion.
3. Executor `simulate-only` acceptance, if the user explicitly enables it.
4. Optional controlled server reboot to verify boot ordering, only after the
   user authorizes the reboot.
5. A separately authorized, bounded mainnet smoke test with network, count,
   amount, fees, signer public key, and stop condition stated before sending.

Never turn a simulation or service deployment request into a live send.

## Failure handoff record

If a gate fails, record only:

- public Git commit;
- OS and public tool versions;
- failed gate and timestamp;
- service active/inactive state;
- normalized, redacted failure class;
- whether Monitor socket and Searcher Feed were ready;
- whether any external transaction was attempted;
- the next smallest safe diagnostic step.

Do not work around a readiness failure by reordering services, disabling
fail-closed checks, changing RPC providers silently, or enabling transaction
sending.

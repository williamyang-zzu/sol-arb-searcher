# Operations instructions

## Scope

This directory owns same-host Linux installation, systemd lifecycle management,
readiness checks, and offline orchestration tests. It does not own Searcher
selection behavior, transaction construction, signing, broadcast policy, or
on-chain Program behavior.

## Required safety boundaries

- Never read, source, print, copy, summarize, or upload `runtime.env`, `.env`,
  wallet files, RPC URLs, authorization tokens, keypairs, or seed material.
- Presence, file type, ownership, and permission checks are allowed when the
  user authorizes them; file contents are not.
- Starting `sol-arb-executor-client` can cause real transactions when the
  externally supplied runtime configuration enables sending. Before a physical
  server deployment test, obtain the user's explicit confirmation that real
  sending is disabled. Do not infer this by inspecting the file.
- Do not reboot a server, install operating-system packages, replace runtime
  configuration, change wallet permissions, or enable real sending without
  explicit authorization for that action.
- Never add an implicit public RPC fallback or write credentials into systemd
  units, shell commands, reports, or Git.

## Dependency and readiness contract

- Start order is Monitor -> Searcher -> Executor Client.
- Stop order is Executor Client -> Searcher -> Monitor.
- Monitor is ready only when its service is active and its private Unix socket
  exists.
- Searcher is ready for Executor startup only when its service is active and
  the loopback Candidate/Trigger Feed accepts a connection.
- Executor startup is accepted only after a bounded stability interval.
- A failed dependency check must stop the forward startup flow. Do not make
  readiness best-effort merely to keep a deployment moving.

## Script quality

- Keep production scripts Bash, fail-fast, non-interactive except for `sudo`,
  and heavily commented in plain Chinese so the operator can maintain them
  without Codex.
- Avoid `eval`, secret-bearing command-line values, broad recursive deletion,
  unbounded log dumps, and automatic edits to runtime configuration.
- Preserve the offline command-substitution fixture. Tests must not call real
  systemd, read runtime configuration, open network connections, or send a
  transaction.

## Verification

After an operations change, run:

```bash
bash -n ops/scripts/deploy.sh \
  ops/scripts/manage.sh \
  ops/scripts/test-command-fixture.sh \
  ops/scripts/test-manage.sh
ops/scripts/test-manage.sh
git diff --check
```

Physical-server acceptance is a separate gate. Follow
`docs/remote-deployment-handoff.md`; do not describe the offline fixture as a
complete deployment test.

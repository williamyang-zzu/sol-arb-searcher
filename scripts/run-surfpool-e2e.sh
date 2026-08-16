#!/usr/bin/env bash
set -euo pipefail

if [[ "${SURFPOOL_E2E_ENABLED:-false}" != "true" ]]; then
  echo "Surfpool E2E is disabled; export SURFPOOL_E2E_ENABLED=true explicitly" >&2
  exit 2
fi

npm run typecheck
npm run test:surfpool

#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
logs=$(mktemp -d)
echo "Fault logs in $logs"
for stage in Funded Reserved Dispatched Settled; do
    log="$logs/$stage"
    if SOVEREIGN_TEST_HALT_SALE="$stage" tools/profile.sh --factory >"$log" 2>&1; then
        echo 'Missing expected fault' >&2
        exit 1
    fi
    grep 'exit value 86' "$log"
    grep "^SALEHALT $stage " "$log"
    python3 tools/sale_checkpoint.py "$log"
done

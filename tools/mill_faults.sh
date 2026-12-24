#!/usr/bin/env bash
# A fresh isolated directory and JVM per fault. Never run against a player world.
set -euo pipefail
cd "$(dirname "$0")/../minecraft-mod"
logs=$(mktemp -d)
echo "Fault logs in $logs"
for stage in 0 1 2 3 4; do
    log="$logs/core-$stage"
    SOVEREIGN_TEST_MILL_CRASH=$stage ./gradlew -Psmoke runGameTestServer >"$log" 2>&1
    grep "MILLTEST killed at $stage " "$log"
    grep 'All 5 required tests passed' "$log"
    log="$logs/jvm-$stage"
    if SOVEREIGN_TEST_HALT_STAGE=$stage ./gradlew -Psmoke runGameTestServer >"$log" 2>&1; then
        echo 'Missing expected JVM fault' >&2
        exit 1
    fi
    grep 'exit value 86' "$log"
    grep "^MILLHALT $stage " "$log"
    python3 ../tools/mill_checkpoint.py "$log"
done

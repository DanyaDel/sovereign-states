#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tools/bootstrap.sh
(
    cd core
    cargo fmt --all --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo build --locked
    cargo test --locked
)
python3 tools/parent_exit.py
python3 tools/replay.py
(cd minecraft-mod && ./gradlew build)

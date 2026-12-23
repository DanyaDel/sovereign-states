#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../core"
cargo build --release --example load --locked
for n in 1000 10000 100000 1000000; do
    dir=$(mktemp -d)
    target/release/examples/load "$n" "$dir"
    unlink "$dir/journal"
    unlink "$dir/state"
    unlink "$dir/writer.lock"
    rmdir "$dir"
done
target/release/examples/load years

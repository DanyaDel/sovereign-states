#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .tools
hash=e8d496f7dacade5bf42a11f4fbeb61e9bdfddd494fd292f5f1881ddc169e69cf
if ! echo "$hash  .tools/protoc" | sha256sum --check --status; then
    curl -fSL --retry 3 https://repo.maven.apache.org/maven2/com/google/protobuf/protoc/4.33.5/protoc-4.33.5-linux-x86_64.exe -o .tools/protoc.tmp
    echo "$hash  .tools/protoc.tmp" | sha256sum -c
    chmod +x .tools/protoc.tmp
    mv .tools/protoc.tmp .tools/protoc
fi
.tools/protoc --version

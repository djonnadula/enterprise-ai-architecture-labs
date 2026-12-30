#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo run --quiet --locked --offline -- check fixed
sh scripts/replay.sh
actual=$(mktemp)
trap 'rm -f "$actual"' EXIT
sh scripts/record.sh > "$actual"
diff -u evidence/results.txt "$actual"

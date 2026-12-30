#!/bin/sh
# Recreate the two changes in a disposable local Git repository.
set -eu
cd "$(dirname "$0")/.."
source_dir=$PWD
work=$(mktemp -d "${TMPDIR:-/tmp}/retry-replay.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$work/src"
cp Cargo.* .gitignore "$work/"
cp src/* "$work/src/"
for layer in gateway sdk; do
    cp evidence/once.rs "$work/src/$layer.rs"
done
cd "$work"
export CARGO_TARGET_DIR="$work/target"
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_OBJECT_DIRECTORY
git init -q -b base
git config user.name 'Retry lab'
git config user.email 'lab@example.invalid'
git config commit.gpgsign false
git add .gitignore Cargo.lock Cargo.toml src
git commit -qm 'Both clients call once'
check() {
    cargo test --locked --offline --lib --quiet
    status=0
    report=$(cargo run -q --locked --offline -- check "$2") || status=$?
    printf '%s  ' "$1"
    printf '%s\n' "$report" | tail -1
    test "$status" = "$3"
    printf '%s\n' "$report" | grep -Fq "inventory=$4 final=503"
}
check base merged 0 1
for layer in gateway sdk; do
    git checkout -qb "$layer" base
    cp "$source_dir/src/$layer.rs" "src/$layer.rs"
    git add "src/$layer.rs"
    git commit -qm "Retry 503 in $layer"
    check "$layer" merged 0 3
done
git checkout -qb combined gateway
git merge --no-ff -qm 'Combine independent changes' sdk
check combined merged 2 9
check single-owner fixed 0 3
echo 'Replay passed. Only the combined candidate breached the cap.'

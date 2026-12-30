#!/bin/sh
# Emit deterministic results. Redirect to a file or compare with the fixture.
set -eu
cd "$(dirname "$0")/.."
lab() { cargo run --quiet --locked --offline -- "$@"; }
lab demo
for fault in down recover:2 recover:3; do
    for plan in merged fixed; do
        printf '\n'
        lab trace "$plan" "$fault"
    done
done

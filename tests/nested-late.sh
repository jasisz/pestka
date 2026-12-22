#!/bin/sh
# A late binder, with and without INDEX and in a subset. Pass 200000
# to put more than a chunk of MAIN between the two occurrences.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
bin="${PESTKA_BIN:-$root/.build/target/release/main}"
susz="${SUSZ_BIN:-susz}"
n=${1:-2000}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

check() {
    code=0
    "$bin" --progress "$@" >"$tmp/log" 2>&1 || code=$?
    grep -E '^progress: nested |^(accepted|checked:|rejected:)' "$tmp/log"
    test "$code" = "$want"
    if [ "$want" = 1 ]; then grep -q '^rejected: MdNest:' "$tmp/log"; fi
    grep -q '^progress: nested origins ' "$tmp/log"
    awk '/^progress: nested / { bytes += $(NF-1) } END { exit (bytes >= 65536) }' "$tmp/log"
    if [ "$mode" = shared ]; then
        if grep -q '^progress: nested names ' "$tmp/log"; then exit 1; fi
    else
        grep -q '^progress: nested names ' "$tmp/log"
    fi
}

for mode in shared same changed; do
    want=0
    if [ "$mode" = changed ]; then want=1; fi
    python3 -I "$root/tests/nested-late.py" "$mode" "$n" >"$tmp/late.ndjson"
    "$susz" pack "$tmp/late.ndjson" "$tmp/late.susz" --threads 4
    python3 -I "$root/tests/indexbad.py" drop "$tmp/late.susz" "$tmp/plain.susz"
    check "$tmp/late.susz" 4
    check "$tmp/plain.susz" 1
    check --only MdNest "$tmp/late.susz" 4
done

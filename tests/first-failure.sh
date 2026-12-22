#!/bin/sh
# omega fails and t loops if checked. A subset can admit omega unchecked,
# so a later failure in last must then wait for t.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
bin="${PESTKA_BIN:-$root/.build/target/release/main}"
susz="${SUSZ_BIN:-susz}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

reject() {
  code=0
  "$root/bin/capped" 2000 4 "$bin" "$@" >"$tmp/log" 2>"$tmp/err" || code=$?
  if [ "$code" != 1 ] || [ "$(tail -1 "$tmp/log")" != "rejected: omega: function expected" ]; then
    cat "$tmp/log" "$tmp/err"
    exit 1
  fi
}

for example in then_used after_axiom; do
  f="$root/tests/export/illtyped/bad_omega_$example.ndjson"
  "$susz" pack "$f" "$tmp/in.susz"
  for w in 1 4; do
    reject "$f" "$w"
    reject "$tmp/in.susz" "$w"
    reject --dealt "$tmp/in.susz" "$w"
    reject --brew "$tmp/brew.k" "$tmp/in.susz" "$w"
    "$susz" kompot show "$tmp/brew.k" "$tmp/in.susz" --sha256 >"$tmp/show"
    grep -Eq ' 0 +0 +rejected +omega$' "$tmp/show"
    grep -Eq ' 0 +0 +not checked +t$' "$tmp/show"
    if [ "$example" = after_axiom ]; then
      grep -Eq ' accepted +first$' "$tmp/show"
      grep -Eq ' not checked +last$' "$tmp/show"
    fi
    "$susz" kompot carry "$tmp/in.susz" "$tmp/brew.k" "$tmp/in.susz" "$tmp/carry.k"
    reject --drink "$tmp/carry.k" --kompot-sample 0 "$tmp/in.susz" "$w"
    reject --drink "$tmp/carry.k" --kompot-sample 10 --kompot-seed 7 "$tmp/in.susz" "$w"
    echo "ok   $example with WORKERS=$w"
  done
done

# Separate omega and t by at least one full run in the fixed assignment.
awk '/^\{"thm":/ {
  for (i = 5; i < 37; ++i) {
    printf "{\"in\":%d,\"str\":{\"pre\":0,\"str\":\"p%d\"}}\n", i, i
    printf "{\"axiom\":{\"name\":%d,\"levelParams\":[],\"type\":0,\"isUnsafe\":false}}\n", i
  }
}
{print}' "$root/tests/export/illtyped/bad_omega_then_used.ndjson" >"$tmp/dealt.ndjson"
for w in 1 4; do
  reject --dealt "$tmp/dealt.ndjson" "$w"
  code=0
  "$root/bin/capped" 2000 2 "$bin" --only t,last --progress "$tmp/in.susz" "$w" >"$tmp/log" 2>"$tmp/err" || code=$?
  [ "$code" = 142 ] || { cat "$tmp/log" "$tmp/err"; exit 1; }
  if [ "$w" = 4 ]; then
    grep -q 'failed: rejected: last:' "$tmp/err"
  fi
  echo "ok   waiting for t before last with WORKERS=$w"
done

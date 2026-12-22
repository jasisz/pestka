#!/bin/sh
# Susz 0.8. A full sample must see the signatures the literal uses. A
# change of native rules must stop a drink even with no sample. Changing
# only letE.nondep must leave its theorem for the checker.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
bin="${PESTKA_BIN:-$root/.build/target/release/main}"
susz="${SUSZ_BIN:-susz}"
src="$root/tests/export/wellformed"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

check() {
  "$root/bin/capped" 2000 20 "$bin" "$@"
}
for name in bytes_native bytes_one nondep; do
  "$susz" pack "$src/$name.ndjson" "$tmp/$name.susz"
  check --brew "$tmp/$name.k" "$tmp/$name.susz" 1
done
sed 's/"nondep":true/"nondep":false/g' "$src/nondep.ndjson" >"$tmp/let.ndjson"
"$susz" pack "$tmp/let.ndjson" "$tmp/let.susz"

# The definition of beforeOfNat (49) does not mention UInt8.ofNat in
# its syntax. Brew it after the conversion, then move it before.
early="$src/../illtyped/bytes_early.ndjson"
awk '/^\{"def":\{"name":49,/ { def = $0; next } { print } END { print def }' "$early" >"$tmp/late.ndjson"
"$susz" pack "$tmp/late.ndjson" "$tmp/late.susz"
"$susz" pack "$early" "$tmp/early.susz"
check --brew "$tmp/late.k" "$tmp/late.susz" 1

for mode in "" --static-only; do
  carry() {
    "$susz" kompot carry "$tmp/$1.susz" "$tmp/$1.k" "$tmp/$2.susz" "$tmp/out.k" $mode
  }
  for name in bytes_native bytes_one; do
    carry "$name" "$name"
    check --drink "$tmp/out.k" --kompot-sample 999 --kompot-seed 7 "$tmp/$name.susz" 4 >"$tmp/log" 2>&1 || { cat "$tmp/log"; exit 1; }
    grep -E 'a sample of [1-9][0-9]* checked with the trap' "$tmp/log"
    other=bytes_native
    if [ "$name" = bytes_native ]; then other=bytes_one; fi
    carry "$name" "$other"
    status=0
    check --drink "$tmp/out.k" --kompot-sample 0 "$tmp/$other.susz" 4 >"$tmp/log" 2>&1 || status=$?
    [ "$status" = 2 ] && grep -F '(other settings)' "$tmp/log" || { cat "$tmp/log"; exit 1; }
  done
  carry late early
  status=0
  check --drink "$tmp/out.k" --kompot-sample 0 "$tmp/early.susz" 4 >"$tmp/log" 2>&1 || status=$?
  [ "$status" = 1 ] && grep -F 'beforeOfNat:' "$tmp/log" || { cat "$tmp/log"; exit 1; }

  carry nondep let
  check --drink "$tmp/out.k" --kompot-sample 999 --kompot-seed 7 "$tmp/let.susz" 4 >"$tmp/log" 2>&1 || { cat "$tmp/log"; exit 1; }
  # The two axioms can carry by trace only. The theorem never carries.
  if [ -z "$mode" ]; then
    grep -F '2 of 3 declarations carried' "$tmp/log"
  else
    grep -F '0 of 3 declarations carried' "$tmp/log"
  fi
done

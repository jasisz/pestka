#!/bin/sh
# A change of binder name inside an inductive affects its dependents.
# Rename both copies to keep a valid block, then only one to split it.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
bin="${PESTKA_BIN:-$root/.build/target/release/main}"
susz="${SUSZ_BIN:-susz}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cat "$root/tests/export/wellformed/good_nested_shared.ndjson" >"$tmp/start.ndjson"
cat >>"$tmp/start.ndjson" <<'END'
{"in":31,"str":{"pre":0,"str":"useMd"}}
{"forallE":{"binderInfo":"default","body":57,"name":0,"type":57},"ie":167}
{"bvar":0,"ie":168}
{"ie":169,"lam":{"binderInfo":"default","body":168,"name":0,"type":57}}
{"def":{"all":[31],"hints":"opaque","levelParams":[],"name":31,"safety":"safe","type":167,"value":169}}
END
sed 's/"str":"x"/"str":"y"/g' "$tmp/start.ndjson" >"$tmp/both.ndjson"
sed '/"in":30,/s/"str":"x"/"str":"y"/' "$tmp/start.ndjson" >"$tmp/one.ndjson"
for f in start both one; do
  "$susz" pack "$tmp/$f.ndjson" "$tmp/$f.susz"
done
"$bin" --brew "$tmp/start.k" "$tmp/start.susz" 1
for mode in "" --static-only; do
  for f in start both one; do
    "$susz" kompot carry "$tmp/start.susz" "$tmp/start.k" "$tmp/$f.susz" "$tmp/out.k" $mode
    status=0
    "$bin" --drink "$tmp/out.k" --kompot-sample 0 "$tmp/$f.susz" 4 >"$tmp/log" 2>&1 || status=$?
    cat "$tmp/log"
    case "$f" in
      start) [ "$status" = 0 ] && grep -q '1 of 3 declarations carried' "$tmp/log" || exit 1 ;;
      both) [ "$status" = 0 ] && grep -q '0 of 3 declarations carried' "$tmp/log" || exit 1 ;;
      one) [ "$status" = 1 ] && grep -q 'rejected: MdNest:' "$tmp/log" || exit 1 ;;
    esac
  done
done

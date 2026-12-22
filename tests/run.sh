#!/bin/sh
# Runs the compiled checker on every export under tests/export and compares the exit
# status with the one its directory expects:
#   wellformed/   0 (accepted)
#   malformed/    1 (rejected while reading)
#   illtyped/     1 (rejected by the checker: made from tests/export/PestkaBad.lean
#                    by mkbad.py, each a declaration the checker must not accept;
#                    walls_*Bad from tests/export/Walls.lean, origin_sumBad
#                    from tests/export/Origin.lean, nat_* from
#                    tests/export/NatSize.lean: a result past 128 MiB is
#                    refused before it is computed, as the reference does)
# The walls_*Good exports (tests/export/Walls.lean) hold only when definitional
# equality is tried in the right order: the wrong one computes 2^23 steps and
# runs past the 20 s cap. nat_shiftGood (NatSize.lean) shifts by 2^24 + 1
# bits, one past what Bits.shiftLeft took before Aver 0.36.1.
# origin_sumGood (tests/export/Origin.lean) holds only when a side of lazy
# delta that comes to the form the other side began at meets it: otherwise a
# loop of 300000 rounds runs past the 20 s cap.
# renov_* (wellformed/ and illtyped/) are tests of the kernel renovation's
# flags (lean4#16595), taken from the Arena's renovation tests
# (lean-kernel-arena, renovation/Renovation.lean), exported as format 3.2;
# renov_flags_* are made from them by hand: flags in a 3.1 export (read and
# used), and in malformed/ a 3.2 export whose type lacks its flags, a type
# with only some of them, and a 3.1 export mixing flagged blocks with others.
# renov_sBTree* come from tests/export/RenovationNested.lean: the auxiliary
# recursor of a nested block with large elimination, nested through a type
# without it, does not reduce, as in the reference kernel.
# renov_norefl_* come from the Arena beta's renovation tests
# (lean-kernel-arena-beta, Lean pr-release-16595-55bd690), whose types carry
# the flags but no isReflexive (Susz kind 8): an Acc-like reflexive type, a
# nested and a mutual block, and an Acc with large elimination that must be
# rejected; in malformed/ made from them by hand: isReflexive on one type of
# a block only, on one block of a file only, and a type with neither flags
# nor isReflexive.
# renov_rules_* (wellformed/ and illtyped/) test the renovation's new rules
# with the same toolchain: Quot in Sort (max 1 u) (lean4#15023), level
# comparison with imax, eta for partial applications of constructors and
# recursors (lean4#15373, lean4#15374) and unit-like types (lean4#15372).
# Most are the Arena beta's renovation tests 100-129; eta_rec_minors* and
# unitlike_pi17/pi40/wrap20 (and their _bool counterparts, which must be
# rejected) come from Gruszka's tests/adv, made from 120_unitLikeNested:
# functions of 17 and 40 arguments into a unit-like type, a unit-like type
# wrapped 20 times, and a recursor missing its minors and major premise.
# hunt_* (wellformed/ and illtyped/) are the valid or invalid exports of the
# conformance hunt of 2026-11-26 against Lean 55bd690, whose invalid ones
# that proved False are in soundness-findings/ under their own names.
# Of them, from the audit of shortcuts of 2026-11-26: hunt_natAdd* (a
# constructor or an axiom named Nat.add). From 0.4.0 the third constructor
# reaches its own true branch and the axiom is stuck, so CtorTrue succeeds,
# CtorFalse and both axiom proofs fail. nat-add-native is the Arena case.
# natop_loop gives add an ill-typed helper that loops on beta reduction.
# natop_budget has a well-typed body with 40000 recursor steps. A failed
# attempt to validate it must leave it available as a definition.
# The other natop_* are Gruszka's vectors (tests/adv, scripts/natop_vectors.py).
# They cover a different addition, multiplication depending on it, a changed
# initial fuel, a wrong truth table cell and valid renamed helpers.
# hunt_litRecMutualNat* (a Nat in a mutual block, its
# Nat.rec on a literal not computed as values; such a Nat is not the
# built-in, so both are rejected at their literal, the Honest one too, which
# the reference accepts), hunt_closedFailThenEager
# (the eagerReduce comparison now uses the exported gcd body, expression
# 6946. The earlier substitution of the axiom gcdStuck makes t2 invalid),
# hunt_natInPropLiteral (a Nat declared in Prop: not the built-in, so its
# literals are rejected, which the reference accepts as proofs),
# hunt_groundNatAdd* (Nat.add at a level, also run with --ground, which
# must unfold it), hunt_prefix* (a literal before a constant it stands for:
# rejected on any number of workers, see below).
# {good,bad}_nested_* and {good,bad}_ind_proof_let come from Gruszka
# scripts/nested_vectors.py. Compare names and binder info when grouping,
# ignore both on replay, and keep nondep even inside a theorem proof.
# shared_type_{let,nested} are Lean 4.38.0-rc1 exports of the Arena tests
# perf/shared-type.lean, roots sharedLet and SharedNested. Their sixty
# shared conjunctions have 2^60 leaves when read as a tree.
# bytes_* come from Gruszka scripts/byte_vectors.py. Two further probes use
# the same prelude. In bytes_collapsed the conversion maps every code to
# zero. In bytes_early the empty literal comes before UInt8.ofNat.
# issue5_* (wellformed/ and illtyped/) are the vectors of Gruszka's issue 5
# (jasisz/gruszka#5, reported by Mrmaxmeier): a literal whose type, Nat or
# String, is unsafe, missing, a safe definition, or a Nat whose second
# constructor is not Nat.succ, each proving False; and a Nat with its
# literals used as they should be (LiteralsNeedTheBuiltins in Check.Decl).
# hunt_imaxTriples* are made for the hunt's F2 (by hand, like the Arena beta's
# 109_levelImaxNested twenty times under one max): imaxes deciding on twenty
# independent triples of parameters, true for every assignment (Nested,
# Distrib), or false through the last triple (LastNotAssoc, LastNotDistrib);
# split by cases on both sides together they ran past the 20 s cap.
#   unsupported/  2 (declined: format version)
# and every export tests/soundness.py kept under tests/soundness-findings, each
# invalid, against 1 (rejected), and the conformance hunt's proofs of False:
# queue-forward-* (a constant named before its place, carried as a fact by
# a queued worker), nat-without-succ-* (a type named Nat whose second
# constructor is not Nat.succ, its casesOn on a literal).
# Every file runs twice: as given, and with --reorder-always, which checks out
# of file order wherever the reader allows it, as mathlib is; these files are
# too small to pass the limits' unit that turns it on otherwise. The status
# must be the same.
root=$(cd "$(dirname "$0")/.." && pwd)
bin="${PESTKA_BIN:-$root/.build/target/release/main}"
# PESTKA_ARGS adds arguments before the file, for example --high-memory.
fail=0
for mode in "" --reorder-always; do
  tag=${mode:+" [$mode]"}
  for dir in export/wellformed:0 export/malformed:1 export/illtyped:1 export/unsupported:2 soundness-findings:1; do
    name=${dir%%:*}
    want=${dir##*:}
    for f in "$root"/tests/"$name"/*.ndjson; do
      "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS $mode "$f" >/dev/null 2>&1
      got=$?
      if [ "$got" -eq "$want" ]; then
        echo "ok   ${name#export/}/$(basename "$f")$tag"
      else
        echo "FAIL ${name#export/}/$(basename "$f")$tag: status $got, expected $want"
        fail=1
      fi
    done
  done
done
# A declaration naming a constant placed after it, where a worker that checked
# a later user of that constant could carry a fact about it back: rejected
# on any number of workers, whichever worker gets which part of the queue
# (FactsOnlyForward in Check.Queue). Accepted as proofs of False 3 to 20 times
# in 20 on 2, 4 and 8 workers before; five runs on 2 and on 8 workers each,
# as which worker gets what depends on time.
for f in "$root"/tests/soundness-findings/queue-forward-*.ndjson; do
  bad=0
  for w in 2 8; do
    for i in 1 2 3 4 5; do
      "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$f" $w >/dev/null 2>&1
      got=$?
      [ "$got" -eq 1 ] || { echo "FAIL soundness-findings/$(basename "$f") on $w workers, run $i: status $got, expected 1"; bad=1; fail=1; }
    done
  done
  [ $bad -eq 1 ] || echo "ok   soundness-findings/$(basename "$f") on 2 and 8 workers, 5 runs each"
done
# The audit's exports also on one worker, where one worker's facts meet
# every declaration (hunt_closedFailThenEager was rejected only there), and
# hunt_groundNatAdd* with --ground, whose machine computed Nat.add at a
# level by its name (natOpAt in Check.Ground).
for dir in export/wellformed:0 export/illtyped:1; do
  name=${dir%%:*}
  want=${dir##*:}
  for f in "$root"/tests/"$name"/hunt_*.ndjson; do
    "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$f" 1 >/dev/null 2>&1
    got=$?
    if [ "$got" -eq "$want" ]; then
      echo "ok   ${name#export/}/$(basename "$f") [1 worker]"
    else
      echo "FAIL ${name#export/}/$(basename "$f") [1 worker]: status $got, expected $want"
      fail=1
    fi
  done
  for f in "$root"/tests/"$name"/hunt_ground*.ndjson "$root"/tests/"$name"/natop_*.ndjson "$root"/tests/"$name"/bytes_*.ndjson; do
    "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS --ground "$f" 1 >/dev/null 2>&1
    got=$?
    if [ "$got" -eq "$want" ]; then
      echo "ok   ${name#export/}/$(basename "$f") [--ground]"
    else
      echo "FAIL ${name#export/}/$(basename "$f") [--ground]: status $got, expected $want"
      fail=1
    fi
  done
done
# A good proof could succeed by unfolding alone. Check which shortcuts the
# renamed helpers earn, and that changing the last truth table cell loses xor.
check_native() {
  report=$("$root/bin/capped" 2000 20 "$bin" --nat-ops "$root/tests/export/$1.ndjson" 1)
  if [ "$?" = 0 ] && [ "$report" = "native Nat $2" ]; then
    echo "ok   $1 [--nat-ops]"
  else
    echo "FAIL $1: $report, expected native Nat $2"
    fail=1
  fi
}
check_native wellformed/natop_valid_beta_renamed "7/14 add sub div mod beq ble xor"
check_native illtyped/natop_wrong_bool_cell "6/14 add sub div mod beq ble"
check_native illtyped/natop_changed_fuel "4/14 add sub beq ble"
check_native wellformed/natop_real_mul_fake_add "0/14"
check_native wellformed/natop_budget "0/14"
check_native illtyped/natop_loop "0/14"
check_native wellformed/bytes_native "0/14 native ByteArray 2/2 size getAsNat!"
check_native illtyped/bytes_size "0/14 native ByteArray 1/2 getAsNat!"
check_native illtyped/bytes_get "0/14 native ByteArray 1/2 size"
check_native illtyped/bytes_of_nat "0/14 native ByteArray 1/2 size"
check_native illtyped/bytes_one "0/14 native ByteArray 1/2 size"
check_native illtyped/bytes_oob "0/14 native ByteArray 1/2 size"
# A literal before a constant it stands for (String.ofList, Char.ofNat or
# List.cons placed after it), with later declarations finding the same facts
# where the constant is placed: rejected on any number of workers. A
# computation past the literal prefix dealt to the end of a prefix run
# (ComputationsSpread), a rest of the prefix handed to a worker that checked
# past it (FactsOnlyForward), or List.cons not counted among the constants
# (LiteralPrefix) let 2 to 8 workers accept them, 3 to 16 times in 16.
for f in "$root"/tests/export/illtyped/hunt_prefix*.ndjson; do
  bad=0
  for w in 2 4 8; do
    for i in 1 2 3 4; do
      "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$f" $w >/dev/null 2>&1
      got=$?
      [ "$got" -eq 1 ] || { echo "FAIL illtyped/$(basename "$f") on $w workers, run $i: status $got, expected 1"; bad=1; fail=1; }
    done
  done
  [ $bad -eq 1 ] || echo "ok   illtyped/$(basename "$f") on 2, 4 and 8 workers, 4 runs each"
done
# Restore the substitution of gcdStuck for gcd from the original hunt.
stuck=$(mktemp) || exit 1
sed 's/"type": 36, "value": 6946/"type": 36, "value": 41/' "$root/tests/export/wellformed/hunt_closedFailThenEager.ndjson" > "$stuck"
"$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$stuck" 1 >/dev/null 2>&1
got=$?
rm -f "$stuck"
if [ "$got" -eq 1 ]; then
  echo "ok   generated/gcdStuck"
else
  echo "FAIL generated/gcdStuck: status $got, expected 1"
  fail=1
fi
# A theorem over 16382 binders, its innermost variable one past the 16383 a
# node's stored loose range saturates at: generated, as the export is 2.4 MB.
deep=$(mktemp) || exit 1
python3 "$root/tests/gen_deep_binder_export.py" 16382 "$deep"
"$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$deep" >/dev/null 2>&1
got=$?
rm -f "$deep"
if [ "$got" -eq 0 ]; then
  echo "ok   generated/deep-binder-16382"
else
  echo "FAIL generated/deep-binder-16382: status $got, expected 0"
  fail=1
fi
# (fun w => fun x1..x16383 => x1) c, the body bound variable 16382 under a
# saturated range: equal to fun xs => x1 (good), not to fun xs => c (bad),
# which the machine's instantiation took it for (SaturatedRangeWalked).
# Generated, as each is 2 to 4 MB.
for kind in good bad; do
  python3 "$root/tests/gen_deep_beta_export.py" 16383 16382 $kind "$deep"
  "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$deep" >/dev/null 2>&1
  got=$?
  want=0; [ $kind = bad ] && want=1
  if [ "$got" -eq "$want" ]; then
    echo "ok   generated/deep-beta-16383-$kind"
  else
    echo "FAIL generated/deep-beta-16383-$kind: status $got, expected $want"
    fail=1
  fi
done
# Two lists of 200000 cells, equal only cell by cell, each tail one
# comparison deeper (DeepArgumentsResumed): equal, and with the last cell
# changed, unequal; before, a stack overflow. Generated, as each is 17 MB.
for kind in good bad; do
  python3 "$root/tests/gen_deep_list_export.py" 200000 "$deep" $([ $kind = bad ] && echo bad)
  "$root/bin/capped" 2000 20 "$bin" $PESTKA_ARGS "$deep" >/dev/null 2>&1
  got=$?
  want=0; [ $kind = bad ] && want=1
  if [ "$got" -eq "$want" ]; then
    echo "ok   generated/deep-list-200000-$kind"
  else
    echo "FAIL generated/deep-list-200000-$kind: status $got, expected $want"
    fail=1
  fi
done
rm -f "$deep"
exit $fail

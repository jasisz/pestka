<p align="center">
  <img src="logo.svg" alt="" width="96">
</p>

<h1 align="center">Pestka</h1>

<p align="center">
  A Lean 4 kernel, written in <a href="https://github.com/jasisz/aver">Aver</a>.
</p>

<p align="center">
  <a href="#written-in-aver">Aver</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="#checking-again-with-kompot">Kompot</a> ·
  <a href="#what-it-checks">What it checks</a> ·
  <a href="#large-developments">Large developments</a> ·
  <a href="docs/architecture.md">Inside the kernel</a> ·
  <a href="docs/benchmarks.md">Benchmarks</a>
</p>

---

Pestka checks Lean proofs with its own implementation of Lean’s type theory.
Give it an export of a Lean environment and it checks the declarations, down
to universe levels, reduction and recursors. Lean itself is not involved in
the check.

**Upgrading from 0.3.3?** That version accepted a proof of `False`
([Lean Kernel Arena #542](https://github.com/leanprover/lean-kernel-arena/pull/542)).
Pestka 0.4.0 fixes the variable reuse that made this possible. Recheck
exports you relied on and create fresh Kompot files.

Pestka is built around [Susz](https://github.com/jasisz/susz), a binary form
of [lean4export](https://github.com/leanprover/lean4export) files. It also
reads lean4export's ndjson directly, but converting it to Susz first with the
`susz` tool is much faster.

Pestka follows the reference kernel's substitution-based approach.
**It does not use normalization by evaluation (NbE).** The experiment is
how far you can push that algorithm with better sharing, caching and
reduction.

It checks **all of mathlib**: 702,040 declarations in the recorded export.
The same Aver source also compiles to **WebAssembly**, where it checks the
same corpus under V8. In a local run of the
[Lean Kernel Arena](https://arena.lean-lang.org/checker/pestka/) tests
from 20 December 2026, the native checker gave the expected verdict on
**all 444 files**. [Measurements and setup →](docs/benchmarks.md)
It has also checked whole exports of CFSG (39.7 million declarations, in
1 h 59 min on 64 workers and 125 GiB), the Riemann hypothesis claim and FLT.
[Large developments →](#large-developments)

*Pestka* is Polish for a fruit stone — a kernel. It's also what you call
something that's a piece of cake.

Mathlib? Dla Pestki to pestka. Tylko nie od razu.

## Written in Aver

[Aver](https://github.com/jasisz/aver) is a statically typed, pure functional
language designed for AI to write and humans to review. Pestka is written
by an AI agent under human guidance, and gives the language a substantial
program to work on: a proof checker running over all of mathlib. The same
source runs natively through Aver's Rust backend and as WebAssembly through
its own wasm-gc backend.

There is a connection in the other direction, too. Aver can send laws from
its source to Lean for proof checking. Pestka uses those laws to state
properties of substitution, universe arithmetic and the metadata its
optimizations rely on. Some already have proofs checked by Lean;
[the verification notes](docs/development.md#laws) describe which ones.
So Lean checks properties of code written in Aver, while that code checks
Lean proofs.

## Try it

You need a Rust toolchain. From a checkout of this repository:

```sh
# Install the Aver version this checkout uses.
cargo install aver-lang --version "$(cat .aver-version)" --locked

# Build the native checker and try a small included export.
bin/build
.build/target/release/main tests/export/wellformed/small.ndjson
```

The last line should be:

```text
accepted
```

To check your own export, convert it to Susz and check that:

```sh
cargo install susz --version 0.8.0 --locked
susz pack MyModule.ndjson MyModule.susz
.build/target/release/main MyModule.susz
```

Passing the ndjson file straight to Pestka works too. Pestka then converts it
in memory with its own converter, written in Aver, which gives the same bytes
but is several times slower than `susz`.

Pestka uses four workers by default. Pass a worker count as the second
argument, for example `MyModule.ndjson 1`. Each declaration sees only the
environment available at its position in the file; the verdict reports the
first failure in file order. Once every earlier declaration has passed,
Pestka reports the failure without waiting for later proofs to finish.

Pestka runs in its low-memory mode by default; pass `--high-memory` before
the file name for the fast mode, which uses more memory.
See [low-memory mode](docs/usage.md#low-memory-mode) for the tradeoff.

Need an export first? See [producing input](docs/usage.md#producing-input).
Lean and `lean4export` are needed to make the file, but not to check it.

## Checking again with Kompot

After a small change to a project, most declarations of the new export are
the same as before. Kompot lets Pestka skip those: a first check writes
what each declaration read, `susz kompot carry` (susz 0.8 or later) works
out which declarations of the new export are unchanged, and the next check
checks only the rest and a random sample of what carried.

```sh
.build/target/release/main --brew old.kompot old.susz      # full check; also writes old.kompot
susz kompot carry old.susz old.kompot new.susz new.kompot  # what carries to new.susz
.build/target/release/main --drink new.kompot new.susz     # checks what did not carry, and a sample
```

- `--brew K` checks the whole Susz file and writes the Kompot file K: each
  declaration's outcome and which parts of other constants its check read.
  Each declaration is checked on its own, without facts found by other
  declarations, so it costs more than a plain run.
- `--drink K` takes a file `susz kompot carry` wrote for this Susz file,
  from a file the same Pestka build brewed in the same memory mode.
  The two files must also agree on which Nat and ByteArray operations Pestka can
  compute natively. Otherwise `--drink` declines the file.
  Declarations that carried are not checked
  again, except a random sample checked with a trap: a read outside what
  the declaration read before ends the run, which then asks for a full
  check. Inductive blocks and quotients are always checked again. The last
  line says how much was skipped: `accepted (N checked, M carried from
  <hash>)`.
- `--kompot-sample N` sets the sample's size (default 1 % of the carried
  declarations, at least 20; `0` checks none), `--kompot-seed S` its seed
  (the seed used is printed). The sample is an audit, not a guarantee.

Kompot needs a Susz file, not ndjson. The file and the executable are
pinned when the run starts and checked again at the end; if either changed,
nothing is written and the run declines. `--brew` and `--drink` cannot be
used together yet, nor with `--only`, `--dealt` or `--ground`. A plain run,
without these options, records nothing. More in
[the usage notes](docs/usage.md#kompot) and in Kompot's specification,
[docs/kompot.md](https://github.com/jasisz/susz/blob/main/docs/kompot.md)
in susz. Benchmarks and Arena results are always without Kompot.

## What it checks

Pestka implements Lean's type theory, including:

- Universe polymorphism and definitional equality.
- Mutual and nested inductive types, with recursors derived by Pestka and
  compared against the export.
- Quotients, proof irrelevance, and literals for `Nat`, `String` and
  `ByteArray`.
- The renovation's rules that come after Lean 55bd690: complete comparison
  of universe levels with `imax`, eta for partial applications of
  constructors and recursors and for unit-like types with fields
  ([lean4#15372](https://github.com/leanprover/lean4/pull/15372) to
  [lean4#15374](https://github.com/leanprover/lean4/pull/15374)), and
  `Quot` in `Sort (max 1 u)` when the export declares it so
  ([lean4#15023](https://github.com/leanprover/lean4/pull/15023)).

Pestka checks each of 14 Nat operations against its recursion equations
on fresh variables before using native arithmetic. The check uses the
definition in the export. For example, `Nat.mul` can use native addition
only if `Nat.add` has already passed. A different definition of addition
keeps its own meaning, even in a file with a custom prelude.

Lean 4.38 byte array literals expand to `ByteArray.mk` applied to an
`Array` of bytes built with `UInt8.ofNat`. Pestka checks the types used in
that expansion. It also checks the equations for `ByteArray.size` and
`ByteArray.getAsNat!` before computing them directly on literals.
If an equation fails or the check runs out of steps, Pestka unfolds
the definition as usual. Run `.build/target/release/main --nat-ops FILE`
to see which operations passed. This command gives no verdict on the file.

Use [Susz 0.8](docs/susz.md) or later to pack exports with byte array
literals or `letE.nondep`. The flag matters when comparing nested types
and recursors. Pestka also checks the universe levels of occurrences of
an inductive type exactly as written in its constructors.

The input is [Susz 1](https://github.com/jasisz/susz/blob/main/docs/spec.md)
or lean4export ndjson 3.1 or 3.2. Format 3.2 gives every inductive type the
five flags of the kernel renovation
([lean4#16595](https://github.com/leanprover/lean4/pull/16595)):
`isImpredicative`, `isK`, `hasProjections`, `hasEta`, `hasLargeElim`. Pestka
checks that each flag is allowed for the declaration and then goes by the
flags for projections, structure eta, K-like reduction and large
elimination. A block without flags is checked as before the renovation; a
3.2 export whose types lack them, or a file that mixes flagged blocks with
others, is rejected. Lean's exports since the renovation's commit 55bd690
also leave out `isReflexive`, which Lean no longer keeps: a flagged type may
come without it (Susz kind 8), and then Pestka neither needs it nor computes
it, as Lean's kernel does not. Where an export gives it, Pestka still
compares it with its own. The types of a file carry it all or none. The
last output line and exit code give the result:

| Output | Exit code | Meaning |
| :--- | :---: | :--- |
| `accepted` | `0` | The check passed. |
| `rejected: <why>` | `1` | The input failed a check. |
| `declined: <why>` | `2` | The input needs something Pestka does not support. |

Axioms are assumptions: Pestka checks their types, not proofs of them.
Unsafe and partial declarations are skipped and kept out of the logical
environment. If an inductive block cannot be checked, the final result is
`declined`, never `accepted`.

## Large developments

| Development | Declarations | Pestka | Workers | Wall | Peak memory | Result |
| :--- | ---: | :--- | ---: | ---: | ---: | :--- |
| CFSG | 39,656,013 | v0.2.4 | 64 | 1:59:43 | 124.8 GiB | Accepted |
| Riemann hypothesis claim | 1,468,418 | f8f5052 | 64 | 9 min 41 s | 34 GB | Accepted |
| FLT | 1,710,994 | — | 16 | 6 min 18 s | 27 GB | Accepted |

Whole exports checked on AWS, PGO builds. Wall time and peak memory
(maximum resident set size) come from GNU `time -v`.

- **CFSG:** export `cfsg-5437cdc`, r7a.16xlarge (64 vCPU, 493 GB),
  2026-12-03, Aver 0.38.0, PGO trained on Init and the CFSG certificate
  `LyOm_hh_nes_checks`. CPU time (user + sys) 414,035 s, 1778 T
  instructions, 1226 T cycles. All 39,656,013 declarations checked, none
  admitted unchecked; the only axioms used are `propext`,
  `Classical.choice` and `Quot.sound`. Workers take their jobs from a
  queue, so they stay busy to the end.
- **Riemann hypothesis claim:** r7a.48xlarge, 2026-11-21, Aver 0.36.1.
- **FLT:** c7a.metal-48xl limited to 16 cores, 2026-11-16, including the
  conversion to Susz; median of three runs.

Earlier CFSG runs: v0.2.0 (b58afd2), same machine and workers, 2026-11-25:
2:01:19, 128.4 GiB, CPU time 400,827 s. v0.1.0 (bc6471e) on r7a.8xlarge
(32 vCPU): 4:05:37, 101.8 GiB; its workers got their chunks in a fixed
order, and the last half hour was one heavy chunk still running while the
others had finished.

For comparison, [Gruszka](https://github.com/jasisz/gruszka), our NbE
kernel, checks the same CFSG export on the same r7a.16xlarge with 64 workers
in 1:14:05, at 216.0 GiB (Gruszka 0.2.8).

## A few things inside

**Variables can be reused across proofs.** A fresh name every time a binder
opens makes equivalent terms look different to a cache. Pestka identifies
a free variable by its type, value and how many of the same kind are already
open. Distinct variables in one scope stay distinct; equivalent binders
elsewhere can reuse earlier inference, reduction and equality results.
Those results survive between declarations in bounded caches.

**Recursive definitions can produce their own shortcuts.** When a definition
is unfolded often enough, Pestka reduces it on fresh variables and splits
on the constructors its recursor needs. That produces a tree of reduction
rules for later calls. The rules come from the definition's body, and can
skip repeated unfolding, pattern matching and structural recursion machinery.

**Proof arguments needn't be compared.** Lean treats proofs of the same
proposition as equal. When comparing two applications of a constant,
Pestka reads the argument types from the constant's signature. Once earlier
arguments agree, a proof argument can be skipped: its proposition is already
the same on both sides. This avoids walking through potentially large proofs
just to establish an equality the type theory already gives us.

**Checking order matters.** On large inputs, workers group declarations by
namespace so related proofs meet the same cached results before they are
evicted. This cut about 9% of the instructions on mathlib. Reordering is
allowed only when the reader has established that every constant reference
points backwards in the file; failures are still reported in file order.

**Failed comparisons are useful results.** During a declaration, the checker
also remembers pairs of terms it found definitionally unequal. Otherwise,
trying different routes through an equality problem can repeat the same
expensive dead end hundreds of times.

The [implementation notes](docs/architecture.md) cover these ideas, the lazy
reduction machine, term representation and the measurements behind them.

## Also runs as WebAssembly

Aver has its own wasm-gc backend. It compiles the same checker directly to
WebAssembly; terms, maps and closures become garbage-collected objects in
the engine.

With Node 24 or later and Binaryen's `wasm-opt` installed:

```sh
cargo install aver-lang --version "$(cat .aver-version)" --locked --features wasm
bin/build-wasm
bin/run-wasm tests/export/wellformed/small.ndjson
```

The runner uses V8 and checks that the verdict agrees with the exit status.
A host failure exits with `3`. Native and wasm measurements, including
mathlib, are in the [benchmark tables](docs/benchmarks.md).

## Working on Pestka

```sh
aver check . --module-root .     # Types, effects and lint
aver verify . --module-root .    # Examples and laws
bin/build
tests/run.sh                    # Accepted, rejected and unsupported fixtures
```

The core lives in [`core/`](core), the checker in [`check/`](check), and the
export reader in [`export/`](export). [`main.av`](main.av) ties them together.

For a closer look:

- [Build and run](docs/usage.md) — exports, PGO, command reference and runtimes.
- [Inside the kernel](docs/architecture.md) — algorithms and optimizations.
- [Benchmarks](docs/benchmarks.md) — native and WebAssembly results, with setup.
- [Development](docs/development.md) — tests, laws and the source map.

## License

Apache License 2.0, see [LICENSE](LICENSE). `wasm-host/` is copied from Aver, which is MIT.

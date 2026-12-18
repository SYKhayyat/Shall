# Working in this repo

`docs/SPEC.md` is the way in: it holds the instructions and the map, and the spec itself is one
file per part under `docs/spec/`. Read it before changing behaviour, and record what you did
after — `spec/plan.md` stays the plan and the commit message says how far it got. Every rule in
`spec/target-state.md` has a matching entry in `spec/why.md` explaining the bug it exists to
prevent; **do not change a target-state rule without reading its why entry first.**

**Every open question lives in `docs/spec/decisions.md`, with a status.** Do not answer one in
code. A decision the register calls open is the owner's to make; a decision it marks *built,
never ruled* is code that ran ahead of a ruling and is still theirs to reverse.

## The shape of the program: input → file → output (owner's model, 2026-11-14)

**The intent:** an honest, portable description of your machine, which you own. *Inputs keep it
honest; outputs keep it in charge.*

Shall has three parts, and every command belongs to one of them:

- **The file** — the declaration. It describes a machine; it is the only authority.
- **Input** — how things get into the file: typing it, imperative commands (`add`, `install`),
  adopting what the machine already has (`adopt`, `export --from-scan`). Inputs exist because
  nobody writes a complete description by hand; without them the file is too expensive to keep.
- **Output** — what is done with the file: syncing, rebuilding, diffing, planning, exporting.
  Outputs exist so the file is never decorative; without them it drifts into fiction.

**Each part needs its own plumbing**, and the plumbing is part of the model, not incidental to it:
the file needs one parser and one writer that preserves what the user wrote (II.16); inputs need
the machine-reading half (scan, adopt) to land as edits; outputs need the plan, the guard and the
executor. Trust (plan visible first, guard on every removal, *ask, then do*) is plumbing that every
output path shares — not a feature of any one command.

When building or reviewing, ask which part the code is in:

- **Input code writes the file and nothing else.** It never touches the machine. An input that
  changes the machine directly is a P1 violation.
- **Output code reads the file and the machine, and never writes the file.** Its behaviour is a
  function of those two and nothing else. It makes the machine equal the file in both
  directions: `sync` installs what the file names, and `purge-undeclared` and `remove-orphans`
  are its strong form, taking off what the file does not name (`C36`). That is output, not an
  exception.
- **A compound verb is an input followed by an output**, built as that composition — not a third
  code path that happens to have the same effect.
- **The core primitive is the difference between file and machine.** `diff` shows it, `sync`
  closes it by changing the machine, `adopt` closes it by changing the file. Two engines computing
  that difference is two of everything.
- **Some commands are deliberately outside the model** — ephemeral ones (`try`, `shell`, `run`),
  history (`snapshot`, `rollback`, `bisect`), and `heal`, which repairs what no declaration can
  express (a wedged manager's lock, an operation a killed run left half done) and records each
  repair in the history in place of a file edit (`C35`). Name them as exceptions; don't bend the model to
  swallow them, and don't let them grow file-shaped side effects.

This is **P9** in `docs/spec/principles.md` (ruled 2026-12-18, `C75`), and the declaration —
not the generated records under `locks/` — is "the file". The module layout is unchanged: the
model is enforced by review, the audit table and the boundary tests, not by moving directories.

## Asking while building (owner ruling, 2026-07-23)

Build without stopping for permission. **Stop and ask only for these four:**

1. Anything with an ID in the register — `D*`, `W*`, `K*`, `N*`, `T*`, `U*`.
2. Anything that changes behaviour a user would notice.
3. Anything that would remove a feature.
4. Anything where Part II looks wrong. **Do not fix Part II yourself.**

**Do not stop for** implementation detail, naming, file layout, test structure, or a choice
between two options that is invisible from outside the program. Make the call and put the
reasoning in the commit message.

**When a question is answered, the ruling ships in that same commit** — rewritten into
`decisions.md`, and into `target-state.md` plus `why.md` if it is a rule rather than a detail. A
ruling that lives only in a chat log is exactly the drift that made 84 decisions unanswerable.

## Comments (P6)

**A comment states a constraint the code can't show. Nothing else.**

- Not *what* the line does — the line does that.
- Not *where it came from* — git does that.
- Not *that it's good*, or which spec paragraph blessed it — that's narration, and V.42
  bans it. A comment that cites `V.n` to explain a design is usually narration; a comment
  that says "this must run before the snapshot, or the rollback has nothing to revert to"
  is a constraint. Prefer the second.

If you can express the constraint in a name or a type instead of a comment, do that.

## NO LEGACY

This is a rewrite, not a migration. There are **no compatibility shims, no old-format
readers, no dual code paths kept "just in case".** When a thing is replaced, the old thing is
deleted in the same change — including the config keys, the docs, and the tests that named
it. A green test suite over the old model is not progress; it means the old model still runs.

## Fix the whole family, not one instance

A bug you find is a **representative of a family**, not a lone instance. Before you call a
fix done, find the siblings and fix them in the same change:

- the same bug class in the adjacent code path
- the parallel field / the other branch of the same enum / the twin adapter
- every layer that carries the same value (the in-code default *and* the YAML/JSON default
  *and* the CLI flag *and* the docs)
- the other caller that copy-pasted the same pattern

A fix that patches only the one line reported and leaves its siblings live has not fixed the
bug — it has hidden it, because the reported symptom disappears while the class survives.

Also binding:

- **No change breaks existing code.** Every change must leave existing callers and behaviour
  working — verify that, don't assume it.
- **Test the family, not the finding.** Bug fix = write the failing test first, watch it fail,
  then fix. Then extend the test to the neighbouring cases too — each enum value, each score,
  each config layer, the twin field — so a sibling can't reappear unnoticed. Don't write a test
  that pins only the exact reported case.
- **Say what you covered.** When you report the fix, list the sibling sites you checked,
  including ones you decided were *not* affected and why.

Case in point: the container harness was fixed to stop asserting a package was gone with
`command -v` — which answers from the shell's hash table and keeps naming a deleted file —
while the identical check, and its twin bug of calling the `lx` shell function inside
`sh -c` where no subshell can see it, sat untouched in the Windows script for another hour.
One reported symptom, two live siblings.

## Changes

- One parser for `backend:name` (the grammar in `config/grammar/`). Anything that splits on
  `:` and trusts the prefix is a bug.
- Every path that removes calls the guard (`app/sync/guard.rs`); every install/change path
  calls the `[guard]` gate. A guard on one command is a guard on nothing.
- Prefer deleting to fixing. Two of everything is how this repo got into trouble; when you
  find a second implementation of something, the task is to remove one, not to reconcile them.

## Never wait

**Never run a command over ~30 seconds in the foreground.** Background it and start the next
independent piece of work in the same message. Waiting, polling and status-reporting are not
work, and a foreground long command blocks everything until it returns.

This repo is full of them — the suite is ~20 minutes, an image build 15-30, the container harness
another 10, `cargo mutants` longer than all of it. Completion arrives as a notification either
way, so backgrounding costs nothing and foregrounding costs the whole duration.

Two corollaries, both learned the hard way here:

- **Launch in the same breath as the edit that precedes it.** Do not finish the edit, narrate it,
  and launch afterwards.
- **Order by what unblocks the most.** Two image builds and a harness run have no reason to be
  sequential; a `cargo` command and another `cargo` command do, because they share the target
  lock. Contention is the only thing to schedule around.

## Verify

**Fast tier (a couple of minutes, while editing):** `./scripts/smoke.sh`. It builds the tree,
checks the documents against the register, runs the harnesses' own predicates, compares the
release/install surface with itself, and runs a named set of end-to-end modules — and it prints
**every check it skipped and why**, so a green banner never covers work that did not happen. Use it
between full runs; it is not a substitute for the chain below.

**Full chain (before pushing):** `cargo build --all-targets` → `cargo test --no-fail-fast` →
`cargo clippy --all-targets --all-features --locked -- -D warnings` → `cargo fmt -- --check` →
`scripts/unix-check.sh`. Report honestly: unverified is not done, and a skipped step is a
said-so, not a done.

**Clippy is spelled the way `ci.yml` spells it, for the same reason `cargo fmt` is.** This line
used to read `cargo clippy --all-targets`, which is *weaker* than the gate — no `--all-features`,
and warnings that are merely warnings locally are fatal on the board. A local gate stricter than
CI refuses work CI would take; a local gate looser than CI passes work CI will refuse, which is
worse, because it is discovered after the push. `--all-features` matters most on exactly the
change that has no source in it at all: a dependency bump, where the new version's lints arrive
without a line of yours moving. **Both release scripts have always had this right** — the gap was
only ever in the per-change chain, which is the same shape as the `cargo fmt` story above and the
same reason: a gate that runs at release finds it after the board is already red.

**This chain runs on Windows, so four of its five steps verify one platform of two — and nothing
used to say so.** `scripts/unix-check.sh` is the fifth step and the only one that compiles the
**45 `cfg`-gated blocks across 17 source files** the other four cannot see. It runs `cargo check`
in a container, because the cheap alternative does not exist: `cargo check --target
x86_64-unknown-linux-gnu` from this host dies in `mlua`'s vendored C build for want of
`x86_64-linux-gnu-gcc`.

**What it costs to skip it, measured rather than argued.** `d1b3618` named one private associated
const across a module boundary, under `#[cfg(unix)]` on both sides. The local chain was clean.
Every Apple, Linux and MSRV job went red, and so did all seven distro integration jobs — and
because the container harness *builds its binary in-image*, a tree that does not compile on Linux
takes every fault-injection check offline with it. So the same commit introduced a blocker and
disabled the only instrument that could have reported it, and both sat for 26 commits. The first
thing the restored harness did was hand back a second blocker from that same commit.

**And the mirror of that gap is now closable, which it was not for the whole of #97.** The
paragraph above says `unix-check.sh` is the only thing that compiles the `cfg`-gated blocks the
other four steps cannot see. That is true of the **unix** half and was true of **both** halves
until 2026-09-29, when the Windows code was found **not to compile at all** — fourteen errors
across `account.rs`, `dir.rs` and `extras.rs`, none of which any local step could see and all of
which the MSVC job had been reporting since `#71` landed.

**`cargo check --target x86_64-pc-windows-gnu` from a Linux host does it, and it needs no
linker.** `check` type-checks without linking, so nothing but a C compiler is required — and
`mlua`/`xz2`/`zstd`/`zip` all vendor C, so it needs one for the *target*:

```bash
# The cross C toolchain, without which cc-rs dies looking for `lib.exe`:
nix build --impure --expr 'let p = import <nixpkgs> {}; in p.pkgsCross.mingwW64.stdenv.cc' --out-link /tmp/mingw-cc
# The target's std, which `rustup target add` would do if there were a `rustup`:
V=$(rustc --version | grep -oE '[0-9]+\.[0-9]+\.[0-9]+')
curl -sSLO "https://static.rust-lang.org/dist/rust-std-$V-x86_64-pc-windows-gnu.tar.xz"
tar xf "rust-std-$V-x86_64-pc-windows-gnu.tar.xz"
cd "rust-std-$V-x86_64-pc-windows-gnu" && ./install.sh --prefix="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu" --disable-ldconfig

export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:/tmp/mingw-cc/bin:$PATH"
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-cc
export CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-c++
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
cargo check --target x86_64-pc-windows-gnu --lib
```

**Use `-gnu`, not `-msvc`.** The `cfg(windows)` code and the `winapi` crate are identical on
both, so the type errors are the same errors — and `msvc` additionally wants `lib.exe`, which
does not exist here, so it fails in `cc-rs` before reaching a line of Shall's. **`-D warnings`
matters as much as the errors**: two of the fourteen were `unused_variables` from a binding used
only inside a `#[cfg(unix)]` block, which is a warning on Windows and fatal under CI's gate.
First run is ~25 minutes (all 448 crates for a new target); after that ~40 seconds.

**The macOS half of the same gap costs two commands and no linker, and it does not need the
crate.** `cargo check --target aarch64-apple-darwin` over the tree dies in `mlua`'s vendored Lua
for want of an Apple cross C compiler, but a `cfg`-shaped defect is in *one file*, and compiling
that file is enough to see it:

```bash
nix-shell -p zlib --run '
  export LD_LIBRARY_PATH=$(nix-build "<nixpkgs>" -A zlib --no-out-link)/lib
  R=$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu
  $R/bin/rustc --sysroot $R --edition 2021 --test --target aarch64-apple-darwin \
      --emit=metadata -D warnings <file>.rs -o /tmp/x.rmeta'
```

**`--test` and `--emit=metadata` are both load-bearing.** Without `--test` the file's `#[test]`
functions are not compiled at all, so every helper they are the only user of reports as dead and
the answer is noise; with `--emit=metadata` nothing links, which is the only reason this works
without a cross toolchain.

**The rule it exists for, measured on `#222`:** a `#[cfg]` on a test is a `#[cfg]` on everything
that test is the only user of, so a `#[cfg(all(unix, not(target_os = "macos")))]` test with a
helper above it is `dead-code` on macOS — fatal under `-D warnings`, and invisible to every step
of the local chain, because none of them compiles that half. Put the platform split *inside* the
test and assert on every platform, rather than gating the test and hoping the other side has a
reader.

**What this changes about the rule above.** The honest form is now *"the local chain verifies one
platform of two, and the other is one `nix build` and one `curl` away"* — not that the other
cannot be checked. A gate that can be run should be run; the reason it was not is that nobody had
tried, and the cost of the not-trying was fourteen errors and a red job.

**And the Windows half can be *run*, not only type-checked, because wine runs the test binary.**
`cargo check` compiles the `cfg(windows)` code; it does not execute it, which is how a test that
passes on Linux fails on the Windows leg for a reason no local command could see — twice on
2026-11-24, most memorably two hooks appending to one file where `Add-Content` lost a write to
the other's handle. Three things are needed beyond the cross toolchain above, and each one cost a
way that looked like a code defect:

```bash
nix build --impure --expr 'let p = import <nixpkgs> {}; in p.pkgsCross.mingwW64.stdenv.cc' --out-link /tmp/mingw-cc
nix build --impure --expr 'let p = import <nixpkgs> {}; in p.pkgsCross.mingwW64.windows.mingw_w64_pthreads' --out-link /tmp/mingw-pthreads
nix build nixpkgs#zlib --out-link /tmp/zlib
mkdir -p /tmp/mingw-shim
# `cargo build --target` links with `-l:libpthread.a`, which `mingwW64.stdenv.cc` does not carry,
# and nix's cc-wrapper ignores LIBRARY_PATH, so the search path has to ride on the linker itself.
for n in x86_64-w64-mingw32-cc x86_64-w64-mingw32-gcc; do
  printf '#!/bin/sh\nexec /tmp/mingw-cc/bin/%s "$@" -L/tmp/mingw-pthreads/lib\n' "$n" > /tmp/mingw-shim/$n
  chmod +x /tmp/mingw-shim/$n
done
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:/tmp/mingw-shim:/tmp/mingw-cc/bin:$PATH"
export LD_LIBRARY_PATH=/tmp/zlib/lib              # the rustup rustc wants libz.so.1
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-cc CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-c++ \
       AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
cargo test --no-run --target x86_64-pc-windows-gnu --test suite
WINEPATH="/tmp/mingw-cc/bin;/tmp/mingw-pthreads/bin" WINEDEBUG=-all \
  nix shell nixpkgs#wine64 --command wine \
  target/x86_64-pc-windows-gnu/debug/deps/suite-*.exe --test-threads 1 <filter>
```

**The shim is on `PATH` and not in `RUSTFLAGS` on purpose.** `cargo` fingerprints `RUSTFLAGS`, so
adding `-L` there rebuilds all 448 crates; a shim named what the linker is already called costs
nothing, and `-L` on a compile of vendored C is harmless.

**What wine cannot do is name itself as a limit in advance — so name it here.** There is no
`powershell` under wine, so any test whose hook script is `#!...powershell` (the Windows branch of
`both_install_hooks_fire_for_their_own_package`, and the hook tests beside it) fails there with an
absent interpreter. That is the emulator, not the code: the same tests pass on the real Windows
runner, which is what the leg is for.

**And the whole suite under wine is not a gate — it was measured on 2026-11-24 and it is
`3070 passed, 263 failed`.** The 263 are one thing, not 263 things: they build a path from
`CARGO_TARGET_TMPDIR`, which is a POSIX path, and a Windows binary handed `/home/...` mixed with
`\\` refuses it — `$SHALL_DATA_DIR` is `/home/shaul/shall/target/x86_64-pc-windows-gnu/tmp\grade2-info-bare\data`, which is not an absolute path. That is the emulator's split between
two path models and it is not evidence about the product. **So wine is for a targeted claim** —
"does this `cfg(windows)` branch behave", which is the only thing no Linux step can answer — and
not for a full sweep. Use the script below rather than re-deriving the setup, which took three
wrong turns to get right:

```bash
scripts/windows-check.sh                     # compiles the tree for x86_64-pc-windows-gnu, -D warnings
scripts/windows-check.sh --run <filter>      # builds the suite for the target and runs it under wine
```

**Which behaviours only the container harness can verify — state this, do not re-run and hope.**
The Rust suite is hermetic: it drives mock providers, so any behaviour that depends on a *real*
manager's answer is outside what it can reach. A red harness is therefore not "a job to re-run
later", it is **this list of properties currently unverified**:

- the removal guard's OS-essential protection against a manager that actually reports one
  (the hermetic half of this now has a fixture — `guard.rs`'s `Essentials` — but only the
  harness sees the real query);
- crash and fault injection: `crash/midway`, `crash/completed`, `crash/groupkill`, and whether a
  killed process leaves the state the recovery tests *construct by hand*;
- a backend's real install → list → binary-on-PATH → remove lifecycle;
- argv and terminator behaviour of a manager as installed, rather than as the table infers it.

**And which of those were even attempted.** A harness section that stops running cannot fail —
every check it did not make is a check that did not fail — so the container harness prints
`shall-it-section: <section> <n>` per section and `scripts/section-floor.txt` ratchets those
counts per host class. **One of those counts is a union:** `Plan-smoke` owes a check for every
backend the sections above could not drive for real, so its own number falls when one of them is
promoted — the line reads `<n> (+<k> covered above = <n+k>)` and the floor compares the sum, so a
coverage gain is not a shortfall and a collapse still is. **A `soft` is not an excuse for one.** A shortfall the harness announced
is excused by a dated line carrying both the count it covers and the text this run printed; a
section that stopped in silence prints no `soft` and is excused by nothing, which is the whole
point. `crash/groupkill` once lost 10 of its 10 checks on one image and the run stayed green, so
this is not hypothetical — and the Windows and macOS sweeps print no tally yet, so **the floor is
in force on the container matrix only**, which is half of Q12's rule 6 and the honest reading of
it until the tally is ported.

**`cargo fmt -- --check` is part of this chain, not a release-time afterthought.** CI rates it
fatal on every push, and it is the one gate a change with no logic in it can break: renaming
`nexus::` to `shall::` re-sorted two import groups past `petgraph`, which turned the whole board
red — main plus every open dependabot PR — on a commit that touched only names. The release
scripts catch it, but they run at release; this chain runs per change. Spelled as `ci.yml` spells
it, because a local gate stricter than CI refuses work CI would take.

**The hook is not optional, and it is not automatic.** `.githooks/pre-commit` refuses a commit
that gate would reject; `git config core.hooksPath .githooks` turns it on, once per clone, and a
clone that has not run it has no hook at all. `git commit --no-verify` is the bypass when you mean
it. The hook is formatting only — clippy and the suite take minutes, and a pre-commit hook that
takes minutes gets bypassed until it gates nothing.

**`--no-fail-fast`, always.** Without it, cargo stops at the first test *target* that fails, so a
failure in the lib abandons the whole integration suite and the run tells you about one defect out
of however many there are. Both release scripts and CI already pass it — this line was the only
place that did not.

**The integration suite is one target, `suite`, listed module by module in `tests/main.rs`.**
Cargo does not auto-discover `tests/*.rs` (`autotests = false`), so **a new test file does not run
until it is a `mod` in that file** — `every_test_file_is_in_the_suite` fails when the two
disagree, which is the only reason the arrangement is safe. To run one file:
`cargo test --test suite <module_name>::`.

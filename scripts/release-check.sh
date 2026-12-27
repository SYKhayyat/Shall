#!/usr/bin/env bash
# release-check.sh — the single "am I ready to ship?" gate for Linux/macOS.
#
# Runs, in order, everything a release must pass and prints one go/no-go verdict:
#   1. HERMETIC gates (any host, fast, no Docker):
#        cargo fmt -- --check       (HARD)
#        cargo clippy -D warnings   (HARD)
#        cargo test --release --no-fail-fast   (HARD — all unit/integration tests)
#        cargo build --release      (HARD)
#        scripts/decision-count.sh --check     (HARD — every documented count matches the register)
#        scripts/harness-logic-test.sh         (HARD — the harnesses' own predicates)
#        scripts/harness-mutation-test.sh      (HARD — those predicates can still go red)
#   2. REAL integration matrix (needs Docker on Linux): every distro image + the broad `tools`
#        image, each doing real install→list→remove for every feasible backend, full feature
#        coverage, and a self-checking coverage audit. On macOS (no Docker for Linux images)
#        this step runs the native sweep instead.
#
# Usage:
#   ./scripts/release-check.sh                 # full: hermetic gates + Docker matrix (incl. gentoo)
#   SKIP_DOCKER=1 ./scripts/release-check.sh   # hermetic gates only
#   DISTROS="ubuntu tools" ./scripts/release-check.sh   # subset of images
#
# Exit code is non-zero if any HARD gate failed — wire it straight into CI or a pre-release hook.
set -u
# The image Dockerfiles use `--mount=type=cache`, which the daemon rejects without BuildKit.
export DOCKER_BUILDKIT=1
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || (cd "$(dirname "$0")/.." && pwd))"
cd "$REPO_ROOT" || { echo "cannot cd to repo root"; exit 2; }

GREEN=""; RED=""; YEL=""; RST=""
if [ -t 1 ]; then GREEN="$(printf '\033[32m')"; RED="$(printf '\033[31m')"; YEL="$(printf '\033[33m')"; RST="$(printf '\033[0m')"; fi
step()  { echo; echo "############### $* ###############"; }
result="" ; hard_fail=0
pass()  { echo "${GREEN}[PASS]${RST} $1"; result="${result}\n  ${GREEN}PASS${RST}  $1"; }
fail()  { echo "${RED}[FAIL]${RST} $1"; result="${result}\n  ${RED}FAIL${RST}  $1"; hard_fail=1; }
info()  { echo "${YEL}[INFO]${RST} $1"; result="${result}\n  ${YEL}INFO${RST}  $1"; }

OS="$(uname -s)"
SKIP_DOCKER="${SKIP_DOCKER:-0}"

# ------------------------------------------------------------------ 1. hermetic
step "1. HERMETIC GATES (cargo fmt / clippy / test / build)"

if cargo fmt -- --check >/dev/null 2>&1; then pass "cargo fmt -- --check (formatting clean)"
else fail "cargo fmt -- --check reports diffs — run \`cargo fmt\`"; fi

echo "-> cargo clippy --all-targets --all-features -- -D warnings"
if cargo clippy --all-targets --all-features --locked -- -D warnings; then pass "clippy: no warnings"
else fail "clippy reported warnings/errors"; fi

echo "-> cargo test --release --no-fail-fast"
# `--no-fail-fast` because CI does: without it cargo stops at the first test TARGET that
# fails, and this suite has dozens. A local gate that measures less than CI turns a local GO
# into a NO-GO on the push (G-4).
if cargo test --release --no-fail-fast; then pass "cargo test: all tests pass"
else fail "cargo test: failures"; fi

echo "-> cargo build --release"
if cargo build --release; then pass "release build succeeds"
else fail "release build FAILED"; fi

# **The other platform.** Every gate above this line compiles one OS, and on Windows that leaves
# 45 `cfg`-gated blocks across 17 source files unread — which is how a private associated const
# named across a module boundary took every Apple, Linux and MSRV job red, took the container
# harness (and with it every fault-injection check) offline, and sat for 26 commits.
#
# Soft, on the same reasoning as `cargo-deny` below: it needs a reachable Docker daemon, and a
# release script that refuses to run without one stops being run. It says so loudly when it
# cannot answer, because a skipped step is a said-so and not a done.
echo "-> scripts/unix-check.sh"
if sh "$(dirname -- "$0")/unix-check.sh" --lib; then pass "unix-check: the tree compiles for Linux"
else info "unix-check did not pass — the cfg(unix) blocks are unverified on this run"; fi

# **And the third gap is behaviour, not types.** `unix-check` compiles the Unix half; until now
# nothing here compiled the Windows half *or* ran it, so a test that passes on Linux and fails on
# the Windows runner was invisible until the board. `windows-check.sh` type-checks the target
# (`-gnu`, because `-msvc` wants `lib.exe` and dies in `cc-rs` before reaching a line of Shall's),
# and its `--run` executes the suite as a Windows binary under wine, which is how the
# `Add-Content` race was found. Soft and conditional: it needs nix, and a first build of ~25
# minutes for a new target, and a release script that refuses to run without either stops being run.
if command -v nix >/dev/null 2>&1; then
  echo "-> scripts/windows-check.sh"
  if bash "$(dirname -- "$0")/windows-check.sh"; then
    pass "windows-check: the tree compiles for x86_64-pc-windows-gnu"
  else
    info "windows-check did not pass — the cfg(windows) blocks are unverified on this run"
  fi
else
  info "windows-check skipped — no nix here, so the cfg(windows) blocks are unverified"
fi

# **And the one path no other gate reaches: activation.** `unix-check` compiles the Unix half and
# `windows-check` the Windows one, and both stop at "it builds". `nixos:` is the backend whose
# failure mode is a machine that evaluates and then will not *activate*, and a `schedule:` is the
# one provisioner that needs a real systemd bus — so `nixos-activation.sh` boots a NixOS VM and
# drives install, removal and a timer through it (issues #72, #220). Soft, and it needs both nix and
# the test's own floor: without either it says so rather than skipping in silence.
if command -v nix >/dev/null 2>&1; then
  echo "-> scripts/nixos-activation.sh"
  if bash "$(dirname -- "$0")/nixos-activation.sh"; then
    pass "nixos-activation: activation, removal and a real timer drove a NixOS VM"
  else
    info "nixos-activation did not pass — activation and timer placement are unverified on this run"
  fi
else
  info "nixos-activation skipped — no nix here, so activation is unverified"
fi
# The switch itself (#225): `nixos-activation`'s VM has no network, so a real `nixos-rebuild
# switch` is driven by this one, which boots NixOS with a disk and a network. Soft, like the above,
# and it needs /dev/kvm to finish in minutes rather than hours.
if command -v nix >/dev/null 2>&1 && [ -w /dev/kvm ]; then
  echo "-> scripts/nixos-switch-vm.sh"
  if bash "$(dirname -- "$0")/nixos-switch-vm.sh"; then
    pass "nixos-switch: shall switched a NixOS machine to a new generation and back"
  else
    info "nixos-switch did not pass — a real switch is unverified on this run"
  fi
else
  info "nixos-switch skipped — needs nix and a writable /dev/kvm"
fi
# The other layout (#299, C70): the same machine built from a flake, so `switch_argv`'s
# `--flake <dir>#<host>` branch is judged by the system that comes back running, not by a mock's
# argv. Soft, like the above, and it needs a network and /dev/kvm for the same reason.
if command -v nix >/dev/null 2>&1 && [ -w /dev/kvm ]; then
  echo "-> scripts/nixos-flake-vm.sh"
  if bash "$(dirname -- "$0")/nixos-flake-vm.sh"; then
    pass "nixos-flake-switch: shall rebuilt a flake-configured NixOS machine and switched it back"
  else
    info "nixos-flake-switch did not pass — the --flake rebuild is unverified on this run"
  fi
else
  info "nixos-flake-switch skipped — needs nix and a writable /dev/kvm"
fi

# The `rust-mutation` CI job, run locally over the smallest of the four files it covers.
#
# **Why one file and not four.** The nightly job mutates `guard.rs`, `exit.rs`, `datalock.rs` and
# `transaction.rs` against the whole suite, which is hours: `guard.rs` alone is 125 mutants at
# roughly seven minutes each. A release script that takes an afternoon is a release script nobody
# runs, and this predicate asks that a developer can find out locally — not that they repeat CI.
#
# **`--lib` was wrong here, and it measured nothing at all.** Lesson 13 of the 2026-08-13 review:
# a mutation score is a statement about the test command you gave it, and scoping to the wrong
# target is what reported `GuardScope::reconciles` as an uncaught mutant when a lib test asserts
# it for all twelve scopes. This script then made that mistake in the other direction and in the
# same shape: `src/core/exit.rs` has had **no `#[cfg(test)]` module** since `b2e9466f` moved every
# test to the folder that owns it, so `--lib` compiled zero tests and could not have caught a
# mutant. It did not report a false green either — it reported the opposite, five survivors, and a
# release gate that reds on a correct tree is one people learn to read past.
#
# Measured rather than reasoned: `-- --lib` gives "5 mutants tested: 5 missed", and
# `-- --test suite core::exit` gives "5 mutants tested: 5 caught" in five minutes. The filter is
# the whole of exit.rs's observability because the only file outside `tests/core/exit/` that calls
# `code()` is `src/main.rs`, which calls `Exit::Failed` — and `the_codes_are_fixed` pins that
# number, so the survivor list cannot move without the filtered tests moving. CI runs the nightly
# shard over the whole suite; this is the cheap local predicate, and now it is a real one.
echo "-> cargo mutants over src/core/exit.rs"
if command -v cargo-mutants >/dev/null 2>&1; then
    if cargo mutants --no-shuffle --file src/core/exit.rs -- --test suite core::exit; then
        pass "mutation: the exit codes and their meanings are guarded"
    else fail "mutation: a mutant of src/core/exit.rs survived — see mutants.out/"; fi
else
    info "cargo-mutants not installed (cargo install cargo-mutants --locked); the nightly job runs the full four regardless"
fi

# The `supply-chain` and `msrv` CI jobs, run locally — because a CI job nothing local drives is a
# gate a developer finds out about from a red push, which is what `grade6_gate_parity` asserts
# against. Both are soft here and hard in CI: `cargo-deny` and a pinned toolchain are installs a
# contributor may not have, and a release script that refuses to run without them stops being run.
echo "-> cargo deny check (advisories, bans, licences, sources)"
if command -v cargo-deny >/dev/null 2>&1; then
    if cargo deny check advisories bans licenses sources; then pass "cargo deny: clean"
    else fail "cargo deny: findings — see above"; fi
else
    info "cargo-deny not installed (cargo install cargo-deny --locked); CI runs it regardless"
fi

# The `shell` CI job. Two files in this repo were already writing `# shellcheck disable=`
# directives for a linter nothing ran, which is a suppression addressed to nobody — and the
# harnesses that decide pass/fail for every backend are shell, where a quoting bug is a wrong
# verdict. Soft here for the same reason cargo-deny is: an install a contributor may not have.
echo "-> shellcheck (scripts/*.sh, docker/**/*.sh)"
if command -v shellcheck >/dev/null 2>&1; then
    # shellcheck disable=SC2046  # word-splitting the file list is the point
    if shellcheck -S warning $(ls scripts/*.sh docker/*/*.sh 2>/dev/null); then
        pass "shellcheck: clean"
    else fail "shellcheck: findings - see above"; fi
else
    info "shellcheck not installed (apt/brew install shellcheck); CI runs it regardless"
fi

echo "-> cargo check on the declared MSRV"
MSRV="$(grep -m1 '^rust-version' Cargo.toml | cut -d'"' -f2)"
# The guard the `.ps1` twin has and this did not. An empty `$MSRV` — `rust-version` renamed,
# moved, or quoted differently — makes the test below `grep -q "^"`, which matches every line of
# `rustup toolchain list`, so the check reports GO having run `cargo +"" check`. A gate that
# passes hardest when its input is missing is the shape this script exists to catch elsewhere.
if [ -z "$MSRV" ]; then
    fail "could not read rust-version from Cargo.toml — the MSRV check cannot run"
elif rustup toolchain list 2>/dev/null | grep -q "^$MSRV"; then
    if cargo "+$MSRV" check --all-targets --locked; then pass "builds on the declared MSRV ($MSRV)"
    else fail "does NOT build on rust-version = $MSRV — raise it deliberately or fix the use"; fi
else
    info "toolchain $MSRV not installed (rustup toolchain install $MSRV); CI runs it regardless"
fi

# **The cross targets CI type-checks on every push.** `cross-check` in ci.yml runs
# `cargo check --target` for the two targets whose C toolchain is one apt package; without this a
# developer breaks an aarch64 or musl build and learns it from the push. Soft: it needs the
# target's std installed, and a release script that refuses to run without one stops being run.
for t in aarch64-unknown-linux-gnu x86_64-unknown-linux-musl; do
    if rustup target list --installed 2>/dev/null | grep -qx "$t"; then
        echo "-> cargo check --target $t --all-targets --locked"
        if cargo check --target "$t" --all-targets --locked; then pass "cargo check --target $t: $t compiles"
        else info "cargo check --target $t did not pass — the $t build is unverified on this run"; fi
    else
        info "cargo check --target $t skipped — target $t is not installed here"
    fi
done

# CI runs both of these and this script ran neither, so a local GO could still be a CI NO-GO —
# the same asymmetry E3/E4 found in `cargo fmt`, one file over. release-check.ps1 runs the
# predicates; parity between the two release scripts is asserted from ci.yml by
# `tests/the_review_apparatus_is_rust_tests.rs`, so a gate added to CI fails until it is added
# here too.
# The decision register's counts are typed in three files and its own script checks them against
# the register by reading it. CI runs it; this script did not, so a local GO could ship a tree
# whose SPEC.md and decisions.md disagree about how many decisions are ruled (#21's class of
# drift, one file over).
echo "-> scripts/decision-count.sh --check"
if sh scripts/decision-count.sh --check >/dev/null; then
    pass "the decision register's documented counts match it"
else
    sh scripts/decision-count.sh --check | grep -E '^  BAD' || true
    fail "a documented decision count disagrees with the register"
fi

echo "-> scripts/harness-logic-test.sh"
if SHALL_BIN="$REPO_ROOT/target/release/shall" bash scripts/harness-logic-test.sh; then
    pass "harness predicates"
else fail "harness predicates FAILED"; fi

# A harness is trustworthy because its checks can go red, not because they are green. This
# runs them against a `shall` that does nothing and fails if too many still pass.
echo "-> scripts/harness-mutation-test.sh --check"
if bash scripts/harness-mutation-test.sh --check; then
    pass "harness mutation budget"
else fail "harness mutation budget EXCEEDED — checks that examine nothing"; fi

# And the OTHER harness (G-4). CI mutation-tests both; this script tested one, and the parity
# gate reported ok because it compared basenames. The four-distro
# harness runs on every push against 136 checks and was measured in exactly one place.
#
# Run INSIDE the container, the way CI measures it, when one is available. The mutation
# budgets for this harness are the runner's numbers — a run on the bare host aborts the
# harness at the first unguarded container-only variable (f48567e5, issue #50) and, once
# that is fixed, measures a genuinely different machine: the floors sit ~2 checks above what
# a host without the image's packages can catch. Enforcing the runner's floor on the host is
# "a gate that fails for being wrong about the machine", which this file's sibling
# (harness-mutation-test.sh) says in its own words. The host-side invocation is the fallback
# when no Docker daemon or image is present.
if command -v docker >/dev/null 2>&1 && docker image inspect shall-it-ubuntu >/dev/null 2>&1; then
    echo "-> scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check (in shall-it-ubuntu)"
    if docker run --rm --entrypoint sh \
            -v "$REPO_ROOT/docker/integration/run-in-container.sh:/src/docker/integration/run-in-container.sh:ro" \
            -v "$REPO_ROOT/scripts/lifecycle-floor.txt:/src/scripts/lifecycle-floor.txt:ro" \
            -v "$REPO_ROOT/scripts/section-floor.txt:/src/scripts/section-floor.txt:ro" \
            -v "$REPO_ROOT/scripts/harness-mutation-test.sh:/src/scripts/harness-mutation-test.sh:ro" \
            shall-it-ubuntu -c \
            "cd /src && bash scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check apt jq"; then
        pass "container harness mutation budget"
    else fail "container harness mutation budget EXCEEDED — checks that examine nothing"; fi
else
    echo "-> scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check (host, no shall-it-ubuntu)"
    if bash scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check apt jq; then
        pass "container harness mutation budget"
    else fail "container harness mutation budget EXCEEDED — checks that examine nothing"; fi
fi

# ------------------------------------------------------------------ 2. integration
if [ "$SKIP_DOCKER" = "1" ]; then
    info "SKIP_DOCKER=1 — skipped the real integration matrix (hermetic gates only)"
elif [ "$OS" = "Darwin" ]; then
    step "2. NATIVE INTEGRATION (macOS — no Linux containers; sweeping brew)"
    if SHALL="$REPO_ROOT/target/release/shall" bash scripts/integration-windows.sh brew wget; then
        pass "native brew integration sweep PASS"
    else fail "native brew integration sweep FAILED"; fi
elif command -v docker >/dev/null 2>&1; then
    step "2. REAL INTEGRATION MATRIX (Docker: every distro + tools + gentoo)"
    # Full release coverage includes gentoo (emerge, SMOKE-ONLY). Override with DISTROS=…
    # Every image CI drives, plus gentoo, which is nightly there. `opensuse`, `void` and
    # `storage` were missing: CI has run all three on every push since 2026-07-31, and the
    # parity checker could not see it because a matrix row is not a script name (G-4).
    # `slackware` joined on 2026-08-14, when `slackpkg` stopped being argv-tested-only and got
    # an image that installs and removes for real. It is in CI's nightly matrix for the same
    # reason `gentoo` is — the image builds for tens of minutes — and in this one because a
    # release gate that skips an image is a release nobody checked that backend for.
    export DISTROS="${DISTROS:-ubuntu fedora arch alpine opensuse void storage tools gentoo slackware guix}"
    if ./docker/integration/run.sh; then pass "integration matrix ($DISTROS) PASS"
    else fail "integration matrix ($DISTROS) had FAILURES"; fi

    # **The one image that is not a lifecycle sweep, because it answers a different question**
    # (`#220`). Every image above is a plain rootfs, so `systemctl` there answers "System has not
    # been booted with systemd as init system" — and `src/app/scheduler/systemd.rs` is the only
    # provisioner there is. So no gate in this repo, CI or local, had ever converged a config
    # whose `schedules` file was non-empty: the plan half was tested by a mock and the placement
    # half by nothing. This boots the image privileged with systemd as PID 1 and asserts that a
    # declared schedule becomes an enabled timer, that a second `sync` finds it already in effect,
    # and that undeclaring it takes the timer away.
    #
    # Soft when docker is absent, like every branch of this section — the script it calls prints
    # the skip with its reason rather than passing quietly.
    if ./docker/integration/run-systemd.sh; then pass "systemd schedules integration PASS"
    else fail "systemd schedules integration FAILED"; fi

    # **The round trip: one machine adopts itself, a fresh one syncs what it wrote.**
    #
    # 0.9's promise, and no harness here could assert it — every one of them has a single
    # machine. Two `docker run`s of one image are the pair it needs, and the second starts from
    # the image rather than from anything the first one did. CI runs this on apt, dnf and pacman
    # on every push; this drives the apt leg, which is the one the image beside it already
    # provides. `docker/integration/round-trip.sh` says what it proves and what it does not.
    #
    # **The job is in `reached_by` in `tests/review/grade6_gate_parity_sees_whole_jobs_tests.rs`,
    # and that test is why this block exists**: a CI job driven by nothing a developer can run is
    # the finding that test was written for, and `round-trip` arrived as exactly that failure.
    if docker image inspect shall-it-ubuntu >/dev/null 2>&1 ||
        docker build -q -f docker/integration/Dockerfile.ubuntu -t shall-it-ubuntu . >/dev/null 2>&1; then
        RT="$(mktemp -d)"
        if docker run --rm -u 0 -e BACKEND=apt \
                -v "$REPO_ROOT/docker/integration/round-trip.sh:/src/round-trip.sh:ro" \
                -v "$RT:/handover" \
                --entrypoint sh shall-it-ubuntu /src/round-trip.sh adopt /handover &&
            docker run --rm -u 0 -e BACKEND=apt \
                -v "$REPO_ROOT/docker/integration/round-trip.sh:/src/round-trip.sh:ro" \
                -v "$RT:/handover" \
                --entrypoint sh shall-it-ubuntu /src/round-trip.sh sync /handover; then
            pass "round trip (adopt on one machine, sync on a fresh one) PASS"
        else
            fail "round trip FAILED"
        fi
        rm -rf "$RT"
    else
        info "round trip skipped: no shall-it-ubuntu image and none could be built"
    fi

    # **The install script, run the way the README tells a stranger to run it.** CI has done
    # this nightly since `S-19`; nothing local did, so the one gate that answers *"does a
    # person who has never seen this repo end up with a working program"* was unreachable from
    # a developer's machine. Same container, same assertion: not the exit code, but a `shall`
    # on PATH afterwards. A script that reports success and installs nothing is the failure
    # this exists to catch.
    #
    # **The three additions are the CI job's, carried to the twin the same way the twin's are
    # carried to the job.** This gate used to be the CI job with the hard-won parts stripped:
    # no Rust (so `~/.cargo/bin` — where both the download and the source path put `shall` —
    # was never on PATH, and `command -v shall` failed on the very success it asserts), no
    # `SHALL_NO_ADOPT` (so a container with a TTY blocked on the prompt), and an asserted
    # exit code (so `shall check health`'s exit 2 by design read a green install as red).
    # The abort that produced issue #52 hid all of it: the gate died at line 106 before any of
    # these could be reached. CI learned them the hard way and documented each in its comment
    # (`U21`, `H2`); this is that comment's twin.
    step "2b. THE INSTALL SCRIPT, IN A CLEAN CONTAINER"
    if docker run --rm -v "$REPO_ROOT:/src:ro" -e SHALL_REF="${SHALL_REF:-}" -e SHALL_NO_ADOPT=1 debian:stable-slim sh -c '
            set -e
            apt-get update -qq >/dev/null
            apt-get install -y -qq curl ca-certificates build-essential pkg-config libssl-dev git >/dev/null
            # The source-build path needs a toolchain, and the container has none. Installed
            # here rather than mocked, for the reason the CI job gives: this is the path every
            # user gets while no release is tagged, so it is the path that has to compile.
            curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null
            . "$HOME/.cargo/env"
            # Deliberately not asserting on the exit code: the last act of install.sh is
            # `shall check health`, which exits 2 by design when it finds work (U21, H2).
            sh /src/scripts/install.sh || echo "install.sh exited $? — asserting on the artifact, not the code"
            command -v shall || { echo "install.sh exited 0 and left no shall on PATH"; exit 1; }
            shall --version
        '; then pass "install.sh leaves a working shall on PATH"
    else fail "install.sh did not leave a working shall on PATH"; fi
else
    fail "Docker not found — cannot run the real integration matrix (install Docker, or SKIP_DOCKER=1 for hermetic-only)"
fi

# ------------------------------------------------------------------ verdict
step "RELEASE VERDICT"
printf "%b\n" "$result"
echo
if [ "$hard_fail" -eq 0 ]; then
    echo "${GREEN}=====> GO: every hard gate passed. Ready to release.${RST}"
    exit 0
else
    echo "${RED}=====> NO-GO: at least one hard gate failed (see above).${RST}"
    exit 1
fi

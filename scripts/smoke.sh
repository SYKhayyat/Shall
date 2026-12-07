#!/usr/bin/env bash
# smoke.sh — "is this tree sane right now?" in a couple of minutes, not half an hour.
#
# `release-check.sh` is the shippability gate: a release build, the whole suite, the Docker matrix.
# That is the right thing to run before tagging and the wrong thing to run while editing — so
# people run nothing, and the first time they learn a workflow file has drifted from an installer
# is on the nightly. This is the tier between "cargo check" and "release".
#
# What it runs, and why each one is here rather than in the full gate:
#
#   1. THE TREE BUILDS. A debug build of the current binary. Everything below that needs the
#      binary uses this one, so a failure here stops the run rather than producing four confusing
#      follow-on failures.
#   2. THE DOCUMENTS AGREE WITH THE REGISTER. `decision-count.sh --check` — seconds, and it catches
#      the drift that a hand-edited count causes every time.
#   3. THE HARNESSES' OWN PREDICATES. `harness-logic-test.sh` — the shell harnesses have their own
#      library, and it is not compiled by `cargo test`.
#   4. THE RELEASE/INSTALL SURFACE AGREES WITH ITSELF. The review tests that compare ci.yml's
#      matrix, the release job, install.sh and install.ps1 in both directions. This is the drift
#      #21 was filed about: a target added to the workflow and not to an installer, or a version
#      bumped in one place.
#   5. THE SMOKE SUBSET. A named set of test modules that exercise the command surface end to end
#      — dry-run previews, refusals, JSON documents, the exit-code policy — without the whole
#      suite. Chosen for "would catch a broken binary", not for coverage.
#   6. THE ON-MISS FIXTURE. `run.sh` drives the command-not-found half — the shell handlers, the
#      four ways a manager's install can fail, and the withdrawal that follows — against one
#      stand-in manager. It is here rather than in `cargo test` because `apply` refuses to act
#      without a terminal: the fixture's `on-pty.py` holds one open and the cases wait for the
#      screen to go quiet, which makes this the slowest check in the tier at about two minutes.
#      The four files that make it up: `on-miss/run.sh`, `on-miss/on-pty.py`, the stand-in
#      `on-miss/bin/luarocks`, the record `on-miss/expected.txt`, and the README beside them that
#      says what it does not reach (`on-miss/README.md`).
#
# **Every check reports whether it ran.** A check that is skipped says so and says why, because a
# silent skip is indistinguishable from a pass in a log nobody reads closely — that is the
# acceptance criterion this script exists to meet, and it is the same defect the integration
# harnesses were cured of.
#
# Usage:
#   ./scripts/smoke.sh                 # everything that can run on this host
#   ./scripts/smoke.sh --no-build      # skip step 1 (the binary is already built)
#   ./scripts/smoke.sh --list          # print the checks and the smoke module set, run nothing
#
# Exit code is non-zero if any check ran and failed. A skipped check is not a failure and is not
# counted as a pass either — the summary says how many of each.

set -u
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || (cd "$(dirname "$0")/.." && pwd))"
cd "$REPO_ROOT" || { echo "cannot cd to repo root"; exit 2; }

GREEN=""; RED=""; YEL=""; RST=""
if [ -t 1 ]; then
    GREEN="$(printf '\033[32m')"; RED="$(printf '\033[31m')"
    YEL="$(printf '\033[33m')";  RST="$(printf '\033[0m')"
fi

step()  { echo; echo "===== $* ====="; }
pass()  { echo "${GREEN}[PASS]${RST} $1"; passed=$((passed + 1)); echo "PASS  $1" >> "$LEDGER"; }
fail()  { echo "${RED}[FAIL]${RST} $1"; failed=$((failed + 1)); echo "FAIL  $1" >> "$LEDGER"; }
skip()  { echo "${YEL}[SKIP]${RST} $1 — $2"; skipped=$((skipped + 1)); echo "SKIP  $1 — $2" >> "$LEDGER"; }

# The smoke module set. Named prefixes, matched against the suite's full test paths.
#
# These are the modules whose whole job is to drive a real binary end to end: a preview that
# writes nothing, a refusal that cites a line, a JSON document a script can read, an exit code
# that means what the policy says. They are not the coverage — they are the part that fails when
# the binary is broken rather than when a detail is.
SMOKE_MODULES=(
    "e2e::dry_run_every_verb_tests"
    "e2e::grade2_info_tests"
    "e2e::grade4_refusal_names_the_line_tests"
    "e2e::grade7_protected_skip_is_reported_tests"
    "e2e::unknown_backend_family_tests"
    "core::exit_policy"
    "verbs::plan"
    "review::the_panic_sites_are_counted_and_not_just_read_past"
    "review::the_smoke_tier_reports_what_it_did_not_run"
)

LEDGER="$(mktemp)"
passed=0; failed=0; skipped=0
trap 'rm -f "$LEDGER"' EXIT

DO_BUILD=1
for arg in "$@"; do
    case "$arg" in
        --no-build) DO_BUILD=0 ;;
        --list)
            echo "checks:"
            echo "  1. the tree builds (debug)"
            echo "  2. the documents agree with the register"
            echo "  3. the harnesses' own predicates"
            echo "  4. the release/install surface agrees with itself"
            echo "  5. the smoke subset:"
            for m in "${SMOKE_MODULES[@]}"; do echo "       $m"; done
            echo "  6. the on-miss fixture (~2 min: it holds a terminal open)"
            exit 0
            ;;
        *)
            echo "unknown argument: $arg (try --list)" >&2
            exit 2
            ;;
    esac
done

# ---------------------------------------------------------------- 1. the tree builds
if [ "$DO_BUILD" = "1" ]; then
    step "1. THE TREE BUILDS"
    if cargo build 2>&1 | tail -5 | grep -q "^error"; then
        fail "cargo build"
        # Everything below needs the binary, so stopping is honest rather than producing four
        # follow-on failures that all say "the same thing went wrong".
        echo
        echo "${RED}stopping: nothing below can run without a build${RST}"
        echo
        echo "summary: $passed passed, $failed failed, $skipped skipped"
        exit 1
    fi
    pass "cargo build"
else
    skip "cargo build" "--no-build"
fi

# ------------------------------------------- 2. the documents agree with the register
step "2. THE DOCUMENTS AGREE WITH THE REGISTER"
if [ ! -f scripts/decision-count.sh ]; then
    skip "decision-count.sh --check" "the script is not in this tree"
elif bash scripts/decision-count.sh --check >/dev/null 2>&1; then
    pass "decision-count.sh --check"
else
    fail "decision-count.sh --check"
    bash scripts/decision-count.sh --check 2>&1 | grep -E "BAD|FAILED" | head -10
fi

# ------------------------------------------------ 3. the harnesses' own predicates
step "3. THE HARNESSES' OWN PREDICATES"
if [ ! -f scripts/harness-logic-test.sh ]; then
    skip "harness-logic-test.sh" "the script is not in this tree"
elif bash scripts/harness-logic-test.sh >/dev/null 2>&1; then
    pass "harness-logic-test.sh"
else
    fail "harness-logic-test.sh"
    bash scripts/harness-logic-test.sh 2>&1 | tail -15
fi

# --------------------------------- 3b. the task list agrees with the tracker
#
# Two lists, two tools, and until 2026-11-22 nothing read both: eight items sat open on issues
# that had shipped and thirteen open issues had no item. The check maps exit 2 to a **named
# skip**, because a machine without `gh` or `comtai` has verified nothing.
if [ ! -f scripts/tracker-agrees.sh ]; then
    skip "tracker-agrees" "the script is not in this tree"
else
    tracker_out="$(bash scripts/tracker-agrees.sh 2>&1)"; tracker_code=$?
    case "$tracker_code" in
        0) pass "tracker-agrees — $(printf '%s' "$tracker_out" | tail -1)" ;;
        2) skip "tracker-agrees" "$(printf '%s' "$tracker_out" | tail -1 | sed 's/^SKIP: //')" ;;
        *) fail "tracker-agrees"; printf '%s\n' "$tracker_out" | grep -E "^FAIL" | head -10 ;;
    esac
fi

if [ ! -f scripts/tracker-agrees-test.sh ]; then
    skip "tracker-agrees-test" "the test is not in this tree"
elif bash scripts/tracker-agrees-test.sh >/dev/null 2>&1; then
    pass "tracker-agrees-test"
else
    fail "tracker-agrees-test"
    bash scripts/tracker-agrees-test.sh 2>&1 | grep -E "^FAIL" | head -10
fi

# -------------------------------- 4. the release/install surface agrees with itself
step "4. THE RELEASE/INSTALL SURFACE AGREES WITH ITSELF"
#
# The module #21 was filed about. It compares `ci.yml`'s matrix, its release job, `install.sh` and
# `install.ps1` in both directions, so a target added in one place and forgotten in another is a
# red check rather than a broken install on somebody's machine.
release_module="review::the_release_publishes_what_the_installers_ask_for_tests"
if cargo test --test suite "$release_module" -- --test-threads=1 >/dev/null 2>&1; then
    pass "$release_module"
else
    fail "$release_module"
    cargo test --test suite "$release_module" -- --test-threads=1 2>&1 | grep -E "panicked|assertion|FAILED" | head -10
fi

# ----------------------------------------------------------------- 5. the smoke subset
step "5. THE SMOKE SUBSET"
#
# One `cargo test` invocation per module rather than one filter, so a module that matches nothing
# is reported as a skip rather than passing silently as "0 tests ran, 0 failed".
for module in "${SMOKE_MODULES[@]}"; do
    if ! cargo test --test suite "$module" -- --list >/dev/null 2>&1; then
        skip "$module" "the module does not exist in this tree"
        continue
    fi
    ran="$(cargo test --test suite "$module" -- --list 2>/dev/null | grep -c ': test$')"
    if [ "$ran" -eq 0 ]; then
        skip "$module" "it matches no tests (a renamed or removed module)"
        continue
    fi
    if cargo test --test suite "$module" >/dev/null 2>&1; then
        pass "$module ($ran tests)"
    else
        fail "$module ($ran tests)"
        cargo test --test suite "$module" 2>&1 | grep -E "panicked|assertion|FAILED" | head -8
    fi
done

# ------------------------------------------------------- 6. the on-miss fixture
#
# The C45 fixture from `shall-slim` (`284547ff`) drives what a shell does with a command it could
# not find: `on_miss = true` writes a line, asks, installs, and takes the line back when the
# manager turns out not to have done it. Nothing ran it, so its README asserted a coverage that
# did not exist (#279).
#
# **Compared by name, not by a diff.** `expected.txt` was printed on one machine (macOS, bash 3.2,
# zsh 5.9), and `run.sh` prints a different case on a host it cannot check — no bash 4 gives one
# `skip` where the record has an `ok`, no `zsh` gives a single `skip` in place of five zsh cases,
# no `python3` gives one in place of everything that needs a terminal. So a literal `diff` fails on
# a *correct* run for having a different bash, which is why nothing ran it for a year.
#
# What is pinned instead: **no case fails, and every case the record names either runs or is
# covered by a skip that said why**. The three host-dependent substitutions are named below; a
# recorded case covered by none of them is a real gap and fails the check.
step "6. THE ON-MISS FIXTURE"
on_miss=tests/fixtures/on-miss
if [ ! -x "$on_miss/run.sh" ]; then
    skip "on-miss fixture" "the fixture is not in this tree"
elif [ ! -x target/debug/shall ]; then
    skip "on-miss fixture" "no target/debug/shall to drive (it is built by step 1)"
else
    on_miss_out="$(sh "$on_miss/run.sh" target/debug/shall 2>&1)"
    on_miss_fails="$(printf '%s\n' "$on_miss_out" | grep -c '^FAIL')"
    # `status<space>name` on both sides, so the two are compared by what ran rather than by how
    # the columns lined up.
    on_miss_ran="$(printf '%s\n' "$on_miss_out" | sed -n 's/^\(ok\|FAIL\|skip\)  */\1|/p')"
    on_miss_names="$(printf '%s\n' "$on_miss_ran" | cut -d'|' -f2-)"

    # The substitutions, in one place. Each says which recorded case this host cannot run, and the
    # one line `run.sh` printed instead. `grep -q` on the run's own output, so an excuse is a fact
    # about this run and not an assumption about the host.
    on_miss_excused() {
        case "$1" in
            "bash handler: no bash 4 or newer here, and older ones never call command_not_found_handle")
                printf '%s\n' "$on_miss_names" | grep -qxF "bash handler: a name no manager has still exits 127" ;;
            "bash handler: a name no manager has still exits 127")
                printf '%s\n' "$on_miss_out" | grep -q '^skip  bash handler: no bash 4' ;;
            zsh\ handler:*)
                printf '%s\n' "$on_miss_out" | grep -q '^skip  zsh handler: no zsh on this machine' ;;
            install\ exits*|what\ was\ really\ installed*)
                printf '%s\n' "$on_miss_out" | grep -q '^skip  everything at a terminal' ;;
            *)
                return 1 ;;
        esac
    }

    on_miss_missing=""; on_miss_excused_count=0
    while IFS= read -r name; do
        [ -z "$name" ] && continue
        printf '%s\n' "$on_miss_names" | grep -qxF "$name" && continue
        if on_miss_excused "$name"; then
            on_miss_excused_count=$((on_miss_excused_count + 1))
        else
            on_miss_missing="$on_miss_missing$name
"
        fi
    done < <(sed -n 's/^\(ok\|FAIL\|skip\)  *//p' "$on_miss/expected.txt")

    on_miss_ok="$(printf '%s\n' "$on_miss_ran" | grep -c '^ok|')"
    on_miss_skipped="$(printf '%s\n' "$on_miss_ran" | grep -c '^skip|')"
    if [ "$on_miss_fails" -gt 0 ] || [ -n "$on_miss_missing" ]; then
        fail "on-miss fixture ($on_miss_ok ok, $on_miss_skipped skipped)"
        printf '%s\n' "$on_miss_out" | grep '^FAIL' | head -10
        if [ -n "$on_miss_missing" ]; then
            echo "  the record names cases this run neither ran nor excused:"
            printf '%s' "$on_miss_missing" | sed 's/^/    /' | head -10
        fi
    else
        pass "on-miss fixture ($on_miss_ok ok, $on_miss_skipped skipped, $on_miss_excused_count not checkable on this host)"
        # Named rather than counted: "two skips" is not a fact a reader can act on.
        printf '%s\n' "$on_miss_ran" | grep '^skip|' | sed 's/^skip|/  skip: /'
    fi
fi

# ------------------------------------------------------------------------- summary
echo
echo "================= SUMMARY ================="
sort "$LEDGER" | sed 's/^/  /'
echo "-------------------------------------------"
echo "  $passed passed, $failed failed, $skipped skipped"
echo
if [ "$failed" -gt 0 ]; then
    echo "${RED}SMOKE FAILED${RST}"
    exit 1
fi
if [ "$skipped" -gt 0 ]; then
    echo "${YEL}SMOKE PASSED, with $skipped check(s) skipped — read the skips above${RST}"
    exit 0
fi
echo "${GREEN}SMOKE PASSED${RST}"

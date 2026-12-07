#!/usr/bin/env bash
# fails_saying "desc" pattern cmd... — the command FAILS with 1, and says why.
#
# **The fourth corner of the predicate set, and a different claim from `nok_saying`.** `ok` is
# 0, `refuses_with_3` is 3-saying, `answers` is 0-or-2, and `nok_saying` is any-non-zero-saying —
# which accepts 2 and 3. At a site whose contract is "Shall could not carry the command out",
# both of those are the *wrong answer*, and a reader has to see that from the predicate: 2 is a
# read-only command reporting work to do, and 3 is the guard refusing on purpose.
#
# It exists because the `unsupported` remove-mode site was checked with `grep_ok` — a predicate
# for commands that ANSWER — at a site whose contract is that the command FAILS (#181). Shall
# exits 1 there, which `src/core/exit.rs`'s table makes the correct row, and the check called
# that "it did not answer".
fails_saying() { # description pattern command...
    desc="$1"; pat="$2"; shift 2
    "$@" >/tmp/itw.out 2>&1; rc=$?
    if [ "$rc" = 1 ] && grep -q "$pat" /tmp/itw.out; then
        PASS=$((PASS + 1)); _credit_section; echo "  PASS  $desc (failed on purpose, saying so)"; return 0
    fi
    FAILC=$((FAILC + 1))
    if [ "$rc" = 1 ]; then
        _rw="failed, but nothing said /$pat/"
    elif [ "$rc" = 0 ]; then
        _rw="it succeeded — the manager has no uninstall verb, so it cannot have"
    elif [ "$rc" = 3 ]; then
        _rw="the guard refused; this is not a guard refusal"
    elif [ "$rc" = 2 ]; then
        _rw="it reported differences; apply converges or fails, it does not report"
    elif never_ran "$rc"; then
        _rw="rc=$rc: the command never ran"
    else
        _rw="rc=$rc: expected 1"
    fi
    FAILED_NAMES="$FAILED_NAMES
    - $desc ($_rw)"
    echo "  FAIL  $desc ($_rw)"; excerpt; return 1
}

# ============================================================================
# Shall v7 native Windows/macOS sweep — host-native backends (scoop/winget/
# choco/brew) driven through the real `shall` binary. These OSes can't run in a
# Linux container, so this mirrors the container harness (run-in-container.sh)
# for the host, section for section — including its COVERAGE AUDIT.
#
#   scripts/integration-windows.sh [backend] [package]
#   e.g. scripts/integration-windows.sh scoop jq        # user-scoped, reversible
#        SHALL=./target/release/shall.exe scripts/integration-windows.sh
#
# scoop is the safe default (user-scoped, trivially reversible). Shall's own
# state is isolated via SHALL_CONFIG_DIR / SHALL_DATA_DIR; real package installs
# do affect the host, so prefer scoop and a throwaway package.
#
# THIS RUNS ON A REAL MACHINE, not a disposable container. So the real-lifecycle
# sweep is limited to managers that install per-user and uninstall cleanly; the
# machine-wide ones (winget, choco, psresource) are plan-smoked and NAMED as
# such, because proving a parser is not worth writing to a developer's Program
# Files. Every one of them still gets its argv/planner wiring exercised.
#
# HARD exit-code assertions (ok/nok/grep_ok); the run exits non-zero on any hard
# failure.
# ============================================================================
set -u

BACKEND="${1:-scoop}"
PKG="${2:-jq}"
SHALL="${SHALL:-shall}"

# Every fixture belongs to this invocation. A fixed child of TMPDIR lets two sweeps on one
# machine delete each other's config, data, and ledgers, and lets an interrupted sweep leave the
# next one judging state it did not create.
RUN_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/shall-it-win.XXXXXX")" || {
    echo "FATAL: cannot create an isolated temporary root for the sweep" >&2
    exit 2
}
cleanup_run() { rm -rf "$RUN_ROOT" 2>/dev/null || true; }
trap cleanup_run EXIT INT TERM
export TMPDIR="$RUN_ROOT"
export SHALL_CONFIG_DIR="${TMPDIR}/shall-it-win-config"
export SHALL_DATA_DIR="${TMPDIR}/shall-it-win-state"
mkdir -p "$SHALL_CONFIG_DIR" "$SHALL_DATA_DIR"

# The coverage ledger. Files, not variables: `grep_ok` runs its command in a
# pipeline, and a pipeline is a subshell whose variable writes die with it.
LEDGER="${TMPDIR}/shall-it-win-ledger"
rm -rf "$LEDGER" 2>/dev/null; mkdir -p "$LEDGER"
: > "$LEDGER/cmd-real"; : > "$LEDGER/cmd-help"
: > "$LEDGER/be-life"; : > "$LEDGER/be-life-partial"; : > "$LEDGER/be-life-unmeasured"; : > "$LEDGER/be-smoke"

record_argv() {
    _sub=""; _skip=""
    for _a in "$@"; do
        if [ -n "$_skip" ]; then _skip=""; continue; fi
        case "$_a" in
            -c|--config|--config-dir) _skip=1; continue ;;
            -*) continue ;;
            *) _sub="$_a"; break ;;
        esac
    done
    [ -n "$_sub" ] || return 0
    # `<cmd> --help` proves clap is wired and nothing else (IV.1), so it is
    # ledgered apart and does NOT satisfy the audit.
    case " $* " in
        *" --help "*|*" -h "*) echo "$_sub" >> "$LEDGER/cmd-help"; return 0 ;;
    esac
    echo "$_sub" >> "$LEDGER/cmd-real"
}

# Every call is wrapped, because this harness has no container to kill it: an
# `uninstall` that hung here stopped the whole sweep for as long as anyone let it, and
# a run that never ends reports nothing at all. 900s is longer than any real build on
# this host and short enough that a wedged command is a named failure instead of a wait.
#
# `timeout` is GNU coreutils: Linux ships it, macOS ships neither it nor `gtimeout`
# unless somebody installed coreutils. Naming it unconditionally is what a whole macOS
# run cost — every wrapped call exited 127, and 127 is indistinguishable from a refusal
# to anything that only asks "was it non-zero". Unbounded is worse than a wedge only if
# nobody is told, so the fallback is announced rather than assumed.
if command -v timeout >/dev/null 2>&1; then
    TO="timeout 900"
elif command -v gtimeout >/dev/null 2>&1; then
    TO="gtimeout 900"
else
    TO=""
fi
# An automated sweep has nobody at the keyboard, so it must not hand anything a keyboard.
#
# Shall gives a mutation's child `Stdio::inherit()` when its own stdin is a terminal
# (`core/executor/command.rs`), so a manager that asks a question inherits *this* terminal and waits
# for an answer that is never coming. Measured on this host: the same install is 48ms with no
# terminal on stdin and 21.9s with one, where 21.9s is the whole `command_idle_timeout_secs`
# bound elapsing. At the shipped default of 900 that is a fifteen-minute silence.
#
# **This is the host class where the child really can read it.** On Unix the terminal handed to
# a mutation was a handle it could only freeze on — it leads its own process group, so a read
# there is `SIGTTIN` — and the product no longer hands it one at all (`II.71`, `#132`). Windows
# has no process groups, so the console genuinely works and the answer is `exec < /dev/null`
# here rather than in the spawn.
#
# `exec` rather than a redirect on each call, because the per-call form has to be remembered
# at ~200 sites and the three background holders are not call sites at all. An explicit pipe
# still wins over this, so `printf … | lx repl` is unaffected.
#
# `SHALL_IT_KEEP_TTY=1` puts the terminal back, and exists so the stall can still be
# REPRODUCED on demand. A fix that also deletes the only way to observe the bug leaves nobody
# able to show it ever existed, or to notice it coming back.
HAD_TTY=no; [ -t 0 ] && HAD_TTY=yes
if [ "${SHALL_IT_KEEP_TTY:-0}" = "1" ]; then
    echo "stdin: keeping the terminal (SHALL_IT_KEEP_TTY=1) — this run can stall on purpose"
else
    exec < /dev/null
fi

# --- Stall capture ---------------------------------------------------------
#
# Four times a full sweep sat with an idle `shall` and a log that had stopped, and four times
# the process was killed to get moving again — which is what destroyed the only evidence that
# could name the cause. The capture has to be armed BEFORE the run, not written afterwards.
#
# Non-destructive on purpose: it photographs and never kills. A command that is merely slow
# and one that is wedged look identical in a single frame, so the snapshot measures CPU over a
# window and lists the child tree; the report tells them apart, not the threshold.
STALL_DIR="${TMPDIR:-/tmp}/shall-it-win-stall"
rm -rf "$STALL_DIR" 2>/dev/null; mkdir -p "$STALL_DIR"
STALL_REPORT="$STALL_DIR/stalls.txt"
STALL_CURRENT="$STALL_DIR/current"
: > "$STALL_CURRENT"
STALL_AFTER="${SHALL_IT_STALL_AFTER:-150}"   # above the slowest honest call measured here (141s)
STALL_EVERY="${SHALL_IT_STALL_EVERY:-60}"
STALL_SNAPSHOT="$(dirname "$0")/stall-snapshot.ps1"
STALL_PID=""

stall_watch() {
    _snaps=0
    while :; do
        sleep 15
        [ -s "$STALL_CURRENT" ] || { _snaps=0; continue; }
        _started=$(awk '{print $1; exit}' "$STALL_CURRENT" 2>/dev/null)
        case "$_started" in ''|*[!0-9]*) continue ;; esac
        _age=$(( $(date +%s) - _started ))
        [ "$_age" -ge "$STALL_AFTER" ] || continue
        # One at STALL_AFTER, then one every STALL_EVERY, capped: a genuinely long build must
        # not produce a thousand snapshots, and eight is enough to show a trend.
        _due=$(( (_age - STALL_AFTER) / STALL_EVERY + 1 ))
        [ "$_due" -gt "$_snaps" ] || continue
        [ "$_snaps" -ge 8 ] && continue
        _snaps=$((_snaps + 1))
        _what=$(cut -d' ' -f2- < "$STALL_CURRENT")
        echo "  ....  STALL WATCH: \`shall $_what\` has been running ${_age}s — snapshot $_snaps"
        "$STALL_PS" -NoProfile -ExecutionPolicy Bypass \
            -File "$(cygpath -w "$STALL_SNAPSHOT")" \
            -OutFile "$(cygpath -w "$STALL_REPORT")" \
            -Note "in flight ${_age}s: shall $_what" >/dev/null 2>&1
    done
}

# Armed only where it can work. Named when it cannot, because a capture that silently did not
# run reads exactly like a run with nothing to capture.
# `powershell.exe` is not always on PATH under a stripped shell, and the System32 copy is
# always there when Windows is. Resolved once, by name then by path: an arming check that
# depends on a PATH entry disarms the whole capture over a shell setting.
STALL_PS=""
if command -v powershell.exe >/dev/null 2>&1; then STALL_PS="powershell.exe"
elif command -v powershell >/dev/null 2>&1; then STALL_PS="powershell"
elif [ -x "/c/windows/System32/WindowsPowerShell/v1.0/powershell.exe" ]; then
    STALL_PS="/c/windows/System32/WindowsPowerShell/v1.0/powershell.exe"
fi

if [ -r "$STALL_SNAPSHOT" ] && [ -n "$STALL_PS" ] \
   && command -v cygpath >/dev/null 2>&1; then
    stall_watch & STALL_PID=$!
    trap 'kill "$STALL_PID" 2>/dev/null; cleanup_run' EXIT INT TERM
    echo "stall capture armed: >${STALL_AFTER}s in one call photographs the process tree into"
    echo "  $STALL_REPORT"
    # Which arm this run is. A stall that only happens with a terminal on stdin is a different
    # finding from one that happens without, and the report must say which run it was.
    echo "  terminal on stdin at startup: $HAD_TTY; handed to Shall: ${SHALL_IT_KEEP_TTY:-0}"
else
    echo "stall capture NOT armed (needs stall-snapshot.ps1, powershell.exe and cygpath);"
    echo "  a stall this run will be an observation with no cause, again."
fi

lx() {
    record_argv "$@"
    echo "$(date +%s) $*" > "$STALL_CURRENT"
    $TO "$SHALL" "$@"
    _lx_rc=$?
    : > "$STALL_CURRENT"
    return $_lx_rc
}

PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""

# An identity for section 9's `git init`, when this machine has none.
#
# **Per-process, never `git config --global`.** This harness runs on a real machine — that is
# its whole point — so writing a global identity would replace the owner's. The container twin
# did exactly that once it started being run on the host, and thirteen commits went out under
# the wrong name before anyone noticed (2026-07-28).
#
# Only when git has no identity, so a developer's own is left alone. Without it, a clean CI
# runner fails `git init` with `unable to auto-detect email address` — Shall's message is
# right and there is nobody there to act on it — and `diff` and `rollback` never run, which
# then fails the coverage audit for a reason that has nothing to do with them.
if ! git config user.email >/dev/null 2>&1; then
    export GIT_AUTHOR_NAME="Shall Integration" GIT_AUTHOR_EMAIL="integration@shall.invalid"
    export GIT_COMMITTER_NAME="Shall Integration" GIT_COMMITTER_EMAIL="integration@shall.invalid"
fi


# What a failing command actually said. `tail` alone is not that: RUST_BACKTRACE is on in
# CI, so the last lines of a failure are stack frames — on macOS, a column of identical
# `__mh_execute_header`, because the release binary carries no symbols — and the one line
# that says what went wrong scrolls off the top. A frame is never the reason a check
# failed, so the backtrace is dropped and what remains is the message.
#
# **It takes the log as an argument, and that is the point** (2026-07-29). It used to read
# `/tmp/itw.out` and nothing else, so every site reporting a *different* log fell back to a raw
# `tail` with no filtering — including `classify_install`'s retry, which is the one that reports
# a confirmed defect. A real macOS run produced exactly the failure this comment describes:
#
#     FAIL  github: install of github:sharkdp/fd failed twice — a defect, not ecosystem variance
#           |    3: __mh_execute_header
#           |    4: __mh_execute_header       (six frames, no message, nothing to act on)
#
# The cure was already written here and had reached one of its four callers. A helper that only
# helps its first caller is the twin-branch shape this repo keeps finding.
excerpt() { # [logfile] [lines]
    _ex_log="${1:-/tmp/itw.out}"; _ex_n="${2:-8}"
    _kept="$(grep -vE '^[[:space:]]*[0-9]+:|^[[:space:]]*at |^stack backtrace:|^note: [A-Z]?[a-z]* ?run with' "$_ex_log")"
    if [ -n "$_kept" ]; then
        printf '%s\n' "$_kept" | tail -"$_ex_n" | sed 's/^/        | /'
    else
        tail -"$_ex_n" "$_ex_log" | sed 's/^/        | /'
    fi
}
ok() {
    desc="$1"; shift
    if "$@" >/tmp/itw.out 2>&1; then
        PASS=$((PASS + 1)); echo "  PASS  $desc"; return 0
    else
        rc=$?; FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (rc=$rc)"
        echo "  FAIL  $desc (rc=$rc)"; excerpt; return 1
    fi
}
# Is this exit code an ANSWER? 0 (converged) and 2 (differences) are two answers; 1 (failed),
# 3 (refused on purpose) and 124/126/127 (never ran) are three other facts. Twin of the
# predicate in `docker/integration/run-in-container.sh`, and shared by the same three callers
# for the reason that copy exists: a rule written out twice is a rule that can disagree (#54).
answered() { [ "$1" = 0 ] || [ "$1" = 2 ]; }
# For a command whose 2 means "answered, and here is what I found" rather than "failed":
# the aggregate `check` reports findings that way, and a machine with unmanaged packages
# is the ordinary case, not a broken run.
answers() {
    desc="$1"; shift
    "$@" >/tmp/itw.out 2>&1; rc=$?
    if answered "$rc"; then
        PASS=$((PASS + 1)); echo "  PASS  $desc (rc=$rc)"; return 0
    else
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (rc=$rc)"
        echo "  FAIL  $desc (rc=$rc)"; excerpt; return 1
    fi
}
# A command that could not run is not a refusal. 127 (no such command), 126 (not
# executable) and 124 (killed by the bound) all exit non-zero without the program ever
# reaching its own decision — and reading them as "correctly refused" is how a macOS run
# where nothing executed still printed passes.
never_ran() { [ "$1" = 127 ] || [ "$1" = 126 ] || [ "$1" = 124 ]; }
# Refuse to audit a set that collapsed. A set-containment audit over an EMPTY set passes
# without examining anything: the `for` runs zero times, the "untouched" string stays empty,
# and the check reports full coverage. Measured under a do-nothing `shall` stub, the audit
# printed "0 in --help ... 0 registered" and PASSed both of its meta-checks.
#
# The floor detects collapse, not coverage. A real registry is 48 backends on Windows and 56
# on Ubuntu, and a real `--help` carries ~55 subcommands; anything in single figures means the
# program under test did not answer, and an audit of an answer nobody gave proves nothing.
too_few_to_audit() { [ "$2" -lt "$1" ]; }

# Is this `check conflicts` run a report, or silence? Exit 2 is the designed answer when a
# cross-backend provider collision exists (U21); 0 says there is none; anything else is the
# command failing rather than answering. **The report does not have to name the canary.** This
# sweep runs on a host that already has whatever a developer installed, so the collisions it
# finds are the host's, not necessarily `$PKG`'s — requiring `$PKG` failed the nimble sweep on a
# machine whose only conflict was jq's (#54), and this block's own comment already said the
# assertion was "that the conflict is REPORTED". The container harness's twin has always asked
# only for a `MULTIPLE PROVIDERS` row; that is the rule this now shares.
conflicts_reported() { # exit-code output-file
    if [ "$1" -eq 0 ]; then return 0; fi
    [ "$1" -eq 2 ] && grep -q "MULTIPLE PROVIDERS" "$2"
}

nok() {
    desc="$1"; shift
    "$@" >/tmp/itw.out 2>&1; rc=$?
    if [ "$rc" = 0 ]; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (expected non-zero, got 0)"
        echo "  FAIL  $desc (expected refusal, but it succeeded)"; return 1
    elif never_ran "$rc"; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (rc=$rc — never ran, not a refusal)"
        echo "  FAIL  $desc (rc=$rc — the command never ran; that is not a refusal)"
        excerpt; return 1
    elif [ "$rc" = 3 ]; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (rc=3: a deliberate refusal where a failure was expected)"
        echo "  FAIL  $desc (rc=3: Shall refused on purpose; if that is the outcome under test, assert it with refuses_with_3)"
        return 1
    else
        PASS=$((PASS + 1)); echo "  PASS  $desc (failed, as it must)"; return 0
    fi
}

# The other half of `nok`, and the reason it is a separate word: Shall has a dedicated exit code
# for declining on purpose (`Exit::Refused` = 3, U21) and `nok` could not tell it from a crash.
# Measured by the round-6 grader against a stub that answers `--version` and fails everything
# else: SIXTEEN of seventeen surviving checks were refusal checks, every one of them scored
# "correctly refused" because the stub exited 1. The distinction the product publishes is the
# distinction the harness has to assert.
# `nok`, plus the sentence. A negative check that asserts only "non-zero" cannot tell the
# product refusing your input from the binary being broken — measured: a stub that fails
# everything left twelve of these passing (G-8). The pattern is the manager-independent half
# of Shall's own message, so this stays true wherever the sweep runs.
nok_saying() { # description pattern command...
    desc="$1"; pat="$2"; shift 2
    "$@" >/tmp/itw.out 2>&1; rc=$?
    if [ "$rc" = 0 ]; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $desc (expected a failure, got 0)"
        echo "  FAIL  $desc (expected a failure, but it succeeded)"; return 1
    fi
    if never_ran "$rc"; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $desc (rc=$rc: never ran)"
        echo "  FAIL  $desc (rc=$rc: the command never ran; that is not a failure)"
        excerpt; return 1
    fi
    if grep -q "$pat" /tmp/itw.out; then
        PASS=$((PASS + 1)); echo "  PASS  $desc (refused, saying so)"; return 0
    fi
    FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $desc (failed without saying /$pat/)"
    echo "  FAIL  $desc (rc=$rc, but nothing in the output said /$pat/ — it failed for some other reason)"
    excerpt; return 1
}

refuses_with_3() { # description command...
    desc="$1"; shift
    "$@" >/tmp/itw.out 2>&1; rc=$?
    if [ "$rc" = 3 ]; then
        PASS=$((PASS + 1)); echo "  PASS  $desc (refused on purpose, exit 3)"; return 0
    fi
    FAILC=$((FAILC + 1))
    if [ "$rc" = 0 ]; then
        _rw="it succeeded"
    elif never_ran "$rc"; then
        _rw="rc=$rc: the command never ran"
    else
        _rw="rc=$rc: a failure, not the documented refusal (README.md: 3 means refused on purpose)"
    fi
    FAILED_NAMES="$FAILED_NAMES\n    - $desc ($_rw)"
    echo "  FAIL  $desc ($_rw)"
    excerpt; return 1
}
# refuses_saying "desc" pattern cmd... — refused on purpose (exit 3) AND said why.
#
# `refuses_with_3` cannot tell a refusal made for the stated reason from one made for another
# reason, and `nok_saying` accepts any non-zero — a crash that happens to print the same words
# passes it. The checks that assert *which* rule refused need both halves, and until this word
# existed they were written as `grep_ok`, which asserted the sentence and threw the exit code
# away (#157).
refuses_saying() { # description pattern command...
    desc="$1"; pat="$2"; shift 2
    "$@" >/tmp/itw.out 2>&1; rc=$?
    if [ "$rc" = 3 ] && grep -q "$pat" /tmp/itw.out; then
        PASS=$((PASS + 1)); echo "  PASS  $desc (refused on purpose, saying so)"; return 0
    fi
    FAILC=$((FAILC + 1))
    if [ "$rc" = 3 ]; then
        _rw="refused on purpose, but nothing said /$pat/"
    elif [ "$rc" = 0 ]; then
        _rw="it succeeded"
    elif never_ran "$rc"; then
        _rw="rc=$rc: the command never ran"
    else
        _rw="rc=$rc: a failure, not the documented refusal (README.md: 3 means refused on purpose)"
    fi
    FAILED_NAMES="$FAILED_NAMES\n    - $desc ($_rw)"
    echo "  FAIL  $desc ($_rw)"; excerpt; return 1
}
# grep_ok "desc" pattern cmd... — passes when cmd ANSWERS and the answer contains pattern.
#
# **Both halves, because a crash still prints whatever it printed first.** This was a pipeline,
# so `$?` was `grep`'s and the command's was discarded: `lx` could exit 1, 3, 124, or die after
# its first line, and the check passed on that line. "Shall printed the sentence" and "Shall
# answered" are different facts, and U21's exit table is where the difference lives (#157).
#
# A site that means *refused* is spelled `refuses_with_3`, and one that means *failed, saying* is
# `nok_saying`. Neither is this, and neither is a `grep_ok` whose command refuses on purpose.
# **Its own capture file, because a check may be run against a file this predicate already
# wrote.** The `repo list` check below runs `grep_ok … cat /tmp/itw.out` when the command said
# no, and capturing into `/tmp/itw.out` truncates it before `cat` opens it — the same defect the
# container twin was measured with. Every other predicate here captures to `/tmp/itw.out` and
# none of them is ever handed it as an input; this one is, so it gets a name of its own.
grep_ok() {
    desc="$1"; pat="$2"; shift 2
    "$@" >/tmp/itw.grep.out 2>&1; rc=$?
    if ! answered "$rc"; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (rc=$rc: it did not answer)"
        echo "  FAIL  $desc (rc=$rc: it did not answer — only 0 and 2 are answers)"
        excerpt /tmp/itw.grep.out; return 1
    fi
    if grep -q "$pat" /tmp/itw.grep.out; then
        PASS=$((PASS + 1)); echo "  PASS  $desc"; return 0
    else
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - $desc (missing /$pat/)"
        echo "  FAIL  $desc (output missing /$pat/)"; excerpt; return 1
    fi
}
soft() { SOFTC=$((SOFTC + 1)); echo "  soft  $1"; }

# A failure recorded directly, when the thing that failed was not a single command call.
hard() { FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $1"; echo "  FAIL  $1"; }
# A refusal is its own outcome. Shall worked correctly and declined on purpose (exit 3), and
# scoring that as a failure — or as "ecosystem variance" — says the opposite of what happened.
refused() { PASS=$((PASS + 1)); echo "  PASS  $1 (Shall refused, on purpose)"; }

# ---- an absence that means something — the twin of the container harness's pair -------
#
# **An absence on its own proves nothing.** `nok ... query <key>` after a teardown passes
# against a product that reset the value AND against one that never wrote it — measured
# under `scripts/harness-mutation-test.sh`'s fail-everything stub, where the whole
# absence-after family reported PASS while every `lx` call beside it went red.
#
# `witness` is called where the harness already asserts PRESENCE and records the sighting;
# `gone_ok` refuses to score an absence for a subject no sighting was recorded for. On a real
# run the presence holds, so this cannot turn a working leg red: if the presence did not
# hold, the assertion in front of it already failed.
_seen_tag() { printf '%s' "$1" | sed 's/[^A-Za-z0-9]/_/g'; }
witness() { # witness <tag> cmd... — record a sighting when cmd succeeds
    _w_tag="$1"; shift
    if "$@" >/dev/null 2>&1; then
        mkdir -p "$LEDGER/seen"
        : > "$LEDGER/seen/$(_seen_tag "$_w_tag")"
    fi
}
gone_ok() { # gone_ok "desc" <tag> cmd... — cmd must FAIL now and have SUCCEEDED earlier
    _g_desc="$1"; _g_tag="$2"; shift 2
    if [ ! -f "$LEDGER/seen/$(_seen_tag "$_g_tag")" ]; then
        hard "$_g_desc (nothing in this run was ever seen as '$_g_tag', so its absence proves nothing)"
        return 1
    fi
    if "$@" >/tmp/itw.out 2>&1; then
        FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $_g_desc (it is still there)"
        echo "  FAIL  $_g_desc (it is still there)"; return 1
    fi
    PASS=$((PASS + 1)); echo "  PASS  $_g_desc (was there, now gone)"; return 0
}

# The other direction, and it needs the same control for the opposite reason.
#
# `gone_ok` asks "did this go away", and a product that never put it there answers yes. `stays_ok`
# asks "is this still here", and a product that never touched it also answers yes — because the
# machine already had it. **A presence assertion over something the host shipped before the run is
# not a check, and which one it is depends on the host**: the macOS runner ships `wget`, so
# "$PKG is still installed after unmanage" read PASS there against a `shall` that installed
# nothing at all, while the same check on a host without it read FAIL. Two verdicts, one check,
# decided by what the machine happened to have.
#
# So this one demands a sighting recorded EARLIER in the run: the thing has to have been seen to
# ARRIVE, not merely to be present. The twin of `witness pkg-binary` in the container harness, and
# the same argument — a claim that a command spared a package is a claim about the package this
# run installed.
stays_ok() { # stays_ok "desc" <tag> cmd... — cmd must SUCCEED now, having been witnessed earlier
    _s_desc="$1"; _s_tag="$2"; shift 2
    if [ ! -f "$LEDGER/seen/$(_seen_tag "$_s_tag")" ]; then
        hard "$_s_desc (nothing in this run was ever seen as '$_s_tag', so its being here now proves nothing)"
        return 1
    fi
    if "$@" >/tmp/itw.out 2>&1; then
        PASS=$((PASS + 1)); echo "  PASS  $_s_desc (was there, still there)"; return 0
    fi
    FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $_s_desc (it is gone)"
    echo "  FAIL  $_s_desc (it is gone)"; return 1
}

# A manager whose own uninstall deletes the package and keeps its launcher.
#
# **The entry is not an excuse any more; it is the expected leftover, and the assertion is that
# Shall NAMED it** (`#136`, C11). `assert_binary_gone` used to soften these to a `soft`, which
# recorded the leftover and left the promise broken — the file still answered, and the user was
# never told. Shall deletes no files a manager wrote, so what it owes is the sentence; the
# strict check still runs first, so a manager that starts cleaning up passes as gone.
removal_leaves_binary() {
    case "$1" in
        bun) echo "bun's own \`remove -g\` drops the package and keeps its .exe/.bunx launchers (reproduced against bun directly, with no Shall involved)" ;;
        # nimble's own uninstall removes the package from its listing and leaves the `.cmd`
        # launcher its install wrote into `~\.nimble\bin`. Shall runs exactly `nimble uninstall
        # -y <pkg>`; on run 42361477256 it returned 0 and nimble's listing dropped the package,
        # so the file survives **nimble's** uninstall, not Shall's removal. The Linux control
        # (same nimble version, no Shall) has its symlink removed by the same command, so this
        # is the Windows wrapper path rather than a cleanup nimble never does. Not reproduced by
        # hand on Windows: the evidence is the run.
        nimble) echo "nimble's own Windows uninstall drops the package and leaves the .cmd launcher its install wrote in ~/.nimble/bin (run 42361477256)" ;;
        *)   echo "" ;;
    esac
}

# assert_binary_gone <backend> <binary> <what-the-name-resolved-to-before-the-install>
#
# The question is "did this backend's install get undone", NOT "does this name resolve".
# Two managers can ship a binary of the same name, and one of them may hold it on
# purpose: cabal's canary is `hello`, cabal has no uninstall verb, so its `hello` stays
# for the rest of the run — and go's canary is also `hello`. Asking PATH handed cabal's
# leftover to go as a failure, on a removal that had worked.
#
# So the assertion is against the state before the install: whatever the install added
# must be gone, and whatever was already there is not this backend's to answer for.
assert_binary_gone() {
    _be="$1"; _bin="$2"; _was="$3"
    _now="$(path_of "$_bin")"
    # A binary that was never on PATH is "gone" by PATH from the moment it was installed, so
    # this check answered yes before the removal ran. Where the install SAID the file went is
    # the only place that can tell, and it is the fourth argument.
    [ -n "$_now" ] || _now="$(off_path_copy "$_be" "$_bin" "${4:-}")"
    if [ "$_now" = "$_was" ]; then
        if [ -n "$_now" ]; then
            PASS=$((PASS + 1))
            echo "  PASS  $_be: $_bin is back to the pre-install $_now (not this backend's copy)"
        else
            PASS=$((PASS + 1)); echo "  PASS  $_be: $_bin is gone"
        fi
        return 0
    fi
    _known="$(removal_leaves_binary "$_be")"
    if [ -n "$_known" ]; then
        # The leftover is expected from this manager, so the question is whether the removal
        # said so. Asked of the removal's OWN output (`/tmp/itw-remove.out`, written by the
        # call site), not of the lifecycle log: the install log names where the binary went, so
        # grepping that would pass before the removal ran.
        _base="$(basename "$_now")"
        if [ -s /tmp/itw-remove.out ] && grep -qF -- "$_base" /tmp/itw-remove.out; then
            PASS=$((PASS + 1))
            echo "  PASS  $_be: $_bin is still there after removal, and Shall named it — $_known"
            return 0
        fi
        FAILC=$((FAILC + 1))
        FAILED_NAMES="$FAILED_NAMES\n    - $_be: $_bin is still there after removal and the removal said nothing about it (at $_now)"
        echo "  FAIL  $_be: $_bin is still there after removal and the removal said nothing about it — $_known"
        return 1
    fi
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES\n    - $_be: $_bin is still on PATH after removal (at $_now)"
    echo "  FAIL  $_be: $_bin is still on PATH after removal (at $_now)"
    return 1
}

# Why an install failed — a question, not an assumption (E5).
#
# Both harnesses used to soften ANY install failure into a claim about the network, and skip
# that backend's whole remaining lifecycle. In one observed run it fired four times and not
# once was it the network: one was Shall correctly refusing, two were real argv defects
# (`helm`, `luarocks`). Coverage disappeared exactly where the product was broken, and the run
# still reported success.
#
# Sets CLASS to one of:
#   refused    Shall declined on purpose (exit 3, U21). Its own outcome, not a failure.
#   timeout    the build ran out of time (124). Not a verdict on the backend.
#   transient  failed once, succeeded on retry. The caller CONTINUES the lifecycle — skipping
#              it is how list, PATH, remove and gone-from-list went unrun for every backend
#              whose install was flaky.
#   exhausted  Shall classed the failure passing and it did not pass in this window — a rate
#              limit with 20 minutes left on it. SOFT, and recorded as a lifecycle this run
#              could not measure, which is not the same fact as a lifecycle that got worse.
#   defect     failed permanently, or failed twice with nothing classifying it. Hard.
#
#
# TRANSIENCE IS READ, NOT RE-DERIVED (R-3). It is a claim that a second attempt could differ,
# and Shall already answers it — `Retryability`, from the backend's own exit policy. Until
# 2026-07-30 nothing downstream could see that answer, so this function re-derived it by
# RETRYING THE INSTALL IMMEDIATELY. That proxy is wrong for exactly the failures the
# classification gets right: a GitHub rate limit with 1236 seconds left on the window cannot
# succeed one second later, so it scored `defect`, the macOS leg went red, and the
# real-lifecycle ratchet fell 8 -> 7 and went red behind it. Two red jobs over an answer the
# program had already computed.
#
# So `shall-failure-class:` is read, and the retry is kept only where it still adds evidence:
#
#   permanent  -> a defect now. Retrying a 404 to confirm it is still a 404 costs a minute and
#                 tells nobody anything.
#   transient  -> retry ONCE, because "a second attempt could differ" is worth testing where
#                 testing it is cheap. A repeat is NOT a defect: it is exhausted, which is what
#                 `Retryability::Exhausted` means — the claim was tested and did not hold, and
#                 "this can never work" is more than was measured.
#   unknown    -> retry once and treat a repeat as a defect. Nothing classified it, so here the
#                 retry IS the evidence.
#
# A missing class line is a defect too: every failing command emits one, so its absence means
# the binary under test is not the tree that was built.
# $5 runs between the two attempts, for a caller that must clear a declaration the failed
# attempt left behind. Pass `:` when there is nothing to undo.
#
# The install that failed may not be the install that was asked for. That was the shape before
# `C7`: an install converged the whole configuration, so a *different* declaration — one whose
# package name exists nowhere — failed the command, and Shall already says which. The classifier
# stays until a native run confirms a narrowed `apply` never names another line:
#     while applying `slackpkg:clucene` (/tmp/shall-it-config/modules/adopted.txt:107).
# The verdict must name that line, not the subject this leg happened to be driving: the
# slackware nightly spent runs blaming `go` for a `slackpkg:clucene` name that matches
# nothing (#113).
culprit_of() { # logfile -> the key in its `while applying` line, or nothing
    sed -n 's/.*while applying `\([^`]*\)`.*/\1/p' "$1" | tail -1
}
_ci_defect() { # base  rc-text  logfile
    _cd_culprit="$(culprit_of "$3")"
    if [ -n "$_cd_culprit" ]; then
        hard "$_ci_be: $1 (rc=$2; Shall names the failing declaration: $_cd_culprit, not $_ci_spec)"
    else
        hard "$_ci_be: $1 (rc=$2)"
    fi
}
classify_install() { # be  install-spec  rc  logfile  [cleanup]
    _ci_be="$1"; _ci_spec="$2"; _ci_rc="$3"; _ci_log="$4"; _ci_clear="${5:-:}"
    # **Which log the rest of the lifecycle may believe.** A retry that cleared writes its own
    # output, and every assertion below reads an install log to learn where the binary went - so
    # after a transient retry they were reading the attempt that FAILED. Measured 2026-08-21 on
    # the guix nightly: the first `github:sharkdp/fd` install flaked, the retry installed it and
    # said `/root/.local/bin`, and the PATH check read the first log, found no such sentence and
    # reported `nothing said where it went`. The install worked; the harness was looking at the
    # wrong page.
    LIFELOG="$_ci_log"
    if [ "$_ci_rc" -eq 124 ]; then
        soft "$_ci_be: install of $_ci_spec hit the build time limit — not a verdict on the backend"
        excerpt "$_ci_log" 4
        CLASS=timeout; return 0
    fi
    if [ "$_ci_rc" -eq 3 ]; then
        refused "$_ci_be: install of $_ci_spec"
        excerpt "$_ci_log" 3
        CLASS=refused; return 0
    fi
    _ci_class="$(sed -n 's/^shall-failure-class: //p' "$_ci_log" | tail -1)"
    if [ -z "$_ci_class" ]; then
        _ci_defect "install of $_ci_spec failed and printed no failure class" "$_ci_rc" "$_ci_log"
        excerpt "$_ci_log" 6
        CLASS=defect; return 0
    fi
    if [ "$_ci_class" = permanent ]; then
        _ci_defect "install of $_ci_spec failed permanently — a defect, not ecosystem variance" "$_ci_rc" "$_ci_log"
        excerpt "$_ci_log" 6
        CLASS=defect; return 0
    fi
    echo "        (first attempt failed, class=$_ci_class; retrying once)"
    $_ci_clear
    lx -y apply "$_ci_spec" >/tmp/itw-retry.out 2>&1
    _ci_rc2=$?
    if [ "$_ci_rc2" -eq 0 ]; then
        LIFELOG=/tmp/itw-retry.out
        soft "$_ci_be: install of $_ci_spec failed once and succeeded on retry — transient"
        CLASS=transient; return 0
    fi
    if [ "$_ci_class" = transient ]; then
        soft "$_ci_be: install of $_ci_spec is classed transient and did not clear on a retry — exhausted, not a defect (rc=$_ci_rc, $_ci_rc2)"
        excerpt /tmp/itw-retry.out 6
        # Recorded so the ratchet can tell a lifecycle it could not MEASURE from one that got
        # worse. Without this a rate limit ratchets a platform's coverage down permanently.
        echo "$_ci_be" >> "$LEDGER/be-life-unmeasured"
        CLASS=exhausted; return 0
    fi
    _ci_defect "install of $_ci_spec failed twice, unclassified — a defect, not ecosystem variance" "$_ci_rc, $_ci_rc2" /tmp/itw-retry.out
    excerpt /tmp/itw-retry.out 6
    CLASS=defect
}


# ---------------------------------------------------------------------------------------------
# An excuse that has to be written down.
#
# `classify_install` above degrades an ecosystem failure to `exhausted` - soft, and recorded
# in `be-life-unmeasured` so the real-lifecycle ratchet counts it as measurABLE rather than
# as coverage lost. That is right for the case it was built for, a rate-limit window with
# twenty minutes left on it. It is wrong for the case that turned up on 2026-08-21: Hackage
# rotated its TUF root past what Ubuntu's cabal-install trusts, which is not a window that
# moves on its own and which no later run clears until somebody changes the image.
#
# An excuse nobody can see is `|| true` with better manners. So a backend is excused only
# while a dated line in `lifecycle-floor.txt` says so:
#
#     drift <host-class> <backend> <YYYY-MM-DD>   # what broke, in the tool's own words
#
# An unregistered backend does not count toward the floor, so the ratchet fails on the
# shortfall and names it, and the run prints the line to add with today's date. That is the
# whole gate: a human sees it once, and writes down what they decided.
#
# **The line does not expire, and the age is printed instead.** It did expire, at fourteen
# days, on the reasoning that an excuse nothing ages rots. The owner ruled it out on
# 2026-08-21 for a repository that is not attended daily: an expiry turns one upstream
# rotation into a board that goes red and STAYS red, and a permanently red board is one
# nobody reads - which is the failure this whole mechanism exists to prevent, arriving by
# the other road. So every run says how long each excuse has stood. Nobody has to act;
# nobody can say they were not told.
#
# In `lifecycle-floor.txt` and not a file of its own, deliberately: `scripts/` is excluded
# from the build context, so every gate that lives there reaches a container only by being
# mounted, and a gate that is not mounted is a gate not in force - which this repository has
# already paid for once, with the ratchet absent from five legs and every one of them green.

# Days since 1970-01-01 for a YYYY-MM-DD, by arithmetic and not by `date -d`.
#
# This runs in a container (GNU date), on git-bash (GNU date) and on a macOS runner (BSD date),
# and `-d` means a different thing on the third. Arithmetic means the same thing on all three.
#
# NO LINE IN THIS FUNCTION OR THE NEXT MAY END IN `}`. `harness-logic-test.sh` lifts them out of
# both harnesses by name so the twins cannot drift, and its extractor stops at the first line
# that closes a brace — a truncated lift is a syntax error blamed on the harness rather than on
# the extractor. Hence `"${1#*-}"` quoted, and `if`/`fi` where a `{ …; }` guard would read
# better.
days_since_epoch() { # YYYY-MM-DD
    case "$1" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) : ;;
        *) return 1 ;;
    esac
    _de_r="${1#*-}"
    _de_y="${1%%-*}"
    _de_m="${_de_r%%-*}"
    _de_d="${_de_r#*-}"
    # The padding comes off as TEXT, before any arithmetic. `$((10#08))` is a bashism, and this
    # script is `#!/bin/sh` run by whatever the image calls `sh` — dash on Ubuntu, ash on
    # Alpine — where it is a syntax error; plain `$((08))` is worse, because POSIX reads the
    # leading zero as octal and `08` is not a number in base 8. Either way August and September
    # are the two months of the year on which this gate would have failed to parse its own
    # register, which is a fine example of why shellcheck runs on every push.
    _de_m="${_de_m#0}"
    _de_d="${_de_d#0}"
    while :; do case "$_de_y" in 0?*) _de_y="${_de_y#0}" ;; *) break ;; esac; done
    if [ "$_de_m" -lt 1 ] || [ "$_de_m" -gt 12 ]; then
        return 1
    fi
    [ "$_de_m" -le 2 ] && _de_y=$((_de_y - 1))
    _de_era=$((_de_y / 400))
    _de_yoe=$((_de_y - _de_era * 400))
    if [ "$_de_m" -gt 2 ]; then _de_mp=$((_de_m - 3)); else _de_mp=$((_de_m + 9)); fi
    _de_doy=$(( (153 * _de_mp + 2) / 5 + _de_d - 1 ))
    _de_doe=$(( _de_yoe * 365 + _de_yoe / 4 - _de_yoe / 100 + _de_doy ))
    echo $(( _de_era * 146097 + _de_doe - 719468 ))
}

# Whether this host class may still excuse this backend, and what to say if not.
#
# Echoes `ok <days-the-line-has-stood>` or `unrecorded`. Never fails the caller:
# a register line nobody can parse is `unrecorded`, which is the direction that reports rather
# than the direction that excuses.
drift_verdict() { # host-class  backend  register-file  today-in-days
    _dv_class="$1"; _dv_be="$2"; _dv_file="$3"; _dv_today="$4"
    if [ ! -f "$_dv_file" ]; then
        echo unrecorded
        return 0
    fi
    _dv_seen="$(awk -v c="$_dv_class" -v b="$_dv_be" \
        '$1 == "drift" && $2 == c && $3 == b { print $4; exit }' "$_dv_file")"
    _dv_from="$(days_since_epoch "$_dv_seen" 2>/dev/null)"
    if [ -z "$_dv_from" ]; then
        echo unrecorded
        return 0
    fi
    _dv_age=$((_dv_today - _dv_from))
    # A line dated in the future is somebody's typo, not an excuse.
    if [ "$_dv_age" -lt 0 ]; then
        echo unrecorded
        return 0
    fi
    echo "ok $_dv_age"
}

# Which of this run's unmeasurable backends count toward the real-lifecycle floor, and which do
# not.
#
# Three answers, and the difference between them is the whole reason this is a function:
#
#   * a backend whose install failed for a reason Shall classed as PASSING (`Exhausted` — a
#     rate-limit window, a held lock) is not this run's coverage and is not a collapse either. It
#     counts, and the run names it. ANY upstream 5xx reaches here, because a 5xx is now classed
#     transient by the product.
#   * a backend with a dated `drift` line counts too, and the line is the stronger form because
#     the debt is visible in a diff.
#   * a backend nothing knows about counts for nothing and is pointed at, unchanged: the
#     register exists so a real collapse stays red.
#
# **The first rule is one upstream 504 away from being load-bearing, and was missing.** On the
# nightly of 2026-11-08 `github: Download failed … 504 Gateway Timeout` was classed passing,
# retried, failed again, and the ratchet then reported `10 real lifecycle(s)` against a floor of
# 12 on the arch and tools legs — a collapse that had not happened, printed as one. One red line
# became three, and the two shadows named no cause of their own.
tally_unmeasurable() {
    _tu_lines="$LEDGER/be-life"
    # A lifecycle this run PROVED is not unmeasured, whatever an earlier attempt recorded.
    sort -u "$LEDGER/be-life-unmeasured" > "$LEDGER/be-life-unmeasured.u" 2>/dev/null \
        || : > "$LEDGER/be-life-unmeasured.u"
    if [ -s "$_tu_lines" ]; then
        grep -vxF -f "$LEDGER/be-life.u" "$LEDGER/be-life-unmeasured.u" \
            > "$LEDGER/be-life-unmeasured.f" 2>/dev/null || :
    else
        cp "$LEDGER/be-life-unmeasured.u" "$LEDGER/be-life-unmeasured.f"
    fi
    : > "$LEDGER/be-life-unmeasured.u"
    while read -r _tu_be; do
        [ -n "$_tu_be" ] || continue
        case "$(drift_verdict "$HOST_CLASS" "$_tu_be" "$FLOOR_FILE" "$DRIFT_TODAY")" in
            ok\ *)                EXCUSED=$((EXCUSED + 1)) ;;
            unrecorded)           EXHAUSTED_UNREGISTERED=$((EXHAUSTED_UNREGISTERED + 1)) ;;
            *)                    echo "$_tu_be" >> "$LEDGER/be-life-unmeasured.u" ;;
        esac
    done < "$LEDGER/be-life-unmeasured.f"
}



# Is NAME runnable right now? `command -v` alone answers from the shell's hash table
# and keeps naming a path after the file is gone, so a removal check written with it
# cannot fail. A fresh `sh` has an empty cache and has to look.
#
# A predicate answers yes or no and nothing else. `command -v` reports "not found" as 1
# under bash and as 127 under dash and busybox ash — the same 127 that means "I could not
# run at all", which is a distinction `nok` has to make. Collapsing it here keeps that
# ambiguity out of every caller instead of teaching each one about the host's /bin/sh.
on_path() { [ -n "$(path_of "$1")" ]; }

# The suffixes this platform's process launcher appends to a bare name, and a POSIX shell's
# `command -v` does not.
#
# **Windows resolves `nimjson` to `nimjson.cmd`; git-bash's `command -v` never looks at it, and
# that difference reported a correct install as a broken one.** Measured on the 2026-11-04
# nightly: `nimble install nimjson` succeeded, `list` showed it, the install named no off-PATH
# directory (the workflow has already put `~\.nimble\bin` on PATH), and the sweep failed with
# `nimjson is not on PATH and nothing said where it went`. nimble's Windows branch writes a
# `nimjson.cmd` stub and, beside it, an extensionless bash stub that starts with a quote rather
# than a shebang (`packageinstaller.nim`, `setupBinSymlink`) — a file msys does not execute and
# `command -v` therefore does not report. The program really was on a directory that really was
# on PATH; this shell was just asked in a dialect that does not resolve it.
#
# Empty on every other host, so a `.cmd` file there is still only a file: a sweep on macOS must
# not decide that `wget.cmd` is wget.
EXE_SUFFIXES=""
case "$(uname -s 2>/dev/null)" in
    MINGW*|MSYS*|CYGWIN*|Windows*) EXE_SUFFIXES=".exe .cmd .bat .ps1" ;;
esac

# Where does NAME resolve, if anywhere. Same fresh-shell rule as on_path — and the platform's
# own suffixes first, because a name cmd and PowerShell run from a directory PATH names is on
# PATH even when this shell cannot see it.
path_of() {
    _po="$(sh -c 'command -v "$1" 2>/dev/null' _ "$1" || true)"
    if [ -n "$_po" ]; then printf '%s\n' "$_po"; return 0; fi
    for _poe in ${EXE_SUFFIXES:-}; do
        _po="$(path_of_suffix "$1$_poe")"
        if [ -n "$_po" ]; then printf '%s\n' "$_po"; return 0; fi
    done
    return 0
}

# The first PATH directory holding NAME as a file, or "".
#
# A file test rather than an execute test, deliberately: msys decides that a `.cmd` or `.bat`
# is runnable from its extension, and the stub nimble writes carries no execute bit at all —
# so `command -v` and `-x` disagree with the launcher about the same file. The question here
# is what the platform's launcher would find on PATH, and on Windows that is the file.
path_of_suffix() {
    printf '%s\n' "${PATH:-}" | tr ':' '\n' | while IFS= read -r _ps_dir; do
        if [ -n "$_ps_dir" ] && [ -e "$_ps_dir/$1" ]; then
            printf '%s\n' "$_ps_dir/$1"
            break
        fi
    done
}

# The directory an install NAMED as the home of what it just put there, or "" if it named none.
#
# Shall's answer to a bin directory that is not on PATH is a warning naming the directory and
# the line that would add it (E6c/W4). That sentence is the product's promise, so it is what
# the checks below read. Matched against the backend that printed it, so one sync that warns
# about two managers cannot hand one manager's directory to the other.
named_bin_dir() { # backend install-log
    [ -f "$2" ] || return 0
    _nbd_pat="s/.*$1. installs its executables into \\(.*\\), which is not on your PATH.*/\\1/p"
    _nbd="$(sed -n "$_nbd_pat" "$2" | head -1)"
    [ -n "$_nbd" ] || return 0
    cygpath -u "$_nbd" 2>/dev/null || echo "$_nbd"
}

# Where a name sits when PATH cannot reach it: the file in the directory the install named,
# or "" when there is no such file. The extensions are Windows's — `cowsay` on a runner is
# `cowsay.cmd`, and looking only for the bare name reports an installed program as absent.
off_path_copy() { # backend binary install-log
    _opd="$(named_bin_dir "$1" "$3")"
    [ -n "$_opd" ] || return 0
    for _ope in "" .exe .cmd .bat .ps1; do
        [ -e "$_opd/$2$_ope" ] && printf '%s\n' "$_opd/$2$_ope" && return 0
    done
    return 0
}

# Is NAME on this machine at all: resolvable, or sitting where its install said it went?
#
# `on_path` alone answers "can I type it", which stops being the same question the moment the
# install is honest about a directory the host has not wired up — and every assertion built on
# it (survived unmanage, gone after uninstall) was then reading the wrong answer.
binary_present() { # backend binary install-log
    on_path "$2" && return 0
    [ -n "$(off_path_copy "$1" "$2" "$3")" ]
}

# assert_binary_reachable <backend> <binary> <install-log> <what-the-name-resolved-to-before>
#
# An install the user cannot invoke is a failed install reported as a success (E6c). On a clean
# runner most per-user managers install into a directory nobody's PATH names, so asking PATH
# alone fails runs where the product did everything it promised and passes runs where it said
# nothing at all. So the assertion is the promise: the name resolves, OR the install named the
# directory and the file is in it. Silence plus an unreachable binary is the defect — measured
# 2026-07-29 on a clean Windows runner, `github` and `yarn` both.
#
# The fourth argument is the question "is a binary of this name reachable" cannot answer: WHOSE.
# Two managers ship a binary of the same name — cabal's canary is `hello` and so is go's — and
# `go: hello is on PATH` passed on the tools image against /root/.cabal/bin/hello, which cabal
# had installed four lifecycles earlier (G-3). Its twin `assert_binary_gone` was given this
# value and this one was not, in the same three lines of the same function.
assert_binary_reachable() { # backend binary install-log prior-resolution
    # `$3` is used where it stands rather than named: every variable this function sets is a
    # global in a POSIX shell, and `harness-logic-test.sh` lifts these bodies and runs them
    # against globals of its own. Naming the log clobbered the test's `$_rlog` and broke three
    # unrelated predicates that had nothing to do with the change.
    _rbe="$1"; _rbin="$2"; _rprev="${4:-}"
    _rnow="$(path_of "$_rbin")"

    # It resolves somewhere it did not resolve before: this install is what put it there.
    if [ -n "$_rnow" ] && [ "$_rnow" != "$_rprev" ]; then
        PASS=$((PASS + 1)); echo "  PASS  $_rbe: $_rbin is on PATH (at $_rnow)"; return 0
    fi

    # Either nothing resolves, or the name still resolves to whatever owned it before. PATH
    # cannot answer for this backend in either case, so the evidence is the directory the
    # install named — asked directly, because `binary_present` starts by asking PATH and PATH
    # is the thing that is lying here.
    _rdir="$(named_bin_dir "$_rbe" "$3")"
    _rcopy=""
    [ -n "$_rdir" ] && _rcopy="$(off_path_copy "$_rbe" "$_rbin" "$3")"
    if [ -n "$_rcopy" ]; then
        PASS=$((PASS + 1))
        if [ -n "$_rnow" ]; then
            echo "  PASS  $_rbe: $_rbin still resolves to the pre-existing $_rnow, and this backend's own copy is at $_rcopy"
        else
            echo "  PASS  $_rbe: $_rbin is not on PATH, and the install said so, naming $_rdir"
        fi
        return 0
    fi

    FAILC=$((FAILC + 1))
    if [ -n "$_rnow" ]; then
        _rwhy="$_rbin resolves to $_rnow, which was already there before this install — nothing here shows $_rbe installed anything"
    elif [ -z "$_rdir" ]; then
        _rwhy="$_rbin is not on PATH and nothing said where it went"
    else
        _rwhy="the install named $_rdir and $_rbin is not in it"
    fi
    FAILED_NAMES="$FAILED_NAMES\n    - $_rbe: $_rwhy"
    echo "  FAIL  $_rbe: $_rwhy"
    return 1
}

echo "=============================================================="
echo " Shall v7 Windows/macOS harness — backend=$BACKEND package=$PKG"
echo " SHALL=$SHALL"
echo "=============================================================="

# Runnable, not merely present — and runnable THROUGH the wrapper every check below uses.
# `command -v` answers about the binary alone, so a missing `timeout` left every one of
# the sweep's own invocations exiting 127 while this line reported the binary was fine.
if ! $TO "$SHALL" --version >/dev/null 2>&1; then
    echo "FATAL: '${TO:+$TO }$SHALL --version' did not run — nothing below would be tested."
    command -v "$SHALL" >/dev/null 2>&1 \
        || echo "       not on PATH: set SHALL to the built binary, or build it. Looked for '$SHALL'"
    [ -n "$TO" ] || echo "       (no timeout wrapper in use, so the binary itself is the fault)"
    exit 2
fi
[ -n "$TO" ] || soft "no \`timeout\` nor \`gtimeout\` on this host — commands run unbounded"

# --- 1. Bootstrap ----------------------------------------------------------
echo "[1] Bootstrap"
ok "init scaffolds the repo" lx init
ok "priority file exists" test -f "$SHALL_CONFIG_DIR/priority"
ok "active file exists" test -f "$SHALL_CONFIG_DIR/active"
grep_ok "priority names this backend" "$BACKEND" cat "$SHALL_CONFIG_DIR/priority"

# The health gate: one verdict, and the count follows it.
#
# **A shared runner ships managers this sweep does not test**, and the image updates move
# their state under us: composer stopped answering JSON, winget lost its listing, between two
# green runs with no Shall commit between. The gate keeps its teeth for the BACKEND UNDER TEST
# — if it cannot run, the sweep is red — and downgrades failures in other managers to soft,
# naming each, because those are facts about GitHub's image.
#
# **It had no teeth at all.** The question it asked was `grep -v "\[$BACKEND\]"`, and a health
# row reads `[FAIL] composer` — so the pattern never matched anything, and a sick backend under
# test was excused by a sick manager that was not. And the soft branch never took back the
# FAIL that `ok` had already counted, so the sweep went red on a health check it had just
# excused: measured on the 2026-10-26 nightly, where composer and winget were excused and the
# leg still failed on them.
health_gate() {
    _hg_out=/tmp/itw-health.out
    lx check health >"$_hg_out" 2>&1
    _hg_rc=$?
    if [ "$_hg_rc" -eq 0 ]; then
        PASS=$((PASS + 1)); echo "  PASS  check health"; return 0
    fi
    # The rows that are not OK, and the backend under test's own row among them. `absent` is in
    # the second list and not the first: a manager nobody installed is information, and the
    # backend under test being absent is this sweep's business.
    _hg_sick="$(grep -E '^  \[(FAIL|WARN)\]' "$_hg_out" || true)"
    _hg_mine="$(grep -E "^  \[(FAIL|WARN|absent)\] $BACKEND( |$)" "$_hg_out" || true)"
    if [ -n "$_hg_mine" ]; then
        FAILC=$((FAILC + 1))
        FAILED_NAMES="$FAILED_NAMES\n    - check health (rc=$_hg_rc, backend under test implicated)"
        echo "  FAIL  check health (rc=$_hg_rc) — the backend under test is sick"
        printf '%s\n' "$_hg_mine" | sed 's/^/          /'
        return 1
    fi
    if [ -n "$_hg_sick" ]; then
        SOFTC=$((SOFTC + 1))
        echo "  soft  check health reports sickness in managers this sweep does not test:"
        printf '%s\n' "$_hg_sick" | sed 's/^/          /'
        return 0
    fi
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES\n    - check health (rc=$_hg_rc, with no sick row to name)"
    echo "  FAIL  check health (rc=$_hg_rc)"; excerpt "$_hg_out"
    return 1
}

# --- 2. Discovery / read-only ---------------------------------------------
echo "[2] Discovery / read-only verbs"
health_gate
answers "check drift" lx check drift
# The aggregate `check` exits 2 when it has findings to report, and an unmanaged package
# on a developer's own machine is a finding. Every named section exits 0.
answers "check parses the model" lx check
# `check absent`'s name says "lists nothing" and `protected`'s says "lists guarded packages".
# Both used to assert only that the command exited 0, which a do-nothing binary satisfies: an
# absence of output and a success are the same observation. The `absent:` pattern matches the
# backticks Shall wraps the key in without naming them — a literal backtick inside double quotes
# is a command substitution in a POSIX shell, and this runs under git-bash's sh.
grep_ok "check absent says nothing is declared absent" "No .absent:. lines are in force" lx check absent
grep_ok "protected lists guarded packages" "Protected packages" lx protected
ok "plan --dry-run" lx --dry-run plan

# --- 3. Dry-run safety -----------------------------------------------------
echo "[3] Dry-run safety"
ok "sync --dry-run" lx --dry-run sync
ok "install --dry-run shows a plan" lx --dry-run apply "$BACKEND:$PKG"

# --- 4. The guard's ratio rule, on an UNADOPTED machine -------------------
# IV.1: the only state in which this tests anything. After `adopt` the machine is
# nearly all managed, so the ratio it exists to catch never fires.
echo "[4] purge-undeclared, before adopt"
refuses_with_3 "purge-undeclared is refused on a machine Shall has not adopted" lx -y purge-undeclared
refuses_saying "and it is the unadopted-machine ratio that refused" \
    "adopt\|allow-mass-purge" lx -y purge-undeclared

# --- 5. Install -> list -> remove (real, reversible on scoop) --------------
echo "[5] Real lifecycle"
# This host is not disposable. If it already had the package, the uninstall below would
# take away something the developer chose, so it is put back at the end and the run says
# so rather than leaving a hole nobody notices.
PKG_WAS_HERE=""
# `on_path` here and `binary_present` below, deliberately: this runs BEFORE the install, so
# there is no log in which anything could have named a directory yet.
on_path "$PKG" && PKG_WAS_HERE=1
# And WHERE it resolved, which is what tells a binary this install put there from one that was
# already on PATH under the same name (G-3). The lifecycle sweep below has always recorded this
# for the removal half; section 5 recorded nothing.
#
# **Empty when the host already had the package**, and that is the whole subtlety. This sweep
# does not remove a developer's software, so when `$PKG` was already installed the resolution
# CANNOT change and comparing against it calls a correct run a failure. Measured on the macOS
# runner, which ships wget: `FAIL brew: wget resolves to /opt/homebrew/bin/wget, which was
# already there before this install`. The canary loop below needs no such guard — it skips a
# canary this host already has (`left alone rather than removed`), so anything it does install
# is genuinely new.
PKG_PREPATH=""
[ -z "$PKG_WAS_HERE" ] && PKG_PREPATH="$(path_of "$PKG")"

lx -y apply "$BACKEND:$PKG" >/tmp/itw-life0.out 2>&1
IRC=$?
CLASS=installed
[ "$IRC" -ne 0 ] && classify_install "$BACKEND" "$BACKEND:$PKG" "$IRC" /tmp/itw-life0.out

# `transient` continues: the retry inside `classify_install` succeeded, so the package IS on
# the machine and every check below it is answerable. This is the half of E5 that mattered —
# the old catch-all skipped list, PATH, second-sync, unmanage and uninstall for any backend
# whose install hiccuped once.
if [ "$CLASS" = installed ] || [ "$CLASS" = transient ]; then
    [ "$CLASS" = installed ] && { PASS=$((PASS + 1)); echo "  PASS  install $BACKEND:$PKG"; }
    echo "$BACKEND" >> "$LEDGER/be-life"
    grep_ok "list shows $PKG" "$PKG" lx list
    assert_binary_reachable "$BACKEND" "$PKG" /tmp/itw-life0.out "$PKG_PREPATH"
    # The sighting both absence claims below lean on, taken while the package is certainly here
    # and BEFORE anything here can have removed it. It used to be recorded after `unmanage`,
    # which is the only thing `stays_ok` cannot use: an arrival has to precede the claim that it
    # survived, or the claim has nothing to be a survivor OF.
    #
    # Taken only when the host did NOT already own the package, for the same reason S36 below
    # declines to assert an absence in that case: a machine that came with the binary has one
    # whatever this run did, so sighting it is sighting the machine and calling it an arrival.
    if [ -z "$PKG_WAS_HERE" ]; then
        witness pkg-binary binary_present "$BACKEND" "$PKG" /tmp/itw-life0.out
    fi
    ok "second sync is a no-op" lx -y sync
    # `unmanage` belongs here and not with the read-only verbs: "forgets it WITHOUT
    # uninstalling it" is only a proof while something is installed to leave behind.
    ok "unmanage forgets a package without uninstalling it" lx unmanage "$BACKEND:$PKG"
    # Was `ok`, and on the macOS runner — which ships wget — that is a fact about the machine,
    # not about `unmanage`: it read PASS there against a shall that installed nothing.
    if [ -n "$PKG_WAS_HERE" ]; then
        soft "$PKG predates the run, so its survival across unmanage is not this sweep's to assert"
    else
        stays_ok "$PKG is still installed after unmanage" pkg-binary \
            binary_present "$BACKEND" "$PKG" /tmp/itw-life0.out
    fi
    ok "declaring it again takes it back" lx -y apply "$BACKEND:$PKG"
    ok "uninstall $BACKEND:$PKG" lx -y apply "$BACKEND:$PKG" --delete
    # Kept before anything below overwrites `/tmp/itw.out`: the leftover check asks whether THIS
    # removal named the file, and a later command's output would pass the check without the
    # removal ever having said anything.
    cp /tmp/itw.out /tmp/itw-remove.out 2>/dev/null || : > /tmp/itw-remove.out
    # S36 again, on the package the run did not install. When the host already owned
    # $PKG, absence is not this harness's to demand: the manager may legitimately keep a
    # formula another one depends on, and a second copy may live outside its prefix. The
    # strict assertion is kept for the case it is actually about — a package this run put
    # on the machine and took back off.
    if [ -n "$PKG_WAS_HERE" ]; then
        if binary_present "$BACKEND" "$PKG" /tmp/itw-life0.out; then
            soft "$PKG is still there after uninstall — it predates the run, so absence is not asserted"
        else
            PASS=$((PASS + 1)); echo "  PASS  $PKG binary gone after uninstall"
        fi
    else
        # **Through `assert_binary_gone`, not `gone_ok`.** This is a package the run installed
        # and took back off, so absence is asserted — but a manager whose own Windows uninstall
        # leaves the launcher its install wrote (nimble's `.cmd`, measured on `42361477256`) is
        # not a Shall defect, and #136's fix is that the removal **names the file**. `gone_ok`
        # only asks "is it gone", so on the Windows sweep it reported the named leftover as
        # `nimjson binary gone after uninstall (it is still there)` — the fix working, scored as
        # a failure. `assert_binary_gone` asks the same question the canary section asks: gone,
        # or still there and named by the removal's own output.
        _lallowed="$(removal_leaves_binary "$BACKEND")"
        if [ -n "$_lallowed" ] && binary_present "$BACKEND" "$PKG" /tmp/itw-life0.out; then
            if [ -s /tmp/itw-remove.out ] && grep -qF -- "$PKG" /tmp/itw-remove.out; then
                PASS=$((PASS + 1))
                echo "  PASS  $PKG binary still there after uninstall, and Shall named it — $_lallowed"
            else
                FAILC=$((FAILC + 1))
                FAILED_NAMES="$FAILED_NAMES\n    - $PKG binary still there after uninstall and the removal said nothing about it"
                echo "  FAIL  $PKG binary still there after uninstall and the removal said nothing about it — $_lallowed"
            fi
            soft "$PKG's leftover launcher is its manager's own uninstall, not Shall's removal"
        else
            gone_ok "$PKG binary gone after uninstall" pkg-binary \
                binary_present "$BACKEND" "$PKG" /tmp/itw-life0.out
        fi
    fi
    if [ -n "$PKG_WAS_HERE" ]; then
        if lx -y apply "$BACKEND:$PKG" >/dev/null 2>&1; then
            soft "$PKG was on this host before the run — put back, so the sweep leaves nothing missing"
        else
            soft "$PKG was on this host before the run and could NOT be put back — reinstall it by hand"
        fi
    fi
else
    # A refusal, a timeout or a defect. `classify_install` has already recorded the verdict
    # with the right severity; the lifecycle below it is genuinely unanswerable, because
    # nothing was installed to look at.
    echo "$BACKEND" >> "$LEDGER/be-life-partial"
fi

# --- 6. Negative path ------------------------------------------------------
echo "[6] Negative path"
nok "installing a nonexistent package fails" lx -y apply "$BACKEND:shall-no-such-pkg-zzz"
# Kept before the next verb overwrites it: the row below asks what the product DID with this
# failure, and when it did not withdraw the line the evidence is the sentence this run printed —
# which is how nimble's reworded `Package <name>@any version not found.` was found to have left
# the marker behind (`src/core/exit_policy.rs`, `nimble()`). A red here used to name the line
# that stayed and not one word about why.
cp /tmp/itw.out /tmp/itw-failed-install.out 2>/dev/null || :
answers "a failed install leaves the model parseable" lx check
# This asserts the PRODUCT withdrew the line. It used to `grep -v` the name out and then
# assert it was gone, which tested its own `grep -v` and printed PASS on every run while the
# product did the opposite — and the scrub was load-bearing, because the line left behind then
# failed `rollback`, `activate` and `restore --force` later in this same sweep.
#
# The name here is QUALIFIED, so the backend resolves and the install fails: by the ruling of
# 2026-07-27 (Q1) that is withdrawn when the backend's own ExitPolicy calls the failure
# permanent. If this goes red, $BACKEND has no policy that can tell a wrong name from a
# dropped network — which is a real gap in that backend, not a reason to put the scrub back.
IMPERATIVE="$SHALL_CONFIG_DIR/modules/imperative.txt"
if [ -f "$IMPERATIVE" ]; then
    # `nok` returns 0 on a pass, so the negation here is "the line was still there".
    if ! nok "the unresolvable name is out of the manifest" \
        grep -q "shall-no-such-pkg-zzz" "$IMPERATIVE"; then
        echo "        the failed install itself said:"
        sed 's/^/          /' /tmp/itw-failed-install.out 2>/dev/null | head -20
    fi
fi

# --- 7. Adopt (II.9: Windows managers install no deps, so adopt is exact) --
echo "[7] Adopt"
ADOPTED_FILE="$SHALL_CONFIG_DIR/modules/adopted.txt"
nok "nothing is adopted before adopt runs" test -s "$ADOPTED_FILE"
ok "adopt runs" lx -y adopt
ok "adopt wrote an adoption manifest" test -s "$ADOPTED_FILE"
# No `|| echo 0`: `grep -c` prints the count AND exits 1 when it is zero, so the
# fallback would append a second line and the `test -ge` below would be a syntax error.
ADOPTED=$(grep -vc '^[[:space:]]*#\|^[[:space:]]*$' "$ADOPTED_FILE" 2>/dev/null)
[ -n "$ADOPTED" ] || ADOPTED=0
echo "        adopted=$ADOPTED package(s)"
ok "adopt recorded at least one package" test "$ADOPTED" -ge 1

# --- 8. The guard ----------------------------------------------------------
echo "[8] The guard"
# `lx` is a shell function, so `sh -c "lx …"` ran nothing at all and this asserted
# only that the binary still exists — which it would whatever Shall did.
#
# **Running the command through `$TO` fixed half of that, and the other half was still the
# assertion.** `on_path "$SHALL"` is a question about the filesystem, and a binary that fails
# everything answers it without ever entering the delete path: this was the one survivor of the
# fail-everything stub and it left the Windows catch count at 107 against a floor of 108, so the
# mutation gate was red for a check that proved nothing rather than for a product that broke.
#
# What a working Shall answers here is a refusal that names its reason: `shall` is not a package
# any backend on this host installed it as, so there is no declared line to undeclare and no
# drift Shall owns to remove. Both branches in `src/verbs/apply.rs` say "nothing was
# uninstalled", so that sentence is the assertion. The exit code alone cannot tell that refusal
# from the stub's plain failure, and did not.
nok_saying "an uninstall attempt on Shall itself is refused, saying what it found" \
    "nothing was uninstalled" lx -y apply shall --delete
ok "and Shall is still reachable afterwards" on_path "$SHALL"
# **This establishes its premise instead of assuming the host's package census supplies
# one.** It used to assert only that `purge-undeclared` refuses after adopt, and what did
# the refusing was the ratio (II.11) — whose denominator is the undeclared crawl. When the
# crawl stopped surveying `service:` (correctly: `priority` names package managers, and a
# sweep must not propose to delete every running service), several hundred entries left that
# denominator on every host, the ratio rose over 0.1, and the refusal went away. Nothing
# about the guard changed. The assertion had been reading a property of the runner image.
#
# So the premise is built here: one package that IS undeclared on this host is written into
# `protected_packages`, and the refusal that names it is the thing under test. That holds on
# a machine with four undeclared packages and on one with four hundred.
PREFS="$SHALL_CONFIG_DIR/preferences.toml"
# The list is printed before the ratio is consulted, so it is there whether the command
# would have gone on to refuse or to sweep.
#
# **The first name that cannot break the file it is written into, not simply the first.**
# winget reports MSIX packages as `MSIX\AdobeAcrobatDCCoreApp_23.1.0.0_x64__pc75e8sa7ep4e`,
# and a backslash in a TOML basic string is an escape — `\A` is not one, so the whole
# preferences file failed to parse and the command exited 1. A refusal that never happened
# because the config was unreadable would have read as this test passing had it been
# asserting on the exit code alone.
VICTIM=$($TO "$SHALL" --dry-run purge-undeclared 2>/dev/null \
    | sed -n 's/^  [a-z0-9]*:\([A-Za-z0-9][A-Za-z0-9._+-]*\)$/\1/p' | head -1)
if [ -n "$VICTIM" ]; then
    # Restored by copy, not by editing the file back. A `sed` that deletes from `[guard]`
    # to EOF also deletes whatever a later step put there, and this harness runs 300 more
    # checks against this config.
    [ -f "$PREFS" ] && cp "$PREFS" "$PREFS.beforeguard"
    printf '\n[guard]\nprotected_packages = ["%s"]\n' "$VICTIM" >> "$PREFS"
    echo "        protecting an undeclared package by name: $VICTIM"
    refuses_with_3 "purge-undeclared refuses a sweep that would take a protected package" \
        lx -y purge-undeclared
    refuses_saying "and the refusal names the protection rather than some other failure" \
        "protected" lx -y purge-undeclared
    if [ -f "$PREFS.beforeguard" ]; then
        mv "$PREFS.beforeguard" "$PREFS"
    else
        rm -f "$PREFS"
    fi
else
    soft "purge-undeclared: nothing is undeclared on this host, so the protected-package refusal has no subject"
fi

# --- 9. Git history + rollback --------------------------------------------
echo "[9] Git history + rollback"
if ok "git init" lx git init; then
    ok "git status reads the repo" lx git status
    # Driven through the binary, not `sh -c "lx …"`: `lx` is a function and a subshell
    # never sees it, so the old form ran nothing and reported whatever came after.
    $TO "$SHALL" -y sync >/dev/null 2>&1 || true
    ok "sync commits" lx git log --limit 5
    # `shall` matches the config path, the binary name and half the error messages.
    # `shall:` is the commit-subject prefix and nothing else — grep for what only the
    # right answer contains (IV.1), especially with a config dir named shall-it-win-*.
    grep_ok "git log shows a shall commit" "shall:" lx git log --limit 10
    ok "git commit records the current state on demand" lx git commit -m "shall: harness checkpoint"
    ok "diff HEAD runs" lx diff HEAD
    ok "rollback HEAD accepted" lx -y rollback HEAD
fi

# --- 10. rebuild asserts, and writes no commit (K14) ----------------------
echo "[10] rebuild"
commits() { git -C "$SHALL_CONFIG_DIR" rev-list --count HEAD 2>/dev/null || echo 0; }
# K2 (ruled 2026-07-24): a bare `rebuild` no longer REFUSES — it WARNS loudly and rebuilds
# `--all`. Checked with `--dry-run` so the harness does not churn every manual package.
ok "bare rebuild is accepted, not refused (K2)" lx --dry-run rebuild
grep_ok "bare rebuild warns it will rebuild EVERY declared package (K2)" \
    "EVERY declared package" lx --dry-run rebuild
BEFORE_COMMITS=$(commits)
if [ "$BEFORE_COMMITS" -ge 1 ]; then
    ok "rebuild $BACKEND:$PKG runs" lx -y rebuild "$BACKEND:$PKG"
    AFTER_COMMITS=$(commits)
    echo "        commits before=$BEFORE_COMMITS after=$AFTER_COMMITS"
    ok "rebuild wrote no git commit (K14)" test "$BEFORE_COMMITS" = "$AFTER_COMMITS"
else
    soft "no manifest history on this host — K14's no-commit proof needs a commit to compare"
fi

# --- 11. Backend chains, the per-host lock, and unlock (II.7b) -------------
# Which backend a BARE line resolves to on this host, or "" when the resolver cannot give it
# one. First argument: the priority list to ask through, one manager per line. Second: the name.
#
# **A bare name is a question only a searchable manager can answer.** The resolver asks every
# manager in `priority` whether it has the name (`src/app/sync/resolver.rs`), so a manager with
# no search probe can only say "I could not tell", and a name nobody answers for is refused —
# correctly — as `no package manager this line accepts has …`. `nimble` declares
# install/remove/list and no `search_args`, so on the Windows sweep `nimjson` resolves nowhere,
# and the three chain rows below went red on a resolution refusal that says nothing about the
# grammar they exist to test (#112, measured on the 2026-11-04 nightly).
#
# Asked of the product rather than of a table here: `eval` is read-only and gives a bare line a
# backend through the same resolver the rows under test use. A table of which managers can
# search would be a second copy of `builtin_backends.toml`, and the copy is what goes stale.
bare_backend() { # priority-text name
    _bb_cfg="${TMPDIR:-/tmp}/shall-it-bare"
    rm -rf "$_bb_cfg"; mkdir -p "$_bb_cfg/modules" "$_bb_cfg/profiles"
    printf '%s\n' "$1" > "$_bb_cfg/priority"
    printf 'Work\n' > "$_bb_cfg/active"
    printf 'use base\n' > "$_bb_cfg/profiles/Work"
    printf '%s\n' "$2" > "$_bb_cfg/modules/base.txt"
    env SHALL_CONFIG_DIR="$(cygpath -w "$_bb_cfg" 2>/dev/null || echo "$_bb_cfg")" \
        SHALL_DATA_DIR="$(cygpath -w "$_bb_cfg/state" 2>/dev/null || echo "$_bb_cfg/state")" \
        $TO "$SHALL" eval 2>/dev/null \
        | sed -n 's/.*"backend": "\([^"]*\)".*/\1/p' | head -1
}

echo "[11] Chains and the per-host lock"
LOCKFILE=$(ls "$SHALL_CONFIG_DIR"/locks/bare.*.toml 2>/dev/null | head -1)
echo "        lock file: ${LOCKFILE:-<none>}"
# The three rows below write the name with no manager in front, so each one needs this host to
# be able to answer "which backend is this". Where it cannot, they use the sweep's other cargo
# canary instead: the rows are about chain grammar, and a substituted name still tests the
# grammar. Dropping them would leave the one sweep whose manager cannot search with no chain
# coverage at all, which is the shape of a check that quietly stopped existing (#99).
CHAIN_PKG=""
for _cp in "$PKG" hexyl jq catj; do
    if [ -n "$(bare_backend "$(cat "$SHALL_CONFIG_DIR/priority" 2>/dev/null)" "$_cp")" ]; then
        CHAIN_PKG="$_cp"; break
    fi
done
if [ -z "$CHAIN_PKG" ]; then
    soft "this host can give no name a backend from a bare line, so the three chain rows are unanswerable here"
else
    [ "$CHAIN_PKG" = "$PKG" ] || echo "        a bare \`$PKG\` resolves to no backend here; the chain rows use \`$CHAIN_PKG\`"
    ok  "a chain is legal"           lx --dry-run apply "$BACKEND,cargo:$CHAIN_PKG"
    ok  "a chain may end in list"    lx --dry-run apply "$BACKEND,list:$CHAIN_PKG"
    ok  "list alone is legal"        lx --dry-run apply "list:$CHAIN_PKG"
fi
nok_saying "an empty slot is refused" "has an empty backend"   lx --dry-run apply "$BACKEND,,cargo:$PKG"
nok_saying "an unknown link is refused" "is not a backend Shall uses" lx --dry-run apply "$BACKEND,nope:$PKG"
nok_saying "list must come last" "must come last"        lx --dry-run apply "list,$BACKEND:$PKG"
nok_saying "a name repeated is refused" "is named twice" lx --dry-run apply "$BACKEND,$BACKEND:$PKG"
nok_saying "a pattern cannot span one" "must match in exactly one backend"  lx --dry-run apply "$BACKEND,cargo:re:^$PKG"
# A manager no Windows host has: a pin to it must say so rather than no-op.
nok "a pin to a manager this host lacks is not silent" lx -y apply "apt:$PKG"
ok  "unlock backends --list runs"  lx unlock backends --list
ok  "unlocking an unfrozen name is not an error" lx unlock backends shall-never-frozen-zzz
# Z2: the scope is not optional in the sense that matters — a bare name is not one.
#
# **The refusal is Shall's now, not clap's, and that is the assertion.** While the scope was a
# closed `--axis`-style enum, a bare name was rejected by the argument parser with `invalid
# value` and this check asserted that string. `J4` made the scope a list — nine kinds, three
# groups, `kind:qualifier`, `--except` — which no enum can express, so the word arrives as a
# `String` and Shall refuses it itself. Asserting the vocabulary rather than the refusal is
# deliberate: a message that says no without saying what to type instead is the puzzle `V.42`
# bans, and this is the one place a user meets that vocabulary by getting it wrong.
nok_saying "a name where the scope goes is refused" "is not something Shall can freeze" \
    lx unlock shall-never-frozen-zzz
nok_saying "and the refusal teaches the vocabulary" "everything, packages, scripts" \
    lx unlock shall-never-frozen-zzz

# --- 11b. A manager that could not answer is not one that said no (V.7c) ---
echo "[11b] Silence is not a no"
REAL_CARGO=$(sh -c 'command -v cargo' 2>/dev/null)
# This section silences cargo's search and then asserts that `$PKG` still resolves — which can
# only happen if the backend under test can answer for the name itself. A manager with no
# search probe cannot, and then the only candidates are cargo (silenced on purpose) and silence,
# so the row would be asserting that a refusal is a resolution. Asked of the product the same
# way section 11 asks (#112).
BE_ANSWERS_BARE="$(bare_backend "$BACKEND" "$PKG")"
if [ -z "$REAL_CARGO" ]; then
    soft "no cargo on this host — cannot stage a manager that fails to answer"
elif [ -z "$BE_ANSWERS_BARE" ]; then
    soft "$BACKEND cannot answer for a bare \`$PKG\`, and this section silences the only other candidate — nothing here would be a silent manager"
else
    # Shadow only cargo's *search*, so exactly one candidate in the chain goes silent
    # while the manager under test is untouched.
    #
    # The shim has to be something the host's process launcher will actually run.
    # Windows resolves a bare `cargo` through PATHEXT, so there it must be a `.bat`;
    # every other host resolves the executable bit, and a `.bat` on macOS is an inert
    # file that shadows nothing — so this section staged no silent manager at all, and
    # then reported that the plan failed to mention one.
    SILENT_BIN="${TMPDIR:-/tmp}/shall-it-silent-bin"
    rm -rf "$SILENT_BIN"; mkdir -p "$SILENT_BIN"
    case "$(uname -s 2>/dev/null)" in
        MINGW*|MSYS*|CYGWIN*|Windows_NT)
            printf '@echo off\r\nif "%%1"=="search" (\r\n  echo error: failed to fetch the registry index 1>&2\r\n  exit /b 1\r\n)\r\n"%s" %%*\r\n' \
                "$(cygpath -w "$REAL_CARGO" 2>/dev/null || echo "$REAL_CARGO")" > "$SILENT_BIN/cargo.bat"
            ;;
        *)
            cat > "$SILENT_BIN/cargo" <<EOSHIM
#!/bin/sh
if [ "\$1" = "search" ]; then
    echo "error: failed to fetch the registry index" >&2
    exit 1
fi
exec "$REAL_CARGO" "\$@"
EOSHIM
            chmod +x "$SILENT_BIN/cargo"
            ;;
    esac

    SILENT_CFG="${TMPDIR:-/tmp}/shall-it-silent"
    rm -rf "$SILENT_CFG"; mkdir -p "$SILENT_CFG/modules" "$SILENT_CFG/profiles"
    printf 'cargo\n%s\n' "$BACKEND" > "$SILENT_CFG/priority"
    printf 'Work\n' > "$SILENT_CFG/active"
    printf 'use base\n' > "$SILENT_CFG/profiles/Work"
    printf '%s\n' "$PKG" > "$SILENT_CFG/modules/base.txt"

    silent_lx() {
        env PATH="$SILENT_BIN:$PATH" \
            SHALL_CONFIG_DIR="$(cygpath -w "$SILENT_CFG" 2>/dev/null || echo "$SILENT_CFG")" \
            SHALL_DATA_DIR="$(cygpath -w "$SILENT_CFG/state" 2>/dev/null || echo "$SILENT_CFG/state")" \
            $TO "$SHALL" "$@"
    }
    grep_ok "a plan past a silent manager says which one" "could not answer" \
        silent_lx --dry-run plan
    ok "a sync past a silent manager still resolves" silent_lx -y sync
    # The ruling: it resolved, and wrote nothing down, so the next sync asks again.
    nok "and freezes nothing" sh -c \
        "cat '$SILENT_CFG'/locks/bare.*.toml 2>/dev/null | grep -q '$PKG'"
    rm -rf "$SILENT_BIN" "$SILENT_CFG"
fi

# ==========================================================================
# 12. REAL lifecycle for every other manager on this host
# ==========================================================================
# The container harness sweeps every manager its image ships. A developer's
# machine is not disposable, so the same sweep runs only for managers that
# install per-user and uninstall cleanly. The machine-wide ones are named in
# no_lifecycle_reason and plan-smoked in section 13 instead — an unexplained
# skip is the vacuous check IV.1 bans.
echo "[12] Real lifecycle, every other user-scoped manager on this host"

# The ceiling for the block below. It may only go DOWN; raising it is Q4's item 4 happening.
#
# Was 15, measured: that many backends were in neither `canary()` nor `no_lifecycle_reason()`.
# The nightly of 2026-08-11 printed them by name — `14 backend(s) have no path to a real
# lifecycle (ceiling 15) — cabal composer conda flatpak macports mix nix opam pkg pkg_add pkgin
# snap spack stack` — under a line calling itself the release blocker, and that had been the
# whole of the report for weeks: a count, with no statement about any individual member.
#
# **A count is not an answer, and fourteen unexplained skips is the vacuous check IV.1 bans,
# fourteen times.** Every one of those names now says either what runs it or why nothing here
# can, so the expected count is nought. Derived rather than measured, and stated as such: the
# nightly is what confirms it, and it fails BY NAME if a fifteenth appears.
LIFECYCLE_GAP_CEILING=0
canary() {
    case "$1" in
        scoop)    echo "jq|jq|full|" ;;
        # zoxide, and not jq/rg/fd: those three are this host's scoop, pixi and github canaries,
        # so a leftover from any of them would answer winget's check for it. It is also a
        # portable zip package, which winget installs under the user's own profile with the argv
        # Shall already sends — measured 2026-07-30, install and uninstall both clean, with no
        # `--scope` flag and no elevation.
        #
        # **No binary is asserted, and the reason is not that it is missing.** A winget portable
        # package lands in `%LOCALAPPDATA%\Microsoft\WinGet\Links`, and winget adds that
        # directory to the *persisted* user PATH — `Path environment variable modified; restart
        # your shell to use the new value`. A shell that is already running cannot see it, so
        # `on_path` asks a question whose honest answer is "yes, in your next shell". Nor does
        # the off-PATH fallback apply: that reads Shall's own "installs its executables into
        # DIR, which is not on your PATH" warning, and Shall is right not to print it here —
        # the directory IS on PATH, just not on this process's copy of it.
        #
        # `list --backend winget` is the presence assertion, and the lifecycle still proves
        # install → list → uninstall → gone. Measured by hand 2026-07-30: the alias is created,
        # `winget list` shows it, uninstall removes it, and `winget list` then finds nothing.
        winget)   echo "ajeetdsouza.zoxide||full|" ;;
        # Chocolatey only reaches this row on an elevated shell; `no_lifecycle_reason` says so
        # and skips it otherwise. `bat` is nothing else's canary on this platform.
        #
        # It is NOT dependency-free, and the line that said so was never measured: an elevated
        # `choco install -y bat` pulls eleven packages — three chocolatey extensions, five KB
        # hotfixes, `less` and `vcredist140` — and any one of them can fail or ask for a reboot
        # while `bat` itself never installs. That is the whole of what CI 30684191791 found, and
        # it is why the canary stays as it is: a dependency-free package would pass this row
        # without ever exercising the path that broke.
        choco)    echo "bat|bat|full|" ;;
        # A PowerShell module, so there is no binary on PATH — the field is empty rather than
        # faked, and `list --backend psresource` is the presence assertion.
        psresource) echo "powershell-yaml||full|" ;;
        # **One binary name per backend.** `cowsay` was the canary for npm, pnpm, yarn AND bun,
        # and `pycowsay` for both pipx and uv — so whichever installed first owned the name and
        # the others' PATH checks passed on somebody else's binary. G-3 made that visible
        # (`pnpm: cowsay resolves to .../bun/bin/cowsay, which was already there`) and the fix
        # is a distinct canary per backend, not a weaker check. Each binary was verified from
        # the registry (`npm view <pkg> bin`) rather than assumed.
        npm)      echo "cowsay|cowsay|full|" ;;
        pnpm)     echo "json|json|full|" ;;
        yarn)     echo "catj|catj|full|" ;;
        bun)      echo "sort-package-json|sort-package-json|full|" ;;
        pipx)     echo "pycowsay|pycowsay|full|" ;;
        uv)       echo "pyjokes|pyjoke|full|" ;;
        gem)      echo "colorize||full|" ;;
        cargo)    echo "hexyl|hexyl|full|" ;;
        github)   echo "sharkdp/fd|fd|full|fd" ;;
        # The three the disposable-host rule opened up. Each is a manager that works fine here
        # and was declined out of respect for the developer's machine, so each gets a canary
        # that only runs where `disposable_host` is true.
        #
        # No binary check on any of them: a pip module, a VS Code extension and an Emacs package
        # are none of them a program on PATH, and asserting one would be asserting a guess.
        # `list` is the presence proof, as it is for `helm` and `mise`.
        pip)      echo "six||full|" ;;
        vscode)   echo "ms-python.python||full|" ;;
        emacs)    echo "hydra||full|" ;;
        # A pinned release asset, so a red run means one thing. The list-token is the name Shall
        # records for a `web:` install, which is derived from the URL rather than chosen here.
        web)      echo "https://github.com/bootandy/dust/releases/download/v1.1.1/dust-v1.1.1-x86_64-pc-windows-msvc.zip|dust|full|dust" ;;
        mise)     echo "jq||full|" ;;
        asdf)     echo "jq||full|" ;;
        brew)     echo "wget|wget|full|" ;;
        # Each of these installs into a per-user directory (~/go/bin, ~/.dotnet/tools,
        # ~/.pub-cache/bin, ~/.pixi/bin, ~/.nimble/bin), so a real lifecycle here leaves
        # nothing behind outside the developer's own profile.
        go)       echo "golang.org/x/example/hello|hello|full|hello" ;;
        dotnet)   echo "dotnetsay|dotnetsay|full|" ;;
        pub)      echo "sass|sass|full|" ;;
        pixi)     echo "ripgrep|rg|full|" ;;
        nimble)   echo "nimjson|nimjson|full|" ;;
        luarocks) echo "luafilesystem||full|" ;;
        # A helm plugin installs under the user's own helm data dir and reaches PATH
        # through nothing — it is run as `helm diff` — so no binary is asserted.
        helm)     echo "secrets||full||@url=https://github.com/jkroepke/helm-secrets,unverified" ;;
        krew)     echo "ns|kubectl-ns|full|" ;;
        *)        echo "" ;;
    esac
}

# True when this process can write the machine-wide locations an installer needs. `net session`
# is the cheapest reliable answer on a shell that has no `id -u` worth trusting: it needs the
# Server service and fails with "Access is denied" for a non-elevated token.
is_elevated() {
    net session >/dev/null 2>&1
}

# Is this host disposable — a runner that is destroyed after the job, rather than somebody's
# machine?
#
# Four exemptions below are host-RESPECT rather than impossibility: Shall can install a VS Code
# extension, an Emacs package or a system-Python module perfectly well, and this sweep declines
# to do it on a developer's box because it would leave their editor and their Python changed.
# On a runner there is nobody to inconvenience, and `Q4` is explicit that an exemption must be
# something the harness genuinely cannot do — not something it would rather not.
#
# Detected, never assumed: `CI` is set by GitHub Actions and by every other runner worth the
# name, and a developer who wants the wide sweep can set it for one run.
disposable_host() { [ -n "${CI:-}" ]; }

no_lifecycle_reason() {
    case "$1" in
        # winget, choco and psresource were excused here until 2026-07-30 on the grounds that
        # they touch the real machine — which is true of scoop, npm and cargo too, and those
        # have had real lifecycles all along. The owner ruled the excuse away: install and
        # uninstall, like every other manager. What is left is DETECTED rather than assumed, so
        # a host that can run one gets a real lifecycle and only a host that genuinely cannot
        # prints a reason. An assumed skip is a check nobody will ever revisit.
        choco)      is_elevated || echo "chocolatey writes to C:\\ProgramData and this shell is not elevated, so the install would fail on permissions rather than on anything Shall did — re-run from an elevated shell to lifecycle it" ;;
        psresource) powershell -NoProfile -Command "exit (\$null -eq (Get-Command Install-PSResource -ErrorAction SilentlyContinue))" >/dev/null 2>&1 \
                        || echo "this host has no PSResourceGet cmdlets, so there is no manager here to lifecycle — Shall's own health check prints the one command that installs it" ;;
        mas)        echo "needs a signed-in App Store account — plan-smoked instead" ;;
        pip)        disposable_host || echo "installs into the system Python this host runs on, and this host is somebody's — plan-smoked instead" ;;
        link)       echo "a dependent statement (link:SRC), not a package name — smoked in 13" ;;
        service)    echo "a dependent statement (service:NAME), and starting one mutates the host" ;;
        setting)    echo "a dependent statement (setting:K @value=), and it writes a live desktop setting" ;;
        # `dir` was in NEITHER table here, and the coverage audit failed it by name on every
        # native sweep once the ceiling reached 0 (#112's third family). The container harness
        # drives it for real — declared, created, mode-asserted, torn down — in its own 14b, on
        # every image. This sweep could too, but the container canary is `dir:PATH @mode=0700`
        # and `@mode=` is refused on Windows (`dir.rs`: "mode ownership permissions are not
        # supported on this platform"), so the shared script would fork the canary per host to
        # drive it. The container's lifecycle is the coverage until that fork is worth having.
        dir)        echo "a dependent statement (dir:PATH), driven with its mode in section 14b of the container harness on every image" ;;
        vscode)     disposable_host || echo "installs an extension into the developer's real editor profile" ;;
        emacs)      disposable_host || echo "installs a package into the developer's real Emacs profile" ;;
        mise|asdf)  disposable_host || echo "rewrites the host's tool-version shims" ;;
        # `web:` had no lifecycle ANYWHERE, and the reason given was "no stable public
        # canary" — which was a search nobody had done rather than a fact. A pinned GitHub
        # release asset is exactly a stable public URL; `dust` is chosen because nothing else
        # in this table installs it, so the binary it leaves cannot be confused with another
        # backend's canary. `appimage` keeps the reason it has: Windows cannot run one.
        appimage)   echo "an AppImage is a Linux artifact; this host cannot run one — lifecycled on the storage image instead" ;;
        # It IS an install target — `btrfs:PATH` runs `subvolume create` — and the sentence that
        # stood here until 2026-07-31 ("a snapshot provider, not an install target") is the one
        # that kept three destructive backends unrun for months. The Linux harness was corrected
        # on 2026-07-30 and this copy was not, which is the twin-site failure this repo keeps
        # finding. What actually excuses it is the machine, not the backend: creating a subvolume
        # needs a real btrfs filesystem, and Windows has none to give.
        btrfs|lvm|zfs) echo "$1 needs a real block device on a Linux filesystem; the privileged \`storage\` image lifecycles it for real, and this host cannot" ;;

        # ---- The fourteen this sweep counted and never named ----------------
        #
        # Every line below is either "another harness runs it" or a confession. A backend that
        # is lifecycled in the `tools` container is NOT untested — it is untested *here*, and
        # saying which is the difference between a coverage gap and a coverage map. The ones
        # with no runner anywhere are the honest half, and they are what the README has to say
        # out loud before a release (Q4).

        # Linux-only, by the kernel and the daemon they need. There is no version of these that
        # runs on macOS or Windows, so this is a wall rather than a cost.
        flatpak)    echo "Flatpak is a Linux runtime with a session bus; this host is not Linux — the container matrix names its own reason for it" ;;
        snap)       echo "snapd is a Linux daemon over systemd; this host is not Linux, and no image in the matrix runs systemd either — argv-tested only, everywhere" ;;

        # No BSD host exists anywhere in this project's CI. Named so the gap is a stated fact
        # rather than an absence somebody has to notice.
        pkg)        echo "FreeBSD's native manager, and there is no FreeBSD host in this matrix at all — argv-tested only, everywhere" ;;
        pkg_add)    echo "OpenBSD's native manager, and there is no OpenBSD host in this matrix at all — argv-tested only, everywhere" ;;
        pkgin)      echo "the pkgsrc binary manager (NetBSD, SmartOS), and there is no pkgsrc host in this matrix at all — argv-tested only, everywhere" ;;

        # **The one on this list a runner could actually attempt**, and nobody has. Written as a
        # cost rather than a wall on purpose: `nix` carried "impossible" for months on reasoning
        # nobody re-derived, and it turned out to be a price (Q17).
        macports)   echo "MacPorts installs a whole second package tree under /opt/local beside Homebrew and has never been attempted on a runner — a cost nobody has priced, not a wall" ;;

        # `nixos:` writes a module into /etc/nixos and hands it to `nixos-rebuild`. That is a
        # property of the operating system, not of the shell: no amount of tooling makes a
        # macOS or Windows host into a NixOS one. The receipt for the lifecycle that HAS been
        # driven, and the one step still open, are in `proving.rs`; `scripts/nix-validate.sh`
        # is what asks a real Nix evaluator about every module this code generates.
        nixos)      echo "declares system state through /etc/nixos and \`nixos-rebuild\`, so it needs the host to BE NixOS — this one is not, and no runner in this matrix is either; scripts/nix-validate.sh evaluates every generated module against real nixpkgs instead" ;;

        # Lifecycled for real in the `tools` container image, which ships each of these and has
        # a canary for it. Installing them here would be testing their installers on somebody's
        # machine, which is what `disposable_host` exists to refuse.
        cabal|composer|conda|mix|nix|opam|spack)
                    echo "$1 gets a real install/list/binary/remove in the \`tools\` container image, which ships it and has a canary for it; installing it here would test its installer rather than Shall" ;;

        # The same image, and the same reason the container harness gives: the toolchain can be
        # baked in, the package's build cannot.
        stack)      echo "a Haskell package builds from source, so the toolchain can be baked into an image and the build cannot — smoked here, and named the same way in the container harness" ;;

        *)          echo "" ;;
    esac
}


# Remove the file this section's own install left behind, and say so.
#
# **The sweep owns what it installs, so it cleans what it installs.** `removal_leaves_binary`
# names the managers whose uninstall keeps its shim, and for *this* section that is the right
# answer: the product said what it left, so the section passes and the file stays.
#
# It is the wrong answer for the next section in the same run, which installs the same canary,
# finds the name resolving exactly where it resolved before, and has nothing left to prove
# delivery with - because Shall's warning about a bin directory is printed only when that
# directory is off PATH, and a leftover shim that resolves is by definition in one that is on
# it. Measured on one Windows host, twice in two runs: `pipx: pycowsay resolves to
# ~/.local/bin/pycowsay, which was already there before this install`, then, after that shim was
# removed by hand, the same line for `nimble: nimjson` (#197).
#
# The evidence is this section's own bookkeeping rather than PATH: `$2` is the resolution read
# BEFORE this section installed anything. Empty means nothing answered to the name then, so a
# file answering to it now was put there by this section and by nothing else. Non-empty is
# somebody else's file, including another manager's, and is left alone.
clear_own_leftover() { # binary prior-resolution
    _col_was="${2:-}"
    [ -n "$_col_was" ] && return 0
    _col_now="$(path_of "$1")"
    [ -n "$_col_now" ] || return 0
    [ -f "$_col_now" ] || return 0
    rm -f "$_col_now" 2>/dev/null || true
    # The twin spelling: nimble writes `nimjson` and `nimjson.cmd`, `path_of` resolves to the
    # `.cmd`, and a bare-name sibling would survive the rm above — leaving the exact shim the
    # next run cannot prove delivery against (#197, measured as the extensionless `nimjson` in
    # ~/.nimble/bin after a green sweep that had removed only its `.cmd` twin).
    _col_stem="${_col_now%.cmd}"; _col_stem="${_col_stem%.exe}"; _col_stem="${_col_stem%.ps1}"
    [ "$_col_stem" = "$_col_now" ] || rm -f "$_col_stem" 2>/dev/null || true
    if [ -e "$_col_now" ] || [ -e "$_col_stem" ]; then
        soft "$1: this run left $_col_now behind and it could not be removed — a second run of this sweep will find the name already resolving there"
    else
        soft "$1: this run's own install left $_col_now behind after the removal; removed, so a second run starts where this one did"
    fi
    return 0
}

# A manager whose `list` answers a different question than its `install`. Named, because
# "the install worked and `list` does not show it" is otherwise indistinguishable from a
# parser that is broken — which is the one thing this section exists to catch.
list_cannot_show() {
    case "$1" in
        cabal) echo "\`cabal list --installed\` reports the GHC package DB (libraries); \`cabal install\` builds an EXECUTABLE into ~/.cabal/bin, which that DB never mentions" ;;
        *)     echo "" ;;
    esac
}

# Did the install DELIVER anything? The manager's exit code is its opinion, not evidence.
#
# **This gate was written for the container harness and never came here.** `install_delivered`
# lives in `docker/integration/run-in-container.sh`, where an install that returned 0 having
# delivered nothing was scored as a real lifecycle and every removal check below it passed
# vacuously. The sibling harness kept the old shape — "PASS <be> installed <pkg> for real" on
# rc=0 alone — so on Windows every manager could report an install that put nothing on the
# machine, and the two checks after it (the listing and the PATH) were the only witnesses, both
# of them reported as failures without the evidence that would say which one was broken.
#
# **Both witnesses are asked, and neither returns early.** The listing matching is not evidence
# that the binary arrived, and the binary arriving is not evidence that the listing works; a
# backend needs one of them, and the gate says which.
install_delivered() { # backend
    _id_be="$1"
    _id_arrived=0
    # The listing is captured rather than piped, because a failure here is the one place the
    # reader needs to see what Shall said — and `grep_ok` throws the output away by design.
    _id_list=/tmp/itw-listing.txt
    # A lister that cannot speak for its backend is not evidence against it, so its listing is
    # not asked; the binary is the only witness it has.
    if [ -z "$(list_cannot_show "$_id_be")" ]; then
        lx list --backend "$_id_be" >"$_id_list" 2>&1
        # **A listing that does not show the package is printed, not just scored.** "Output
        # missing /x/" says what the check wanted; what Shall actually said is the diagnosis,
        # and it is the one thing this gate exists to make visible.
        if grep_ok "$_id_be: list shows $ctok" "$ctok" cat "$_id_list"; then
            _id_arrived=1
        else
            echo "        --- what the listing said ---"
            sed 's/^/        | /' "$_id_list" | head -20
        fi
    fi
    if [ -n "$cbin" ] && assert_binary_reachable "$_id_be" "$cbin" "$LIFELOG" "$_prepath"; then
        _id_arrived=1
    fi
    [ "$_id_arrived" -eq 1 ]
}

# Take a canary's line back out of the manifest.
#
# Every install syncs the WHOLE model, so a line left behind is retried by every backend
# after this one — and they then fail with the FIRST one's error. That happens for two
# reasons and both are by design: a pinned name a manager could not install stays (V.7c),
# and a manager with no uninstall verb cannot take its own line out.
#
# Both halves matter. Deleting the line stops the next sync from re-installing it;
# `unmanage` stops the registry from reporting it as drift and trying to REMOVE it —
# which is the state a failed removal leaves behind, and it fails identically on every
# sync after that.
undeclare_canary() {
    $TO "$SHALL" unmanage "$1" >/dev/null 2>&1 || true
    _imp="$SHALL_CONFIG_DIR/modules/imperative.txt"
    [ -f "$_imp" ] || return 0
    grep -v -F "$1" "$_imp" > "$_imp.tmp" 2>/dev/null
    mv "$_imp.tmp" "$_imp"
}

READY_LIST=$(lx check health 2>/dev/null | grep '^\[READY\]' | awk '{print $2}' | sort)

# And the backends Shall reports as degraded ONLY because a setup step it offers to run has not
# been run (Q10/Q11/Q13). They belong in the lifecycle for the same reason they are degraded:
# `lx -y apply` performs that setup, so leaving them out tests the offer nowhere — which is
# what happened the first night the health check shipped, when `mix` dropped from a real
# lifecycle to a plan-smoke and the run still said PASS.
#
# The sentence is Shall's own (`src/verbs/check.rs`); if it changes, this must change with it,
# which is why it is one grep in one place rather than a pattern in each check.
SETUP_LIST=$(lx check health 2>/dev/null \
    | grep 'before it can install anything' \
    | sed -n 's/.*\] *\([A-Za-z0-9_-]*\).*/\1/p' | sort)
[ -n "$SETUP_LIST" ] && echo "        needs setup, and the sweep exercises it anyway: $(echo $SETUP_LIST | tr '\n' ' ')"
READY_LIST=$(printf '%s\n%s\n' "$READY_LIST" "$SETUP_LIST" | grep -v '^[[:space:]]*$' | sort -u)
echo "        READY backends: $(echo $READY_LIST | tr '\n' ' ')"

lifecycle() {
    be="$1"
    spec="$(canary "$be")"
    cpkg="$(echo "$spec" | cut -d'|' -f1)"
    cbin="$(echo "$spec" | cut -d'|' -f2)"
    cmode="$(echo "$spec" | cut -d'|' -f3)"
    ctok="$(echo "$spec" | cut -d'|' -f4)"
    # `@k=v` appended at INSTALL only: helm installs a plugin from a URL and removes it
    # by name, so the two verbs cannot be handed the same string (U39).
    copts="$(echo "$spec" | cut -d'|' -f5)"
    [ -n "$ctok" ] || ctok="$cpkg"

    echo "    -- $be:$cpkg"
    grep -qx "$be" "$SHALL_CONFIG_DIR/priority" 2>/dev/null || echo "$be" >> "$SHALL_CONFIG_DIR/priority"

    # Same rule as section 5: a canary this host already had must not be taken away.
    had_it=""
    lx list --backend "$be" 2>/dev/null | grep -q "$ctok" && had_it=1
    if [ -n "$had_it" ]; then
        soft "$be: $cpkg is already installed on this host — left alone rather than removed"
        echo "$be" >> "$LEDGER/be-life-partial"
        return 0
    fi

    # Read before the install, because the removal check below is a comparison against
    # it: a name another manager already owns must not be scored as this one's leftover.
    _prepath="$(path_of "$cbin")"
    [ -n "$_prepath" ] && soft "$be: $cbin already resolves to $_prepath — the removal check compares against that, not against absence"

    # A canary left declared makes every LATER backend sync the whole model and fail with THIS
    # one's error — nine identical stack traces under nine different names. So each attempt
    # below clears its own line before the next thing runs.
    _clear_canary() {
        $TO "$SHALL" unmanage "$be:$cpkg" >/dev/null 2>&1 || true
        _imp="$SHALL_CONFIG_DIR/modules/imperative.txt"
        if [ -f "$_imp" ]; then
            grep -v -F "$be:$cpkg" "$_imp" > "$_imp.tmp" 2>/dev/null
            mv "$_imp.tmp" "$_imp"
        fi
    }

    lx -y apply "$be:$cpkg$copts" >/tmp/itw-life.out 2>&1
    lrc=$?
    # **Set here and not only inside `classify_install`, which runs ONLY when the install
    # failed.** Every assertion below reads this to learn where the binary went, and under
    # `set -u` an unset one is not a wrong answer, it is the whole harness dying on the
    # common path - measured, twelve integration jobs red in one nightly. `classify_install`
    # re-points it at the retry's log when a retry is what answered.
    LIFELOG=/tmp/itw-life.out
    if [ "$lrc" -ne 0 ]; then
        # One classifier, shared with section 5. Two copies of this decision is how section 5
        # kept the catch-all for a month after section 12 lost it.
        classify_install "$be" "$be:$cpkg$copts" "$lrc" /tmp/itw-life.out _clear_canary
        case "$CLASS" in
            transient) : ;;   # the retry succeeded; the lifecycle below is answerable
            defect)    echo "$be" >> "$LEDGER/be-life-partial"; _clear_canary; return 1 ;;
            *)         echo "$be" >> "$LEDGER/be-life-partial"; _clear_canary; return 0 ;;
        esac
    fi
    PASS=$((PASS + 1)); echo "  PASS  $be installed $cpkg for real"
    echo "$be" >> "$LEDGER/be-life"

    _nolist="$(list_cannot_show "$be")"
    [ -n "$_nolist" ] && soft "$be: list does not show $ctok — $_nolist"

    # **Did it actually arrive?** The manager's exit code is its opinion, not evidence, and the
    # removal half below answers `nok "$be: $ctok is gone from list"` — a grep that finds
    # nothing, which passes on a package that was never here.
    #
    # So the two witnesses are asked first, and their answer decides whether the rest of the
    # lifecycle can mean anything. When nothing arrived the backend is recorded as UNMEASURED,
    # because this registry answered 0 and served nothing: that is a fact about the machine,
    # and the coverage ratchet must not read it as coverage lost.
    if ! install_delivered "$be"; then
        soft "$be: the install returned 0 and delivered nothing — \`$ctok\` is not in this backend's listing and \`$cbin\` is not on PATH, so the removal half below would have scored a package that was never here"
        echo "$be" >> "$LEDGER/be-life-unmeasured"
        echo "$be" >> "$LEDGER/be-life-partial"
        echo "        --- what the install said ---"
        excerpt "$LIFELOG" 12
        echo "        --- what the listing said ---"
        excerpt /tmp/itw-listing.txt 20
        undeclare_canary "$be:$cpkg"
        return 1
    fi

    if [ "$cmode" = "unsupported" ]; then
        # `fails_saying`, not `grep_ok`: the one site in the sweep whose contract is that the
        # command FAILS. `src/core/exit.rs` makes that exit 1 (`Shall failed — it could not
        # carry the command out`): nothing converged, `apply` does not report, and the guard was
        # never consulted. Read against `grep_ok`'s 0-or-2 this is scored as "it did not
        # answer" (#181).
        fails_saying "$be: removal refused as unsupported, saying so" \
            "not support\|unsupport\|cannot remove\|no remove" \
            lx -y apply "$be:$cpkg" --delete
        # That refusal is correct AND it leaves the line, so take it out by hand.
        clear_own_leftover "$cbin" "$_prepath"
        undeclare_canary "$be:$cpkg"
        return 0
    fi
    ok "$be: uninstall $cpkg" lx -y apply "$be:$cpkg" --delete
    # The removal's own output, before `nok` below overwrites /tmp/itw.out: the leftover check
    # asks whether THIS command named the file a manager's uninstall left behind (#136).
    cp /tmp/itw.out /tmp/itw-remove.out 2>/dev/null || : > /tmp/itw-remove.out
    [ -n "$_nolist" ] || nok "$be: $ctok is gone from list" sh -c \
        "$SHALL list --backend '$be' 2>/dev/null | grep -q '$ctok'"
    [ -n "$cbin" ] && assert_binary_gone "$be" "$cbin" "$_prepath" "$LIFELOG"
    [ -n "$cbin" ] && clear_own_leftover "$cbin" "$_prepath"
    undeclare_canary "$be:$cpkg"
    return 0
}

for be in $READY_LIST; do
    [ "$be" = "$BACKEND" ] && continue          # section 5 already did this one
    reason="$(no_lifecycle_reason "$be")"
    if [ -n "$reason" ]; then
        soft "$be: no real lifecycle here — $reason"
        continue
    fi
    if [ -z "$(canary "$be")" ]; then
        # It still gets a plan-smoke below, so the audit passes — which is the point of
        # saying this out loud: the host could have run it for real and did not.
        soft "$be: READY here and this harness has no canary — it falls through to the plan-smoke, which is weaker than this host could give"
        continue
    fi
    lifecycle "$be"
done

# The dependent statements this harness drives for REAL, as case labels.
#
# Its twin in `docker/integration/run-in-container.sh` holds the same table for the container
# matrix, and `lifecycle_coverage_union_tests` reads BOTH — because a dependent statement can be
# unreachable on one platform and trivial on the other, which is exactly the case here.
dependent_lifecycle() {
    case "$1" in
        setting)  echo "section 12b: written to HKCU, read back, changed, undeclared, reset" ;;
        *)        echo "" ;;
    esac
}

# ==========================================================================
# 12b. A DEPENDENT STATEMENT DRIVEN FOR REAL — setting:
# ==========================================================================
# `setting:` was exempted in both harnesses as *"it writes to a live desktop settings store
# (dconf/gsettings) that no image here runs a bus for"*. True of Linux, and it was never asked
# of Windows: `setting_stores.toml` says the store here is `reg`, which needs no bus, no session
# and no desktop. A per-user value under a key nothing else reads is as harmless as the temp
# directory this harness already writes into.
#
# **The teardown is the half worth having.** Removing a `setting:` line runs the store's `reset`,
# which returns the key to the store's own default — on Windows, `reg delete`. Nothing had ever
# observed that happen against a real registry.
echo "[12b] setting: driven for real, through the Windows registry"
if command -v reg >/dev/null 2>&1; then
    _set_f0=$FAILC
    SET_SUBKEY='Software\ShallIntegrationCanary'
    SET_NAME=Mode
    SET_MOD="$SHALL_CONFIG_DIR/modules/imperative.txt"

    # **`reg` is called through this, because a bare `reg query ... /v NAME` cannot work here.**
    # This harness runs under Git Bash, whose MSYS layer rewrites any argument that looks like an
    # absolute path — and `/v` and `/f` look exactly like one. `reg` then answers `ERROR: Invalid
    # syntax` to every call. Measured on Windows 11: the same query is `Invalid syntax` bare and
    # returns the value under `MSYS_NO_PATHCONV=1`.
    #
    # It cost four wrong verdicts on this section's first night, and only two of them looked like
    # failures. The two `grep_ok`s reported the value missing from a registry that had it; the two
    # `nok` controls — "the value does not exist before sync", "the value is really gone" — PASSED,
    # because a command that always fails is indistinguishable from a key that is really absent.
    # A control satisfied by its own instrument being broken is the vacuous check this repository
    # keeps finding, arriving here as the thing that hid the other two.
    #
    # `scripts/unix-check.sh` already sets this variable for the same reason.
    winreg() { MSYS_NO_PATHCONV=1 reg "$@"; }

    # And the positive control, because the paragraph above is the whole argument for it: prove
    # `reg query` can read a value that certainly exists, before believing it about one that
    # should not. `CurrentVersion\ProgramFilesDir` is present on every Windows since NT.
    grep_ok "reg query can read the registry at all (the control the controls needed)" \
        "REG_SZ" \
        winreg query 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion' /v ProgramFilesDir

    winreg delete "HKCU\\$SET_SUBKEY" /f >/dev/null 2>&1
    # The control: the value must be absent before the sync that writes it, or every assertion
    # below passes over whatever a previous run left behind.
    nok "the registry value does not exist before sync" \
        winreg query "HKCU\\$SET_SUBKEY" /v "$SET_NAME"
    printf 'setting:%s/%s @value=prefer-dark\n' "$SET_SUBKEY" "$SET_NAME" >> "$SET_MOD"
    ok "sync applies a declared setting" lx -y sync
    grep_ok "the value is really in the registry" "prefer-dark" \
        winreg query "HKCU\\$SET_SUBKEY" /v "$SET_NAME"
    # A changed declaration must reach the store. A `setting:` that only ever wrote on first
    # sight would look identical to a working one until the day somebody edited the value.
    grep -v -F "setting:$SET_SUBKEY/$SET_NAME " "$SET_MOD" > "$SET_MOD.tmp" 2>/dev/null
    mv "$SET_MOD.tmp" "$SET_MOD"
    printf 'setting:%s/%s @value=prefer-light\n' "$SET_SUBKEY" "$SET_NAME" >> "$SET_MOD"
    ok "sync applies a CHANGED setting" lx -y sync
    grep_ok "the new value replaced the old one" "prefer-light" \
        winreg query "HKCU\\$SET_SUBKEY" /v "$SET_NAME"
    witness registry-value winreg query "HKCU\\$SET_SUBKEY" /v "$SET_NAME"
    grep -v -F "setting:$SET_SUBKEY/$SET_NAME " "$SET_MOD" > "$SET_MOD.tmp" 2>/dev/null
    mv "$SET_MOD.tmp" "$SET_MOD"
    ok "sync resets a setting whose declaration is gone" lx -y sync
    gone_ok "the value is really gone from the registry" registry-value \
        winreg query "HKCU\\$SET_SUBKEY" /v "$SET_NAME"
    winreg delete "HKCU\\$SET_SUBKEY" /f >/dev/null 2>&1
    # Credited only when the whole block passed: a ledger row written before the assertions
    # is the harness telling the ratchet a number the machine did not give it.
    [ "$FAILC" = "$_set_f0" ] && echo "setting" >> "$LEDGER/be-life"
else
    soft "setting: no \`reg\` on this host, which is not a Windows host — nothing to drive"
fi

# ==========================================================================
# 13. PLAN-SMOKE — every backend this host cannot (or must not) run for real
# ==========================================================================
echo "[13] Plan-smoke, every backend not lifecycled above"

ALL_BACKENDS=$(lx check health --json 2>/dev/null \
    | sed -n 's/.*"backend"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sort -u)
echo "        registered backends: $(echo $ALL_BACKENDS | wc -w)"
ok "check health --json enumerates the registry" test -n "$ALL_BACKENDS"

SMOKE_CFG="${TMPDIR:-/tmp}/shall-it-win-smoke"
rm -rf "$SMOKE_CFG" 2>/dev/null; mkdir -p "$SMOKE_CFG/modules" "$SMOKE_CFG/profiles"
printf 'Work\n' > "$SMOKE_CFG/active"
printf 'use base\n' > "$SMOKE_CFG/profiles/Work"
: > "$SMOKE_CFG/modules/base.txt"
: > "$SMOKE_CFG/priority"
for b in $ALL_BACKENDS; do echo "$b" >> "$SMOKE_CFG/priority"; done

SMOKE_CFG_ARG="$(cygpath -w "$SMOKE_CFG" 2>/dev/null || echo "$SMOKE_CFG")"
SMOKE_DATA_ARG="$(cygpath -w "$SMOKE_CFG/state" 2>/dev/null || echo "$SMOKE_CFG/state")"
smoke_lx() {
    record_argv "$@"
    env SHALL_CONFIG_DIR="$SMOKE_CFG_ARG" SHALL_DATA_DIR="$SMOKE_DATA_ARG" $TO "$SHALL" "$@"
}

smoke_pkg() {
    case "$1" in
        github)   echo "sharkdp/fd" ;;
        go)       echo "golang.org/x/example/hello" ;;
        composer) echo "psr/log" ;;
        emerge)   echo "app-misc/jq" ;;
        vscode)   echo "ms-python.python" ;;
        flatpak)  echo "org.freedesktop.Platform" ;;
        helm)     echo "secrets@url=https://github.com/jkroepke/helm-secrets,unverified" ;;
        # The storage effectors get the same plan-smoke as everything else, carrying the options
        # that make them declarations rather than bare names (Q18). This host has no such
        # filesystem, which is what a plan-smoke is for: the grammar, the planner and the argv
        # are exercised without a device.
        btrfs)    echo "/mnt/fs/data@quota=10G,mount=/srv" ;;
        lvm)      echo "vg0/data@size=10G" ;;
        zfs)      echo "tank/data@quota=10G,mount=/mnt/data" ;;
        web)      echo "https://example.invalid/tool.tar.gz" ;;
        appimage) echo "https://example.invalid/tool.AppImage" ;;
        *)        echo "$PKG" ;;
    esac
}

for be in $ALL_BACKENDS; do
    grep -qx "$be" "$LEDGER/be-life" 2>/dev/null && continue
    case "$be" in
        service)
            printf 'service:Spooler\n' > "$SMOKE_CFG/modules/base.txt"
            answers "service: a service statement parses" smoke_lx check
            ok "service: and reaches a plan" smoke_lx --dry-run sync
            : > "$SMOKE_CFG/modules/base.txt"
            echo "$be" >> "$LEDGER/be-smoke"; continue ;;
        link)
            printf 'link:/etc/hostname @target=/tmp/shall-it-hostname\n' > "$SMOKE_CFG/modules/base.txt"
            answers "link: a link statement parses" smoke_lx check
            ok "link: and reaches a plan" smoke_lx --dry-run sync
            : > "$SMOKE_CFG/modules/base.txt"
            echo "$be" >> "$LEDGER/be-smoke"; continue ;;
        setting)
            printf 'setting:org.gnome.desktop.interface/color-scheme @value=prefer-dark\n' \
                > "$SMOKE_CFG/modules/base.txt"
            answers "setting: a setting statement parses" smoke_lx check
            ok "setting: and reaches a plan" smoke_lx --dry-run sync
            : > "$SMOKE_CFG/modules/base.txt"
            echo "$be" >> "$LEDGER/be-smoke"; continue ;;
    esac
    sp="$(smoke_pkg "$be")"
    # The plan names the package; its options are not part of that name.
    sp_tok="${sp%%@*}"
    if grep_ok "$be: a dry-run install plans $be:$sp" "$be:$sp_tok" \
            smoke_lx --dry-run apply "$be:$sp"; then
        echo "$be" >> "$LEDGER/be-smoke"
    fi
done

# ==========================================================================
# 14. The command surface, RUN — not just `--help`
# ==========================================================================
# 23 of the previous run's 61 checks were `<cmd> --help`, which proves clap is
# wired and nothing else. Every command below is actually executed; the ones that
# cannot be are exempted BY NAME in EXEMPT_CMDS.
echo "[14] Command surface, executed"

ok "vars resolves this machine's variables" lx vars
# `eval` is the one output that will acquire consumers Shall cannot see, so the thing
# asserted is the contract: a top-level schema version.
grep_ok "eval prints a versioned document" '"schema"' lx eval
# `repl` (U34) reads stdin until EOF; a piped session drives the loop and exits, and runs through
# `lx` so the coverage check counts it as really executed, not merely `--help`'d.
if printf ':help\n:vars\n:quit\n' | lx repl >/tmp/it.out 2>&1; then
    PASS=$((PASS + 1)); echo "  PASS  repl evaluates a piped session and exits on EOF (U34)"
else
    FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - repl piped session failed"
    echo "  FAIL  repl piped session"; excerpt /tmp/it.out 4
fi
answers "check unmanaged lists what Shall does not manage" lx check unmanaged
ok "path prints the config repo" lx path
ok "path --explain says which source won" lx path --explain
ok "config show prints the active configuration" lx config show
answers "policy checks the desired state against [guard]" lx policy
# jq arrives via choco AND via the sweep's scoop install, so a cross-provider conflict is
# the CORRECT answer here and exits 2 by design (U21). So is any other collision this used host
# already carries: the report proves the command works, and it does not have to name this
# sweep's canary (see `conflicts_reported`).
_rc=0
lx check conflicts >/tmp/itw.out 2>&1 || _rc=$?
if conflicts_reported "$_rc" /tmp/itw.out; then
    PASS=$((PASS + 1)); echo "  PASS  check conflicts reports cross-backend conflicts"
else
    FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES\n    - check conflicts (rc=$_rc)"
    echo "  FAIL  check conflicts (rc=$_rc)"; excerpt /tmp/itw.out
fi
# `adapters` (S78) — the eight extension surfaces. Twin of the block in
# `docker/integration/run-in-container.sh`; change one, change the other. A fresh machine has no
# `adapters/` directory at all, which is the state almost every machine is in and the one a
# survey must report without complaining about.
grep_ok "adapters names every surface it knows" "firewall" lx adapters
grep_ok "adapters says an unextended machine has extended nothing" "extended nothing" lx adapters
nok_saying "adapters refuses a name that is not a surface, and lists the real ones" "is not an extension surface" lx adapters nosuchsurface
# **The failure a plugin system has that a built-in does not**: a file that is present,
# approved, valid TOML and read by nobody, because the array key is `backends` and the reader
# wants `backend`. Every other signal says fine. `rows in force` is the only one that does not.
mkdir -p "$SHALL_CONFIG_DIR/adapters"
printf '[[backends]]\nname = "mymgr"\n' > "$SHALL_CONFIG_DIR/adapters/backends.toml"
grep_ok "an adapter file nobody approved is reported unapproved" "unapproved" lx adapters backends
lx lock adapters >/dev/null 2>&1
grep_ok "a table nobody opens is 'no rows', not 'in use'" "no rows" lx adapters backends
printf '[[backend]]\nname = "mymgr"\ninstall = "cmd /c exit 0"\n' > "$SHALL_CONFIG_DIR/adapters/backends.toml"
lx lock adapters >/dev/null 2>&1
grep_ok "a row of the right kind is in force" "in use" lx adapters backends
# Malformed degrades rather than refusing (owner ruling, 2026-08-10), and `check adapters` is
# where that fact is an exit code instead of a warning nobody re-reads.
printf 'this is not toml at all\n' > "$SHALL_CONFIG_DIR/adapters/backends.toml"
# Approved first, and that ordering is the point: `standing_of` asks II.12 before it asks the
# parser, so an unapproved file reads `unapproved` whatever is inside it. Without this line the
# check below tests the approval ledger and calls it a parse result.
lx lock adapters >/dev/null 2>&1
grep_ok "an unreadable adapter file is reported malformed" "malformed" lx adapters backends
# The ruling: `sync` degrades rather than refusing. Asserted on the words Shall prints, not on
# exit 0 — a check that only wants exit 0 is a check a do-nothing binary passes, which is what
# the mutation gate exists to say. The exit code half is `a_malformed_adapter_does_not_refuse_a_
# sync` in the Rust suite, where it is a real assertion rather than a survivor.
grep_ok "a malformed adapter warns, naming the file, and the sync goes on" "is not in use" lx sync --dry-run
# The exit code is `a_malformed_adapter_does_not_refuse_a_sync` in the Rust suite. Here it is
# the report, because a `nok` cannot tell a refusal from a crash — which is the second thing the
# mutation gate measures, and it was right about these two as well.
grep_ok "check adapters names a file that is not in force" "not in force" lx check adapters
rm -f "$SHALL_CONFIG_DIR/adapters/backends.toml"
grep_ok "check adapters is clean once the file is gone" "extended nothing" lx check adapters
ok "sbom emits a bill of materials" lx sbom
# `try` rehearses in a container. Named against an image that cannot exist, so the
# answer is a refusal on every host: with no runtime it refuses for want of one, with a
# runtime it refuses for want of the image — and neither spends ten minutes building.
refuses_with_3 "try refuses to rehearse on an image that is not there" lx try --image shall-it-no-such-image
refuses_saying "try's refusal says what it refused" "refusing to rehearse" lx try --image shall-it-no-such-image
# `add` vendors a source's modules. A local path is the network-free case: it copies the
# module in and reports it. The line names the package this run already manages, so
# vendoring it declares nothing new.
SHARE_SRC="${TMPDIR:-/tmp}/shall-it-share"
rm -rf "$SHARE_SRC" 2>/dev/null; mkdir -p "$SHARE_SRC/modules"
printf '%s:%s\n' "$BACKEND" "$PKG" > "$SHARE_SRC/modules/shared.txt"
ok "add vendors a module from a local source" lx add "$SHARE_SRC"
ok "add brought the module file in" test -f "$SHALL_CONFIG_DIR/modules/shared.txt"
nok "add refuses a source that does not exist" lx add "${TMPDIR:-/tmp}/shall-it-no-such-source"
# Proved, then taken back out: a module left behind changes what every section after
# this one plans, and this section is about `add`, not about the model.
rm -f "$SHALL_CONFIG_DIR/modules/shared.txt"
ok "completions powershell generates a script" lx completions powershell
ok "profile list" lx profile list
ok "profile active" lx profile active
ok "profile create scaffolds one" lx profile create HarnessProfile
# "scaffolds" is a claim about the disk and the line above only reads an exit code. Found by
# running this harness against a `shall` that does nothing and exits 0: both `create` checks
# and both `show` checks passed, because not one of the four ever looked at a file.
ok "profile create wrote the profile" test -f "$SHALL_CONFIG_DIR/profiles/HarnessProfile"
ok "profile show reads it back" lx profile show HarnessProfile
ok "module list" lx module list
ok "module create scaffolds one" lx module create harness-module
ok "module create wrote the module" test -f "$SHALL_CONFIG_DIR/modules/harness-module.txt"
ok "module show reads it back" lx module show harness-module
ok "snapshot list" lx snapshot list
ok "schedule list" lx schedule list
ok "service list" lx service list
if lx repo list >/tmp/itw.out 2>&1; then
    PASS=$((PASS + 1)); echo "  PASS  repo list enumerates repositories"
else
    grep_ok "repo list says which backends cannot enumerate" \
        "not supported\|does not support" cat /tmp/itw.out
fi
ok "list enumerates what is installed" lx list
ok "hooks status says which managers are hookable" lx hooks status
ok "hooks shell-init prints the wrapper functions" lx hooks shell-init bash
# `heal` when there is nothing to recover — and the check has to say WHICH, because by the time
# it runs this sweep has deliberately failed an install and that leaves a `Failed` entry in the
# journal, which `get_incomplete_actions` counts as incomplete. The old check asserted rc=0 and
# therefore passed or failed on whether an earlier deliberate failure happened to still be
# there: heads on ubuntu, tails on tools and macOS, in one CI run. Proved not a regression by
# building the pre-session tree in a worktree and getting the same rc=1.
#
# What W36 ruled is what is asserted: heal NAMES what it could not recover and does not exit 0
# while saying so. Both states are legitimate; the two that cannot both be true are not.
# Through `lx`, not `$TO "$SHALL"`: the wrapper is what records a subcommand as EXECUTED,
# and the first version of this check called the binary directly — so the coverage audit
# reported `heal` as only ever --help'd, which is precisely the claim this sweep exists
# to refuse. Measured: `FAIL every subcommand is executed — only --help'd: heal`.
_heal_out=$(lx heal 2>&1); _heal_rc=$?
if printf '%s' "$_heal_out" | grep -q "could not be recovered"; then
    if [ "$_heal_rc" -ne 0 ]; then
        PASS=$((PASS + 1)); echo "  PASS  heal names what it could not recover, and says so in the exit code"
    else
        hard "heal reported an unrecovered operation and exited 0 (W36)"
    fi
elif [ "$_heal_rc" -eq 0 ]; then
    PASS=$((PASS + 1)); echo "  PASS  heal had nothing to recover and said nothing"
else
    hard "heal exited $_heal_rc without naming anything it could not recover"
fi
ok "clean-cache frees archives" lx clean-cache
# **Split in two, and the second half is the one with teeth.** This used to be one check named
# `clean-cache frees archives without removing a package`, which asserted only that the command
# exited 0 — and the "without removing a package" was a claim no command in the line examined.
# It is also a claim this sweep can only sometimes make: section 5 installs its canary back at
# the end, and the canary loop removes what it installed, so whether a package is on the machine
# at this point depends on what the run before it did. The sighting is the question, and the
# harness's own idiom for a survival proof it has no subject for is `soft`, not a pass.
if [ -f "$LEDGER/seen/pkg_binary" ]; then
    stays_ok "and without removing a package" pkg-binary \
        binary_present "$BACKEND" "$PKG" /tmp/itw-life0.out
else
    soft "clean-cache's survival proof — this run left no package installed to spare, so there is nothing to bound"
fi
ok "update refreshes repository metadata" lx update
ok "watch --once runs a single unattended reconcile" lx -y watch --once
ok "search finds something" lx search "$PKG"
# `info` describes what is INSTALLED, so it needs a subject and a manager to ask. Both were
# missing: the canary section before this one removes every package it installs, and the name
# was unpinned — so an absent `$PKG` went through bare-name resolution, which asks the machine
# rather than the verb. Measured on the 2026-11-24 nightly (`45171335650`): `info nimjson`
# exited 1 with "no manager reported `nimjson`, but 2 of them could not be asked" after nimble
# had dropped it, while the same line passed an hour earlier in section 5 when it was installed.
# Pinned and installed, the assertion is about `info` and not about what the run before left.
#
# **An install that fails here is `classify_install`'s to judge, not a `soft` of this line's own.**
# The first version softened it, and the mutation gate answered in the direction that matters: the
# check then reported `soft` against a `shall` that fails everything, so the store of checks that
# CAN go red went from 108 to 107 and the floor refused the change. A conditional that turns a
# broken product into a skip is the defect the mutation gate exists to find, and it found it in
# this file before the fix shipped.
if lx -y apply "$BACKEND:$PKG" >/tmp/itw-reinfo.out 2>&1; then
    ok "info reads a package's metadata" lx info "$BACKEND:$PKG"
    lx -y apply "$BACKEND:$PKG" --delete >/dev/null 2>&1 \
        || soft "$PKG could not be taken back off after the info check — this sweep leaves it installed"
else
    _ri_rc=$?
    classify_install "$BACKEND" "$BACKEND:$PKG" "$_ri_rc" /tmp/itw-reinfo.out
fi
ok "why explains a package's provenance" lx why "$PKG"
ok "lock records installed versions" lx lock
ok "upgrade --dry-run previews" lx --dry-run upgrade
ok "remove-orphans previews without removing" lx --dry-run remove-orphans
ok "activate converges onto the named profiles" lx -y activate Main
ok "deactivate previews dropping one" lx --dry-run deactivate HarnessProfile
ok "hold pins a package against bulk upgrade" lx hold "$PKG"
ok "unhold releases it" lx unhold "$PKG"
ok "teleport previews moving a package between managers" lx --dry-run teleport "$PKG" cargo
lx check security >/tmp/itw.out 2>&1; rc=$?
if answered "$rc"; then
    PASS=$((PASS + 1)); echo "  PASS  check security scans for vulnerabilities"
else
    soft "check security ran but could not reach the OSV.dev database"
fi
ok "export writes native manifests" lx export --out "${TMPDIR:-/tmp}/shall-it-win-export"
# PINNED to this host's manager. An unpinned name resolved to a library crate on a
# machine that had cargo and not the tool, so the check failed on the resolver's
# answer rather than on `run`.
ok "run executes inside an ephemeral environment" lx run -p "$BACKEND:$PKG" true

# `plan` exits 2 when it finds work (`H2`, owner 2026-08-13) — it is a read-only command
# that looked, which is what 2 means. `answers` is the helper for exactly that: 0 or 2 is
# an answer, 1 and 3 are not.
answers "plan freezes a reviewable file" lx plan --out "${TMPDIR:-/tmp}/shall-it-win-plan.json"
ok "the plan file exists" test -f "${TMPDIR:-/tmp}/shall-it-win-plan.json"
ok "execute reads a saved plan" lx --dry-run execute "${TMPDIR:-/tmp}/shall-it-win-plan.json"

# `edit` shells out to $VISUAL/$EDITOR; `true` is an editor that exits 0.
record_argv edit priority
ok "edit opens a file in \$EDITOR" env EDITOR=true VISUAL=true $TO "$SHALL" edit priority

# reset deletes the registry. The command is exercised through the refusal it owes a
# machine that still has a config repo — running it for real would end the run.
refuses_with_3 "reset refuses while a config repo still exists" lx reset
refuses_saying "and says --force is what overrides it" "force" lx reset

ok "self-upgrade --check reports the version and source" lx self-upgrade --check

# --- 14b. bundle → restore, the round trip (V.59) -------------------------
echo "[14b] bundle → restore"
BUNDLE_DIR="${TMPDIR:-/tmp}/shall-it-win-bundle"
RESTORE_DIR="${TMPDIR:-/tmp}/shall-it-win-restored"
rm -rf "$BUNDLE_DIR" "$RESTORE_DIR" 2>/dev/null
ok "bundle packs the config" lx bundle --out "$BUNDLE_DIR"
ok "the bundle directory exists" test -d "$BUNDLE_DIR"
mkdir -p "$RESTORE_DIR"
RESTORE_ARG="$(cygpath -w "$RESTORE_DIR" 2>/dev/null || echo "$RESTORE_DIR")"
# The data dir is a SIBLING, not a child: put Shall's state inside the config directory
# and the very first command makes that directory non-empty, so `restore` refuses it —
# and the test for "restores into a clean directory" can never run.
RESTORE_STATE_DIR="${TMPDIR:-/tmp}/shall-it-win-restored-state"
rm -rf "$RESTORE_STATE_DIR" 2>/dev/null
RESTORE_STATE_ARG="$(cygpath -w "$RESTORE_STATE_DIR" 2>/dev/null || echo "$RESTORE_STATE_DIR")"
restore_lx() {
    env SHALL_CONFIG_DIR="$RESTORE_ARG" SHALL_DATA_DIR="$RESTORE_STATE_ARG" $TO "$SHALL" "$@"
}
record_argv restore "$BUNDLE_DIR"
ok "restore into a clean config directory" restore_lx restore "$BUNDLE_DIR"
answers "the restored model parses" restore_lx check
refuses_with_3 "restore refuses a config directory that is not empty" restore_lx restore "$BUNDLE_DIR"
ok "and --force overrides it" restore_lx restore "$BUNDLE_DIR" --force

# The two destinations a rename cannot replace on Windows: a read-only file, and a symlink to a
# directory. Both are `Access is denied` there and both succeed on Unix, so only this leg can
# say whether `restore` still writes over them.
RESTORE_OVER="$(cd "$BUNDLE_DIR" && ls modules/*.txt 2>/dev/null | head -1)"
if [ -n "$RESTORE_OVER" ]; then
    printf '# not the bundle\n' > "$RESTORE_DIR/$RESTORE_OVER"
    chmod 444 "$RESTORE_DIR/$RESTORE_OVER"
    ok "restore --force writes over a read-only file" restore_lx restore "$BUNDLE_DIR" --force
    ok "and the file holds the bundle's bytes" cmp -s "$BUNDLE_DIR/$RESTORE_OVER" "$RESTORE_DIR/$RESTORE_OVER"

    LINKED_DIR="${TMPDIR:-/tmp}/shall-it-win-linked-dir"
    rm -rf "$LINKED_DIR" 2>/dev/null; mkdir -p "$LINKED_DIR"; printf 'keep\n' > "$LINKED_DIR/inside"
    chmod 644 "$RESTORE_DIR/$RESTORE_OVER" 2>/dev/null; rm -f "$RESTORE_DIR/$RESTORE_OVER"
    case "$(uname -s 2>/dev/null)" in
        MINGW*|MSYS*|CYGWIN*|Windows*)
            # Git Bash's `ln -s` copies instead of linking. `/D` needs a privilege the hosted
            # runner has and a person's machine may not, so a junction is the second try.
            _over_w="$(cygpath -w "$RESTORE_DIR/$RESTORE_OVER")"; _dir_w="$(cygpath -w "$LINKED_DIR")"
            MSYS_NO_PATHCONV=1 cmd /c mklink /D "$_over_w" "$_dir_w" >/dev/null 2>&1 \
                || MSYS_NO_PATHCONV=1 cmd /c mklink /J "$_over_w" "$_dir_w" >/dev/null 2>&1 ;;
        *) ln -s "$LINKED_DIR" "$RESTORE_DIR/$RESTORE_OVER" ;;
    esac
    if [ -f "$RESTORE_DIR/$RESTORE_OVER/inside" ]; then
        ok "restore --force writes over a symlink to a directory" restore_lx restore "$BUNDLE_DIR" --force
        ok "and the file holds the bundle's bytes" cmp -s "$BUNDLE_DIR/$RESTORE_OVER" "$RESTORE_DIR/$RESTORE_OVER"
        ok "and the directory it pointed at is as it was" test -f "$LINKED_DIR/inside"
    else
        hard "no symlink to a directory could be made, so restore over one was not run"
    fi
else
    hard "the bundle holds no module, so restore over a read-only file and over a symlink was not run"
fi

# --- 14c. `--help` for the whole surface ----------------------------------
# Kept, but demoted: it catches a subcommand whose clap wiring is broken, and the
# audit below does not accept it as coverage.
echo "[14c] --help across the surface"
HELP_CMDS=$("$SHALL" --help 2>&1 | sed -n '/^Commands:/,/^Options:/p' \
    | sed -n 's/^  \([a-z][a-z-]*\) .*/\1/p' | grep -v '^help$' | sort -u)
for c in $HELP_CMDS; do
    ok "\`$c --help\` exists" lx "$c" --help
done

# ==========================================================================
# 14d. A REAL CRASH IN THE MIDDLE OF A TRANSACTION (GRADER §5)
# ==========================================================================
# The twin of `run-in-container.sh`'s 16d, and it is here because a check on one harness is a
# check on one platform — round 7's own finding, about `winget`. The write-ahead log, the
# recovery and the data lock are all cross-platform code with a Windows-specific file layer
# under them, which is exactly where "it works on Linux" stops being evidence.
#
# Three things this platform cannot do, each MEASURED here rather than assumed:
#   * no group kill — `setsid` does not exist on Windows, so the package manager cannot be
#     taken down with Shall and the hostile third iteration the container runs is absent.
#   * no `sudo` section — `run_on` inserts `sudo` only when `!cfg!(windows)`, so there is no
#     privileged path on this platform to drive. Its absence is correct, not a gap.
#   * the canaries are scoop's, because scoop is user-scoped and reversible; a machine-wide
#     manager is not something to crash halfway through on somebody's real computer.
echo "[14d] SIGKILL mid-transaction, then heal"

JOURNAL="$SHALL_DATA_DIR/journal.jsonl"

# How many operations are still OPEN — and the emphasis is the whole point.
#
# `journal.jsonl` is APPEND-ONLY: one line per state change, carrying the same id each time, so
# a single successful install writes `InProgress` and then `Completed` and both lines stay.
# Counting `InProgress` lines therefore answers "how many operations ever started", which on a
# healthy run is every one of them. The first draft of the container twin did exactly that and
# reported 32 operations open on a run where heal had resolved all of them — a finding
# manufactured by the instrument. So the question is about the LAST line for each id.
journal_status_tally() { # awk-condition over the final status of each id
    [ -f "$JOURNAL" ] || { echo 0; return 0; }
    sed -n 's/.*"id":"\([^"]*\)".*"status":"\([^"]*\)".*/\1 \2/p' "$JOURNAL" \
        | awk -v want="$1" '
            { last[$1] = $2 }
            END { n = 0; for (k in last) if (index(want, last[k]) > 0) n++; print n + 0 }'
}
journal_open()       { journal_status_tally "InProgress Abandoned"; }
journal_incomplete() { journal_status_tally "InProgress Abandoned Failed"; }
# Operations the log has closed. The `completed` iteration below kills the run once this
# rises, which is the window neither of the other two can reach: an install the log already
# calls done, in a process that has not yet written the ownership registry.
journal_completed()  { journal_status_tally "Completed"; }
journal_open_names() {
    [ -f "$JOURNAL" ] || return 0
    sed -n 's/.*"id":"\([^"]*\)".*"status":"\([^"]*\)".*/\1 \2/p' "$JOURNAL" \
        | awk '{ last[$1] = $2 } END { for (k in last) if (last[k] == "InProgress" || last[k] == "Abandoned") print "        | " k }'
}

# scoop packages whose binary IS the package name, and none of them another canary here: `jq`
# is scoop's own, `rg` is pixi's, `fd` is github's and `zoxide` is winget's. Two canaries
# sharing a binary name is the G-3 collision by construction.
#
# FILTERED against the machine: this is a developer's real computer, and a package it already
# has is not a transaction step. What is left is what this host can turn into one.
CRASH_PKGS=""
for _c in gron grex tokei; do
    on_path "$_c" || CRASH_PKGS="$CRASH_PKGS $_c"
done
CRASH_N=0
for _c in $CRASH_PKGS; do CRASH_N=$((CRASH_N + 1)); done

# Whether this host can actually INSTALL that fixture, which is a different question from
# whether the binaries are absent from PATH. Set by the control sync below, read by the
# killed-holder recovery check — which declares the same fixture and judges a *sync* by its exit
# code, so a run that failed because the fixture is unavailable would be that sentence about
# something else. Found on the container side, where slackware carries none of its three
# candidates; kept in step here because the two harnesses have the same section and the same
# premise.
CRASH_FIXTURE_OK=0

CRASH_POLL=0.1
sleep 0.1 2>/dev/null || CRASH_POLL=1

crash_declare() {
    for _p in $CRASH_PKGS; do
        grep -qx "$BACKEND:$_p" "$IMPERATIVE" 2>/dev/null || echo "$BACKEND:$_p" >> "$IMPERATIVE"
    done
}
crash_undeclare() {
    [ -f "$IMPERATIVE" ] || return 0
    for _p in $CRASH_PKGS; do
        grep -v -x "$BACKEND:$_p" "$IMPERATIVE" > "$IMPERATIVE.tmp" 2>/dev/null
        mv "$IMPERATIVE.tmp" "$IMPERATIVE"
    done
}
crash_installed() { _n=0; for _p in $CRASH_PKGS; do on_path "$_p" && _n=$((_n + 1)); done; echo "$_n"; }
crash_missing()   { _m=""; for _p in $CRASH_PKGS; do on_path "$_p" || _m="$_m $_p"; done; echo "$_m"; }
# UNINSTALL FIRST, undeclare second. `shall apply --delete` refuses a package no active file
# declares — *"nothing was uninstalled: it is not declared in any active file"* — so taking the
# line out first makes every cleanup refuse. Measured on the container twin, where it cost two
# thirds of the section's coverage before anyone noticed.
crash_wipe() {
    : > /tmp/crash-wipe-win.out
    for _p in $CRASH_PKGS; do
        on_path "$_p" || continue
        {
            echo "--- uninstall $BACKEND:$_p"
            echo "    declared in imperative.txt: $(grep -cx "$BACKEND:$_p" "$IMPERATIVE" 2>/dev/null || echo 0)"
        } >> /tmp/crash-wipe-win.out
        $TO "$SHALL" -y apply "$BACKEND:$_p" --delete >> /tmp/crash-wipe-win.out 2>&1
        echo "    rc=$? and $_p is now $(on_path "$_p" && echo 'STILL on PATH' || echo 'gone')" >> /tmp/crash-wipe-win.out
    done
    crash_undeclare
}

# crash_run <tag> <when>
#   when   `open`       kill the moment the log opens a new entry — the manager may not have started
#          <n>          kill once n of the canaries have reached the filesystem
#          `completed`  kill once the log has CLOSED an operation this run opened
#
# The third one is `S87`'s window, and it is not a variation on the other two. Ownership is
# held in memory through a sync and written to `registry.json` once, at the end; the log is
# written per operation. A kill between those two leaves the package installed, `Completed` in
# the log — so recovery has nothing to replay — and owned by nobody, and the one command for
# removing it then plans no change and reports success. Polling the filesystem cannot aim at
# that window: a canary reaches disk well before its entry closes.
crash_run() {
    _tag="$1"; _when="$2"
    _open_before=$(journal_open)
    _done_before=$(journal_completed)
    crash_declare
    record_argv sync

    # No `timeout` wrapper: killing the wrapper would leave Shall running and this section
    # would then be measuring an orphan. The spin budget below is the bound instead.
    "$SHALL" -y sync >"/tmp/crash-win-$_tag.out" 2>&1 &
    _pid=$!
    _spins=0
    while [ "$_spins" -lt 3000 ]; do
        if [ "$_when" = open ]; then
            [ "$(journal_open)" -gt "$_open_before" ] && break
        elif [ "$_when" = completed ]; then
            [ "$(journal_completed)" -gt "$_done_before" ] && break
        else
            [ "$(crash_installed)" -ge "$_when" ] && break
        fi
        kill -0 "$_pid" 2>/dev/null || break
        sleep "$CRASH_POLL"; _spins=$((_spins + 1))
    done

    _open_at_kill=$(journal_open)
    _done_at_kill=$(journal_completed)
    kill -9 "$_pid" 2>/dev/null
    wait "$_pid" 2>/dev/null

    # The DELTA, not the total: what this iteration is answerable for is what it added.
    _opened=$((_open_at_kill - _open_before))
    _closed=$((_done_at_kill - _done_before))
    if [ "$_when" = completed ]; then
        # This iteration is answerable for a CLOSED operation, not an open one — a kill that
        # leaves nothing open is exactly what it aims at, so measuring it by `_opened` would
        # skip the run every time it worked.
        if [ "$_closed" -lt 1 ]; then
            soft "crash/$_tag: the kill closed no operation in the write-ahead log ($_done_before before, $_done_at_kill after), so this iteration measured nothing"
            crash_wipe
            return 0
        fi
        PASS=$((PASS + 1))
        echo "  PASS  crash/$_tag: SIGKILL landed with $_closed operation(s) closed in the write-ahead log and $_opened still open, with $(crash_installed) of $CRASH_N canaries on disk"
    elif [ "$_opened" -lt 1 ]; then
        soft "crash/$_tag: the kill opened no new entry in the write-ahead log ($_open_before before, $_open_at_kill after), so this iteration measured no recovery"
        crash_wipe
        return 0
    else
        PASS=$((PASS + 1))
        echo "  PASS  crash/$_tag: SIGKILL left $_opened newly-opened operation(s) in the write-ahead log ($_open_at_kill open in all), with $(crash_installed) of $CRASH_N canaries on disk"
    fi

    _hout=$(lx heal 2>&1); _hrc=$?

    if printf '%s' "$_hout" | grep -q "could not be recovered"; then
        if [ "$_hrc" -ne 0 ]; then
            PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: heal named what it could not recover, and said so in the exit code"
        else
            hard "crash/$_tag: heal reported an unrecovered operation and exited 0 (W36)"
        fi
    elif [ "$_hrc" -eq 0 ]; then
        PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: heal recovered the interrupted operation(s)"
    else
        hard "crash/$_tag: heal exited $_hrc without naming anything it could not recover"
    fi

    if printf '%s' "$_hout" | grep -q 'CommandFailed {\|absent_name:\|retry: Permanent\|retry: Transient'; then
        hard "crash/$_tag: heal printed the journal's own struct at the user — $(printf '%s' "$_hout" | grep -o 'CommandFailed {\|absent_name:\|retry: [A-Za-z]*' | head -1)"
    else
        PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: heal's report is in the user's words, not the journal's"
    fi

    _still=$(journal_open)
    if [ "$_still" -gt 0 ] && ! printf '%s' "$_hout" | grep -q "could not be recovered"; then
        hard "crash/$_tag: $_still operation(s) are still open after heal (this crash opened $_opened of them), and heal named none of them"
        journal_open_names | head -5
    else
        PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: nothing is open in the log that heal did not name"
    fi

    answers "crash/$_tag: the model still parses after the crash" lx check

    # **Every canary the crash left on the machine is under management.** `S87`: the ownership
    # registry is written once, at the end of a run, and the log is written per operation — so
    # a kill in between leaves a package installed and owned by nobody, and nothing downstream
    # notices. The sync converges (the package IS installed) and the preview plans nothing
    # (there is nothing to plan); the damage shows up only at the cleanup below, as a removal
    # that reports success and takes nothing away.
    _unowned=""
    for _p in $CRASH_PKGS; do
        on_path "$_p" || continue
        $TO "$SHALL" why "$BACKEND:$_p" 2>&1 | grep -q "not under Shall management" && _unowned="$_unowned $_p"
    done
    if [ -z "$_unowned" ]; then
        PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: every canary the crash left on the machine is under Shall management"
    else
        hard "crash/$_tag: the crash left$_unowned installed and under nobody's management, so the command for removing them will report success and take nothing away"
    fi

    if lx -y sync >"/tmp/crash-conv-win-$_tag.out" 2>&1 && [ "$(crash_installed)" -eq "$CRASH_N" ]; then
        PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: the sync after the crash converged onto all $CRASH_N canaries"
        # Asked of the PLAN, not of a phrase: a converged machine that also reports one
        # protected package it left alone prints a different sentence and has done nothing
        # wrong. What "nothing left to do" means is zero planned changes.
        lx --dry-run sync >"/tmp/crash-plan-win-$_tag.out" 2>&1
        if ! grep -q "Planned changes" "/tmp/crash-plan-win-$_tag.out" \
           || grep -qi "already up to date\|nothing to do" "/tmp/crash-plan-win-$_tag.out" \
           || grep -q "install 0 *remove 0" "/tmp/crash-plan-win-$_tag.out"; then
            PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: and the preview after that plans no change at all"
        else
            hard "crash/$_tag: a converged machine still has a plan — $(grep -i 'install\|remove' "/tmp/crash-plan-win-$_tag.out" | head -2 | tr '\n' ' ')"
        fi
    else
        hard "crash/$_tag: the sync after the crash did not converge — still missing:$(crash_missing)"
        excerpt "/tmp/crash-conv-win-$_tag.out" 6
    fi

    crash_wipe
    _left=$(crash_installed)
    if [ "$_left" -eq 0 ]; then
        PASS=$((PASS + 1)); echo "  PASS  crash/$_tag: the canaries are off the machine again"
    else
        hard "crash/$_tag: the cleanup uninstall left $_left of$CRASH_PKGS still on PATH"
        sed 's/^/        | /' /tmp/crash-wipe-win.out
        # The twin of the container's diagnostic: `already up to date` over an installed package
        # is either "Shall thinks it is not installed" or "Shall thinks it is not managed", and
        # only `why` separates them. Added here in the same change, because this branch reported
        # the same sentence on the macOS leg with the same missing fact.
        for _p in $CRASH_PKGS; do
            on_path "$_p" || continue
            echo "        ? why $BACKEND:$_p"
            $TO "$SHALL" why "$BACKEND:$_p" 2>&1 | sed 's/^/        ? /' | head -6
        done
    fi
}

# Before anything is killed: what does the log look like after an ordinary run? Fourteen
# sections of installs and removals have run above this line and every one of them either
# finished or failed, and both outcomes close their entry.
_baseline_open=$(journal_open)
_baseline_total=$(journal_status_tally "InProgress Abandoned Failed Completed Recovered")
if [ "$_baseline_total" -lt 1 ]; then
    # An audit of an empty set passes without examining anything — the collapse
    # `too_few_to_audit` exists for, and the one check of this kind that survived a shall
    # which fails everything on the container twin.
    hard "journal: the write-ahead log has no entries at all after fourteen sections of installs and removals — nothing recorded an operation, so there is nothing to audit"
elif [ "$_baseline_open" -eq 0 ]; then
    PASS=$((PASS + 1)); echo "  PASS  journal: an ordinary run left nothing open in the write-ahead log ($_baseline_total recorded, $(journal_incomplete) failed-and-retryable)"
else
    hard "journal: $_baseline_open operation(s) are still open in the write-ahead log and nothing crashed"
    journal_open_names | head -5
fi

# An entry `heal` cannot act on AT ALL — the branch a crash cannot produce on its own. Built
# from a REAL journal line with its backend renamed, never hand-written: an `Install` entry
# that omits `options` lands in the corrupt-log branch instead.
_ghost="$(grep '"action":{"Install"' "$JOURNAL" 2>/dev/null | tail -1)"
if [ -z "$_ghost" ]; then
    soft "heal: no real install entry to build an unreachable one from, so the silent-skip branch was not driven"
else
    printf '%s\n' "$_ghost" \
        | sed -e 's/"id":"[^"]*"/"id":"shallnosuchmgr:ghost:00000000000000000000000000000001"/' \
              -e 's/"backend":"[^"]*"/"backend":"shallnosuchmgr"/g' \
              -e 's/"name":"[^"]*"/"name":"ghost"/' \
              -e 's/"status":"[^"]*"/"status":"InProgress"/' \
        >> "$JOURNAL"
    _hout=$(lx heal 2>&1); _hrc=$?
    if printf '%s' "$_hout" | grep -q "shallnosuchmgr"; then
        PASS=$((PASS + 1)); echo "  PASS  heal: an operation it cannot act on is named rather than skipped in silence"
    else
        hard "heal: an entry naming a manager this machine does not have was skipped without a word (rc=$_hrc)"
        printf '%s\n' "$_hout" | tail -4 | sed 's/^/        | /'
    fi
    if [ "$_hrc" -ne 0 ]; then
        PASS=$((PASS + 1)); echo "  PASS  heal: and it says so in the exit code rather than reporting success"
    else
        hard "heal: an operation was left unresolved and heal exited 0 (W36's family)"
    fi
    # Taken back out AFTER the assertions, never before one.
    grep -v shallnosuchmgr "$JOURNAL" > "$JOURNAL.tmp" 2>/dev/null
    mv "$JOURNAL.tmp" "$JOURNAL"
fi

if [ "$CRASH_N" -lt 2 ]; then
    soft "crash/heal: this host already has gron, grex and tokei, so a sync over them is not a multi-step transaction — named rather than run vacuously"
else
    # The control. If this cannot converge the fixture is wrong, and every iteration below
    # would be measuring the fixture instead of the write-ahead log.
    crash_declare
    if lx -y sync >/tmp/crash-control-win.out 2>&1 && [ "$(crash_installed)" -eq "$CRASH_N" ]; then
        PASS=$((PASS + 1)); echo "  PASS  crash/heal: the control sync installs all $CRASH_N canaries ($CRASH_PKGS)"
        CRASH_FIXTURE_OK=1
        crash_wipe
        crash_run open open
        crash_run midway 1
        # And the one neither of those can reach: the log has CLOSED an operation, and the run
        # has not yet written down what it owns (`S87`).
        crash_run completed completed
        soft "crash/groupkill: Windows has no \`setsid\`, so Shall cannot be put in a process group of its own and the package manager cannot be killed with it — the container twin runs that iteration"
    else
        soft "crash/heal: the control sync did not install$CRASH_PKGS on this host, so the crash loop has no fixture — $(tail -c 300 /tmp/crash-control-win.out | tr '\n' ' ')"
        crash_wipe
    fi
fi

# ==========================================================================
# 14e. TWO RUNS AT ONCE, AND KILLING THE ONE THAT HOLDS THE LOCK (GRADER §6)
# ==========================================================================
# `DataLock` is an OS lock on an open handle, and on Windows that is a different kernel
# primitive from the one the container twin exercises. Both were asserted only by unit tests
# inside ONE process, which is the one place a file lock cannot fail.
#
# The holder is a real Shall rather than a `flock`. `flock` exists in this shell, but it locks
# through the POSIX emulation layer and Shall locks through `fs2` — whether those two contend
# is an assumption, and an unverified assumption in the holder makes every assertion below a
# statement about MSYS. A real Shall holder needs no such belief.
echo "[14e] Two runs at once, and killing the lock holder"

LOCKOWNER="$SHALL_DATA_DIR/shall.lock.owner"
since() { echo $(( $(date +%s) - $1 )); }

if [ "$CRASH_N" -lt 1 ]; then
    soft "two-writers: no free canary on this host, so a holding sync would have no work and could not be caught holding"
else
    rm -f "$LOCKOWNER"
    crash_declare
    "$SHALL" -y sync >/tmp/lock-holder-win.out 2>&1 &
    _holder=$!
    _spins=0
    while [ "$_spins" -lt 600 ] && [ ! -s "$LOCKOWNER" ]; do
        kill -0 "$_holder" 2>/dev/null || break
        sleep "$CRASH_POLL"; _spins=$((_spins + 1))
    done

    if [ ! -s "$LOCKOWNER" ] || ! kill -0 "$_holder" 2>/dev/null; then
        soft "two-writers: the holder finished before it could be caught holding, so there was nothing to contend with"
        kill -9 "$_holder" 2>/dev/null; wait "$_holder" 2>/dev/null
    else
        _stamp="$(cat "$LOCKOWNER")"
        if printf '%s' "$_stamp" | grep -q "pid"; then
            PASS=$((PASS + 1)); echo "  PASS  lock: the holder published its own command and pid — $_stamp"
        else
            hard "lock: the holder's stamp names no pid — it says '$_stamp'"
        fi

        # A second writer, while the first is demonstrably holding. Waiting with no reason given
        # is indistinguishable from hanging, so the message is the assertion.
        _t0=$(date +%s)
        $TO "$SHALL" -y sync >/tmp/two-writers-win.out 2>&1
        _rc=$?
        _waited=$(since "$_t0")
        if grep -q "waiting for the data directory" /tmp/two-writers-win.out; then
            PASS=$((PASS + 1)); echo "  PASS  two-writers: the second run announced the wait instead of going quiet (${_waited}s)"
        elif kill -0 "$_holder" 2>/dev/null; then
            hard "two-writers: a second Shall ran alongside a live one and never named the holder"
            excerpt /tmp/two-writers-win.out 6
        else
            soft "two-writers: the first run finished before the second reached the lock, so there was no overlap to measure"
        fi
        kill -9 "$_holder" 2>/dev/null; wait "$_holder" 2>/dev/null

        # SIGKILL the holder. `Drop` never runs, so the stamp outlives the process that wrote
        # it — and if anything ever decided to wait by reading that FILE rather than by trying
        # the lock, this is where it costs two minutes.
        rm -f "$LOCKOWNER"
        "$SHALL" -y sync >/tmp/lock-holder2-win.out 2>&1 &
        _corpse=$!
        _spins=0
        while [ "$_spins" -lt 600 ] && [ ! -s "$LOCKOWNER" ]; do
            kill -0 "$_corpse" 2>/dev/null || break
            sleep "$CRASH_POLL"; _spins=$((_spins + 1))
        done
        if [ ! -s "$LOCKOWNER" ]; then
            soft "lock: the second holder never published a stamp, so the killed-holder check had no corpse to leave behind"
            kill -9 "$_corpse" 2>/dev/null; wait "$_corpse" 2>/dev/null
        else
            kill -9 "$_corpse" 2>/dev/null; wait "$_corpse" 2>/dev/null
            if [ -s "$LOCKOWNER" ]; then
                PASS=$((PASS + 1)); echo "  PASS  lock: the stamp outlived the process that wrote it, which is the state under test"
            else
                soft "lock: the stamp was already gone after the kill, so the corpse case is weaker than intended"
            fi
            # **The lock is timed by a command whose entire cost IS the lock.**
            #
            # `unlock backends <a name nothing froze>` takes the data lock, writes a ledger and
            # asks no package manager anything, so its duration is the acquisition and nothing
            # else. A sync cannot answer this question, and the container twin proved it: one
            # `zypper` command installing three packages spent 121 seconds of entirely correct
            # work, and a stopwatch over the sync called it the data-lock timeout. This script
            # held the same stopwatch at `>= 30`, four times likelier to fire, and had simply
            # not met a slow enough manager yet.
            #
            # **It runs before `heal`, and that ordering is the positive control.** `heal` is a
            # `Writer`: it takes the data lock for its whole run and `Drop` deletes the stamp. So
            # with `heal` first, the "is the corpse's stamp gone" branch below could never fire —
            # the step added to clear the *manager's* orphaned lock had silently disabled the
            # only evidence that Shall's own lock was ever taken. The probe needs no `heal`,
            # because it never goes near a manager.
            _t0=$(date +%s)
            $TO "$SHALL" -y unlock backends shall-never-frozen-zzz >/tmp/lock-corpse-probe-win.out 2>&1
            _probe=$(since "$_t0")
            if grep -q "waiting for the data directory\|is locked by" /tmp/lock-corpse-probe-win.out 2>/dev/null; then
                hard "lock: taking the lock after a killed holder waited on the data directory — the stale stamp file was believed over the lock (${_probe}s)"
                excerpt /tmp/lock-corpse-probe-win.out 6
            elif [ "$_probe" -ge 30 ]; then
                hard "lock: taking the lock after a killed holder cost ${_probe}s, and this command has no manager work to spend it on"
                excerpt /tmp/lock-corpse-probe-win.out 6
            # **Positive evidence that the lock was taken, not merely that nothing complained.**
            # `DataLock`'s `Drop` deletes the stamp, so the corpse's file is gone once something
            # has taken and released the lock — and is still there if nothing did. Without this
            # the whole branch passed against a stub that does nothing and exits 0, which is a
            # check that cannot fail and therefore proves nothing when it passes.
            elif [ -s "$LOCKOWNER" ]; then
                hard "lock: the killed holder's stamp is still on disk after a run that takes the lock — nothing took and released it, so this check had nothing to measure"
                excerpt /tmp/lock-corpse-probe-win.out 6
            else
                PASS=$((PASS + 1)); echo "  PASS  lock: a killed holder's lock died with it — the next run took it in ${_probe}s and released it"
            fi

            # **The subject here is Shall's own lock, so the package manager's is cleared
            # first.** Killing a holder mid-sync also orphans the manager it had started, which
            # keeps its own lock and leaves it behind — so the sync below would fail on *that*
            # lock and this check would report it as a Shall lock that was not released. The
            # container twin learned this and this script did not, which is the same one-of-two
            # split as the assertion below it. `heal` is the command whose job that repair is
            # (II.50).
            $TO "$SHALL" -y heal >/tmp/lock-corpse-heal-win.out 2>&1 || true
            _t0=$(date +%s)
            $TO "$SHALL" -y sync >/tmp/lock-corpse-win.out 2>&1
            _rc=$?
            _took=$(since "$_t0")
            # **The exit code is asked LAST, and under its own name.** It used to be asked
            # first, so any failure of the sync was reported as a lock that had not been
            # released. The macOS nightly failed exactly that way for six nights running:
            #
            #     FAIL  lock: a run after a killed holder failed (rc=1) instead of taking
            #           the free lock
            #           | Error: `brew` failed (exit 1): No available formula with the
            #             name "tokei@14.0.0".
            #
            # The lock was taken correctly and instantly. What failed was a version pin naming
            # a Homebrew formula that does not exist — and the only red line in a 296-assertion
            # run pointed at the wrong mechanism. A check whose name and whose cause are
            # unrelated is the defect `GRADER.md` exists to catch. Two questions, two sentences.
            #
            # The lock question is answered by the message, not by rc and not by the clock: Shall
            # announces its own wait, so a run that was refused by a dead holder's stamp says so.
            # The clock lives on the probe above, where nothing else can spend it.
            if grep -q "waiting for the data directory\|is locked by" /tmp/lock-corpse-win.out 2>/dev/null; then
                hard "lock: the sync after a killed holder waited on the data directory — the stale stamp file was believed over the lock (${_took}s)"
                excerpt /tmp/lock-corpse-win.out 6
            else
                PASS=$((PASS + 1)); echo "  PASS  lock: the sync after a killed holder claimed no wait on the data directory (${_took}s)"
            fi
            # The other question, asked separately because it is a different question — and asked
            # at all only where the fixture it syncs is installable here.
            if [ "$CRASH_FIXTURE_OK" -eq 0 ]; then
                soft "crash-recovery sync: the fixture ($CRASH_PKGS) does not install on this host, so the recovery sync's exit code says nothing about recovery"
            elif [ "$_rc" -ne 0 ] && [ "$_rc" -ne 2 ]; then
                hard "crash-recovery sync: the run after a killed holder failed (rc=$_rc) — the lock was free, so this is a sync defect and not a lock defect"
                echo "        heal said: $(tail -c 300 /tmp/lock-corpse-heal-win.out | tr '\n' ' ')"
                excerpt /tmp/lock-corpse-win.out 6
            fi
        fi
    fi
    crash_wipe
fi

# ==========================================================================
# 15. COVERAGE AUDIT — what did nothing touch? (IV.1)
# ==========================================================================
echo "[15] Coverage audit"

sort -u "$LEDGER/be-life" > "$LEDGER/be-life.u" 2>/dev/null || : > "$LEDGER/be-life.u"
sort -u "$LEDGER/be-life-partial" > "$LEDGER/be-life-partial.u" 2>/dev/null || : > "$LEDGER/be-life-partial.u"
sort -u "$LEDGER/be-smoke" > "$LEDGER/be-smoke.u" 2>/dev/null || : > "$LEDGER/be-smoke.u"
sort -u "$LEDGER/cmd-real" > "$LEDGER/cmd-real.u" 2>/dev/null || : > "$LEDGER/cmd-real.u"

echo "        backends: $(grep -c . "$LEDGER/be-life.u") real lifecycle, \
$(grep -c . "$LEDGER/be-life-partial.u") install-attempted, \
$(grep -c . "$LEDGER/be-smoke.u") plan-smoked"

UNTOUCHED_BE=""
for be in $ALL_BACKENDS; do
    grep -qx "$be" "$LEDGER/be-life.u"         && continue
    grep -qx "$be" "$LEDGER/be-life-partial.u" && continue
    grep -qx "$be" "$LEDGER/be-smoke.u"        && continue
    UNTOUCHED_BE="$UNTOUCHED_BE $be"
done
BE_COUNT=$(echo $ALL_BACKENDS | wc -w)
if too_few_to_audit 10 "$BE_COUNT"; then
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES\n    - coverage: the registry came back empty ($BE_COUNT backend(s)) — nothing was audited"
    echo "  FAIL  the registry enumerated $BE_COUNT backend(s); an audit over that examines nothing"
elif [ -n "$UNTOUCHED_BE" ]; then
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES\n    - coverage: backend(s) no lifecycle and no plan-smoke touched:$UNTOUCHED_BE"
    echo "  FAIL  every registered backend is covered — untouched:$UNTOUCHED_BE"
else
    PASS=$((PASS + 1)); echo "  PASS  every registered backend got a lifecycle or a plan-smoke"
fi

# --- the release blocker, counted (Q4) -----------------------------------
# `Q4` (owner, 2026-07-27) REJECTED labelling untested backends "experimental", and the reason
# is the rule: *this codebase does things; it does not cover for not doing them.* A label turns
# an unfinished job into a permanent disclaimer. So a backend with no real lifecycle in an
# automated gate is a **release blocker**, and its item 4 is *no new backend is added until the
# current set passes*.
#
# That ruling says the coverage is tracked in `plan.md`, and it was not — nothing in the repo
# could answer "which registered backends have no path to a real lifecycle at all". The
# per-run audit above cannot: it asks *lifecycle OR plan-smoke*, and a plan-smoke satisfies it.
# The `soft` in section 12 cannot either: it only looks at backends READY on THIS host, so a
# backend that is ready nowhere is never examined anywhere.
#
# Computed here instead, from the two tables that already exist: a backend has a path to a real
# lifecycle if `canary` gives it one, and an accounted-for reason not to if
# `no_lifecycle_reason` names one. In NEITHER table is the gap, and it is named rather than
# counted silently.
#
# A CEILING, ratcheted the same way the mutation budget is: it may only go down. Failing on
# today's number would paint every run red from the first one, which is how a gate becomes
# something people switch off; failing when it RISES is exactly Q4's item 4, enforceable now.
NO_PATH=""
for be in $ALL_BACKENDS; do
    [ -n "$(canary "$be")" ] && continue
    [ -n "$(no_lifecycle_reason "$be")" ] && continue
    NO_PATH="$NO_PATH $be"
done
NO_PATH_N=$(echo $NO_PATH | wc -w)
# An audit over an empty set passes without examining anything (G2), and this one passed
# LOUDLY: under the do-nothing stub `ALL_BACKENDS` is empty, so nothing is in neither table,
# so the count is 0 and the `else` below congratulated the registry that came back blank. The
# mutation gate caught it on the first run after this check was written — 87 survivors against
# a budget of 86 — which is the gate doing to me exactly what it is for.
if too_few_to_audit 10 "$(echo $ALL_BACKENDS | wc -w)"; then
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES
    - coverage: the registry came back empty, so the lifecycle-gap ceiling examined nothing"
    echo "  FAIL  the lifecycle-gap ceiling cannot judge a registry that enumerated nothing"
elif [ -z "${LIFECYCLE_GAP_CEILING:-}" ]; then
    # Unrecorded, and reported as such rather than compared against a number nobody measured —
    # the same branch the real-lifecycle ratchet takes for a host class it has never seen. The
    # registry is platform-conditional (48 backends on Windows, 56 on Linux), so this harness's
    # number has to come from a run of this harness.
    soft "lifecycle-gap ceiling is not recorded for this harness: $NO_PATH_N backend(s) have no path to a real lifecycle —$NO_PATH"
    echo "        record it in this script:  LIFECYCLE_GAP_CEILING=$NO_PATH_N"
elif [ "$NO_PATH_N" -gt "$LIFECYCLE_GAP_CEILING" ]; then
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES
    - coverage: $NO_PATH_N backend(s) have no path to a real lifecycle, over the ceiling of $LIFECYCLE_GAP_CEILING"
    echo "  FAIL  $NO_PATH_N backend(s) can never get a real lifecycle from this harness, and the"
    echo "        ceiling is $LIFECYCLE_GAP_CEILING:$NO_PATH"
    echo "        Q4 item 4: no new backend until the current set passes. Give it a canary, or"
    echo "        name in no_lifecycle_reason() why it cannot have one."
elif [ "$NO_PATH_N" -gt 0 ]; then
    soft "$NO_PATH_N backend(s) have no path to a real lifecycle (ceiling $LIFECYCLE_GAP_CEILING) —$NO_PATH"
    echo "        Q4: this is the release blocker, not a caption. Lower the ceiling as they land."
else
    PASS=$((PASS + 1)); echo "  PASS  every registered backend has a canary or a stated reason it cannot have one"
fi

# --- the real-lifecycle ratchet (G-11) ------------------------------------
# The audit above accepts a plan-smoke as coverage, so a run with 4 real lifecycles and a run
# with 15 both PASS. This asks the other question: did THIS host class do worse than it has
# done before? The floor lives in `scripts/lifecycle-floor.txt` beside the reasoning.
LIFECYCLES=$(grep -c . "$LEDGER/be-life.u")
# Backends whose lifecycle this run could not MEASURE, because the install failed for a reason
# Shall itself classified as passing and a retry did not clear (a rate-limit window, a held
# lock). That is not the same fact as "this host did fewer lifecycles", and the ratchet must not
# confuse them: a GitHub rate limit on the macOS leg dropped the count 8 -> 7 and turned this
# gate red, and the obvious repair — lowering the floor to 7 — would have ratcheted a
# platform's coverage down permanently over a window that had already moved (R-3).
#
# Excused only for a class Shall computed, and only BY NAME, printed below. A backend that
# genuinely broke is classed `permanent` or `unknown`, is scored a defect, and is not in here —
# so a real collapse still fails this check.
sort -u "$LEDGER/be-life-unmeasured" > "$LEDGER/be-life-unmeasured.u" 2>/dev/null || : > "$LEDGER/be-life-unmeasured.u"
UNMEASURED=$(grep -c . "$LEDGER/be-life-unmeasured.u")
# A stable key. `uname -s` on git-bash is `MINGW64_NT-10.0-26200` — a Windows build number,
# so keying on it would mint a fresh host class (and a free pass) at every OS update.
case "$(uname -s 2>/dev/null)" in
    MINGW*|MSYS*|CYGWIN*|Windows*) HOST_OS=windows ;;
    Darwin*)                       HOST_OS=darwin ;;
    Linux*)                        HOST_OS=linux ;;
    *)                             HOST_OS=unknown ;;
esac
# Inside a container the distro is what decides which managers exist, so it is part of the
# class: ubuntu and the `tools` image are not comparable runs.
HOST_FLAVOUR=""
[ -r /etc/os-release ] && HOST_FLAVOUR="-$(. /etc/os-release 2>/dev/null; echo "${ID:-}")"
HOST_CLASS="windows-native-${HOST_OS}${HOST_FLAVOUR}-$([ -n "${CI:-}" ] && echo ci || echo local)"
FLOOR_FILE="$(dirname "$0")/lifecycle-floor.txt"

# Which of the unmeasurable backends this host class is still allowed to excuse, and which of
# them merely could not be measured this time. One answer for both harnesses, in
# `tally_unmeasurable` above, so the two cannot come to different conclusions about one fact.
EXCUSED=0
EXHAUSTED_UNREGISTERED=0
: > "$LEDGER/be-life-drift-unrecorded"
DRIFT_TODAY="$(days_since_epoch "$(date -u +%Y-%m-%d)")"
tally_unmeasurable
while read -r _drift_be; do
    [ -n "$_drift_be" ] || continue
    soft "ecosystem drift: $_drift_be could not be measured on $HOST_CLASS and no register line excuses it"
    echo "        It does NOT count toward the floor below, so the shortfall is reported rather"
    echo "        than absorbed. Write down what you decided by adding to $FLOOR_FILE:"
    echo "            drift $HOST_CLASS $_drift_be $(date -u +%Y-%m-%d)"
done < "$LEDGER/be-life-drift-unrecorded"
MEASURABLE=$((LIFECYCLES + EXCUSED + EXHAUSTED_UNREGISTERED))
if [ -f "$FLOOR_FILE" ]; then
    FLOOR=$(grep -E "^${HOST_CLASS} " "$FLOOR_FILE" 2>/dev/null | awk '{print $2}' | head -1)
    if [ -z "$FLOOR" ]; then
        # The twin of the container branch, uncounted for the same reason: a record that is not
        # there compares nothing. Only `windows-native-windows-local` is recorded, so the CI
        # runner's own class lands here — and as a PASS it was a green check on the leg with no
        # floor at all.
        soft "real-lifecycle ratchet: no record for $HOST_CLASS yet, so nothing was compared"
        echo "        add to $FLOOR_FILE:  $HOST_CLASS $LIFECYCLES"
    elif [ "$MEASURABLE" -lt "$FLOOR" ]; then
        FAILC=$((FAILC + 1))
        FAILED_NAMES="$FAILED_NAMES
    - coverage: $LIFECYCLES real lifecycle(s) on $HOST_CLASS, below the recorded $FLOOR"
        echo "  FAIL  real-lifecycle ratchet: $LIFECYCLES, and $HOST_CLASS has done $FLOOR before"
        echo "        Something stopped running. A plan-smoke satisfies the audit above, so this"
        echo "        is the only check that notices coverage collapsing rather than breaking."
        [ "$EXCUSED" -gt 0 ] && echo "        ($EXCUSED excused by a dated register line, and it was still not enough.)"
        [ "$EXHAUSTED_UNREGISTERED" -gt 0 ] && echo "        ($EXHAUSTED_UNREGISTERED unmeasurable, classed passing by Shall and counted as not this run's coverage)"
    elif [ "$LIFECYCLES" -lt "$FLOOR" ]; then
        # Short of the floor, and the shortfall is exactly the backends nothing could measure.
        # Reported at full volume and never silently: a run that excuses coverage has to say so,
        # or "silent truncation reads as covered everything when it did not".
        soft "real-lifecycle ratchet: $LIFECYCLES of $FLOOR on $HOST_CLASS, and $EXCUSED backend(s) of $UNMEASURED unmeasurable are excused this run"
        echo "        unmeasurable: $(tr '
' ' ' < "$LEDGER/be-life-unmeasured.u")"
        echo "        Each failed a real install for a reason Shall classed as passing, did not"
        echo "        clear on a retry, and carries a \`drift\` line in $FLOOR_FILE. The"
        echo "        floor is NOT lowered for these: the next clear run measures them again, and"
        echo "        register line says for how long, and every run repeats it."
    else
        PASS=$((PASS + 1))
        echo "  PASS  real-lifecycle ratchet: $LIFECYCLES >= $FLOOR recorded for $HOST_CLASS"
        [ "$LIFECYCLES" -gt "$FLOOR" ] &&             echo "        ratchet up:  sed -i 's/^$HOST_CLASS .*/$HOST_CLASS $LIFECYCLES/' $FLOOR_FILE"
    fi
else
    # The twin of the container harness's branch, and it was silent in the same way: one line,
    # tallied nowhere, so a run with the ratchet missing was indistinguishable from a run that
    # passed it (N-5). Here the file sits next to this script, so absence means someone deleted
    # or moved it — which is exactly when a gate must not go quiet.
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES
    - coverage: the real-lifecycle ratchet is not in force ($FLOOR_FILE is missing)"
    echo "  FAIL  real-lifecycle ratchet: $FLOOR_FILE is missing, so nothing checked whether"
    echo "        coverage collapsed. $LIFECYCLES real lifecycle(s) this run, unmeasured against"
    echo "        $HOST_CLASS."
fi

EXEMPT_CMDS="shell history bisect fleet"
exempt_reason() {
    case "$1" in
        shell)   echo "opens an interactive subshell" ;;
        history) echo "an interactive manifest-history TUI" ;;
        bisect)  echo "restores system snapshots, and may need a reboot between steps" ;;
        fleet)   echo "compares machines over SSH; there are no peers here" ;;
        *)       echo "" ;;
    esac
}
for c in $EXEMPT_CMDS; do echo "        exempt: $c — $(exempt_reason "$c")"; done

UNTOUCHED_CMD=""
for c in $HELP_CMDS; do
    grep -qx "$c" "$LEDGER/cmd-real.u" && continue
    case " $EXEMPT_CMDS " in *" $c "*) continue ;; esac
    UNTOUCHED_CMD="$UNTOUCHED_CMD $c"
done
echo "        subcommands: $(echo $HELP_CMDS | wc -w) in --help, \
$(grep -c . "$LEDGER/cmd-real.u") executed, $(echo $EXEMPT_CMDS | wc -w) exempt"
CMD_COUNT=$(echo $HELP_CMDS | wc -w)
if too_few_to_audit 20 "$CMD_COUNT"; then
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES\n    - coverage: --help listed $CMD_COUNT subcommand(s) — nothing was audited"
    echo "  FAIL  --help listed $CMD_COUNT subcommand(s); an audit over that examines nothing"
elif [ -n "$UNTOUCHED_CMD" ]; then
    FAILC=$((FAILC + 1))
    FAILED_NAMES="$FAILED_NAMES\n    - coverage: subcommand(s) only ever reached via --help:$UNTOUCHED_CMD"
    echo "  FAIL  every subcommand is executed — only --help'd:$UNTOUCHED_CMD"
else
    PASS=$((PASS + 1)); echo "  PASS  every non-exempt subcommand was executed, not just --help'd"
fi

# --- Stalls -----------------------------------------------------------------
#
# Soft, not hard: a slow host is not a defect and this must not turn a red run into a red run
# for the wrong reason. But it is never silent — the four stalls that started this were
# invisible in the result line, and a sweep that says `OK` while it sat idle for an hour is
# reporting on a run that did not happen the way it reads.
kill "$STALL_PID" 2>/dev/null; trap - EXIT INT TERM
if [ -s "$STALL_REPORT" ]; then
    STALL_N=$(grep -c '^STALL SNAPSHOT' "$STALL_REPORT" 2>/dev/null || echo 0)
    soft "stall capture: $STALL_N snapshot(s) taken — a call ran past ${STALL_AFTER}s"
    echo "        $STALL_REPORT"
    echo "        Read the child list: a tree at cpuMsInWindow=0 with a live child is Shall"
    echo "        waiting on that child; the child's command line names what was asked."
    # Only the `shall` trees. The report also carries a flat watched-name table whose rows start
    # at column 0, and matching those printed a dozen of the harness's own `bash` processes
    # instead of the wedged process — the one thing this excerpt exists to show.
    grep -E '^(SHALL PID| +pid=.*cpuMsInWindow)' "$STALL_REPORT" | head -12 | sed 's/^/        /'
fi
cleanup_run

# --- Summary ---------------------------------------------------------------
echo "=============================================================="
echo " RESULT  pass=$PASS  fail=$FAILC  soft=$SOFTC"
if [ "$FAILC" -ne 0 ]; then
    printf " FAILURES:%b\n" "$FAILED_NAMES"
    exit 1
fi
echo " OK — every hard check passed."
exit 0

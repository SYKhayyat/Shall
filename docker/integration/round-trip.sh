#!/bin/sh
# ============================================================================
# The round trip: a machine adopts itself, a **fresh machine of the same image**
# syncs the file that came out, and the second one is asserted against the first.
#
#   round-trip.sh adopt <dir>    in a fresh container: init a config, adopt the
#                                machine, export a script, copy the config out
#   round-trip.sh sync  <dir>    in a fresh container of the same image: take that
#                                config, sync it, and check what arrived
#
# WHY THIS IS NOT THE LIFECYCLE HARNESS
#
#   `run-in-container.sh` asserts install → list → remove for every manager, one
#   command at a time. It cannot assert the thing 0.9 promises, because that takes
#   two machines: the one whose declaration was written and the one rebuilt from
#   it. A container is disposable and the image is identical, so two `docker run`s
#   of the same tag give exactly that pair — and the second one starts from the
#   image's packages, not from anything the first one did.
#
#   It is deliberately a separate instrument with a small number of loud claims
#   rather than a section of the lifecycle harness: the harness's section floors
#   are per image and per section, and a mode that ran a third of the sections
#   would either lower them or have to be excused by name on every image.
#
# WHAT IT PROVES, AND WHAT IT DOES NOT
#
#   Proves: `adopt` writes a manifest on a clean machine; `sync` on an identical
#   clean machine converges it; every package line of the native backend ends up
#   installed; and the second `sync` is `already up to date` rather than work
#   repeated — idempotence, which is the difference between converging and merely
#   succeeding once.
#
#   **`adopt` is narrowed to the image's own package manager here, and that is
#   not a shortcut.** A bare `adopt` also writes `service:` lines from the unit
#   files the image ships, and a container has those files but no systemd bus —
#   so `sync` correctly refuses to place them (`systemctl` failed, exit 1) and
#   the round trip would be measuring a container's shape against a laptop's.
#   The full-channel version of this is the VM rehearsal, where the machine has
#   an init; the schedule half is `docker/integration/run-schedules.sh`, which
#   boots systemd as PID 1 for exactly that reason.
#
#   **`check drift` is not asserted, and the reason is the vocabulary.** On the
#   second machine it reports several hundred *undeclared* packages — installed,
#   declared by nothing — which is what any machine is, base packages included;
#   `purge-undeclared` is the opt-in verb for that and the round trip has no
#   business deciding it. What matters is that nothing the config DECLARES is
#   absent, and that is asserted line by line below.
#
#   Does not prove: that a *different* distribution can converge the same file
#   (that is the four-image rehearsal, not this), or anything about a machine the
#   VM harness has not booted.
# ============================================================================
set -u

MODE="${1:?usage: round-trip.sh adopt|sync <dir>}"
DIR="${2:?usage: round-trip.sh adopt|sync <dir>}"
BACKEND="${BACKEND:-apt}"

export SHALL_CONFIG_DIR=/tmp/rt-config
export SHALL_DATA_DIR=/tmp/rt-state
SHALL="${SHALL:-shall}"

PASS=0
FAILC=0
ok() {
    _d="$1"; shift
    if "$@" >/tmp/rt.out 2>&1; then
        PASS=$((PASS + 1)); echo "  PASS  $_d"
    else
        FAILC=$((FAILC + 1)); echo "  FAIL  $_d"; sed -n '1,6p' /tmp/rt.out | sed 's/^/        /'
    fi
}
say() { echo "        $*"; }
pass() { PASS=$((PASS + 1)); echo "  PASS  $1"; }
fail() { FAILC=$((FAILC + 1)); echo "  FAIL  $1"; }

# A command that is *supposed* to answer exit 2: a refusal with a reason, which is what
# `export` does over a config holding a line the format cannot carry. `ok` cannot express
# that — it scores any non-zero as a failure — and a refusal read as a failure is how an
# honest engine comes to look broken.
refused_2() {
    _d="$1"; shift
    "$@" >/tmp/rt.out 2>&1
    _rc=$?
    if [ "$_rc" = 2 ]; then
        PASS=$((PASS + 1)); echo "  PASS  $_d"
    else
        FAILC=$((FAILC + 1)); echo "  FAIL  $_d (exit $_rc, wanted 2)"
        sed -n '1,4p' /tmp/rt.out | sed 's/^/        /'
    fi
}

# Whether the native manager considers a package installed. One row per backend
# this runs on; a backend with no row is a hard failure rather than a silent pass,
# because "the assertion never ran" and "the package arrived" are not the same fact.
installed() {
    case "$BACKEND" in
        apt)    dpkg -s "$1" >/dev/null 2>&1 ;;
        dnf)    rpm -q "$1" >/dev/null 2>&1 ;;
        pacman) pacman -Q "$1" >/dev/null 2>&1 ;;
        apk)    apk info -e "$1" >/dev/null 2>&1 ;;
        zypper) rpm -q "$1" >/dev/null 2>&1 ;;
        *)      return 1 ;;
    esac
}

case "$MODE" in
adopt)
    rm -rf "$SHALL_CONFIG_DIR" "$SHALL_DATA_DIR" "$DIR"
    mkdir -p "$SHALL_CONFIG_DIR" "$SHALL_DATA_DIR" "$DIR"

    ok "a fresh machine has a config to adopt into" "$SHALL" init
    ok "adopt reads this image's packages and writes a manifest" "$SHALL" adopt "$BACKEND"
    ok "the manifest is where adopt said it would be" test -s "$SHALL_CONFIG_DIR/modules/adopted.txt"

    # The claims about the FILE, counted rather than assumed: an adopt that wrote a
    # header and no lines would otherwise pass every assertion above.
    # **Reported, not gated.** A lean image (the fedora one) legitimately adopts two lines and a
    # developer's machine adopts a hundred and nine; a floor over this number would be a rule
    # about how much software an image ships. What is asserted is that the file carries
    # declarations at all, and that at least one of them is a package for this image's manager.
    LINES="$(grep -vcE '^[[:space:]]*(#|$)' "$SHALL_CONFIG_DIR/modules/adopted.txt" || true)"
    say "the manifest carries $LINES line(s)"
    ok "the manifest carries a declaration, not just its header" test "$LINES" -ge 1
    NATIVE="$(grep -cE "^${BACKEND}:" "$SHALL_CONFIG_DIR/modules/adopted.txt" || true)"
    say "of which $NATIVE are ${BACKEND} packages"
    ok "it found packages for this image's own manager" test "$NATIVE" -ge 1

    # `export` writes a script a machine without Shall could run. Its failure mode is
    # a hole it cannot carry, so this is asserted on the artifact rather than the exit.
    # **`export`'s contract, read off the product rather than assumed.** Exit 0 is a script
    # with nothing left out; exit 2 is "it named what a bash script cannot carry", which is
    # most adopted configs (a `schedule:` line is a unit, and the artifact carries commands).
    # `--best-effort` writes the script in that second case and **still exits 2** — a partial
    # answer that says it is partial is what that flag means, and reading its exit 2 as a
    # failure is how an honest engine comes to look broken.
    mkdir -p /tmp/rt-export
    HOLES=0
    "$SHALL" export --from-declaration --format bash --out /tmp/rt-export >/tmp/rt.out 2>&1
    _rc=$?
    case "$_rc" in
        0)
            pass "export wrote a script with nothing left out"
            ;;
        2)
            pass "export named what a bash script cannot carry"
            HOLES=1
            grep -q "cannot carry" /tmp/rt.out ||
                say "warning: the refusal did not say what it could not carry"
            ;;
        *)
            fail "export answered $_rc, which is neither a script nor a refusal"
            sed -n '1,4p' /tmp/rt.out | sed 's/^/        /'
            ;;
    esac

    if [ "$HOLES" = 1 ]; then
        "$SHALL" export --from-declaration --format bash --best-effort --out /tmp/rt-export \
            >/tmp/rt.out 2>&1
        _rc=$?
        if [ -f /tmp/rt-export/bootstrap.sh ]; then
            pass "best-effort wrote the script anyway (exit $_rc, still 2 by design)"
        else
            fail "best-effort wrote no script"
            sed -n '1,4p' /tmp/rt.out | sed 's/^/        /'
        fi
    fi

    ok "the script is there" test -f /tmp/rt-export/bootstrap.sh
    ok "and it starts with a shebang" \
        sh -c 'head -1 /tmp/rt-export/bootstrap.sh | grep -q "^#!"'
    # The artifact is shell: the packages are there as commands, not as `apt:` lines. One name
    # from the manifest is enough — the per-package assertions in the sync half are where the
    # projection is actually judged.
    FIRST="$(grep -E "^${BACKEND}:" "$SHALL_CONFIG_DIR/modules/adopted.txt" |
        sed -E "s/^${BACKEND}:([^ @]+).*/\1/" | head -1)"
    ok "and it carries a package the config declares (${FIRST:-none})" \
        grep -q -- "$FIRST" /tmp/rt-export/bootstrap.sh

    # **The machine says what it can do with a line it cannot place.** The adopted config carries
    # `schedule:` lines from the image's cron files, and a container has no init to hold them —
    # `unplaceable`, by `C67`. The *machine* setting (not the declaration) is what decides whether
    # that stops the run, so it is written into the copy being handed over.
    PREFS="$SHALL_CONFIG_DIR/preferences.toml"
    if [ -f "$PREFS" ] && grep -q '^\[sync\]' "$PREFS"; then
        say "the config already sets [sync]; leaving it as written"
    else
        # **No `continue_past` is needed for a skip** (`C67`): a line this machine cannot
        # express is not a failure, it is a row in the report, and the run exits 0 either way.
        # What is asked for here is `skipped = "all"`, so the rows are listed rather than counted.
        printf '\n[sync]\nskipped = "all"\n' >>"$PREFS"
        say "the config is told to list every line this machine cannot place"
    fi

    cp -a "$SHALL_CONFIG_DIR" "$DIR/config"
    cp /tmp/rt-export/bootstrap.sh "$DIR/bootstrap.sh" 2>/dev/null || true
    say "handing $(find "$DIR/config" -type f | wc -l) file(s) to the other machine"
    ;;

sync)
    test -d "$DIR/config" || { echo "no config at $DIR/config" >&2; exit 1; }
    rm -rf "$SHALL_CONFIG_DIR" "$SHALL_DATA_DIR"
    mkdir -p "$SHALL_DATA_DIR"
    cp -a "$DIR/config" "$SHALL_CONFIG_DIR"

    # **The projection is the whole promise, and every channel skips rather than fails** (`C67`):
    # a container cannot place the `schedule:` lines the image's cron files declare, and that is a
    # skip with a reason — the run converges the packages, reports the rest and exits 0.
    ok "a fresh machine of the same image syncs the adopted config" "$SHALL" sync -y

    # **Every native package line, checked one by one.** A sync that reported success
    # over a package that is not there is the failure this instrument exists for, and
    # a count would not distinguish it from a line the config does not hold.
    MISSING=""
    TOTAL=0
    for pkg in $(grep -E "^${BACKEND}:" "$SHALL_CONFIG_DIR/modules/adopted.txt" |
        sed -E "s/^${BACKEND}:([^ @]+).*/\1/" | sort -u); do
        TOTAL=$((TOTAL + 1))
        installed "$pkg" || MISSING="$MISSING $pkg"
    done
    say "$TOTAL ${BACKEND} package line(s) in the config"
    # A universal over an empty list is not an assertion: a handover whose manifest never named
    # this backend used to pass the package check having inspected nothing.
    ok "the handover holds at least one ${BACKEND} package line" test "$TOTAL" -ge 1
    ok "every one of them is installed on the second machine" test -z "$MISSING"
    test -z "$MISSING" || say "missing:$MISSING"

    # **Idempotence**, which is the half a per-package check cannot see: a second
    # plan over a converged machine holds no change. `sync -n` is the command that
    # says so, and "already up to date" is its own sentence rather than an empty
    # plan, so the assertion is on the sentence.
    "$SHALL" sync -n >/tmp/rt.out 2>&1
    _rc=$?
    # The answer codes are the contract: 0 is a converged plan, 2 is work reported. Anything
    # else is a command that never answered, and must not fall through to a pass.
    if [ "$_rc" -ne 0 ] && [ "$_rc" -ne 2 ]; then
        fail "a second plan answered $_rc, which is neither up to date nor a plan"
        sed -n '1,6p' /tmp/rt.out | sed 's/^/        /'
    elif grep -qi "already up to date" /tmp/rt.out; then
        pass "a second plan over the converged machine is already up to date"
    elif grep -qE "would (install|remove) .*${BACKEND}:" /tmp/rt.out; then
        fail "a second plan still had package work to do"
        grep -E "would (install|remove) .*${BACKEND}:" /tmp/rt.out | head -5 | sed 's/^/        /'
    elif grep -qE "nothing to express|this machine cannot act on|skipped here|installed and declared nowhere" /tmp/rt.out; then
        # Everything left in the plan is a line this machine cannot express (a `schedule:` with
        # no init), which is reported rather than hidden, and is not work a second run could do.
        pass "a second plan has no package work left, only what this machine cannot place"
    else
        fail "a second plan printed neither a converged answer nor a plan listing (exit $_rc)"
        sed -n '1,6p' /tmp/rt.out | sed 's/^/        /'
    fi
    ok "check config is clean" "$SHALL" check config
    ;;

*)
    echo "usage: round-trip.sh adopt|sync <dir>" >&2
    exit 2
    ;;
esac

echo " RESULT  pass=$PASS  fail=$FAILC"
if [ "$FAILC" -ne 0 ]; then
    exit 1
fi
exit 0

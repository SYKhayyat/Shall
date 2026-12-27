#!/usr/bin/env bash
# **One question, on a machine that can answer it** (`#220`): does a declared schedule become a
# real systemd timer, and does undeclaring it take that timer away again?
#
# Every other integration image answers "no systemd here", so `src/app/scheduler/systemd.rs` —
# the only provisioner there is — was exercised by the hermetic suite's mock and by nothing else.
# The mock proves the plan half; this proves the placement.
#
# Run it as the entrypoint of `Dockerfile.systemd`, privileged, with systemd as PID 1:
#
#   docker run -d --privileged --cgroupns=host --name shall-systemd \
#     -v /sys/fs/cgroup:/sys/fs/cgroup:rw shall-it-systemd
#   docker exec shall-systemd /usr/local/bin/run-schedules.sh
#
# Every check prints `ok` or `FAIL`; a `skip` says what was missing and is not a pass. The exit
# code is non-zero if any check ran and failed, or if no systemd was reachable to ask — a run
# with zero checks is not a green step. `--allow-skip` is the explicit local-use opt-out.
set -u
allow_skip=0
for arg in "$@"; do
    case "$arg" in
        --allow-skip) allow_skip=1 ;;
        *) echo "FAIL  unknown argument: $arg" >&2; exit 2 ;;
    esac
done

pass=0
fail=0
skip=0
ok()   { echo "ok    $1"; pass=$((pass + 1)); }
bad()  { echo "FAIL  $1"; fail=$((fail + 1)); }
na()   { echo "skip  $1 — $2"; skip=$((skip + 1)); }

SHALL=${SHALL:-$(command -v shall || true)}
if [ -z "$SHALL" ]; then
    echo "FAIL  no \`shall\` binary in this image"
    exit 1
fi

# ---------------------------------------------------------------- is there a systemd to ask?
#
# `is-system-running` answers `running`/`degraded` when systemd is PID 1 and `offline` when
# something else is, which is the exact distinction this image exists to make. Anything else
# (starting, maintenance) is waited out briefly: a container that was just started is often
# still converging, and "not ready yet" is not "not there".
state=""
for _ in 1 2 3 4 5 6 7 8 9 10; do
    state=$(systemctl is-system-running 2>/dev/null || true)
    case "$state" in
        running|degraded) break ;;
        offline|unknown|"") state=""; break ;;
    esac
    sleep 3
done
if [ -z "$state" ] || [ "$state" = "offline" ] || [ "$state" = "unknown" ]; then
    na "a schedule reaches a real systemd" \
       "this container has no systemd as PID 1 (run it privileged, with /sbin/init), so the only provisioner there is cannot be asked"
    echo
    echo "summary: $pass passed, $fail failed, $skip skipped (no systemd to ask)"
    [ "$allow_skip" = 1 ] && exit 0
    exit 1
fi

# ---------------------------------------------------------------- a user with a session bus
#
# **Shall's schedules are `--user` timers** (`src/app/scheduler/systemd.rs`): units under
# `~/.config/systemd/user`, enabled with `systemctl --user`. That needs a user manager and its
# bus, and root in a container has neither. So the question is asked as an ordinary user whose
# manager lingering starts at once, the way a logged-in desktop user has one. `dbus-user-session`
# in the image is what gives that manager a bus at `/run/user/UID/bus`.
USER_NAME=schedtest
id "$USER_NAME" >/dev/null 2>&1 || useradd -m -s /bin/bash "$USER_NAME"
USER_ID=$(id -u "$USER_NAME")
USER_HOME=$(getent passwd "$USER_NAME" | cut -d: -f6)
loginctl enable-linger "$USER_NAME"
bus="/run/user/$USER_ID/bus"
for _ in $(seq 1 30); do
    [ -S "$bus" ] && break
    sleep 1
done
if [ ! -S "$bus" ]; then
    bad "no user bus at $bus after enabling linger for $USER_NAME: $(systemctl status "user@$USER_ID.service" --no-pager 2>&1 | tail -5)"
    echo
    echo "summary: $pass passed, $fail failed, $skip skipped"
    exit 1
fi
ok "a lingering user has a systemd user manager to ask"

# Everything below runs as that user, with the session a login would have given it.
CFG=$USER_HOME/sched-cfg
DATA=$USER_HOME/sched-data
as_user() {
    runuser -u "$USER_NAME" -- env -i \
        PATH="$PATH" HOME="$USER_HOME" USER="$USER_NAME" LOGNAME="$USER_NAME" \
        XDG_RUNTIME_DIR="/run/user/$USER_ID" DBUS_SESSION_BUS_ADDRESS="unix:path=$bus" \
        SHALL_CONFIG_DIR="$CFG" SHALL_DATA_DIR="$DATA" \
        GIT_AUTHOR_NAME="Shall Integration" GIT_AUTHOR_EMAIL="integration@shall.invalid" \
        GIT_COMMITTER_NAME="Shall Integration" GIT_COMMITTER_EMAIL="integration@shall.invalid" \
        "$@"
}
UNITS=$USER_HOME/.config/systemd/user
as_user rm -rf "$CFG" "$DATA"

# ---------------------------------------------------------------- a throwaway config
if as_user "$SHALL" init -y >/tmp/init.txt 2>&1; then
    ok "\`shall init\` writes a config"
else
    bad "\`shall init\` failed: $(tail -3 /tmp/init.txt)"
    exit 1
fi

# ---------------------------------------------------------------- declare, converge, assert
if as_user "$SHALL" schedule add nightly --cron '0 3 * * *' --run 'run -- /bin/true' >/tmp/add.txt 2>&1; then
    ok "\`schedule add\` writes the line and places it"
else
    bad "\`schedule add\` failed: $(tail -5 /tmp/add.txt)"
fi
grep_ok() { if grep -q "$2" "$3" 2>/dev/null; then ok "$1"; else bad "$1 ($3 reads: $(tail -3 "$3" 2>/dev/null))"; fi; }
grep_ok "\`schedule add\` put it in the \`schedules\` file" 'schedule:nightly' "$CFG/schedules"

if as_user "$SHALL" sync -y >/tmp/sync.txt 2>&1; then
    ok "\`sync\` converges with the schedule declared"
else
    bad "\`sync\` refused: $(tail -5 /tmp/sync.txt)"
fi

# **The placement half**: a unit on disk, an enabled timer, and systemd knowing about it. Three
# questions because they fail differently — a unit written but not enabled is a schedule that
# never fires, and one enabled but unknown to the manager is one that waits for a reload.
if [ -f "$UNITS/shall-nightly.timer" ]; then
    ok "the timer unit is on disk"
else
    bad "no $UNITS/shall-nightly.timer after a sync"
fi
if [ -f "$UNITS/shall-nightly.service" ]; then
    ok "the service unit is on disk"
else
    bad "no $UNITS/shall-nightly.service after a sync"
fi
if as_user systemctl --user is-enabled --quiet shall-nightly.timer 2>/dev/null; then
    ok "the timer is enabled"
else
    bad "\`systemctl --user is-enabled shall-nightly.timer\` says $(as_user systemctl --user is-enabled shall-nightly.timer 2>&1)"
fi
if as_user systemctl --user list-timers --all 2>/dev/null | grep -q 'shall-nightly'; then
    ok "systemd lists the timer"
else
    bad "systemd does not list shall-nightly.timer: $(as_user systemctl --user list-timers --all 2>&1 | tail -3)"
fi

# ------------------------------------------- and a second sync has nothing left to do, which is
# the property #216/#220 both turn on: placing a thing that is already placed is the defect.
if as_user "$SHALL" sync -y >/tmp/sync2.txt 2>&1; then
    if grep -qi 'up to date\|0 resource' /tmp/sync2.txt; then
        ok "a second \`sync\` finds the schedule already in effect"
    else
        bad "a second \`sync\` placed it again: $(tail -5 /tmp/sync2.txt)"
    fi
else
    bad "a second \`sync\` failed: $(tail -5 /tmp/sync2.txt)"
fi

# ---------------------------------------------------------------- undeclare, assert it is gone
if as_user "$SHALL" schedule remove nightly >/tmp/remove.txt 2>&1; then
    ok "\`schedule remove\` takes the line out"
else
    bad "\`schedule remove\` failed: $(tail -3 /tmp/remove.txt)"
fi
if as_user "$SHALL" sync -y >/tmp/sync3.txt 2>&1; then
    ok "\`sync\` converges the removal"
else
    bad "\`sync\` refused after the removal: $(tail -5 /tmp/sync3.txt)"
fi
if [ ! -f "$UNITS/shall-nightly.timer" ]; then
    ok "the timer unit is gone"
else
    bad "$UNITS/shall-nightly.timer is still on disk after undeclaring"
fi
if ! as_user systemctl --user is-enabled --quiet shall-nightly.timer 2>/dev/null; then
    ok "nothing is enabled under that name"
else
    bad "shall-nightly.timer is still enabled after undeclaring"
fi

echo
echo "summary: $pass passed, $fail failed, $skip skipped"
[ "$fail" -eq 0 ]

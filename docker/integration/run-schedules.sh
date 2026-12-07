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
# code is non-zero if any check ran and failed, which is what makes this usable as a CI step.
set -u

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
    exit 0
fi

# ---------------------------------------------------------------- a throwaway config
export HOME=${HOME:-/root}
export SHALL_CONFIG_DIR=/tmp/sched-cfg
export SHALL_DATA_DIR=/tmp/sched-data
rm -rf "$SHALL_CONFIG_DIR" "$SHALL_DATA_DIR"
mkdir -p "$SHALL_CONFIG_DIR" "$SHALL_DATA_DIR"

if "$SHALL" init -y >/tmp/init.txt 2>&1; then
    ok "\`shall init\` writes a config"
else
    bad "\`shall init\` failed: $(tail -3 /tmp/init.txt)"
    exit 1
fi

# ---------------------------------------------------------------- declare, converge, assert
if "$SHALL" schedule add nightly --cron '0 3 * * *' --run /bin/true >/tmp/add.txt 2>&1; then
    ok "\`schedule add\` writes the line"
else
    bad "\`schedule add\` failed: $(tail -3 /tmp/add.txt)"
fi
grep_ok() { if grep -q "$2" "$3" 2>/dev/null; then ok "$1"; else bad "$1 ($3 reads: $(tail -3 "$3" 2>/dev/null))"; fi; }
grep_ok "\`schedule add\` put it in the \`schedules\` file" 'schedule:nightly' "$SHALL_CONFIG_DIR/schedules"

if "$SHALL" sync -y >/tmp/sync.txt 2>&1; then
    ok "\`sync\` converges the schedule onto systemd"
else
    bad "\`sync\` refused: $(tail -5 /tmp/sync.txt)"
fi

# **The placement half**: a unit on disk, an enabled timer, and systemd knowing about it. Three
# questions because they fail differently — a unit written but not enabled is a schedule that
# runs once after a reboot, and a timer enabled but unknown to systemd is one that will.
if [ -f "/etc/systemd/system/shall-nightly.timer" ]; then
    ok "the timer unit is on disk"
else
    bad "no /etc/systemd/system/shall-nightly.timer after a sync"
fi
if [ -f "/etc/systemd/system/shall-nightly.service" ]; then
    ok "the service unit is on disk"
else
    bad "no /etc/systemd/system/shall-nightly.service after a sync"
fi
if systemctl is-enabled --quiet shall-nightly.timer 2>/dev/null; then
    ok "the timer is enabled"
else
    bad "\`systemctl is-enabled shall-nightly.timer\` says $(systemctl is-enabled shall-nightly.timer 2>&1)"
fi
if systemctl list-timers --all 2>/dev/null | grep -q 'shall-nightly'; then
    ok "systemd lists the timer"
else
    bad "systemd does not list shall-nightly.timer: $(systemctl list-timers --all 2>&1 | tail -3)"
fi

# ------------------------------------------- and a second sync has nothing left to do, which is
# the property #216/#220 both turn on: placing a thing that is already placed is the defect.
if "$SHALL" sync -y >/tmp/sync2.txt 2>&1; then
    if grep -qi 'up to date\|0 resource' /tmp/sync2.txt; then
        ok "a second \`sync\` finds the schedule already in effect"
    else
        bad "a second \`sync\` placed it again: $(tail -5 /tmp/sync2.txt)"
    fi
else
    bad "a second \`sync\` failed: $(tail -5 /tmp/sync2.txt)"
fi

# ---------------------------------------------------------------- undeclare, assert it is gone
if "$SHALL" schedule remove nightly >/tmp/remove.txt 2>&1; then
    ok "\`schedule remove\` takes the line out"
else
    bad "\`schedule remove\` failed: $(tail -3 /tmp/remove.txt)"
fi
if "$SHALL" sync -y >/tmp/sync3.txt 2>&1; then
    ok "\`sync\` converges the removal"
else
    bad "\`sync\` refused after the removal: $(tail -5 /tmp/sync3.txt)"
fi
if [ ! -f /etc/systemd/system/shall-nightly.timer ]; then
    ok "the timer unit is gone"
else
    bad "/etc/systemd/system/shall-nightly.timer is still on disk after undeclaring"
fi
if ! systemctl is-enabled --quiet shall-nightly.timer 2>/dev/null; then
    ok "nothing is enabled under that name"
else
    bad "shall-nightly.timer is still enabled after undeclaring"
fi

echo
echo "summary: $pass passed, $fail failed, $skip skipped"
[ "$fail" -eq 0 ]

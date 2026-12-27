#!/usr/bin/env bash
# **Boot the systemd image, ask it the schedules question, and take the container down.**
#
# `run-in-container.sh` cannot do this: it runs as a container *command*, and a schedule needs
# systemd as PID 1 — the one thing a container command cannot be. So this is the host-side
# driver: start the image detached and privileged, wait for systemd to report ready, `exec` the
# script that does the checks, then remove the container however that went.
#
#   ./docker/integration/run-systemd.sh          # build, run, report
#   BUILD_ONLY=1 ./docker/integration/run-systemd.sh
#
# Exits non-zero if any check inside the container failed. Skips — with a reason — when docker is
# not here, which is the honest answer for a contributor without it: the same sentence CI's
# `schedules` job would print, so a green local run and a skipped one are not confused.
set -u
# The image Dockerfile uses `--mount=type=cache`, which needs BuildKit.
export DOCKER_BUILDKIT=1

IMAGE=${IMAGE:-shall-it-systemd}
NAME=${NAME:-shall-systemd}
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || (cd "$(dirname "$0")/../.." && pwd))"
cd "$REPO_ROOT" || { echo "cannot cd to repo root ($REPO_ROOT)"; exit 1; }

if ! command -v docker >/dev/null 2>&1; then
    echo "skip  systemd schedules — no docker here, and a schedule needs a container with systemd as PID 1 (#220)"
    exit 0
fi

echo "== building $IMAGE"
if ! docker build -q -f docker/integration/Dockerfile.systemd -t "$IMAGE" . >/tmp/shall-systemd-build.log 2>&1; then
    echo "FAIL  the systemd image did not build:"
    tail -20 /tmp/shall-systemd-build.log
    exit 1
fi
[ "${BUILD_ONLY:-0}" = "1" ] && { echo "ok    image built (BUILD_ONLY)"; exit 0; }

docker rm -f "$NAME" >/dev/null 2>&1 || true
echo "== starting $NAME with systemd as PID 1"
if ! docker run -d --privileged --cgroupns=host \
        -v /sys/fs/cgroup:/sys/fs/cgroup:rw \
        --name "$NAME" "$IMAGE" >/dev/null; then
    echo "FAIL  the container did not start"
    exit 1
fi

ready=0
for _ in $(seq 1 30); do
    state=$(docker exec "$NAME" systemctl is-system-running 2>/dev/null || true)
    case "$state" in
        running|degraded) echo "ok    systemd reports \`$state\`"; ready=1; break ;;
    esac
    sleep 2
done

code=1
if [ "$ready" = "1" ]; then
    echo "== asking the schedules question"
    docker exec "$NAME" /usr/local/bin/run-schedules.sh
    code=$?
else
    echo "FAIL  systemd never came up in 60s:"
    docker exec "$NAME" systemctl status --no-pager 2>&1 | tail -20 || true
fi

# Whatever happened, the logs are the evidence, and the container is not left behind for the
# next run to trip over.
docker exec "$NAME" journalctl --no-pager -n 200 2>&1 | tail -60 || true
docker rm -f "$NAME" >/dev/null 2>&1 || true
exit "$code"

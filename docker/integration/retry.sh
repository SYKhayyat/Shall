#!/bin/sh
# Run one shell snippet until it succeeds, up to three times.
#
# The integration images install their managers from the network best-effort — `|| true`, so a
# manager that cannot install does not fail the build, the image comes up without it, and the
# coverage audit records the gap honestly. One attempt makes that trade badly. `get-helm-3`
# failed once on a morning it had worked six hours earlier, printing nothing but `Failed to
# install helm`; `|| true` swallowed it, the image shipped without helm, and the only thing that
# noticed was the real-lifecycle ratchet going red over a manager nobody had touched.
#
# **Retrying does not weaken the trade.** A manager that genuinely cannot install fails all three
# attempts, still degrades to `|| true`, and the ratchet still catches the lost coverage. The
# only thing that changes is that a blip stops costing a nightly.
#
# **Not applied blanket-fashion to the distro's own package layers.** Those are not best-effort:
# they fail the build loudly, which is a re-run rather than a silent hole, and wrapping every RUN
# in a retry is how a build that is genuinely broken takes three times as long to say so.
#
# **One exception, and it is a measured one.** opensuse's `zypper install` *is* wrapped, because
# Tumbleweed's repodata is rewritten continuously: run `42523470970` met a mirror answering `404`
# for three packages inside a single `refresh`, zypper exited 4, and the whole leg went red before
# a test ran. That is not a broken build being retried — it is a rolling index being copied while
# it moves, which is exactly the blip this script is for. The other distro layers keep failing
# loudly, and a genuinely broken opensuse build still fails all three attempts.
#
# The snippet is one argument, run under `sh -c`, so pipelines and `&&` chains work unchanged:
#
#     RUN retry 'curl -fsSL https://example.invalid/install | bash' || true
set -u

# **`5` was too impatient for the failure this exists for.** A 504 from a CDN edge is a
# seconds-to-a-minute kind of weather — the nightly of 2026-11-08 lost four attempts at
# `github:sharkdp/fd` and four more inside the arch build to `504 Gateway Timeout`, all within
# ~25 seconds of each other, so the backoff had not yet crossed the far end's own recovery. The
# delay starts at 15s and doubles, so the third attempt lands a minute after the first: still a
# blip being absorbed, still three attempts, still `|| true` afterwards.
ATTEMPTS=3
# Overridable so the harness that tests this script does not spend 45 seconds asleep.
DELAY=${RETRY_DELAY:-15}
# **And when it does give up, say which failure it was (#286).** Three attempts that end in
# `exit 4` is a fact about zypper and not about the build: the opensuse leg failed on run
# `47911180434` at `docker build`, before a test or a probe ran, and the log said only that the
# step failed — so a rolling index caught mid-rewrite and a genuinely broken Dockerfile were the
# same red line. The distinction is cheap because the deciding words are already in the output:
# a mirror says `404`, `not found on medium`, `Could not resolve host`; a build says `error:` and
# names a compiler. Nothing here re-runs anything on the strength of the verdict — it prints one
# line and keeps the exit code, so a wrong guess costs a sentence rather than a swallowed failure.
mirror_shaped() {
    grep -qiE '404|not found on medium|curl error|timeout exceeded|access denied|refused to connect|failed to download|repodata|could not resolve host|temporary failure in name resolution|connection (refused|reset|timed out)|no route to host' "$1"
}

if [ "$#" -eq 0 ]; then
    echo "retry: nothing to run" >&2
    exit 2
fi

ATTEMPT_LOG=$(mktemp)
trap 'rm -f "$ATTEMPT_LOG"' EXIT

n=1
while :; do
    # Buffered per attempt rather than streamed, because the verdict below has to read what the
    # failed attempt said. One attempt's output is a build step, not an interactive session.
    sh -c "$*" >"$ATTEMPT_LOG" 2>&1
    status=$?
    cat "$ATTEMPT_LOG" >&2
    [ "$status" -eq 0 ] && exit 0
    if [ "$n" -ge "$ATTEMPTS" ]; then
        echo "retry: giving up after $n attempts (exit $status): $*" >&2
        if mirror_shaped "$ATTEMPT_LOG"; then
            echo "retry: THIS IS THE NETWORK, NOT THE BUILD — the last attempt named a 404, a \
missing package file, a timeout or a host that did not resolve. Re-running is the right \
answer, and a green run afterwards says nothing was wrong with the tree." >&2
        else
            echo "retry: THIS IS THE BUILD — nothing in the last attempt named a 404, a missing \
package file, a timeout or an unresolvable host. Three attempts is all a blip needs, so a \
re-run is not the answer: read the output above." >&2
        fi
        exit "$status"
    fi
    echo "retry: attempt $n of $ATTEMPTS failed (exit $status), ${DELAY}s and again: $*" >&2
    sleep "$DELAY"
    n=$((n + 1))
    DELAY=$((DELAY * 2))
done

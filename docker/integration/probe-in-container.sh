#!/bin/sh
# The argv and `--` probe, run inside an integration image.
#
#   probe-in-container.sh [test filter...]
#
# The filters are the ones CI appends to the call (`argv_drift_tests::` and
# `terminator_probe_tests::`); with none given the two the probe exists for are the default, so
# a caller that names no filter still measures them and a caller that names others is obeyed.
#
# Every image prefers the suite binary it was built with: `/usr/local/bin/suite` where the image
# ships one there (`gentoo`, `guix`) and `/opt/shall-it/suite` where it was copied from
# `docker/integration/prebuilt/`. An image built with neither — a bare `docker build` with an
# empty prebuilt directory — compiles the suite in place, which is what every image did before.
#
# Needs the repo bind-mounted at the path the `suite` was compiled with: the terminator probe
# reads `scripts/terminator-floor.txt` from CARGO_MANIFEST_DIR — `/src` for a `suite` built
# inside an image, the checkout path for one built on the runner (`-v "$PWD:$PWD:ro"`).
set -u

# Without this the terminator half returns early and passes, so the step reports green while
# measuring nothing.
export TERMINATOR_PROBE=1

if [ "$#" -eq 0 ]; then
    set -- argv_drift_tests:: terminator_probe_tests:: --nocapture
fi

for candidate in /usr/local/bin/suite /opt/shall-it/suite; do
    if [ -x "$candidate" ]; then
        exec "$candidate" "$@"
    fi
done

# **Never the runner's own `target/`.** `/src` is the bind mount of the host checkout, and the
# probe runs as root (`-u 0`, `--privileged`), so a fallback compile into `/src/target` leaves
# root-owned files the runner cannot clean up. Callers pass `-e CARGO_TARGET_DIR=/tmp/target`;
# this default is the same answer for a caller that forgets.
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/target}"
export CARGO_TARGET_DIR

cd /src && exec cargo test --test suite -- "$@"

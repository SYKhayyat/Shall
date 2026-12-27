#!/bin/sh
# The argv and `--` probe, run inside an integration image.
#
#   probe-in-container.sh
#
# Every image prefers the suite binary it was built with: `/usr/local/bin/suite` where the image
# ships one there (`gentoo`, `guix`) and `/opt/shall-it/suite` where it was copied from
# `docker/integration/prebuilt/`. An image built with neither — a bare `docker build` with an
# empty prebuilt directory — compiles the suite in place, which is what every image did before.
#
# Needs the repo bind-mounted at /src (`-v "$PWD:/src"`): `argv_drift_tests` reads
# `scripts/terminator-floor.txt` from the build's CARGO_MANIFEST_DIR, which is /src.
set -u

# Without this the terminator half returns early and passes, so the step reports green while
# measuring nothing.
export TERMINATOR_PROBE=1

for candidate in /usr/local/bin/suite /opt/shall-it/suite; do
    if [ -x "$candidate" ]; then
        exec "$candidate" argv_drift_tests:: terminator_probe_tests:: --nocapture
    fi
done

cd /src && exec cargo test --test suite -- argv_drift_tests:: terminator_probe_tests:: --nocapture

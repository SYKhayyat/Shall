#!/bin/sh
cd /home/shaul/shall-hunt/fix/w-dshall || exit 1
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target
step() { echo "=== $*"; "$@"; echo "=== exit $? : $*"; }
step cargo build --all-targets
step cargo test --no-fail-fast
step cargo clippy --all-targets --all-features --locked -- -D warnings
step cargo fmt --check
step sh scripts/windows-check.sh

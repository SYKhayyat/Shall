# URGENT: restore purge-undeclared's refusal (revert the behaviour of 677d5dcf)

Work only in /home/shaul/shall-hunt/fix/w-dshall (branch dec/shall, HEAD 4488ce21 = origin/main).
Commit there. Do not push.

CI run 51520007902 failed (Ubuntu, Alpine, storage; log: /home/shaul/shall-hunt/fix/logs/ci-shall.log).
Since 677d5dcf, `shall -y purge-undeclared` on an adopted machine no longer refuses with exit 3:
protected packages are dropped before vet_deliberate, so it mass-removes everything else (in CI it
broke dpkg part-way, which caused the later failures). docker/integration/run-in-container.sh:1522-1530
asserts the contract that must hold again.

Revert the behaviour of 677d5dcf (and 901294e1, its formatting follow-up): vet_deliberate and the
engine get the set they got at 65ae2d82, so the refusal is back. Keep every other change on the
branch (keep_open listing in cleanup.rs included). Remove the test that 677d5dcf added, and add one
test that fails if a protected undeclared package no longer makes the bare command refuse.
Check the log for any failure NOT explained by the purge (list them in your report; do not guess).
Never run purge-undeclared, apply or sync on this machine outside the test suite's fixtures.
One cargo build at a time: prefix every cargo command with
`flock /home/shaul/.cache/ksav-crew/build.lock env CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target`.
Run the gate (build --all-targets, test --no-fail-fast, clippy --all-targets --all-features --locked
-- -D warnings, fmt --check, scripts/windows-check.sh); fix/reports/f-gate.md says which three tests
fail only because of this sandbox, and which XDG variables to set.

The machine is short of memory: also set CARGO_BUILD_JOBS=4 on every cargo command.

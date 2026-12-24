Work only in /home/shaul/shall-hunt/fix/w-skip (Shall, branch dec/skip-protected). Follow its CLAUDE.md
(docs/SPEC.md, no legacy, comments state only constraints, never edit docs/spec/target-state.md).

Owner ruling (approved 2026-12-24): add `purge-undeclared --skip-protected`.

Behaviour:
- Without the flag: NOTHING changes. A protected or OS-essential undeclared package still makes
  `-y purge-undeclared` refuse the whole set with exit 3 (contract in
  docker/integration/run-in-container.sh around line 1522). Do not weaken it.
- With the flag: packages the guard blocks (protected_packages or OS-essential) are left installed and
  listed with the reason under a "kept" heading; every other undeclared package is removed. The one
  list that is printed, vetted, confirmed by typed count and handed to the engine is the allowed list.
  All other guards still apply (mass-purge ratio and --allow-mass-purge, confirmation rules, engine vet).
  If nothing is left to remove, say so and exit 0. --dry-run / preview honours the flag.
- The flag must never cause a protected package to be removed, including by dependency cascade if the
  existing engine checks that.
- The refusal message for the whole-set case should name --skip-protected as one way forward (only for
  this command, not other verbs that share the guard message).
- Commit 677d5dcf has an earlier implementation of the split (`purge_list`) and a test; reuse what fits.

Also: update docs (SPEC.md and any CLI reference / help / completions that list flags), and tests:
e2e with a stub backend (see tests/e2e/a_protected_undeclared_package_makes_the_bare_purge_refuse_tests.rs)
proving (a) the flag keeps the protected one and removes the rest, checking the stub's recorded calls,
(b) typed/dry-run count matches. Tests must pass on macOS and Windows too (gate Unix-only stubs).

Never run purge-undeclared or any removal against this real machine; stubs only, with temp HOME/XDG dirs.
Build: CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target CARGO_BUILD_JOBS=4, one build at a
time via `flock /home/shaul/.cache/ksav-crew/build.lock`. Run: cargo build --all-targets; cargo test
--no-fail-fast (XDG_CONFIG_HOME/DATA/CACHE to /tmp dirs); cargo clippy --all-targets --all-features --locked
-- -D warnings; cargo fmt --check; sh scripts/windows-check.sh.
Commit by path, message ending:
Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>
Do not push. Write the report with the gate results.

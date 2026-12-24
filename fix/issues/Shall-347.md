# Shall #347: rollback of a removal on a backend that cannot pin versions never reinstalls anything

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** data-loss
**Checked:** cause confirmed by Claude reading the code (not re-driven); skeptic pass: **CONFIRMED**

- Repro: 101 declared pacman packages, synced, then rebuilt so the removals split into two
  batches (MAX_BATCH = 100); the second batch's removal fails. Setup:
  ```
  cd $HUNT/run/transaction/home
  cp $HUNT/shtar/test/stub.sh stubs/pacman && chmod +x stubs/pacman
  # apply the three pacman stub edits above
  rm -rf cfg5 data5 .stub/pacman && mkdir -p cfg5/modules cfg5/profiles .stub/pacman
  printf 'use base\n' > cfg5/profiles/Default; printf 'Default\n' > cfg5/active
  printf 'pacman\n' > cfg5/priority; : > cfg5/modules/base.txt
  for i in $(seq -w 0 99); do echo "pacman:p$i" >> cfg5/modules/base.txt; done
  echo 'pacman:zzbad' >> cfg5/modules/base.txt
  cd $HUNT
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg5 SHALL_DATA_DIR=/home/u/data5 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL -y sync'
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg5 SHALL_DATA_DIR=/home/u/data5 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl RUST_LOG=info; : > .stub/log; timeout 120 $SHALL -y rebuild --allow-mass-removal; echo REBUILD=$?; grep -c "pacman -S" .stub/log; ls .stub/pacman | wc -l'
  ```
- Observed (verbatim excerpts):
  ```
  ERROR sync{scope=Rebuild}: rollback could not reinstall pacman:p99 that this run removed — it is now MISSING: Operation not supported by backend '`pacman` cannot install an exact version, so `p99@version=1.0` cannot be met — Arch is rolling — the repositories publish one version of a package and pacman has no flag that asks for another'
  ... (100 such lines, p99 down to p00) ...
  ERROR sync{scope=Rebuild}: Parallel Transaction failed: rollback was incomplete — 100 compensating action(s) failed: pacman:p99 (now missing), ...
  REBUILD=1
  0          # pacman -S lines in the stub log: no reinstall was ever attempted
  1          # .stub/pacman holds only zzbad: p00..p99 are gone from the machine
  ```
  Without the failing second batch, `shall rebuild` works fine; the 100 packages were removed
  successfully by the first batch and the rollback tried to reinstate them.
- Expected, and why: `plan_undo` deliberately pushes `Undo::ReinstateRemoved` for a removal on a
  non-reconciling run (`GuardScope::Rebuild::reconciles() == false`,
  `src/core/transaction/rollback.rs:195-230`), and the executor already has the rule for a
  compensating install on a manager that cannot pin a concrete version: strip the version and
  warn rather than refuse (`src/core/transaction/retry.rs:409-450`, and tests
  `a_manager_that_cannot_pin_is_not_sent_the_version`). The rollback path must therefore
  reinstate `pacman:p99` at whatever pacman offers today instead of failing before invoking
  pacman, leaving 100 removed packages missing.
- Cause: `Transaction::reinstate` (`src/core/transaction/rollback.rs:403-427`) builds a
  `PackageSpec` with `options.set("version", v)` and calls `h.install` directly, bypassing the
  version-stripping in `Transaction::command_packages` (`src/core/transaction/retry.rs:424-447`).
  Generic install then returns `Error::Unsupported` for a concrete version with no `version_pin`
  (`src/backends/generic/install.rs:372-384`), so the compensating command never reaches the
  manager.

---

<details><summary>Skeptic's notes</summary>

- Repro (fresh box): pacman stub as copied from `stub.sh` with only two realistic additions:
  `-Q` with no argument lists installed packages (`name 1.0`, as real pacman does), `-Rs zzbad`
  sleeps 2 and fails, and `-Rs` of an absent name answers `error: target not found: NAME` exit 1.
  Config with 101 declared pacman packages `p00…p99` + `zzbad`, `max_parallel = 4` in
  `preferences.toml` so the two 100/1 removal batches run together.
  ```
  $SHALL -y sync
  : > .stub/log
  timeout 120 $SHALL -y rebuild --allow-mass-removal
  ```
- Output:
  ```
  rb=1
  rollback-errors: 100
  ERROR sync{scope=Rebuild}: rollback could not reinstall pacman:p99 that this run removed — it is now MISSING: Operation not supported by backend '`pacman` cannot install an exact version, so `p99@version=1.0` cannot be met — Arch is rolling — the repositories publish one version of a package and pacman has no flag that asks for another'
  ERROR sync{scope=Rebuild}: Parallel Transaction failed: rollback was incomplete — 100 compensating action(s) failed: pacman:p99 (now missing), … pacman:p00 (now missing)
  S-calls: 0
  installed now: 1 (zzbad)
  ```
- Why: the rollback path in `reinstate` (`src/core/transaction/rollback.rs:403-427`) builds a
  `PackageSpec` with `version` and calls `h.install` directly. The documented compensating
  rule that strips a version on a manager that cannot pin lives in
  `Transaction::command_packages` (`src/core/transaction/retry.rs:409-447`) and is never
  reached from rollback; the generic installer then returns `Unsupported`
  (`src/backends/generic/install.rs:372-384`). The real manager is not to blame, the stub only
  reports the version it installed.
- Corrected severity: **data-loss** (unchanged) — 100 installed packages are left removed and
  the rollback never ran a single `pacman -S`.

---

</details>


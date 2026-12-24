# f-ci-sh: shtar main red in CI

Work dir: `/home/shaul/shall-hunt/fix/w-dshtar` (branch `dec/shtar`, HEAD 155404f = origin/main).
Log examined: `/home/shaul/shall-hunt/fix/logs/ci-sh.log` (failed steps of run 51509850355).

## Cause (one cause, both symptoms)

`run.lisp` exports `SHTAR_SHIPPED=<checkout>`, so the default backend search
path always contains the shipped `backends/` — including `apt`, `apk`, `brew`,
`npm`, each with `:list`. The default *also* includes `$cfg/backends` (the
throwaway fixture), but a `sync --prune` without `--backend-dir` therefore
loads and lists the host's real package managers as well.

The three new sections added in 3ad724f, 28f425d and 155404f called
`sync --prune` without `--backend-dir "$cfg/backends"`, so the tests asked the
machine running them what it had and planned to remove it:

- `test/run.sh:334` "a :run backend with no list action does not fail --prune":
  the guard limit stopped it (exit 3) after listing 42 real items on macOS
  (brew … sbcl, npm) and 119 on Ubuntu (apt apt, apt bash, apt coreutils,
  apt sbcl …). Both expectations failed.
- `test/run.sh:351/357` "the guard is on by default": with
  `(setf *guard-limit* nil)` the guard was off, so the same list was actually
  removed: on macOS `brew` uninstalled 42 formulae (log 04:33:02 → 04:34:40,
  ~98 s), on Ubuntu/Debian `sudo apt-get remove -y` removed the container's
  system packages including `sbcl`. On Alpine apk refused (non-root-like
  failure) and sbcl survived, which is why only 3 checks failed there.
- After that run, every later `shtar` invocation died with
  `shtar: line 4: exec: sbcl: not found` — not a leaked PATH/HOME: the test
  had uninstalled the interpreter (and on Ubuntu's `Gates` leg, removing 119
  apt packages including dpkg/bash/coreutils is what pushed the job past the
  45 min timeout).
- `test/run.sh:409/423` "a sync --prune lists each backend once" and "a sync
  --prune that installs and prunes succeeds" had the same missing flag; they
  would prune the host as soon as sbcl was present again.

No other test lists or removes host state: `test/fences.sh` runs with a PATH
stubbed by `test/stub.sh`; `test/hostile.sh`, `test/usage.sh`, `test/run.sh`
elsewhere pass `--backend-dir` (checked by grep over all `prune`/`adopt` uses;
`adopt` calls name one backend, and `adopt apt` uses a fake `dpkg-query` in
PATH).

## Fix

`test/run.sh` only — added `--backend-dir "$cfg/backends"` to the five
`sync --prune` commands that lacked it (lines 337, 354, 360, 412, 426), and a
comment in `reset_backends` recording that the shipped backends are on the
default search path so every `--prune`/`adopt` must name the fixture dir. No
test was weakened, skipped, or removed.

## What ran where

- No docker/podman binary is installed on this machine (`which docker` →
  none; only a nix-store podman derivation, not on PATH), so the CI container
  reproduction could not be run locally; the failure was instead confirmed
  from the captured CI log, which names the exact real packages the guard
  refused (`brew … brew sbcl, npm npm`) and then the nil-guard run's ~98 s
  removal ending in `exec: sbcl: not found`.
- `sh -n test/run.sh` → ok.
- `sh test/run.sh` (full e2e suite, fixed tree, host machine):
  `337 passed, 0 failed`, EXIT=0. `grep '^FAIL'` → 0, and the host's package
  managers were never listed (the prune tests now only see `$cfg/backends`).
- `make test` (image, unit, e2e, fences, shape, contract, doc-check, budget,
  hostile, quoting, usage, roundtrip, modules, fuzz, installed,
  harness-mutation) run locally in the background (log
  `/tmp/f-ci-sh-maketest.log`): EXIT=0, every target green (e2e 337 passed, 0
  failed).

## Shortcuts taken that would be costly to reverse

none.

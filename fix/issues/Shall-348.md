# Shall #348: `execute --yes` applies the *current* resources instead of the resources frozen in the plan

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** reproduced again by Claude; skeptic pass: **CONFIRMED**

- Repro:
  ```
  cd $HUNT/run/transaction/home
  rm -rf cfg3 data3 && mkdir -p cfg3/modules cfg3/profiles cfg3/files
  printf 'use base\n' > cfg3/profiles/Default; printf 'Default\n' > cfg3/active
  printf 'pacman\n' > cfg3/priority; printf 'hello\n' > cfg3/files/hello.txt
  printf 'link:./files/hello.txt@target=~/.hello\n' > cfg3/modules/base.txt
  cd $HUNT
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg3 SHALL_DATA_DIR=/home/u/data3 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL plan --out /home/u/p.json; true'
  # manifest now drifts to a different target:
  printf 'link:./files/hello.txt@target=~/.bye\n' > run/transaction/home/cfg3/modules/base.txt
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg3 SHALL_DATA_DIR=/home/u/data3 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL execute /home/u/p.json --yes; echo EXEC=$?; ls -la /home/u/.hello /home/u/.bye 2>&1'
  ```
- Observed (verbatim):
  ```
  Wrote plan to /home/u/p.json — 0 install(s), 0 removal(s), 1 resource(s) to place, 0 to undo.
    + link:/home/u/.hello
  WARN apply: system has drifted from the captured plan; applying anyway (--yes).
  Applied plan: 0 installed, 0 removed, 1 resource(s) reconciled.
  ls: cannot access '/home/u/.hello': No such file or directory
  lrwxrwxrwx ... /home/u/.bye -> /home/u/cfg3/./files/hello.txt
  ```
  The captured plan named `link:/home/u/.hello`; `execute` placed `~/.bye`, which was never in
  the plan file. (The reverse also follows: a plan captured to place a resource that the current
  manifest no longer declares will tear it down/is ignored rather than placing it.)
- Expected, and why: `execute` is documented as "applying exactly the captured changes"
  (`src/cli/args.rs:391-393`), and `handle_plan` says "the exact plan you inspect is the one
  `execute` later runs" (`src/cli/args.rs:382-383`); `saved_plan.rs:28-32` says resource lines
  were added precisely so a frozen plan can name them. `--yes` is documented as the override for
  *drift*, not a licence to replace the frozen resource list with the current one.
- Cause: `src/verbs/plan.rs:631-642`: when `plan.resources` is non-empty, `handle_execute` calls
  `apply_non_package_phases(app, &now.state, ...)` — where `now` is the freshly resolved current
  model — instead of applying the plan's own `resources.place` / `resources.undo` /
  `place_intents`. `plan.resources` is only used for `is_empty()` at that point.

---

<details><summary>Skeptic's notes</summary>

- Repro (fresh box):
  ```
  mkdir -p cfg/modules cfg/profiles cfg/files
  printf 'use base\n' > cfg/profiles/Default; printf 'Default\n' > cfg/active
  printf 'pacman\n' > cfg/priority; printf 'hello\n' > cfg/files/hello.txt
  printf 'link:./files/hello.txt@target=~/.hello\n' > cfg/modules/base.txt
  $SHALL plan --out /home/u/p.json            # frozen plan lists place: ["link:/home/u/.hello"]
  printf 'link:./files/hello.txt@target=~/.bye\n' > cfg/modules/base.txt
  $SHALL execute /home/u/p.json --yes
  ```
- Output (plan file printed afterwards still says `"place": ["link:/home/u/.hello"]`):
  ```
  Applied plan: 0 installed, 0 removed, 1 resource(s) reconciled.
   WARN apply: system has drifted from the captured plan; applying anyway (--yes).
  ls: cannot access '/home/u/.hello': No such file or directory
  lrwxrwxrwx 1 u users 34 … /home/u/.bye -> /home/u/cfg_plan/./files/hello.txt
  ```
- Why: `execute` is documented as applying "exactly the captured changes"
  (`src/cli/args.rs:391`) and `--yes` as applying "even if the system has drifted"
  (`src/cli/args.rs:401`), not as re-resolving resources. The plan's own `resources.place`
  is never applied (`src/verbs/plan.rs:631-642` uses the fresh `now.state`).
- Corrected severity: **wrong-result** (unchanged).

---

</details>


# Shall #337: `rollback --dry-run` either refuses (telling you to pass `--dry-run`) or mutates the manifests

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** data-loss
**Checked:** reproduced again by Claude; skeptic pass: **CONFIRMED**

- Repro (fresh box with real git in the box's `PATH`; the `git` stub was removed so the real
  `/run/current-system/sw/bin/git` is used):
  ```
  box hostile-rb2 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    git config --global user.email u@example.com; git config --global user.name U
    $S init >/dev/null 2>&1
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S git init
    $S sync --yes
    printf "apt:alpha\napt:beta\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes
    printf "apt:gamma\n" >> ~/.config/shall/modules/starter.txt   # uncommitted edit
    echo "--- preview without --yes:"
    $S --dry-run rollback HEAD~1; echo rc=$?
    echo "--- preview with --yes:"
    $S --dry-run --yes rollback HEAD~1 >/dev/null 2>&1; echo rc=$?
    echo "manifest now:"; cat ~/.config/shall/modules/starter.txt
  '
  ```
- Observed:
  ```
  --- preview without --yes:
  Refusing to roll back without confirmation in a non-interactive shell. Re-run with --yes to
  proceed, or --dry-run to preview.
  rc=3
  --- preview with --yes:
  rc=0
  manifest now:
  apt:alpha
  ```
  The uncommitted `apt:gamma` was silently discarded by a *dry run*; the working tree was left
  modified (`shall git status` shows `M  modules/starter.txt`).
- Expected, and why: `docs/start-here.md` says "`shall check`, `shall plan`, `shall eval` and every
  `--dry-run` are read-only. `--dry-run` is not a flag some commands remember to honour — it is
  enforced by the single function every file Shall owns is written through, so a preview cannot
  quietly record state, write a snapshot or touch a package." The rollback help text itself lists
  `-n, --dry-run` as an option. A preview must not run `git checkout` on the user's manifests, and
  the non-interactive refusal should not tell the user to pass the flag they just passed.
- Cause: `src/verbs/history.rs:76-90` — `handle_rollback` checks only `if !app.config.yes`
  (and `stdin.is_terminal()`), never `app.config.dry_run`; `git.checkout_files(reference)` at
  `src/verbs/history.rs:93` then mutates the repo unconditionally whenever `--yes` is present.

<details><summary>Skeptic's notes</summary>

- Repro (real git in the box; apt added to priority + stub apt from run/verify1/home/stubs):
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    git config --global user.email u@example.com; git config --global user.name U
    $S init >/dev/null 2>&1
    printf "apt\n" > ~/.config/shall/priority
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S git init >/dev/null
    $S sync --yes >/dev/null 2>&1
    printf "apt:alpha\napt:beta\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    printf "apt:gamma\n" >> ~/.config/shall/modules/starter.txt
    cat ~/.config/shall/modules/starter.txt
    $S --dry-run rollback HEAD~1; echo rc=$?
    $S --dry-run --yes rollback HEAD~1 >/dev/null 2>&1; echo rc=$?
    cat ~/.config/shall/modules/starter.txt
    git -C ~/.config/shall status --short
  '
  ```
- Observed:
  ```
  apt:alpha
  apt:beta
  apt:gamma
  Refusing to roll back without confirmation in a non-interactive shell. Re-run with --yes to proceed, or --dry-run to preview.
  rc=3
  rc=0
  apt:alpha
  M  modules/starter.txt
  ```
  The uncommitted `apt:gamma` is discarded by a dry run with `--yes`, and the refusal message
  tells the user to pass the flag they are already passing.
- Expected: `docs/start-here.md:10` promises every `--dry-run` is read-only; the command's own
  help lists `-n, --dry-run`. `src/verbs/history.rs:79-90` never checks `dry_run` and
  `:93` runs `checkout_files` whenever `--yes` is given.
- Corrected severity: data-loss (uncommitted manifest edits silently lost during a preview);
  also misleading (the refusal).
- Why: reproduced verbatim; no doc or test says rollback's dry-run is a lie.

---

</details>


# Shall #336: `link:` with `@target=~` empties the home directory, then fails with a bare EBUSY

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** data-loss
**Checked:** rechecked by Claude: **only happens if `/home` is writable by the user**. With a normal root-owned `/home` it fails with "Permission denied" and nothing is lost; skeptic pass: **OVERSTATED**

- Repro:
  ```
  mkdir -p run/hostile-home2/home/stubs && cp run/hostile/home/stubs/* run/hostile-home2/home/stubs/ && chmod +x run/hostile-home2/home/stubs/*
  box hostile-home2 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "x\n" > ~/.config/shall/dotfiles/f.txt
    printf "important\n" > ~/my-document.txt
    echo "link:./dotfiles/f.txt @target=~" > ~/.config/shall/modules/starter.txt
    ls -a ~
    timeout 30 $S sync --yes; echo rc=$?
    ls -a ~
    ls -la /home
  '
  ```
- Observed:
  ```
  . .. .config .local my-document.txt stubs
  shall-failure-class: unknown
  Error: I/O error: /home/u: Resource busy (os error 16)
  rc=1
  . .. .local
  drwx------  4 u users   80 ... u
  drwxr-xr-x  5 u users  120 ... u.shall-backup
  ```
  `~/my-document.txt`, `~/.config/shall` and everything else are gone from `~`; the copies are at
  `/home/u.shall-backup` (outside the home, and in this sandbox outside the persisted
  `run/hostile-home2/home`). The config repo itself is now only inside the backup, so the
  declaration cannot be edited to remove itself.
- Expected, and why: a `link:` is "a managed file" (`docs/spec/target-state.md:163`,
  `docs/spec/target-state.md:462` T6 — a file, or a directory at the target, is backed up *before*
  the link replaces it). Replacing the user's home itself is not a file link, and the failure
  should name the offending declaration and path. At minimum the target should be refused when it
  is the home directory (or an ancestor of the config repo), not have its contents removed with
  `remove_dir_all`.
- Cause: `src/backends/link.rs:1132-1186` — plain-link mode backs up the target and then calls
  `remove_deployed_path(&target_path)`; for a directory that reaches
  `src/utils/file.rs:409-411` `fs::remove_dir_all(path)`. `backup_path()` is `<target>.shall-backup`
  (`src/backends/link.rs:154-156`), i.e. `/home/u.shall-backup` when the target is `~`.
  There is no target-is-home guard. A directory at the target is intentionally supported
  (`tests/backends/link/a_directory_at_the_target_is_backed_up_before_the_link_replaces_it.rs`),
  which is why this needs an explicit refusal for the home/repo root.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  cd $HUNT
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "x\n" > ~/.config/shall/dotfiles/f.txt
    printf "important\n" > ~/my-document.txt
    echo "link:./dotfiles/f.txt @target=~" > ~/.config/shall/modules/starter.txt
    timeout 30 $S sync --yes; echo rc=$?
    ls -a ~
    ls -la /home
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: /home/u: Resource busy (os error 16)
  rc=1
  .  ..  .local
  drwx------ 4 u users 80 ... .
  drwxr-xr-x 3 u users 4096 ... u
  drwxr-xr-x 5 u users 120 ... u.shall-backup
  ```
- Why the data loss is a sandbox artifact: before removing `~` the code backs it up to
  `backup_path(~)` = `/home/u.shall-backup` (`src/backends/link.rs:154-156`, `:908`, `:943-948`).
  That write only succeeds because this sandbox's `/home` is owned by `u` and writable
  (on the host `/home` is `nobody:nogroup 755`, and inside the box `/home` is a private
  writable dir). Reproduced the real-world shape by putting the target under a read-only
  parent instead (`/tmp/ro` chmod 555):
  ```
  link:./dotfiles/f.txt @target=/tmp/ro/sub
  ```
  ```
  shall-failure-class: unknown
  Error: I/O error: Permission denied (os error 13)
  rc=1
  total 4
  drwxr-xr-x 2 u users  60 ... .
  dr-xr-xr-x 3 u users  60 ... ..
  -rw-r--r-- 1 u users   5 ... keep.txt
  ```
  On a real (non-root) machine the backup to `/home/u.shall-backup` fails `EACCES` *before*
  `remove_deployed_path`, the home is untouched, and the user gets a bare error instead.
- Corrected severity: misleading (the destructive path needs a writable `/home`, which a
  normal user does not have; what a user really meets is an unexplained Permission denied).
  The missing guard against `@target=` an ancestor of the config repo is still real, and as
  root the same declaration would destroy `/root` content — but that is not the claim made.
- Why: the report's "data-loss" outcome is produced by criterion (a), a sandbox-writable `/home`.

---

</details>


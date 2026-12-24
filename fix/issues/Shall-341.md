# Shall #341: a `dir:` through a symlink loop fails with a bare `I/O error: File exists`, naming neither path nor declaration

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  box hostile-loop sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    ln -s ~/loop ~/loop
    echo "dir:~/loop/sub" > ~/.config/shall/modules/starter.txt
    timeout 20 $S sync --yes; echo rc=$?
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: File exists (os error 17)
  rc=1
  ```
- Expected, and why: an unrecognised or impossible declaration should be an error naming the
  declaration, the path and what was expected (the grammar error style; e.g.
  `src/backends/dir.rs:99-103` gives `dir:… names … which is not a directory`). Here the failure
  does not say which line or which path, and the errno (EEXIST) is not the loop error a reader
  would expect.
- Cause: `src/backends/dir.rs:150-153` calls `ensure_parent_dir_for_user` (`src/backends/link.rs:120-148`);
  its `current.exists()` is false for the loop and it then runs `create_dir` on `/home/u/loop`
  (`src/backends/link.rs:143`), which returns EEXIST; `map_err(Error::from)` propagates the raw
  `std::io::Error` as `Error::Io` with no declaration/path context.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub ~/loop
    $S init >/dev/null 2>&1
    ln -s ~/loop ~/loop
    echo "dir:~/loop/sub" > ~/.config/shall/modules/starter.txt
    timeout 20 $S sync --yes; echo rc=$?
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: File exists (os error 17)
  rc=1
  ```
- Expected: a validation error naming the declaration and path (`dir:~/loop/sub`), as
  `dir:` does elsewhere (`src/backends/dir.rs:99-103`).
- Corrected severity: misleading (low).
- Why: reproduced; `ensure_parent_dir_for_user` (`src/backends/link.rs:120-148`) sees the loop
  as missing, calls `create_dir` and propagates raw `EEXIST`.

---

</details>


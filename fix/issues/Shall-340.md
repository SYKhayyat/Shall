# Shall #340: a torn (non-UTF-8) WAL line bricks every command, including `heal`, and cannot be recovered

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** crash
**Checked:** reproduced again by Claude; skeptic pass: **CONFIRMED**

- Repro (the state is exactly what a `kill -9` during an append leaves when the cut lands inside a
  multi-byte character, or simply a damaged file):
  ```
  box hostile-state sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    printf "\377\376\n" >> ~/.local/share/shall/journal.jsonl
    for c in "heal" "list" "check config" "--dry-run sync" "path"; do $S $c 2>&1 | head -1; done
  '
  ```
- Observed:
  ```
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  ```
  Even `shall path` and `shall heal` fail; there is no message naming the file to delete, and the
  recovery path (`heal`) cannot run.
- Expected, and why: `src/core/journal.rs:20-30` and `:213-224` document the torn-tail rule and
  S10: "A crash partway through an append leaves one truncated line, and every complete line
  before it is still a true record. ... a corrupt WAL must NOT brick every command." A torn line
  is expected and handled when the file decodes as UTF-8; invalid UTF-8 must take the same
  corrupt-file route (move aside, warn, start fresh), not fail every command.
- Cause: `src/core/journal.rs:252-256` — `std::fs::read_to_string(&self.path)` is called before
  the line-by-line `unreadable` accounting; its `Err` (invalid UTF-8) is returned directly, so
  the S10 recovery block at `:272-310` is never reached.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    printf "\377\376\n" >> ~/.local/share/shall/journal.jsonl
    for c in "heal" "list" "check config" "--dry-run sync" "path"; do $S $c 2>&1 | head -1; done
  '
  ```
- Observed (all five):
  ```
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  ```
- Expected: `src/core/journal.rs:284-300` (S10) says a corrupt WAL must not brick every
  command — it should be moved aside with a warning so commands run again. The whole-file
  `read_to_string` at `:252-257` fails on invalid UTF-8 before the per-line recovery block is
  ever reached, so the recovery the comment promises does not run for this input.
- Corrected severity: crash (every verb, including the recovery verb, is unusable until the
  user deletes a file they are not told to delete). Kept.
- Why: reproduced. A kill -9 mid-append can leave a partial multibyte sequence, so the input
  is realistic.

---

</details>


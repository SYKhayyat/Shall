# Shall #339: a non-UTF-8 or unreadable manifest is reported as `no module named …`, with "did you mean the module …?"

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  box hostile-utf8 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    printf "\377\376\0bad\n" > ~/.config/shall/modules/starter.txt
    $S check config 2>&1; echo rc=$?
    chmod 000 ~/.config/shall/modules/starter.txt; $S check config 2>&1 | head -2
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Configuration error: /home/u/.config/shall/active: no module named `starter`
    did you mean the module `starter`? Profiles are Capitalized, modules are lowercase.
  rc=1
  ```
  (and the same for a `chmod 000` module; a non-UTF-8 `profiles/Main` likewise reports
  `no profile named \`Main\`` with hint `Profiles on this machine: Main.`)
- Expected, and why: the file exists; the failure is reading it (invalid UTF-8 / permission
  denied). The error must name the read failure and the file, not tell the user the module does
  not exist — and certainly not suggest the module it just failed to load. `docs/start-here.md`
  and the grammar rule promise errors that name the file and what was wrong.
- Cause: `src/model/modules.rs:55-60` — `std::fs::read_to_string(&path).map_err(|_| …)` discards
  every read error and fabricates `no module named`; `src/model/profiles.rs:135` does the same
  for profiles.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    printf "\377\376\0bad\n" > ~/.config/shall/modules/starter.txt
    $S check config 2>&1; echo rc=$?
    chmod 000 ~/.config/shall/modules/starter.txt; $S check config 2>&1 | head -3
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Configuration error: /home/u/.config/shall/active: no module named `starter`
    did you mean the module `starter`? Profiles are Capitalized, modules are lowercase.
  rc=1
  shall-failure-class: permanent
  Error: Configuration error: /home/u/.config/shall/active: no module named `starter`
    did you mean the module `starter`? Profiles are Capitalized, modules are lowercase.
  ```
- Expected: the file exists; the failure is a read error (invalid UTF-8 / permission denied)
  and should say so. `src/model/modules.rs:55-60` maps every `read_to_string` error to
  `no module named` and hints the module it just failed to read.
- Corrected severity: misleading (kept from the report).
- Why: reproduced; the error text names neither the read failure nor the real cause.

---

</details>


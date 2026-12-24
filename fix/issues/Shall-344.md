# Shall #344: `apt:libc6:i386` can never match the installed listing, so `sync` reinstalls it forever

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  # run/parsing/home/fixtures/dpkg_list.out  (the shape dpkg-query emits for a multi-arch host:
  # the repo's own comment in src/parsers/mod.rs:267-268 says ${Package} prints the bare name)
  installed libc6 2.39-0ubuntu8.4
  installed libc6 2.39-0ubuntu8.4
  installed coreutils 9.4-3ubuntu6

  # run/parsing/home/.config/shall/modules/a.txt
  apt:libc6:i386
  apt:coreutils

  # run/parsing/home/.config/shall/profiles/Main
  use a
  ```
  ```
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl list -b apt
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl plan
  ```
- Observed:
  ```
  apt          libc6                            2.39-0ubuntu8.4
  apt          libc6                            2.39-0ubuntu8.4
  apt          coreutils                        9.4-3ubuntu6
  Wrote plan to shall-plan.json — 1 install(s), 0 removal(s), 0 resource(s) to place, 0 to undo.
  ```
  and the plan contains
  ```json
  "installs": [ { "name": "libc6:i386", "backend": "apt", ... } ]
  ```
- Expected: no change. `apt:libc6:i386` is a legal declaration — the grammar documents the name shape explicitly (`src/config/grammar/statement/parse.rs:596`: *"a name may carry colons of its own — `libc6:i386` …"*), and the i386 package is installed. `sync` must converge.
- Cause: the apt listing format is `dpkg-query -W -f='${db:Status-Status} ${Package} ${Version}\n'` (`src/backends/registry/system.rs:53`). `${Package}` prints the architecture-less name, so both arms come back as `libc6` (as the repo states in `src/parsers/mod.rs:267-268`, and `parse_bare_names` even strips the `:i386` suffix `apt-mark showmanual` prints so the two compare). `${binary:Package}` is the format specifier that carries the qualifier. Nothing in `apt::read_row` (`src/parsers/apt.rs`) can recover the arm, so a declared qualifier matches no row the listing can produce.

<details><summary>Skeptic's notes</summary>

- Repro: fixture `dpkg-query` output `installed libc6 2.39-0ubuntu8.4` (twice) +
  `installed coreutils 9.4-3ubuntu6`, config `apt:libc6:i386` and `apt:coreutils`.
- Observed:
  ```
  Wrote plan to shall-plan.json — 1 install(s), 0 removal(s), ...
  "installs": [ { "name": "libc6:i386", "backend": "apt", ...
  ```
  while `list -b apt` prints only two `libc6` rows and `coreutils`.
- Corrected severity: wrong-result (non-converging install; real dpkg `${Package}` prints the
  architecture-less name, so the two arms are indistinguishable — the repo itself notes this at
  `src/parsers/mod.rs:267-268`).
- Why: `src/backends/registry/system.rs:53` uses `${Package}` rather than `${binary:Package}`;
  nothing in `parse_bare_names`/`apt::read_row` can restore the qualifier.

</details>


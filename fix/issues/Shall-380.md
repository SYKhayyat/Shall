# Shall #380: `examples/modules/base.txt` fails to parse on a Linux machine initialized by `shall init` (`winget` is not in the default `priority`)

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** docs
**Checked:** **UNVERIFIED**: only the original hunter has looked at this

- Repro:
  ```
  shall init
  cp examples/modules/base.txt ~/.config/shall/modules/
  cp examples/profiles/Work ~/.config/shall/profiles/
  echo 'use Work' >> ~/.config/shall/profiles/Main
  shall check config
  ```
- Observed:
  ```
  /home/u/.config/shall/modules/base.txt:15: `winget` is not a backend Shall uses
  add `winget` to your `priority` file, or check the spelling. Not listed means Shall does not use it at all.
  ```
- Expected: `examples/modules/base.txt:13-15` says "An explicit backend says which manager, and skips silently on a host that has not got it. These three lines are one package under three names: each machine installs its own and reports the other two as skipped, and `sync` still succeeds." README: "Working versions of all of these are in `examples/` ... an example that stopped being true would fail the build rather than mislead you." But `shall init` writes a default `priority` with no `winget` entry, so the shipped example is a hard configuration error until the user edits `priority`. Adding `winget` to `priority` makes the same file pass `check config`.
- Cause: the default `priority` produced by `shall init` omits `winget` (and `choco`), while `examples/modules/base.txt` hard-codes `winget:cURL.cURL`.


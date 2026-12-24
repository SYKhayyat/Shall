# Shall #373: Shall: `purge-undeclared`'s preview says "This will remove 334" and lists `apt`, `dpkg`, `base-files`, `bash`, `systemd`, `sudo` — all of which the guard then refuses

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

- Repro (port 2222):
  ```
  ~/shall purge-undeclared --dry-run | head -40        # lists apt, base-files, bash, dpkg...
  ~/shall purge-undeclared --allow-mass-purge --dry-run | tail -15
  ```
- Observed: the preview's list includes the protected/essential packages (`apt:apt`,
  `apt:dpkg`, `apt:base-files`, `apt:bash`, `apt:systemd`, `apt:sudo`, …); only the second
  invocation, via `vet_deliberate`, prints `purge-undeclared: refusing this removal. - apt:apt
  would be removed (protected by config rule apt) …`. Nothing is actually removed.
- Expected: the preview of what will be removed should not name packages the command will
  refuse to remove (or should say they are protected); the task asked to report a preview that
  would remove something essential.
- Cause: `Shall/src/verbs/cleanup.rs:372-395` prints the whole undeclared list before the
  ratio check and before `vet_deliberate` at cleanup.rs:~430, and never filters it through
  the guard.


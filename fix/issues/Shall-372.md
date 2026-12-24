# Shall #372: Shall: `check drift` / `purge-undeclared` list the same package twice for a multi-arch install, inflating the count

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** found on a real Debian 13 VM with real apt; **UNVERIFIED**: only the original hunter has looked at this

- Repro (port 2222, with libc6:amd64 and libc6:i386 both installed):
  ```
  ~/shall check drift | grep -n '^    apt:libc6$'     # two lines: 92 and 93 of the output
  ~/shall purge-undeclared --dry-run | grep -c 'apt:gcc-14-base'   # 2
  ```
- Observed: the undeclared list contains `apt:libc6` twice and `apt:gcc-14-base` twice (two
  architecture rows, same name), and counts them both in "This will remove 334" and in the
  vetted removal list (the guard's refusal list has the duplicate). `purge-undeclared` would
  hand the engine `("apt","libc6")` twice.
- Expected: one entry per (backend, name) in a list of packages to remove; the count and the
  preview should not double-count.
- Cause: `Shall/src/backends/shared_database.rs:110-114` early-returns the rows unchanged when
  no client backend shares apt's database (`rows.iter().all(owns_its_database)`), so the
  `seen.insert((db, name))` dedup at line 140 never runs on a plain apt-only machine. Two
  architecture rows of `libc6` therefore both survive in
  `Inventory::installed_but_undeclared` (inventory.rs:410).


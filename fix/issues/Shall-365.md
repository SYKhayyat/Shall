# Shall #365: `shall shell <unknown-backend:package>` silently opens a shell without the package

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box commands /bin/sh -c 'SHELL=/bin/sh /hunt/bin/shall/shall-x86_64-unknown-linux-musl shell nosuchbackend:foo'
  ```
- Observed: the shell starts and exits 0, with no error and no package:
  ```
   WARN confinement was requested but this command will run unconfined: `bubblewrap` is not available on this host — the session's packages are on `PATH` and nothing is isolated
  ```
  (no other output, exit 0). `shall run -p nosuchbackend:foo -- true` on the comparison path
  returns exit 1 with "`nosuchbackend` is not a backend Shall uses".
- Expected, and why: `EphemeralShell::provision_transient_env` parses each request with
  `if let Ok(spec) = resolver.parse_and_probe_spec(req)` and drops every `Err`, so a typo in
  a package or backend is not reported and the session contains nothing the user asked for.
  A shell that silently lacks a requested package is a wrong result, not a best-effort
  install.
- Cause: `src/app/shell/mod.rs:334-342`.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-c1 sh -c 'SHELL=/bin/sh timeout 20 ... shell nosuchbackend:foo < /dev/null; echo exit=$?'
  ```
- Observed:
  ```
   WARN confinement was requested but this command will run unconfined: ...
  exit=0
  ```
  (no error); the sibling `shall run -p nosuchbackend:foo -- true` exits 1 with
  "`nosuchbackend` is not a backend Shall uses".
- Corrected severity: misleading (silently opens an empty session).
- Why: `src/app/shell/mod.rs:334-342` drops every `parse_and_probe_spec` error.

</details>


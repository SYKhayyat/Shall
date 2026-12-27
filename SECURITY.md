# Security policy

## Reporting a vulnerability

Report suspected vulnerabilities privately through GitHub private security advisories: open the
**Security** tab of this repository and choose **Report a vulnerability**. Do not open a public
issue for it, and do not disclose it publicly before a fix has been released.

A useful report contains:

- the Shall version (`shall --version`) and the operating system;
- the smallest declaration or command that shows the problem;
- what happened, and what should have happened.

## Supported versions

Shall is pre-1.0 and has one development line, `main`. Security fixes land there and ship in the
next published release; there are no maintained release branches.

## What the code guarantees, and what it does not

Shall runs with your user's privileges and drives the package managers and tools already on the
machine, escalating with `sudo` only for the operations a backend needs to be root for. It does
not replace those tools: a package manager's own behaviour, and anything an approved hook,
adapter or `exec:` script does, is outside Shall's guarantees.

The guarantees the code enforces are documented in [`docs/start-here.md`](docs/start-here.md) and
[`docs/spec/target-state.md`](docs/spec/target-state.md). In particular:

- `check`, `eval` and `--dry-run` are read-only; `plan` writes only its plan document.
- Every removal goes through the removal guard, and a protected package cannot be removed by
  `--yes`.
- Hooks, `exec:` scripts and changes under `adapters/` must be approved through `shall lock`
  before they run.
- Downloading backends use HTTPS and verify the checksum by default; a line opts out only with
  its own explicit flag (`@allow_http`, `@unverified`).
- A secret decrypted into a file is written with restrictive permissions before its plaintext
  exists, and a decrypted destination inside the config repo is refused.

Reports that depend on a package manager, init system or operating-system tool behaving
differently from what its documentation says are still useful; include the version and output of
that tool.

# Shall #379: the README grammar block's `link:` example has no `@target=`, and fails validation

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** docs
**Checked:** **UNVERIFIED**: only the original hunter has looked at this

- Repro:
  ```
  shall init
  mkdir -p ~/.config/shall/dotfiles && echo v > ~/.config/shall/dotfiles/vimrc
  echo 'link:./dotfiles/vimrc' > ~/.config/shall/modules/links.txt
  echo 'use links' >> ~/.config/shall/profiles/Main
  shall check config ; shall sync --yes
  ```
- Observed:
  ```
  === check config ===
  OK: every module and profile checks out, reached or not. ...
  === sync ===
  shall-failure-class: permanent
  Error: Validation error: `link:` requires @target=
  rc=1
  ```
- Expected: the grammar example in `README.md` (the "The grammar" block, line `link:./dotfiles/vimrc     # a managed file`) should be a line the grammar accepts. As written, a new user copying it gets a validation failure at sync. (Every example under `examples/modules/` and the README's own `Start`/`apply` text includes `@target=`, so this one line is the outlier.)
- Cause: doc text in `README.md` "The grammar" block; the requirement is enforced at `src/backends/link.rs` validation ("`link:` requires @target=").


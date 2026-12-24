# Shall #355: `@after_install=` (and every per-declaration hook option) parses, is approved, and never runs

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** cause confirmed by Claude reading the code (not re-driven); skeptic pass: **CONFIRMED**

- Severity: wrong-result (a hook the user declared never executes; no warning, no approval entry)
- Repro:
```
./box svc-hooks sh -c '
  …(apt/apt-get/sudo stubs as in the run)…
  cat > $HOME/cfg/setup.sh <<"EOF"
#!/bin/sh
echo ran >> $HOME/.stub/pkg-hooks
EOF
  chmod +x $HOME/cfg/setup.sh
  printf "apt:nginx {\n  after_install = ./setup.sh\n}\n" > $HOME/cfg/modules/starter.txt
  $SHALL sync -y
  ls $HOME/.stub/pkg-hooks
'
```
- Observed: the package installs (`apt install -y nginx`), `$HOME/.stub/pkg-hooks` does not exist,
  `shall lock` prints only `Lock: approved 0 hook(s)`, and `shall check config` does not list the
  hook. There is no warning and no error. (The equivalent `[hooks.after_install] nginx = "…"` in
  `preferences.toml` does run — verified in the same box, after `shall lock` — so the hook engine
  itself works; the per-declaration option is simply never read.)
- Expected: `docs/spec/target-state.md:2204-2205` — "Per-package hooks are attached to a
  declaration (`apt:nginx { after_install = ./setup.sh }`) and fire inside the engine for that one
  package, keyed per package (`after_install:nginx` ≠ `after_install:redis`)" — and
  `docs/spec/target-state.md:2562` maps the old hooks table to `apt:nginx@after_install=./setup.sh`.
  The grammar accepts the option on purpose (`src/config/grammar/statement/validate.rs:679`,
  `tests/config/grammar/a_declaration_block_body_is_options.rs`).
- Cause: no code reads a hook option off a package statement. `LuaHooks::run_hook`
  (`src/app/hooks.rs:217-236`) reads only `config.hooks` (the `[hooks]` table from
  `preferences.toml`, `src/config/declaration.rs:857`). `run_hook` is called by the transaction
  (`src/core/transaction/retry.rs:348,564`) with the package name; a search of `src/` for
  `after_install`/`before_install` finds no consumer of `PackageSpec.options`.

<details><summary>Skeptic's notes</summary>

- Repro (fresh box, apt stub as in `shtat/test/stub.sh` plus an `apt` wrapper that forwards
  install/remove to the same `apt-get` stub — real `apt` is a front-end to `apt-get`):
  ```
  printf 'apt:nginx {\n  after_install = ./setup.sh\n}\n' > cfg/modules/starter.txt
  # cfg/setup.sh: `#!/bin/sh\necho ran >> $HOME/.stub/pkg-hooks`
  $SHALL -y sync; echo SYNC=$?; ls .stub/pkg-hooks; cat .stub/log
  ```
- Output:
  ```
  SYNC=0
  dpkg-query -W -f=${db:Status-Status} ${Package} ${Version}\n
  apt install -y -- nginx
  apt-get install -y -- nginx
  ls: cannot access '/home/u/.stub/pkg-hooks': No such file or directory
  Lock: pinned 0 package version(s) … recorded 0 of 0 unpinned name(s) …
  ```
  The package installs, the hook never runs, and there is no warning or approval entry. (The
  same hook written in `preferences.toml` under `[hooks.after_install]` does run.)
- Why: the transaction's `fire_after_install` calls `LuaHooks::run_hook("after_install", name)`
  (`src/core/transaction/retry.rs:564`), which reads only `config.hooks`
  (`src/app/hooks.rs:217-236`). Nothing in `src/` consumes the per-declaration hook option
  (`after_install` on a `PackageSpec.options`); it is only accepted by the grammar
  (`src/config/grammar/statement/validate.rs:679`). The documented contract is that a
  per-package hook on a declaration fires for that package
  (`docs/spec/target-state.md:2204-2205`, `:2562`).
- Corrected severity: **wrong-result** (unchanged).

---

</details>


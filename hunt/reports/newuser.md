# newuser — driving Shall release as a new user

Task: follow README.md, SHALL-WALKTHROUGH.org, docs/ and examples/ literally (init, add, sync,
check, delete a line, sync). Findings appended as found.

### wrong-result — `apply --delete` on one `link:` line deletes a different `link:` declaration that shares its source
- Repro:
  ```
  shall init
  mkdir -p ~/.config/shall/dotfiles && echo x > ~/.config/shall/dotfiles/vimrc
  cat > ~/.config/shall/modules/links.txt <<'E'
  link:./dotfiles/vimrc@target=~/.config/vimrc
  link:./dotfiles/vimrc @target=~/.vimrc
  E
  echo 'use links' >> ~/.config/shall/profiles/Main
  shall sync --yes
  shall apply --delete "link:./dotfiles/vimrc @target=~/.vimrc" --yes
  cat ~/.config/shall/modules/links.txt
  ```
- Observed: the delete removed BOTH lines, including the `~/.config/vimrc` line the user asked to keep:
  ```
   INFO Removed link:./dotfiles/vimrc@target=~/.config/vimrc in /home/u/.config/shall/modules/links.txt
   INFO Removed link:./dotfiles/vimrc @target=~/.vimrc in /home/u/.config/shall/modules/links.txt
   WARN `link:/home/u/.vimrc` is no longer declared — undoing it.
  ```
  The remaining `~/.config/vimrc` symlink is now undeclared while still on disk, so the next `sync` will remove it too.
- Expected: deleting one declaration removes only that declaration. Two `link:` lines with different `@target=` destinations are two distinct resources; `apply --delete` on the `~/.vimrc` one should leave `~/.config/vimrc` declared. README: "`--delete` takes the line out and undoes it" (singular, the named declaration).
- Cause: `src/config/grammar/statement/mod.rs:339` keys every link by source only — `Statement::Link(n, _) => format!("link:{}", n)` — while `other_key`/`Match::Other` in `src/model/edit.rs:742` matches non-package statements on that key, so `@target=` is dropped. (Contrast `Clone`, which folds `@dir=` into its key.)
### wrong-result — a profile whose name has an extension (`Work.txt`, as `examples/profiles/` ships) is listed as existing and then refused as "no profile named `Work.txt`"
- Repro:
  ```
  shall init
  cp examples/profiles/* ~/.config/shall/profiles/    # Search.txt, Work.txt
  shall activate Work.txt
  shall check config
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Configuration error: <argument>: no profile named `Work.txt`
    Profiles on this machine: Main, Search.txt, Work.txt.
  ```
  `check config` names the file as a broken profile even while listing it as available:
  ```
    /home/u/.config/shall/profiles: no profile named `Search.txt`
    Profiles on this machine: Main, Search.txt, Work.txt.
    /home/u/.config/shall/profiles: no profile named `Work.txt`
    Profiles on this machine: Main, Search.txt, Work.txt.
  ```
- Expected: `Work.txt` is loadable. `examples/profiles/Work.txt:3` states the rule: "A profile's NAME is its filename, extension and all — `active` holds `Work.txt`, not `Work`." `docs/spec/target-state.md:1239` cites `profiles/Work.txt:3`. The message contradicts itself by listing the name it just refused.
- Cause: `src/model/layout.rs:232` `profile_file()` allows only `c.is_alphanumeric() || '_' || '-'`; `.` fails the check, so any profile with an extension maps to the sentinel `"\u{0}invalid-profile"` and reads as missing, while `ProfileLoader::available()` (`src/model/profiles.rs:98`) reads every file name verbatim and lists it.
### misleading — a sync that fails at validation still places the valid `link:` lines, reports no placement, and exits 1
- Repro:
  ```
  shall init
  mkdir -p ~/.config/shall/dotfiles && echo "set number" > ~/.config/shall/dotfiles/vimrc
  cat > ~/.config/shall/modules/links.txt <<'E'
  link:./dotfiles/vimrc@target=~/.vimrc
  link:./missingfile@target=~/.missing
  E
  echo 'use links' >> ~/.config/shall/profiles/Main
  shall sync --yes
  ls -la ~/.vimrc
  ```
- Observed: the run prints only the validation error and exits 1, yet `~/.vimrc` was created (and recorded, so the next `check drift` shows only `~/.missing`):
  ```
  shall-failure-class: permanent
  Error: Validation error: `link:./missingfile` names a file that is not there ...
  rc=1
  lrwxrwxrwx ... /home/u/.vimrc -> /home/u/.config/shall/./dotfiles/vimrc
  ```
  No "Placed N resource(s)" line is printed because the failure aborts before `handle_sync` reaches that print (`src/verbs/sync.rs:1194`).
- Expected: a failed sync either places nothing (the documented transactional behaviour: the walkthrough's glossary defines a transaction as "a group of installs/removals that either all succeed or all roll back"), or it reports what it did place. As shipped, the user is told the sync failed while a file was in fact placed and recorded.
- Cause: the `link:` source check (`src/backends/link.rs:69`) runs per-resource during the apply pass, after the earlier link declarations in the same run have already been placed; the error then aborts before the summary at `src/verbs/sync.rs:1194`.
### docs — the README grammar block's `link:` example has no `@target=`, and fails validation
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
### docs — `examples/modules/base.txt` fails to parse on a Linux machine initialized by `shall init` (`winget` is not in the default `priority`)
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

## Checked and fine

Walked the README/start-here first-user flow in a box with the apt/cargo/npm stubs (SHALL v0.10.0-rc1):

- `shall init` scaffolds `modules/`, `profiles/Main`, `active`, `priority`, `vars`; is idempotent ("kept").
- `shall apply apt:jq` writes the `apt:jq` line to `modules/imperative.txt` and adds `use imperative` to
  `Main`; with `--yes` it installs (stub) and reports a transaction summary; exit 0.
- Non-interactive `sync`/`apply` without `--yes` refuses with the documented message and exit 3.
- `shall check` / `check drift` / `check absent` report the state; the security check fails only because
  the box has no network.
- Hand-write a module + `use tools`: `shall check`, `shall --dry-run sync`, `shall sync`, then delete the
  line and `shall sync` again — install then removal both work and the stub shows the package gone.
- `link:` plain symlink, `@content=` block with `${home}` substitution, `@template=true` with `{{ HOME }}`,
  idempotent re-sync, drift detection after tampering, backup of an existing hand-written file
  (`~/.vimrc.shall-backup`) and restore on undeclare — all as docs/spec/target-state.md describes.
- `dir:` creates, idempotent, removes only when Shall created it and leaves a pre-existing directory alone
  with the documented warning.
- `dotfiles:` tree places links and removing the declaration removes them.
- `absent:` removes an already-installed package and shows the source line.
- `shall path --explain` precedence: stored path, `$SHALL_CONFIG_DIR`, `--config-dir`.
- `shall add <local path>` vendors `modules/` and leaves the source profile behind.
- `shall export --from-declaration --format bash`: refuses `link:` with file:line and writes nothing; `--best-effort`
  writes the script with the hole marked and exits 2.
- `shall info apt:jq`, `shall list` behave as expected.

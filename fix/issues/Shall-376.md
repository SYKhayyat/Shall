# Shall #376: `apply --delete` on one `link:` line deletes a different `link:` declaration that shares its source

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** reproduced again by Claude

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


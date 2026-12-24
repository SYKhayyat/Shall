# Shall #378: a sync that fails at validation still places the valid `link:` lines, reports no placement, and exits 1

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** **UNVERIFIED**: only the original hunter has looked at this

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


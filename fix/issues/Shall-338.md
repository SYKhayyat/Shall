# Shall #338: resources placed before a mid-resource failure are never recorded, so removing them later leaves them behind

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  box hostile-leak sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles; printf hi > ~/.config/shall/dotfiles/f.txt
    printf x > ~/afile
    M=~/.config/shall/modules/starter.txt
    printf "link:./dotfiles/f.txt @target=~/linka\nlink:./dotfiles/f.txt @target=~/linkb\nlink:./dotfiles/f.txt @target=~/afile/child\n" > $M
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb
    ls ~/.config/shall/locks/          # extras.*.toml is absent
    : > $M                            # remove every declaration
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb             # both still there
    $S check unmanaged 2>&1 | tail -2
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: Not a directory (os error 20)
  rc=1
  lrwxrwxrwx 1 u users 38 ... /home/u/linka -> /home/u/.config/shall/./dotfiles/f.txt
  lrwxrwxrwx 1 u users 38 ... /home/u/linkb -> /home/u/.config/shall/./dotfiles/f.txt
  (locks/ is empty)
  already up to date
  rc=0
  lrwxrwxrwx 1 u users 38 ... /home/u/linka …
  lrwxrwxrwx 1 u users 38 ... /home/u/linkb …
  ok  unmanaged   everything you chose is managed
  ```
  (The same happens whether the failing declaration is fixed or removed next: because the first
  sync aborted, neither `linka` nor `linkb` is in `locks/extras.desktop.toml`; the second sync
  has nothing to diff against and reports `already up to date`.)
- Expected, and why: the extras ledger exists so "removing a line removes the thing"
  (`src/app/apply/extras.rs:250-275`): "the applied-extras ledger (`locks/extras.HOST.toml`)
  closes that: this diffs the currently-declared extras against what the last sync recorded,
  undoes the difference, and records the new set." Resources that were actually placed must be
  recorded even when a later declaration in the same pass fails; otherwise they are orphaned
  forever and `check unmanaged` does not see them.
- Cause: `src/app/apply/extras.rs:264-403` — `reconcile` is the only place that saves the ledger
  (`ledger.save(&path)?` at `:402`), and it only runs after the placement/dependents phase
  succeeds. A failing placement (here `link:` target's parent is a file,
  `src/backends/link.rs:1132-1186`) aborts the run before `reconcile`, so nothing is recorded.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles; printf hi > ~/.config/shall/dotfiles/f.txt
    printf x > ~/afile
    M=~/.config/shall/modules/starter.txt
    printf "link:./dotfiles/f.txt @target=~/linka\nlink:./dotfiles/f.txt @target=~/linkb\nlink:./dotfiles/f.txt @target=~/afile/child\n" > $M
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb
    ls ~/.config/shall/locks/
    : > $M
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: Not a directory (os error 20)
  rc=1
  lrwxrwxrwx 1 u users 38 ... /home/u/linka -> /home/u/.config/shall/./dotfiles/f.txt
  lrwxrwxrwx 1 u users 38 ... /home/u/linkb -> /home/u/.config/shall/./dotfiles/f.txt
  (locks/ is empty)
  already up to date
  rc=0
  lrwxrwxrwx 1 u users 38 ... /home/u/linka -> ...
  lrwxrwxrwx 1 u users 38 ... /home/u/linkb -> ...
  ```
- Expected, and why: the applied-extras ledger exists so "removing a line removes the thing"
  (`src/app/apply/extras.rs:250-256`). The only `ledger.save` is at `:402`, after the
  place/dependents phase, so an abort at the failing third `link:` loses the two that were
  created; `check unmanaged` still reports them as managed.
- Corrected severity: wrong-result (orphaned links that no later sync or check sees).
- Why: reproduced; `docs/spec/bugs.md` S20/S28 make the ledger the record of what was applied,
  with no exception for a partial run.

---

</details>


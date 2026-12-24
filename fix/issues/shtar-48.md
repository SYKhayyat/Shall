# shtar #48: shtar overwrites a pre-existing dotfile with no backup, and removing the line deletes it

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** data-loss
**Checked:** reproduced again by Claude. The skeptic calls it intended; Shall by contrast backs the file up first; skeptic pass: **INTENDED**

- Repro:
  ```sh
  cd $HUNT
  rm -rf run/sbs-f1; mkdir -p run/sbs-f1/home/.config/shtar run/sbs-f1/home/src
  printf 'from repo\n'  > run/sbs-f1/home/src/vimrc
  printf 'handwritten\n' > run/sbs-f1/home/.vimrc
  printf '(symlink "~/src/vimrc" "~/.vimrc")\n' > run/sbs-f1/home/.config/shtar/config.lisp
  ./box sbs-f1 sh -c 'ST=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $ST sync; ls -la ~; cat ~/.vimrc'
  # then remove the line and sync again:
  : > run/sbs-f1/home/.config/shtar/config.lisp
  ./box sbs-f1 sh -c 'ST=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $ST sync; ls -la ~; cat ~/.vimrc'
  ```
- Observed:
  ```
  [chg ] symlink  /home/u/src/vimrc /home/u/.vimrc  (.config/shtar/config.lisp:1)
         mkdir -p "$(dirname '/home/u/.vimrc')" && ln -sfn '/home/u/src/vimrc' '/home/u/.vimrc'

  1 statement: 1 changed
  lrwxrwxrwx 1 u users 17 ... .vimrc -> /home/u/src/vimrc
  from repo
  ...
  [rm  ] symlink  /home/u/src/vimrc /home/u/.vimrc
         no longer in the file: rm -f '/home/u/.vimrc'
  ...
  cat: /home/u/.vimrc: No such file or directory
  ```
- Expected: a destination that is a hand-written file is preserved before being replaced, and
  put back when the declaration is removed. Shall does exactly this: it writes
  `~/.vimrc.shall-backup` and restores the original bytes when the line is removed (spec T6,
  `Shall/docs/spec/target-state.md:466`: *"A `link:` that replaces a file you wrote backs it up
  first, and removing the declaration puts it back"*). shtar has no such rule anywhere in its
  docs (`shtar/README.org`, `doc/`) and silently destroys the file; the symlink backend's check
  (`test "$(readlink {2})" = {1}`) cannot even see that a regular file was there, and its apply
  is `ln -sfn`.
- Cause: `shtar/backends/symlink.lisp:6-8` (`ln -sfn`), same shape in
  `shtar/backends/file.lisp:6` (`install -m 0644` overwrites). Nothing in shtar reads the
  existing destination before replacing it.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  printf 'handwritten\n' > run/verify3-f1/home/.vimrc
  printf '(symlink "~/src/vimrc" "~/.vimrc")\n' > .../config.lisp
  ./box verify3-f1 sh -c 'ST=...; $ST sync; cat ~/.vimrc'
  : > .../config.lisp
  ./box verify3-f1 sh -c 'ST=...; $ST sync; cat ~/.vimrc'
  ```
- Observed:
  ```
  [chg ] symlink  /home/u/src/vimrc /home/u/.vimrc  ...
  from repo
  [rm  ] symlink  /home/u/src/vimrc /home/u/.vimrc
  cat: /home/u/.vimrc: No such file or directory
  ```
- Corrected severity: docs/design (not a deviation from shtar's contract).
- Why: the backend is explicitly `ln -sfn` (`backends/symlink.lisp:6-8`) and README's model is
  "Deleting a line removes the thing" (`README.org:95`); shtar documents no backup/restore feature.
  Shall's backup spec is Shall's rule, not shtar's. The file loss is real but by design.

</details>


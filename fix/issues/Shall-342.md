# Shall #342: a dotfiles tree containing a non-UTF-8 filename fails as "names a file that is not there"

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  box hostile-nonutf8path sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "hi\n" > "$(printf "/home/u/.config/shall/dotfiles/bad\377.txt")"
    printf "dotfiles:./dotfiles @target=~/dot\n" > ~/.config/shall/modules/starter.txt
    timeout 30 $S sync --yes; echo rc=$?
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Validation error: `link:/home/u/.config/shall/./dotfiles/bad?.txt` names a file that is not there
  (/home/u/.config/shall/./dotfiles/bad?.txt). A relative source is read from your config repo
  at /home/u/.config/shall — check the path, or make it absolute. …
  rc=1
  ```
  (`?` is the UTF-8 replacement character.) The file does exist; the whole `dotfiles:` tree fails,
  nothing is placed, and the path shown is not the real filename.
- Expected, and why: either handle the raw name or report that the path is not valid UTF-8; a
  false "not there" and a replacement-character path sends the reader looking for the wrong file.
- Cause: dotfiles expansion converts names through a lossy string before validating the source
  (`src/model/dotfiles.rs`), so the non-UTF-8 name no longer names the existing file; the
  validator then reports "not there".

---

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "hi\n" > "$(printf "/home/u/.config/shall/dotfiles/bad\377.txt")"
    printf "dotfiles:./dotfiles @target=~/dot\n" > ~/.config/shall/modules/starter.txt
    timeout 30 $S sync --yes; echo rc=$?
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Validation error: `link:/home/u/.config/shall/./dotfiles/bad?.txt` names a file that is not there (/home/u/.config/shall/./dotfiles/bad?.txt). A relative source is read from your config repo at /home/u/.config/shall — check the path, or make it absolute. Shall will not place a link to nothing: it would exist, and nothing could open it.
  rc=1
  ```
  (`?` is the U+FFFD replacement character; `bad\377.txt` does exist — `ls -b` shows it.)
- Expected: either place it or say the name is not valid UTF-8; claiming the file is not there
  while printing a path with a replacement character sends the reader to the wrong file.
- Corrected severity: misleading (low).
- Why: reproduced; the name goes through lossy conversion during dotfiles expansion before
  the source validator sees it.

---

</details>


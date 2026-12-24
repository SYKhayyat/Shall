# shtar #42: shipped `:run` backend breaks when the user has an empty `backends/` directory

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  ./box own1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; mkdir -p /home/u/d/backends; printf "(pipe \"x\")\n" > /home/u/d/config.lisp; timeout 60 $SHTAR --dir /home/u/d sync; echo exit=$?'
  ```
- Observed:
  ```
  [FAIL] pipe    x  (u/d/config.lisp:1)
         sh "$SHTAR_BACKEND_DIR/pipe.sh" apply 'x' (exit 127) -- sh: /home/u/d/backends/pipe.sh: No such file or directory

  1 statement: 1 failed
  exit=1
  ```
- Expected, and why: `README.org:238-241` says `SHTAR_DIR` and
  `SHTAR_BACKEND_DIR` are in every backend's environment so a backend script
  can find itself; `pipe` is loaded from the shipped directory and its
  `pipe.sh` is there, so it should work. An empty user `backends/` directory
  shadows nothing (`src/backend/load.lisp` loads later directories too).
- Cause: `src/cli/paths.lisp:81-86` `own-backend-directory` picks the first
  existing directory in the search path, not the directory where the loaded
  backend lives. With an empty `~/.config/shtar/backends`, it points
  `SHTAR_BACKEND_DIR` at the empty directory, so the shipped
  `backends/pipe.lisp` cannot find `pipe.sh`.

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  mkdir -p /home/u/d/backends; printf '(pipe "x")\n' > /home/u/d/config.lisp
  ./box verify3-s3 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; timeout 60 $SHTAR --dir /home/u/d sync; echo exit=$?'
  ```
- Observed:
  ```
  [FAIL] pipe    x  (u/d/config.lisp:1)
         sh "$SHTAR_BACKEND_DIR/pipe.sh" apply 'x' (exit 127) -- sh: /home/u/d/backends/pipe.sh: No such file or directory

  1 statement: 1 failed
  exit=1
  ```
- Corrected severity: wrong-result (shipped backend fails on a legal, empty user dir).
- Why: `own-backend-directory` (`src/cli/paths.lisp:81-86`) picks the first *existing* dir instead
  of the directory the loaded backend came from, contradicting README's "a backend script can find
  itself" (`README.org:238-241`). The implementation comment describes this rule, so it is
  arguably a known limitation, but the shipped `pipe` backend breaks.

</details>


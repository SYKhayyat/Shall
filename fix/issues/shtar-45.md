# shtar #45: `shtar claim` is documented and implemented but not a CLI verb

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **OVERSTATED**

- Repro:
  ```
  ./box rec1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; timeout 60 $SHTAR claim apt foo; echo exit=$?'
  ```
- Observed:
  ```
  shtar: claim is not a shtar verb, and there is no config at /home/u/.config/shtar/config.lisp to define one. Try --help.
  exit=2
  ```
- Expected, and why: `README.org:328` and `README.org:565` document
  `shtar claim apt ripgrep`; `lib/record/ownership.lisp:23` implements
  `claim`, and `test/run.sh:1075-1077` expects `claim` to run as a verb and
  print `claimed mark byhand`. The verb table is the source of all CLI verbs
  (`src/cli/verbs.lisp:16-42`), and it omits `:claim`.
- Cause: `src/cli/verbs.lisp` has no `claim` entry (nor a dispatch function
  for it; `src/cli/forget.lisp` only wires `forget`).

<details><summary>Skeptic's notes</summary>

- Repro:
  ```
  ./box verify3-s6 sh -c 'SHTAR=...; $SHTAR claim apt foo; echo exit=$?'
  # and, with a config present:
  ./box verify3-s6 sh -c '... printf "(mark \"byhand\")\n" > ~/.config/shtar/config.lisp; $SHTAR claim mark byhand; echo exit=$?'
  ```
- Observed:
  ```
  shtar: claim is not a shtar verb, and there is no config at /home/u/.config/shtar/config.lisp to define one. Try --help.
  exit=2
  claimed mark byhand: deleting its line will remove it
  exit=0
  ```
- Corrected severity: docs/misleading.
- Why: `claim` *does* run as a CLI word once a config exists (it is reached through
  `config-command`, and `test/run.sh:1075-1077` passes); the real defects are only that the verb
  table (`src/cli/verbs.lisp`) omits it so `shtar help claim` fails and completions do not list it,
  and the no-config error sentence is false.

</details>


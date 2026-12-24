# verify3 — skeptic pass over shtar.md, sidebyside.md, parsing.md, commands.md

Each finding was rebuilt from scratch in `/home/shaul/shall-hunt/box verify3-*` with my own
stub directory (the shipped `shtar/test/stub.sh` extended with apt/apt-mark/apt-cache and
`sudo -n -v` as in sidebyside; fixture stubs where a parser output had to be controlled).
No run directory of another agent was reused.

Verdicts: CONFIRMED, OVERSTATED, INTENDED, NOT-REPRODUCED.

---

## shtar.md

### CONFIRMED — `adopt` fails on a listable backend that currently has no items
- Repro:
  ```
  ./box verify3-s1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR --config /home/u/none.lisp adopt pipe; echo exit=$?'
  ./box verify3-s1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR adopt apt; echo exit=$?'
  ```
- Observed:
  ```
  shtar: backend "pipe" cannot list what it provides, so there is nothing to adopt
  exit=2
  shtar: backend "apt" cannot list what it provides, so there is nothing to adopt
  exit=2
  ```
  With one item in `~/.config/shtar/pipe`, the same command prints `(pipe "foo")`, exit 0.
- Corrected severity: wrong-result (exit 2 on a valid empty machine).
- Why: `items` returns `nil` for an empty list and an unlistable backend alike
  (`src/run/items.lisp:2-9`, `src/engine/adopt.lisp:5-9`); an empty machine is an answer, not
  "cannot list".

### CONFIRMED — `:check-many` gets its arguments shell-quoted twice
- Repro:
  ```
  cat > /home/u/c3.lisp <<'EOF'
  (defbackend okb
    :check "true"
    :check-many "printf '%s\n' {}")
  (okb "one")
  (okb "two")
  EOF
  ./box verify3-s2 sh -c 'timeout 60 /hunt/bin/shtar/shtar-linux-x86_64/bin/shtar --config /home/u/c3.lisp check; echo exit=$?'
  ```
- Observed:
  ```
  [ -- ] okb     one  (home/u/c3.lisp:4)
  [ -- ] okb     two  (home/u/c3.lisp:5)

  2 statements: 2 missing
  exit=1
  ```
  (with a printing template the logged args are `'one'` / `'two'`, quote characters included).
- Corrected severity: wrong-result (a satisfied backend is reported missing: `batch-answer` compares
  the argument against lines that still carry `'...'`).
- Why: `src/engine/batch.lisp:34` pre-quotes with `sh-quote`, then `expand` (`src/text/expand.lisp:32`)
  quotes `{}` again; the shipped apt/pacman/brew templates hide it only because `xargs` strips
  the extra layer.

### CONFIRMED — shipped `:run` backend breaks when the user has an empty `backends/` directory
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

### CONFIRMED — `emit sh` ignores `:after`, so the script is not the same run as `sync`
- Repro:
  ```
  # /home/u/c.lisp: backend a writes "a" to order.log, backend b writes "b" and :after (a);
  # config lists (b "x") then (a "y").
  ./box verify3-s4 sh -c 'SHTAR=...; $SHTAR --config /home/u/c.lisp sync >/dev/null; cat /home/u/order.log; rm -f /home/u/log.a /home/u/log.b /home/u/order.log; $SHTAR --config /home/u/c.lisp emit sh > /home/u/e.sh; sh /home/u/e.sh; cat /home/u/order.log'
  ```
- Observed:
  ```
  sync:
  a
  b
  emit:
  b
  a
  ```
- Corrected severity: wrong-result.
- Why: `src/render/builtins.lisp:13-15` emits in file order and never applies `layers-of`
  (`src/engine/phases.lisp:3-11`), while README:87-89 promises the same run.

### CONFIRMED — `emit sh` ignores `:when` and applies statements `sync` skips
- Repro: config `(w "thing")` with `:when never` (a function returning nil).
  ```
  ./box verify3-s5 sh -c 'SHTAR=...; $SHTAR --config /home/u/w.lisp sync; $SHTAR --config /home/u/w.lisp emit sh > /home/u/w.sh; sh /home/u/w.sh; ls /home/u/w'
  ```
- Observed:
  ```
  [skip] w       thing  (home/u/w.lisp:7)
         skipped: :when said not here

  1 statement: 1 skipped
  after-emit:
  thing
  ```
- Corrected severity: wrong-result.
- Why: the renderer never consults the statement's policy (`src/render/builtins.lisp`,
  `src/render/guarded.lisp`), so `emit sh` disagrees with `sync` on the same machine.

### OVERSTATED — `shtar claim` is documented and implemented but not a CLI verb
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

### OVERSTATED — `--config PATH` cannot name the config whose record entry `forget` should drop
- Repro:
  ```
  ./box verify3-s7 sh -c 'SHTAR=...; printf "(apt \"p2\")\n" > /home/u/c2.lisp; $SHTAR --config /home/u/c2.lisp sync >/dev/null; $SHTAR forget apt p2; echo exit=$?; $SHTAR --config /home/u/c2.lisp forget apt p2; echo exit=$?'
  ```
- Observed:
  ```
  nothing recorded for apt p2
  exit=0
  shtar: forget --config PATH takes no backend: ("apt" "p2")
  exit=2
  ```
- Corrected severity: docs/misleading (usability limitation, clear refusal).
- Why: `shtar help forget` defines `--config PATH` as the dead-section form
  (`src/cli/forget.lisp:4-13`); entry-level `forget` only takes backend words and has no config
  selector. This is a documented design collision, not a wrong result.

### CONFIRMED — any word containing `--` is rejected as an option
- Repro:
  ```
  ./box verify3-s8 sh -c 'SHTAR=...; $SHTAR describe a--b; echo exit=$?; $SHTAR commands a--b; echo exit=$?'
  ```
- Observed:
  ```
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  ```
- Corrected severity: misleading (valid positional word refused).
- Why: `option-p` uses `(search "--" argument)` (`src/cli/parse.lisp:62-64`) instead of checking
  the prefix; any positional argument with `--` (a path, URL, package name) is treated as an option.

---

## sidebyside.md

### INTENDED — shtar overwrites a pre-existing dotfile with no backup, and removing the line deletes it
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

### CONFIRMED — Shall's `check drift` / `purge-undeclared` calls a package the config declares "undeclared" and offers to delete it until a sync has claimed it
- Repro: module `tools.txt` with `apt:jq` after sync, then append `apt:ripgrep` (already installed
  in the stub) and run `check drift` and `--dry-run purge-undeclared --yes`.
- Observed:
  ```
  already up to date
  ? undeclared — installed, nothing declares it, `purge-undeclared` removes it (1):
      apt:ripgrep
  exit=0
  Shall manages 1 package(s). This will remove 1:

    apt:ripgrep

  [DRY-RUN] Nothing removed.
  ```
- Corrected severity: wrong-result (data-loss if purge is actually run).
- Why: `src/app/inventory.rs:411-414` filters only by `state.is_managed`, never by the declared
  set, contradicting spec II.11 (`docs/spec/target-state.md:2042-2046`).

### CONFIRMED — shtar says a missing manager's command "was not attempted" after it ran it
- Repro: no apt binaries on PATH, `sudo` stub present, config `(apt "ripgrep")`, run `shtar sync`.
- Observed:
  ```
  [skip] apt     ripgrep  (.config/shtar/config.lisp:1)
         this machine has no apt-get, so sudo apt-get install -y 'ripgrep' was not attempted

  1 statement: 1 skipped
  exit=0
  ---log---
  sudo apt-get install -y ripgrep
  ```
- Corrected severity: misleading (skip and exit 0 are right; the sentence is false).
- Why: `src/run/enact.lisp:33-46` runs the command first via `perform`, then reports "was not
  attempted" on the failure branch.

---

## parsing.md

### CONFIRMED — a module parameter written `${name}` is not substituted and silently resolves to a global variable or a detected fact instead
- Repro: module `p.txt` with `param user = someone` and `link:/home/${user}/.vimrc@target=/etc/vimrc`,
  profile `use p(user=shaul)`, then `shall eval`.
- Observed:
  ```json
  "name": "/home/u/.vimrc"
  ```
  With `$user` in the same place the output is `"name": "/home/shaul/.vimrc"`.
- Corrected severity: wrong-result (silent wrong path).
- Why: `substitute_params` (`src/model/modules.rs:362-397`) ignores `${...}` while the global
  `split_reference` (`src/model/vars.rs:516-530`) understands it, so the braced form falls through
  to detected fact `user`; decision U32 says params use the existing interpolation.

### CONFIRMED — `apt:libc6:i386` can never match the installed listing, so `sync` reinstalls it forever
- Repro: fixture `dpkg-query` output `installed libc6 2.39-0ubuntu8.4` (twice) +
  `installed coreutils 9.4-3ubuntu6`, config `apt:libc6:i386` and `apt:coreutils`.
- Observed:
  ```
  Wrote plan to shall-plan.json — 1 install(s), 0 removal(s), ...
  "installs": [ { "name": "libc6:i386", "backend": "apt", ...
  ```
  while `list -b apt` prints only two `libc6` rows and `coreutils`.
- Corrected severity: wrong-result (non-converging install; real dpkg `${Package}` prints the
  architecture-less name, so the two arms are indistinguishable — the repo itself notes this at
  `src/parsers/mod.rs:267-268`).
- Why: `src/backends/registry/system.rs:53` uses `${Package}` rather than `${binary:Package}`;
  nothing in `parse_bare_names`/`apt::read_row` can restore the qualifier.

### CONFIRMED — `gem list --local` on an empty gem set is reported as a parser format change
- Repro: stub `gem` printing `*** LOCAL GEMS ***\n\n`, then `shall list -b gem`.
- Observed:
  ```
  Error: `gem` could not be listed, so Shall cannot tell you what it has: `gem` answered with 1 line(s) this parser does not recognise, the first being `*** LOCAL GEMS ***`. Its output format has probably changed.
  exit=1
  ```
- Corrected severity: wrong-result (an empty manager is an error).
- Why: `parse_gem_list` filters the `***` banner (`src/parsers/language.rs:391-394`) but the
  fall-through `or_unrecognised` gets `data_lines(&clean)` (`src/parsers/language.rs:78`), where the
  banner counts as an unread data line.

---

## commands.md

### CONFIRMED — `upgrade --json` prints human text (or nothing) in every mode except profile/module scope
- Repro:
  ```
  ./box verify3-c1 sh -c 'SH=...; $SH --dry-run upgrade --backend apt --json; $SH --dry-run upgrade --all --json; $SH --dry-run upgrade apt:jq --json'
  ```
- Observed:
  ```
  [DRY-RUN] would upgrade:
    ↑ apt:jq
    ↑ apt:ripgrep
  [DRY-RUN] would run each backend's native whole-system upgrade (e.g. `apt upgrade`).
  ```
  No JSON on stdout (non-dry-run targeted prints `Upgraded 2 package(s).`), while
  `upgrade --help` says `--json  Output the plan, or what was actually upgraded, as JSON`.
- Corrected severity: wrong-result (scripts get unparseable output).
- Why: `upgrade_targeted` (`src/verbs/upgrade.rs:146`, prints at :208/:270) and the native path
  (:625-627) do not take/consult `Output`; only the scoped planner path emits JSON.

### CONFIRMED — `check <section> --json` ignores `--json` for `config`, `absent`, and `unmanaged`
- Repro:
  ```
  ./box verify3-c1 sh -c 'SH=...; $SH check config --json; $SH check absent --json; $SH check unmanaged --json'
  ```
- Observed: each prints human prose (e.g. `OK: every module and profile checks out...`,
  `1 \`absent:\` line(s) in force — kept off this machine:`), while `check drift --json` emits a
  JSON object.
- Corrected severity: wrong-result.
- Why: `src/verbs/check.rs:62-75` dispatches these three sections without passing `out`;
  `check_config`/`handle_absent`/`handle_unmanaged` take no `Output`.

### CONFIRMED — a held package skipped by `upgrade --backend` is reported as "held back by --except"
- Repro: `shall hold apt:jq`, then `shall upgrade --backend apt`.
- Observed:
  ```
  upgrade: skipping held apt:jq (`shall unhold` to allow).
  Upgraded 1 package(s) (1 held back by --except).
  ```
- Corrected severity: misleading.
- Why: one `skipped` counter covers both `--except` exclusions and holds
  (`src/verbs/upgrade.rs:231-284`).

### CONFIRMED — `shall shell <unknown-backend:package>` silently opens a shell without the package
- Repro:
  ```
  ./box verify3-c1 sh -c 'SHELL=/bin/sh timeout 20 ... shell nosuchbackend:foo < /dev/null; echo exit=$?'
  ```
- Observed:
  ```
   WARN confinement was requested but this command will run unconfined: ...
  exit=0
  ```
  (no error); the sibling `shall run -p nosuchbackend:foo -- true` exits 1 with
  "`nosuchbackend` is not a backend Shall uses".
- Corrected severity: misleading (silently opens an empty session).
- Why: `src/app/shell/mod.rs:334-342` drops every `parse_and_probe_spec` error.

### CONFIRMED — `--dry-run shell <package>` trips the sync-engine dry-run backstop (exit 3)
- Repro:
  ```
  ./box verify3-c1 sh -c 'SHELL=/home/u/stubs/myshell timeout 30 ... --dry-run shell apt:drypkg; echo exit=$?'
  ```
- Observed:
  ```
  the sync engine was reached while a dry-run was active, which means a caller skipped its preview gate; nothing was written
  exit=3
  ```
- Corrected severity: wrong-result (global `--dry-run` crashes instead of previewing).
- Why: `src/app/shell/mod.rs:350-360` plans and calls `SyncEngine::sync` with no dry-run gate.

### CONFIRMED — `shall hold` counts one package twice when it is both ledger-held and `@hold=true`
- Repro: module line `apt:nmap@hold=true`, then `shall hold apt:nmap`, then `shall hold`.
- Observed:
  ```
  Held packages (2):
    apt:nmap                                 (@hold=true, /home/u/.config/shall/modules/base.txt:3)
    apt:nmap                                 (shall hold)
  ```
- Corrected severity: misleading.
- Why: `Holds::len()` is `ledger.len() + declared.len()` (`src/app/holds.rs:148-150`) without
  deduplicating `(backend, name)`.

### CONFIRMED — unknown-export-format error names four formats and omits the accepted `nix` and script formats
- Repro:
  ```
  ./box verify3-c1 sh -c 'SH=...; $SH export --format xyz; echo exit=$?'
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: unknown export format 'xyz' (brew|pip|npm|apt)
  exit=1
  ```
  while `export --help` lists `brew | pip | npm | apt, nix, or bash | ansible | nix` scripts.
- Corrected severity: docs.
- Why: `src/verbs/inventory.rs:47` hard-codes `(brew|pip|npm|apt)` instead of the format table.

---

## Checked and fine (not re-reported)

- All 21 findings above were either reproduced or bounded; nothing in the four reports failed to
  reproduce.
- The stubs used were the shipped `shtar/test/stub.sh` plus apt extensions, or a fixture stub that
  prints exactly what the real manager prints; no finding depends on a writable `/home` outside the
  sandbox's own `/home/u`.

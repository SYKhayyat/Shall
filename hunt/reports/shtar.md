# shtar bug hunt report

All repros were run through `/home/shaul/shall-hunt/box shtar ...` with
`test/stub.sh` installed under `/home/u/stubs/`.

### wrong-result — `adopt` fails on a listable backend that currently has no items
- Repro:
  ```
  /tmp/mkbox.sh adopt1   # or otherwise put test/stub.sh under run/adopt1/home/stubs
  ./box adopt1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR --config /home/u/none.lisp adopt pipe; echo exit=$?'
  ```
  The same happens with `adopt apt` on a clean stub machine.
- Observed:
  ```
  shtar: backend "pipe" cannot list what it provides, so there is nothing to adopt
  exit=2
  ```
  After `mkdir -p ~/.config/shtar/pipe; touch ~/.config/shtar/pipe/foo`, the
  same command prints `(pipe "foo")` and exits 0.
- Expected, and why: a backend that can list and has nothing installed should
  print nothing and exit 0, as the manual says `adopt` prints statements for
  what the backend already provides (`README.org:376`); the "cannot list"
  error is for a backend without `:list`/`:lisp` (the `cargo` case below).
- Cause: `src/engine/adopt.lisp:8-9` conflates an empty `(items backend)` with
  an unlistable backend; `items` returns `nil` for both.

### wrong-result — `:check-many` gets its arguments shell-quoted twice
- Repro:
  ```
  cat > /home/u/c2.lisp <<'EOF'
  (defbackend myb
    :check "test -f /home/u/m/{raw1}"
    :apply "touch /home/u/m/{raw1}"
    :revert "rm -f /home/u/m/{raw1}"
    :check-many "printf '%s\n' {} > /home/u/batch.log; printf '%s\n' {}")
  (myb "one")
  (myb "two")
  EOF
  mkdir -p /home/u/m
  ./box shtar sh -c 'timeout 60 /hunt/bin/shtar/shtar-linux-x86_64/bin/shtar --config /home/u/c2.lisp check'
  ./box shtar cat /home/u/batch.log
  ```
- Observed:
  ```
  [ -- ] myb     one  (home/u/c2.lisp:6)
  [ -- ] myb     two  (home/u/c2.lisp:7)

  2 statements: 2 missing
  ```
  and `/home/u/batch.log` contains:
  ```
  'one'
  'two'
  ```
  The batch command received the literal quote characters around each argument,
  so it could not match the raw names (`one`, `two`).
- Expected, and why: `README.org:227-229` says `:check-many` is given the batch
  as `{}` with "the batch's arguments are shell-quoted for you" — once, by
  `expand`. `expand` (`src/text/expand.lisp:32`) already calls `sh-quote` for
  `{}`; quoting the args before passing them in double-quotes them.
- Cause: `src/engine/batch.lisp:34` passes `(mapcar #'sh-quote args)` to
  `expand`, whose `{}` branch quotes again. The shipped `apt`/`brew`/`pacman`
  templates hide it only because `xargs` strips one layer of quotes; any
  `:check-many` template that does not go through `xargs` (as documented for
  config backends) gets the wrong names.

### wrong-result — shipped `:run` backend breaks when the user has an empty `backends/` directory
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

### wrong-result — `emit sh` ignores `:after`, so the script is not the same run as `sync`
- Repro:
  ```
  ./box emit1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; cat > /home/u/c.lisp <<EOF
  (defbackend a
    :check "test -f /home/u/log.a"
    :apply "echo a >> /home/u/order.log; touch /home/u/log.a"
    :revert "rm -f /home/u/log.a")
  (defbackend b
    :check "test -f /home/u/log.b"
    :apply "echo b >> /home/u/order.log; touch /home/u/log.b"
    :revert "rm -f /home/u/log.b"
    :after (a))
  (b "x")
  (a "y")
  EOF
  timeout 60 $SHTAR --config /home/u/c.lisp sync >/dev/null; echo sync:; cat /home/u/order.log; rm -f /home/u/log.a /home/u/log.b /home/u/order.log; timeout 60 $SHTAR --config /home/u/c.lisp emit sh > /home/u/e.sh; sh /home/u/e.sh; echo emit:; cat /home/u/order.log'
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
- Expected, and why: `:after (a)` means `a` must finish before `b`
  (`README.org:201`, `src/backend/layers.lisp`). `README.org:87-89` says
  `emit sh` writes the same run as one guarded shell script. The script
  wrote the file-order commands and ran `b` before `a`.
- Cause: `src/render/builtins.lisp:13-15` emits statements in `statements`
  order; unlike `sync`, it never applies `layers-of`/`:after` ordering.

### wrong-result — `emit sh` ignores `:when` and applies statements `sync` skips
- Repro:
  ```
  ./box emit1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; cat > /home/u/w.lisp <<EOF
  (defun never (statement) (declare (ignore statement)) nil)
  (defbackend w
    :check "test -f /home/u/w/{1}"
    :apply "mkdir -p /home/u/w && touch /home/u/w/{1}"
    :revert "rm -f /home/u/w/{1}"
    :when never)
  (w "thing")
  EOF
  timeout 60 $SHTAR --config /home/u/w.lisp sync; echo sync_exit=$?; timeout 60 $SHTAR --config /home/u/w.lisp emit sh > /home/u/w.sh; sh /home/u/w.sh; echo after-emit:; ls /home/u/w 2>/dev/null'
  ```
- Observed:
  ```
  [skip] w       thing  (home/u/w.lisp:7)
         skipped: :when said not here

  1 statement: 1 skipped
  sync_exit=0
  after-emit:
  thing
  ```
- Expected, and why: `sync` asks `:when` per statement and skips it when it
  says not here (`README.org:499-520`, `src/engine/policy.lisp`); the emitted
  script is documented as "the same run" (`README.org:87`) but applies the
  skipped statement. (A config function or a `:when` answer that depends on
  the emitting machine is evaluateable at emit time; either way the script
  currently disagrees with `sync`.)
- Cause: `src/render/builtins.lisp:13-15` never consults `applies-p`/the
  statement's `:when` policy; `guarded` in `src/render/guarded.lisp` also has
  no policy hook.

### wrong-result — `shtar claim` is documented and implemented but not a CLI verb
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

### misleading — `--config PATH` cannot name the config whose record entry `forget` should drop
- Repro:
  ```
  ./box forget1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; printf "(apt \"p2\")\n" > /home/u/c2.lisp; $SHTAR --config /home/u/c2.lisp sync >/dev/null; echo default:; $SHTAR forget apt p2; echo exit=$?; echo with-config:; $SHTAR --config /home/u/c2.lisp forget apt p2; echo exit=$?'
  ```
- Observed:
  ```
  default:
  nothing recorded for apt p2
  exit=0
  with-config:
  shtar: forget --config PATH takes no backend: ("apt" "p2")
  exit=2
  ```
- Expected, and why: `--config PATH` is a global option (`README.org:394`,
  `src/cli/parse.lisp:4-5`) and `shtar forget BACKEND ARG...` is documented
  to forget an entry from the record (`README.org:380`, `README.org:326`);
  with a config not at the default path there is no way to tell `forget`
  which section owns the entry using `--config`.
- Cause: `src/cli/forget.lisp:7-8` reuses the global `:config` option to mean
  "drop the dead section for PATH" and rejects any positional words in that
  branch. A config named anything other than `config.lisp` under the default
  `--dir` cannot be targeted for entry-level `forget`.

### misleading — any word containing `--` is rejected as an option
- Repro:
  ```
  ./box rel1 sh -c 'SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $SHTAR describe a--b; echo exit=$?; $SHTAR commands a--b; echo exit=$?'
  ```
- Observed:
  ```
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  shtar: unexpected argument "a--b" (try --help)
  exit=2
  ```
- Expected, and why: `option-p` is meant to recognize an option word, i.e. a
  word beginning with `--`; a positional argument such as `a--b` (also a
  package name or config function argument) should be accepted as a word.
- Cause: `src/cli/parse.lisp:62-64` uses `(search "--" argument)`, which is
  true for `--` anywhere in the string, instead of checking the start of the
  argument.

## Checked and fine
- Basic `check`, `sync`, second `sync` idempotence, and `sync --prune` of an
  undeclared item and of an orphaned record entry (stub apt).
- `sync --prune` with a failing `:list` command reports `[FAIL]` and the
  summary counts it; a missing manager is skipped and `check` reports missing.
- `emit sh` for present/absent/orphan statements, quoting of arguments with
  spaces/quotes, hostile-argument `test/quoting.sh` gate (7/7 passed), and
  `emit sh` env baking (`SHTAR_DIR`/`SHTAR_BACKEND_DIR`).
- `adopt` + `check` for a non-empty `pipe` backend.
- Record generations `.1`..`.5`, record shape, concurrent second `sync`
  refusing with exit 3 (`record.sexp.lock`), `forget --gone`,
  `forget --config` on a symlinked config parent, and `--no-record` paths.
- Parallel `:parallel` apply executes statements concurrently and returns
  results in file order; reverse `:after` ordering of orphan removals.
- Shipped backends' `:check`/`:apply`/`:revert` templates use `{1}` etc.
  (shell quoting) and the hostile quoting fence passes.

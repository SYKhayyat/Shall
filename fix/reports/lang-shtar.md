# shtar — the config language and the settings around it

Lens: cohesion, intuitiveness, power, and where it differs from Shall for no good reason.
Read-only review: nothing built, nothing run. Evidence is `file:line` in `/home/shaul/shall-hunt/shtar`; the
comparison corpus is `/home/shaul/shall-hunt/Shall`.

shtar has no `docs/spec/decisions.md`. Its rulings live in `README.org` and `doc/*.org`, and the modules in
`lib/` are the de-facto standard library. Where a finding would touch a Shall ruling (`Shall/docs/spec/decisions.md`)
it says so.

## The shape shtar chose, in one paragraph

A shtar config is Common Lisp: `read-and-eval-file` reads each form and evaluates it in the package `shtar-user`
(`src/reader/read-file.lisp:20-29`, `src/config/package.lisp:7-10`). Each backend (`backends/*.lisp`, or the config
itself) declares a verb; a statement is a verb call, which records a struct and never runs anything
(`src/statement/verb.lisp:22-29`, `src/statement/statement.lisp:19-22`). The four policy keys — `:when`,
`:on-failure`, `:lisp`, and the hooks — take a function the config writes (`README.org:430-460`). This is genuinely
more powerful than Shall's line DSL, and the safe-by-default shape is mostly there: placeholders are shell-quoted
unless you write `{raw}` (`src/text/expand.lisp:27-39`), unknown backend keys are refused
(`src/backend/keys.lisp:11-15`), and a surplus argument to a template backend is refused before anything runs
(`src/backend/arity.lisp:61-65`). The problems below are where that shape is not carried through.

---

## Findings, ranked by impact

### 1. The config is re-evaluated for every verb, and its vocabulary can write to the machine
**Problem.** "Evaluating a file never touches the machine" is stated twice as a guarantee
(`src/statement/statement.lisp:5-7`, `src/reader/read-file.lisp:6-8`), and `read-configuration` runs the config
before *every* verb (`src/cli/configuration.lisp:2-8`). But the vocabulary handed to that file includes
`shtar.engine:sync-all` and `shtar.record:forget` / `shtar.record:claim` (`src/config/vocabulary.lisp:26-34`). So a
config that uses the advertised report idiom with `sync-all` (the README shows the `check-all` half at
`README.org:466-474`) converges the machine on `shtar describe`, `shtar commands`, `shtar completion bash`, and
before any `check` can refuse anything. A config that calls `(forget ...)` edits the record at read time, which is
the one file the tool says it never guesses about (`src/record/package.lisp:1-12`).

**Example.**
```lisp
;; a "report" in the config, following the README's own advice
(defun applied () (length (sync-all (statements))))   ; runs on every verb, including `shtar commands`
```
**Proposed design.** Split the vocabulary by phase. Reading gets `statements`, text helpers, `add-hook`,
`defbackend`, `defrenderer`, and the result *inspection* functions. The engine and record verbs
(`sync-all`, `claim`, `forget`, `save-entries`) are available only inside a named command the CLI invokes after
reading, e.g. `(defcommand applied () (length (sync-all (statements))))` — a form read at load and called only when
you type `shtar applied`. Anything mutating called at top level during reading is refused with the file:line of the
form.

**Cost / breaks.** Any existing config that calls `sync-all` or `forget` at top level breaks — correctly, because it
was mutating on every verb. The `defcommand` wrapper is a one-line change.

**Conflict with a ruling.** None. It restores the guarantee the code and README already state.

---

### 2. Policy is per backend only; a single statement cannot carry its own retry, timeout, or condition
**Problem.** `:when`, `:retry`, `:timeout`, `:on-failure` and `:lock` are slots of the backend
(`src/backend/struct.lisp:15-33`), asked once per backend for every statement it owns
(`src/engine/policy.lisp:12-20`). So one package that needs a longer timeout, or one line that only applies on
Debian, forces a whole second `defbackend` with the same templates. Host gating can be faked with a read-time
`(when (probe-file ...) (apt "x"))` (`example/config.lisp:23-24`) — which works, because the config is re-read each
run — but nothing fakes a per-statement `:timeout` or `:retry`.

**Example.** Today you must write this:
```lisp
(defbackend apt :check "dpkg -s {1}" :apply "sudo apt-get install -y {1}")
(defbackend apt-big :check "dpkg -s {1}" :apply "sudo apt-get install -y {1}" :timeout 600 :retry 5)
(apt-big "texlive-full")
```
**Proposed design.** One lexical scope over statements, the way `absent` is one wrapper over any statement:
```lisp
(with-policy (:timeout 600 :retry 5 :when on-debian)
  (apt "texlive-full"))
```
`with-policy` stamps the slots on the statement struct (a new `policy` slot holding a plist), and the engine
resolves statement value → backend value → default. This is orthogonal to `absent` and composes with it.

**Cost / breaks.** One new struct slot and a resolver the policy and retry paths call. Nothing breaks.

**Conflict with a ruling.** None; it is the same move Shall made with per-line modifiers (`@version=`,
`@export=no`) — a declaration should be able to carry its own exception.

---

### 3. `defbackend` is quoted data except for one key, so the language's one extension point does not compose
**Problem.** `defbackend` quotes every value except `:lisp` (`src/backend/define.lisp:9-11, 23-26`). So a string
built by a `let` or a loop cannot be handed to a template key, and the failure is a type error rather than a
statement that works:
```lisp
(let ((tpl "dpkg -s {1}"))
  (defbackend apt :check tpl :apply "sudo apt-get install -y {1}"))
;; => backend "apt": :check takes a command string, not TPL
```
(`src/backend/keys.lisp:23-28`). The docstring admits the reason (`src/backend/define.lisp:9-11`): with evaluated
values `:after (first)` would call the `first` verb rather than name a backend. That is a real hazard, but the
answer is not to make one key in one form behave differently from the rest of the file.

**Example.** A generated backend is impossible without backquote/eval tricks; a declared `:when` takes a bare symbol
(`:when on-debian`, `README.org:507`) while an inline one is `(lambda ...)` — two spellings for one concept inside
one form.

**Proposed design.** One discipline: every value of `defbackend` is evaluated. Names that are names (in `:after`,
and a symbol designator for `:when`/`:on-failure`/`:lock`) are strings or quoted symbols, exactly as they already
are in `arg-string` (`src/text/argument.lisp:17-25`). Function values are `#'fn` or `(lambda ...)`, which already
satisfy `valid-policy-p` (`src/backend/keys.lisp:49-50`).

**Cost / breaks.** Every shipped backend file must change `:after (x)` to `:after '("x")`; that is 17 files, a
mechanical edit. Existing user backends get a clear error, since `(apt)` in an `:after` would now record a statement
and can be caught at `check-after-shape`.

**Conflict with a ruling.** None.

---

### 4. There is no settings layer: per-backend keys have no defaults, and nothing in the config can set a default
**Problem.** Every knob lives in a backend file (`:retry`, `:timeout`, `:parallel`), and a backend with no `:timeout`
has none (`src/backend/struct.lisp:31`, `src/backend/keys.lisp:30-37`). The only other place is env vars and flags
(`src/cli/parse.lisp:3-10`). Wanting a 60-second ceiling on every statement, or `:retry 1` everywhere, means editing
every backend. Shall has the opposite shape: one `preferences.toml` with `max_parallel`, `dry_run`, `yes`
(`Shall/examples/preferences.toml`) and unknown keys refused.

**Example.** A user on a slow mirror has to edit `backends/apt.lisp`, `backends/npm.lisp`, `backends/cargo.lisp` to
add `:retry`, and has no way to say "not on this machine" other than `--no-record` on every invocation.

**Proposed design.** A `defaults` form in the config, read before statements: `(defaults :timeout 60 :retry 1)`,
with a documented precedence, high to low: CLI flag > environment (`SHTAR_*`) > `(defaults ...)` > the backend's own
key > built-in. A backend key overrides a default, because the file that runs the command knows it best; a default
spares the other seventeen. And one line in the README with that table.

**Cost / breaks.** The config is read *after* the backend files (`src/cli/configuration.lisp:5-8`), so a `(defaults ...)`
in `config.lisp` arrives too late to be a slot value at `defbackend` time; apply defaults at resolve time (per run)
rather than at register time. That is a small change in the engine, not in the backend files.

**Conflict with a ruling.** None. Shall's unknown-key-is-error rule (`Shall/examples/preferences.toml` header) is
the right precedent to copy for `defaults` and for the hook names in finding 6.

---

### 5. `--config PATH` does not move the directory that backends, lib and record are found from
**Problem.** `shtar-directory` reads `:dir`, then `SHTAR_DIR`, then XDG, then `~/.config/shtar`
(`src/cli/paths.lisp:2-7`). `config-file` reads `:config` and otherwise `directory/config.lisp`
(`src/cli/paths.lisp:8-10`). So `--config /srv/machine/config.lisp` reads that file but still loads backends and
`(include ...)` modules from `~/.config/shtar/backends` and `~/.config/shtar/lib`
(`src/cli/paths.lisp:11-16, 39-42`). The README's own development example passes both flags
(`README.org:639`: `--dir . --config example/config.lisp`), which is the tell that the intuitive reading is wrong.

**Example.** `shtar check --config ~/dotfiles/shtar/config.lisp` silently uses the default machine's backend
directory. The file's `(include "managers")` resolves against the *default* lib dir, so a module sitting beside the
config is not found.
```console
$ shtar check --config /tmp/try/config.lisp   # no error; backends come from ~/.config/shtar/backends
```
**Proposed design.** When `--config` names a file and `--dir` is not given, derive the directory from the config
file's own directory (the same rule `include` already uses: `site-directory`, `src/config/builtins.lisp:46-51`).
Print nothing extra; it is the obvious meaning.

**Cost / breaks.** A user who keeps backends in one place and swaps `--config` between never would now get the
config's own directory. If that is a real workflow, keep it reachable with `--dir`. No ruling conflict.

**Conflict with a ruling.** None.

---

### 6. A hook on a misspelled event name is accepted and never runs
**Problem.** `add-hook` takes any name and keys a hash table on its downcased spelling
(`src/hook/hooks.lisp:10-18`). The events that exist are exactly five (`src/engine/apply.lisp:18,47,50`,
`src/engine/sync.lisp:20,30`): `:statement-ok`, `:statement-changed`, `:statement-failed`, `:before-sync`,
`:sync-finished`. `(add-hook :statment-failed 'shout)` reads clean, registers, runs `hook-names` happily, and never
fires. Contrast `defbackend`, which refuses an unknown key by name (`src/backend/keys.lisp:11-15`) — exactly the
"never a silent typo" rule.

**Example.**
```lisp
(add-hook :statement-failure 'shout)  ;; typo: registered, never called, nothing said
```
**Proposed design.** A `*hook-events*` list beside `*backend-keys*` (or a `deffine-hook` registry), and `add-hook`
refuses any name not in it, listing the five. `hook-names` keeps working.

**Cost / breaks.** None worth naming; nothing portable or plausible uses a sixth name today.

**Conflict with a ruling.** None. Shall's `deny_unknown_fields` on `preferences.toml` is the same rule.

---

### 7. The same kind of config function fails three different ways, depending on which key it hangs from
**Problem.** A function the config writes can be a policy (`:when`, `:on-failure`), a notice (`add-hook`), or a stop
decision (`:before-sync`). The engine treats an error in each differently:
- a policy that signals becomes a `config-error` and **aborts the run**, with no `file:line` (the error names the
  backend and the condition, `src/engine/policy.lisp:22-27`, and `*site*` is not bound during a run);
- a notice that signals is **swallowed** after one line on stderr (`src/hook/hooks.lisp:38-45`);
- a `:before-sync` function that signals **stops the sync** with a string holding the condition
  (`src/hook/hooks.lisp:47-55`).

So the same mistake — a typo in a helper the hook calls — is fatal under `:when`, silent under `:statement-failed`,
and a refusal under `:before-sync`. Which of the three you get depends on which key you happened to attach the
function to, not on anything the author chose.

**Example.**
```lisp
(add-hook :statement-failed 'shout)      ; that typo the helper makes: printed once, exit 0
(defbackend apt :when on-debian ...)     ; the same typo inside on-debian: run aborts, no file:line
```
**Proposed design.** Two rules, stated in the README and enforced the same way everywhere: a function that
**decides** fails the run with a config-error and the statement's site (bind `*site*` to `stmt-site` while calling
any policy or hook); a function that only **notices** never fails the run, but its failures are counted and printed
at the end as "N hook failure(s)". Bind `*site*` while calling hooks too, so the message says which `add-hook`
line it was.

**Cost / breaks.** Runs that used to finish with a swallowed hook error will still finish (with a count); the policy
error gets better, not different. No ruling conflict.

---

### 8. Arguments lose case and accept `nil` / `t` as literal text
**Problem.** `arg-string` (equivalently `verb` arguments) accepts a string, a symbol, or a number; a symbol is
downcased (`src/text/argument.lisp:17-25`). So `'GitHub` becomes `"github"`, and `t` and `nil` — both symbols —
become the words `"t"` and `"nil"`:
```lisp
(npm 'GitHub)       ;; installs github, not GitHub
(dir nil)           ;; creates a directory literally called "nil"
(file t)            ;; makes a file called "t"
```
The README documents "a symbol loses its case" (`src/text/argument.lisp:18-19`) but not that `t`/`nil` are accepted
as strings at all. A user who reaches for `t` to mean "yes" gets a path.

**Proposed design.** A symbol is a shorthand for a simple lowercase name only: refuse it if its name has any
uppercase letter or any character outside `[a-z0-9._+-]`, and refuse `t` and `nil` outright ("write the string you
mean"). Numbers stay. One spelling per concept: a string is literal, a symbol is a shortcut that never guesses.

**Cost / breaks.** Configs that pass `nil`/`t` on purpose stop working — none in `example/` or `backends/`. A config
with `(apt 'ripgrep)` keeps working.

**Conflict with a ruling.** None.

---

### 9. `:run` and `:lisp` backends warn on every statement with two arguments — noise that trains people to ignore stderr
**Problem.** Template backends compute an arity and refuse surplus arguments (`src/backend/arity.lisp:40-45, 61-65`).
A `:run` or `:lisp` backend cannot be measured, and any statement with more than one argument prints a warning at
load, on every run, for a legitimate call (`src/backend/arity.lisp:46-60`):
```
shtar: service: backend "service" is a :run/:lisp command, so shtar cannot check how many arguments it uses (got 2)  (config.lisp:12)
```
Two problems in that one line: the backend name is printed twice, and it fires for a statement that is exactly what
the backend was written for, e.g. `(service "nginx" "reload")`. A warning that is always on is a warning nobody
reads, which is how a real warning gets missed.

**Proposed design.** An optional `:arity N` key on a backend (`:arity 2` on `service`), checked by the same code
path as the template arity; and no warning for `:run`/`:lisp` statements, since an unstated arity means "any", which
is a decision, not a mistake.

**Cost / breaks.** New key; the warning goes away. That is the point.

**Conflict with a ruling.** None.

---

### 10. `absent` mutates the statement it is given and double-application silently un-inverts
**Problem.** `absent` is a wrapper that flips `stmt-inverted` in place and returns the same struct
(`src/config/builtins.lisp:9-17`). So `(absent (absent (apt "x")))` is a silent no-op, and:
```lisp
(let ((s (apt "x")))
  (absent s)          ;; s is now absent, and so is the statement already recorded above
  ...)
```
is a statement whose recorded copy changed after it was recorded (`statement.lisp:19-22` keeps the same object).

**Proposed design.** `absent` returns a fresh statement (copy with `inverted` set to `t`) and refuses to wrap an
already-inverted one: "absent of an absent statement — write the statement itself". `(absent ...)` stays the one
spelling.

**Cost / breaks.** Negligible.

**Conflict with a ruling.** None.

---

### 11. `include` detects cycles by the path string as written; two spellings of one file recurse until the stack dies
**Problem.** The cycle check compares `(princ-to-string path)` (`src/reader/read-file.lisp:9-18`). `"a"`,
`"a.lisp"`, `"./a"` and the absolute path are four different strings for the same file, so a cycle through any
two spellings escapes detection and recurses. Include also resolves beside the including file, then down `--lib-dir`
(`src/config/builtins.lisp:25-35`); a missing file is handed on to the reader and surfaces as a file-open error
rather than "include "x" not found beside config.lisp or on <lib-dir path>".

**Example.** `lib/a.lisp` says `(include "b")`, `lib/b.lisp` says `(include "a.lisp")` — no error names a cycle.

**Proposed design.** Compare by `truename` when the file exists. When a file is not found, the error names the
include site, the file, and the searched list.

**Cost / breaks.** None.

---

### 12. `add-hook` says "replaces rather than accumulates" and does the opposite for two different functions
**Problem.** `src/hook/hooks.lisp:10-18` removes existing entries with `:test #'equal` and conses the new one. Two
distinct `(lambda ...)`, each compiled, are never `equal`, so they accumulate (newest first); the same symbol added
twice replaces. The docstring and the README (`README.org:547-549`) say only the second half. A user who re-adds a
hook and a user who adds a hook from two included modules get opposite outcomes, with no way to tell which.

**Proposed design.** Pick one and say it. The useful rule: a hook is identified by its function designator; adding
the same designator twice replaces, adding another *adds* — and say that in the docstring, which is what the code
already does.

**Cost / breaks.** None after the wording change. No ruling conflict.

---

### 13. The identical statement twice is accepted silently, and so is the same line twice in the `repl`
**Problem.** `record` pushes every call onto a list with no dedupe (`src/statement/statement.lisp:19-22`), and
`repl` evaluates each new form on top of the statements already read — it only resets the list when a form errors
(`src/cli/repl.lisp:59-69`, `README.org:421-427`). So running `(dir "~/x")` twice in `repl`, or an `include` used
twice, records the statement twice and `check` probes it twice. Nothing says it was a duplicate.

**Proposed design.** At the end of reading, collapse exact duplicates (same backend, same args, same inverted) and
print one line naming both sites, `--all` shows it. Refusing is too harsh for a config built by a loop.

**Cost / breaks.** Low. No ruling conflict.

---

### 14. A backend that shares a name with a Common Lisp function hides it for the rest of the file, with only a stderr line
**Problem.** `verb-symbol` interns the backend's name into `shtar-user` and, when it collides with a `CL` symbol,
`shadow`s it and prints a note on `*error-output*` (`src/statement/verb.lisp:5-20`). If a config defines a backend
named `list`, `first`, `sort` or `format`, every later line that used CL's function now records a statement instead
— and if the message was scrolled past, the resulting behaviour is a statement list full of surprising entries.
Shipped backends dodge this by luck (`dir`, `file`, `pipe`, `service` are not CL names); a user's does not.

**Example.**
```lisp
(defbackend first :run my-first)   ;; note on stderr; then in the same file:
(mapcar #'first items)             ;; records one statement called FIRST per item
```
**Proposed design.** Refuse the collision in the config file ("backend first would hide CL's first; call it first-pkg
or use shtar-user::first"), keep the shadow-with-a-note only for backend files the user did not write. One spelling
per concept: a name in this package means one thing.

**Cost / breaks.** A user backend named after a CL function must be renamed. None shipped.

**Conflict with a ruling.** None.

---

## What is already good and must be kept

- **One reader for `check`, `emit` and `sync`; statements are recorded, never run** (`src/statement/statement.lisp:1-8`). The recorded/executed split is the idea everything else can be built on.
- **Verbs are functions, not syntax** (`src/statement/verb.lisp:22-24`, `src/config/package.lisp:1-3`). `dolist`, `when`, `mapcar`, `let` and `defun` work with no feature to learn; and a config can compute its own statements. Shall's line DSL cannot do this without a template step.
- **Every statement carries `file:line` and every output line prints it** (`src/statement/print.lisp:10-22`). Keep this and extend it to policies and hooks (finding 7).
- **Placeholders are quoted by default with an explicit `{raw}` opt-out** (`src/text/expand.lisp:3-39`), `$` braces left to the shell, and a surplus argument refused before anything runs (`src/backend/arity.lisp:61-65`). That is precisely the owner's shape: safe by default, override on purpose.
- **Unknown backend keys are refused by name** (`src/backend/keys.lisp:11-15`), and a backend that contradicts itself is refused (`:lisp` plus commands, `:list-complete t` with no list, `:lock t` with nothing to ask — `src/backend/contract.lisp:44-62`). Copy this discipline to hooks and settings.
- **`:after` cycles are an error naming the backends in them** (`src/backend/layers.lisp:5-25`), not a silent arbitrary order.
- **A function is one thing in two spellings: a named symbol resolved late, or an inline `(lambda ...)` compiled once** (`src/functions/functions.lisp:1-28`). Keep it; it is the model for all of the language.
- **The record lives outside the config directory** (`src/cli/paths.lisp:43-50`), and `emit sexp` round-trips (`README.org:495-500`).
- **Modules are plain config files using only the public vocabulary** (`lib/*.lisp`, `README.org:565-575`), with an explicit rule that a needed primitive grows the vocabulary rather than reaching inside. That rule is what makes finding 1 fixable in one place.
- **Discovery:** `commands`, `describe`, `doctor` (`doc/reference.org:27-38`), and the shipped backends are readable as documentation.

---

## Where it differs from Shall and does not need to

- **shtar has a choice of heuristic per line; Shall has one line grammar.** Keeping the Lisp config is right for shtar's job — a config that says what a *machine* shall be can loop, can include, can compute. The problem is not Lisp; it is the three places (`defbackend`, settings, the vocabulary split) where the power is turned off again.
- **Shall has `preferences.toml`; shtar has nothing.** This is the clearest gap (findings 4 and 5).
- **Shall refuses an unknown key, shtar refuses an unknown backend key and not an unknown hook name.** Mirror it (finding 6).
- **Shall has per-line modifiers, shtar has none.** Mirror it as `with-policy` (finding 2).
- **The safe-by-default/override pair is already in shtar twice** (`{raw}`, `--prune`); it does not need new philosophy, only to be applied to settings and hooks.

# lang-grammar — configuration language cohesion (grammar, `@options`, `when`, `use`)

Read-only review of the config language as it is parsed today, not as the spec describes it.
Nothing edited. Sources read: `src/config/grammar/{mod.rs,options.rs,gated.rs,exec.rs,error.rs}`,
`src/config/grammar/statement/{mod.rs,parse.rs,validate.rs}`, `src/config/parser.rs`,
`src/config/{settings.rs,declaration.rs,sync.rs}`, `src/model/{modules.rs,profiles.rs,priority.rs,groups.rs,schedule.rs,vars.rs,scope.rs,resolve.rs}`,
`src/app/profile_expr.rs`, `src/backends/{service.rs,link.rs,snap.rs}`,
`docs/spec/{target-state.md,decisions.md}`, and the parser tests under `tests/config/grammar/`.

## The language as it is parsed (the table the report is built from)

**Statement prefixes** — `KEYWORDS` in `src/config/grammar/statement/mod.rs:767`. Every prefix
is a `KeywordRole` (`:705`). `takes_colon()` is `Prefix`; the rest are directives and foreign
refusals. A prefix with `build: None` is parsed above the dispatch loop by hand
(`absent:`, `repo:` in `parse.rs:82-131`).

| prefix | role | option keys (from `validate.rs:181-228`, `:683-724`, `exec.rs:29-33`) | `{ }` block form (`mod.rs:647-676`) |
|---|---|---|---|
| `absent:` | prefix | package keys (`:683-724`) | yes |
| `repo:` | prefix | `url` (`:222`) | **no** — refused as "takes no options" |
| `shim:` | prefix | `source, scope, user` (`:181`) | yes |
| `schedule:` | prefix | `cron, run, notify, enabled, persistent, jitter, elevated, user` (`:190-199`) | yes |
| `service:` | prefix | `enabled, status, user` (`:182`) | yes |
| `link:` | prefix | `target, content, template, decrypt, identity, scope, backup, user, owner` (`:183-186`) | yes |
| `setting:` | prefix | `value, scope, user` (`:200`) | yes |
| `dir:` | prefix | `user, owner, mode` (`:210`) | yes |
| `exec:` | prefix | `runs, undo, on, after` (`exec.rs:29`) | yes |
| `generate:` | prefix | none — `@export` only, via the blanket exception (`validate.rs:616`) | **no** |
| `dotfiles:` | prefix | `target` (`:204`) | yes |
| `firewall:` | prefix | `value` (`:209`) | yes |
| `clone:` | prefix | `dir, rev, on-dirty` (`:228`) | yes |
| `invariant:` | prefix | `path, backed-by, max-age` (`:214`) | yes |
| `apt:name` (any backend) | package line | `PACKAGE_OPTION_KEYS` (`:683-724`) | yes |
| `use` / `param` / `exclude` / `intersect` / `module` / `when` | directive | none (`parse.rs:17-42`, `parse_use`, `parse_param`) | no |
| `if` / `else` / `end` / `import` / `include` | foreign refusal | none | — |

`@export` is accepted on every kind through one bypass (`validate.rs:616-618`) and validated
closed (`:662-672`). Cardinality of a repeated key is checked against a hand-kept list
(`SINGLE_VALUE_OPTION_KEYS`, `:390-423`) in two places (`:623`, `:1055`).

**Constructs**

| construct | files | grammar | source |
|---|---|---|---|
| `module NAME { lines }` | modules | lines | `mod.rs:565-587` |
| `when PRED { lines }` | modules, profiles, `schedules` — nestable | lines | `mod.rs:589-601`, walk `:305-330` |
| `when PRED { names }` | `active`, `priority` — **one level only** | names | `gated.rs:145-185` |
| `use user:NAME { lines }` | modules/profiles, no nested blocks | lines | `mod.rs:471-499` |
| declaration `{ key = value }` | any option-carrying statement | verbatim values | `mod.rs:610-645` |
| `when` predicate | all of the above | `==, !=, <, >, <=, >=, in` | `parser.rs:156-190` |
| set math (profiles only) | profiles | `-pkg`, `exclude`, `intersect`, `\| & \`, `union()/intersect()/diff()` | `parse.rs:37-80`, `profile_expr.rs:31` |

---

## Findings, ranked by impact on a config author

### 1. `when` has no `and`/`or`, and writing one makes the gate silently false

**Problem.** The only conjunction the language can express is a nested `when` block. A
predicate is split at the first operator (`parser.rs:163-181`) and the rest is taken as a
literal right-hand side (`parser.rs:213-218`). So `when os == linux and arch == x86_64`
compares `os` against the string `"linux and arch == x86_64"` and returns false with no error,
while the hint the parser prints promises operators "`==`, `!=` and `in [a, b]`"
(`mod.rs:318-320`) — it never says `and` is impossible. The block is read as "not for this
host" and every line in it disappears.

**Example.**

```
when os == linux and family == debian {
  apt:htop
}
```

Parses, evaluates false on Debian, installs nothing, reports no problem. `shall check` is
clean.

**Proposed design.** Accept `and`, `or`, `not` as keywords in `eval_when` (with `not in`),
parenthesised grouping, and `and` binding tighter than `or`. Refuse any predicate that names
a bare word instead of an operator with an error naming the operators — a second operand the
parser cannot use must be an error, never an atom. Keep the existing comparison operators.

**What it costs/breaks.** Predicate evaluation gains a small parser; predicates that today
"work" by accident (a value containing " and ") start being refused, which is the point.
Nested `when` keeps working unchanged (it becomes sugar for `and`).

**Ruling conflict.** None. II.2 (`docs/spec/target-state.md:206-210`) lists the operators it
supports; this adds the ones a user writes anyway rather than contradicting a decision.

---

### 2. Closed vocabularies in option values are not validated; a typo silently means "off" or "nothing happens"

**Problem.** The option tables name *keys*, never value types (`validate.rs:181-228`). For
`@status` and `@enabled` no value is ever read by the grammar; the readers map unknown values
to a silent no-op:

- `src/backends/service.rs:576-578`: `enabled` is Enable only for `true|yes|1`, and **anything
  else is Disable** (`Some(_) => acts.push(ServiceAction::Disable)`).
- `src/backends/service.rs:584-585`: `status` not in the known set produces **no action at
  all** (`Some(_) | None => {}`), and the "neither given ⇒ enable+start" default at `:587-590`
  does not fire either, because `status` is `Some`.
- `src/app/apply/extras.rs:741-746` has a second, smaller vocabulary (`running/started/start`,
  `stopped/stop`) and `_ => None`.
- Same shape for `@backup` (`backends/link.rs:382`), `@classic` (`backends/snap.rs:83`),
  `@shim`/`@sandbox` (`model/resolve.rs:1200`), `@unverified` (`verbs/plan.rs:22`).

**Example.**

```
service:nginx @enabled=ture
```
disables nginx. `service:nginx @status=runnning` does nothing at all and reports converged.
Neither line gives an error; `validate_extra_options` (`validate.rs:603-650`) only checks the
key names.

**Proposed design.** Give each option key a *type* in the one option table: `Flag`, `Bool`,
`Word(&[&str])`, `Count`, `Text`. The grammar refuses a value outside the type where the line
is read (the pattern `validate_scope` already follows at `validate.rs:535-557`). Readers then
call a typed accessor that cannot receive a string the grammar did not accept. One spelling
per value: `@status=running|stopped|restarted` (drop `started`/`start`/`restarted` synonyms —
there are three spellings for each state in `service.rs:581-583`).

**What it costs/breaks.** Every option key gets a type; configs with a typo now fail at
`check` instead of silently doing nothing (intended). The runtime synonym tables disappear.

**Ruling conflict.** None. It is the rule II.2 already states for values of `@scope` ("a
misspelling is refused with both legal values named", `target-state.md:255`, U19
`decisions.md:850-853`), applied to the keys that never got it.

---

### 3. "True" has five spellings, "false" has five, and the validator and the readers disagree about them

**Problem.** There is no single boolean vocabulary.

- `@export`: only `yes`/`no` (`validate.rs:662-672`); `@export=true` is an error.
- `@template`: only `true`/`false` (`validate.rs:433-441`); `@template=no` is an error.
- `schedule:` options: `true|yes|on|1` and `false|no|off|0` (`model/schedule.rs:121-122`).
- `@hold`: the validator treats anything that is not `false`/`no` as held
  (`validate.rs:1105-1108`), while the consumer compares to the literal `"true"`
  (`core/package.rs:72`). So **`@hold=off` counts as held in the validator and as not-held at
  apply time.**
- `@shim`, `@sandbox`, `@unverified`: only the literal `"true"` is read
  (`model/resolve.rs:1200`, `verbs/plan.rs:22`), and no value is ever refused, so
  `@sandbox=no`, `@shim=off` and `@shim=mabe` all silently mean "no".

**Example.**

```
apt:jq@hold=off,version=1.6      # validator: hold + version is a contradiction (refused)
apt:jq@hold=off                  # no version: accepted, and not held at apply time
link:./x @template=no            # error: "neither on nor off"
apt:jq@shim=false                # accepted, means "no shim"; @shim=mabe too
```

**Proposed design.** One `Bool` type in the option table (finding 2), one literal vocabulary
`true|false` with `yes|no` accepted as the same two values (or `true|false` only), a bare key
meaning `true`, and every other spelling refused. One reader (`Options::flag`) used by every
consumer so the validator and the reader cannot disagree.

**What it costs/breaks.** `@export=yes|no` and the schedule spellings stop being the canonical
form; a migration of existing files is mechanical. `@hold=off` starts being refused (it is a
contradiction today only when a version is also present).

**Ruling conflict.** II.2's table specifies `@export=yes|no` (II.94) and `@template=true|false`.
Pick one of the two literal sets globally and amend those two rows in the same change; the
ruling to respect is "a typo must not read as the default" (`validate.rs:655-660`), which this
strengthens.

---

### 4. A repeated single-valued option is silently first-wins unless the key happens to be on a hand-kept list

**Problem.** `Options::insert` appends (`options.rs:60-63`), so `@key=a,key=b` is a list.
`Options::one` reads the first (`:47-52`). The guard against that is
`SINGLE_VALUE_OPTION_KEYS` (`validate.rs:390-423`), a manual list checked at `:623` and
`:1055`. The list is missing **`url`, `dir`, `rev`, `on-dirty`, `after`, `mount`,
`mount_options`, `size`, `quota`, `classic`, `shim`, `sandbox`, `allow_http`, `unverified`,
`system`, `health`, `jitter`, `persistent`, `elevated`, `allow_shrink`** — i.e. most of the
grammar's newer keys. The comment above the list (`validate.rs:383-389`) claims `after` is
"lists by design"; there is no package key named `after` (`:683-724`), and the only `after` is
`exec:`'s numeric threshold (`exec.rs:29`).

**Example.**

```
apt:curl@health=port:80,health=port:443     # second check silently dropped
repo:apt:ppa:deadsnakes/ppa @url=https://a,url=https://b   # first url wins
clone:github:o/r @dir=a,dir=b               # first dir wins
```

**Proposed design.** Give every key in the option table its cardinality (`one`/`many`) —
default `one` — and derive the refusal from that table instead of a second list. The keys that
are genuinely plural (`requires`, `formats`) say so where they are declared.

**What it costs/breaks.** Nothing but the list. Configs that wrote a repeated key and relied
on the first now fail loudly (intended).

**Ruling conflict.** None. II.2 says "a key given twice makes a list"; this narrows that to
the keys that mean a list.

---

### 5. `when` is two grammars: nesting is a normal part of one and refused in the other

**Problem.** `Document::walk` recurses into a `when` inside a `when` and stacks the gates
(`mod.rs:311-330`), and a test pins it (`tests/config/grammar/when_nests_inside_a_module.rs`).
`gated.rs:164-169` refuses the same construct in `priority`/`active` with the message "`when`
nests one level". One rule is advertised as "one rule, everywhere" (`target-state.md:203-205`).
Note also that nesting is the only conjunction the language has (finding 1), so refusing it in
`active`/`priority` means a conjunction cannot be written in either file at all.

**Example.**

```
# priority — refused
when os == linux {
  when family == debian {
    apt
  }
}
# modules/editors.txt — accepted, identical shape
when os == linux {
  when family == debian {
    apt:htop
  }
}
```

**Proposed design.** Delete the refusal; let the shared `gated` walker recurse the same way
`Document::walk` does and carry the whole gate chain in `GatedLine.gate` (already a `String`,
`gated.rs:23`; it becomes the join of the chain, or the same `Gates` type).

**What it costs/breaks.** `Vocabulary.nesting` messages disappear; `GatedLine` carries a list
of predicates instead of one.

**Ruling conflict.** None — the spec's sentence supports the change.

---

### 6. One subtraction has four spellings, one intersection three, and `union()` survived the ruling that killed `include`

**Problem.** In a profile line:

- subtraction: `-vim` (`parse.rs:69-76`), `exclude heavy` (`parse.rs:37-41`),
  `a \ b` (`profile_expr.rs:34`), `diff(a, b)` (`profile_expr.rs:31`)
- intersection: `intersect security` (`parse.rs:37-41`), `a & b`, `intersect(a, b)`
- union: `use Work` only — but `|` and `union(a, b)` both parse inside an expression.

V.46 killed `include` because "`use` already means union, so a second word for it is two ways
to do one thing" (`parse.rs:44-54`), yet the function forms were left in
(`profile_expr.rs:31`, module doc comment at `profile_expr.rs:1-8` still describes
`include`/`exclude`/`-pkg` as the profile directives, `include` being gone). A module refuses
all four at load (`modules.rs:14-22`) rather than at parse, so `-vim` in a module parses fine
and fails only when the module is reached.

**Example.**

```
# these four say the same thing and are accepted in one file
-vim
exclude vim
security \ vim
diff(security, vim)
```

**Proposed design.** One spelling per operation, chosen by *where* it is written:

- a line directive: `use NAME` (union), `exclude NAME`, `intersect NAME`;
- an expression: `|`, `&`, `\` only — drop `union()/intersect()/diff()` (the V.46 argument
  applies identically to them);
- refuse `-pkg` inside an expression (today `-vim` is only legal at line start, but the
  asymmetry is invisible in the docs);
- refuse set math in a module at parse time, not at load.

**What it costs/breaks.** Any profile using `union(...)`/`diff(...)` must be rewritten;
parenthesised grouping stays.

**Ruling conflict.** None; it completes V.46's own reasoning.

---

### 7. `@url` has two meanings on two statement kinds

**Problem.** `@url` on `repo:` is the repository's address (`validate.rs:222`, read at
`validate.rs:58-70`). `@url` on a package line is "where to install from" (`validate.rs:705`,
U39). Same key, two concepts, one of them a policy decision (install source is restricted by
capability, `validate_install_source_options` at `validate.rs:840-869`).

**Example.**

```
repo:brew:homebrew/cask @url=https://github.com/Homebrew/homebrew-cask
helm:myplugin @url=https://example.com/plugin.tgz
```

**Proposed design.** Rename one of them. `repo:` takes `@address=`; a package keeps `@url=`
(install source) or the reverse — but not both.

**What it costs/breaks.** Existing lines using the renamed side are refused at `check`.

**Ruling conflict.** Yes, both spellings are ruled: U39 names `@url` for the install source,
`#214` (`target-state.md:404-408`) names `@url` for a repository address. A rename amends one
of those two rows in the same commit; that is the cost.

---

### 8. `@export=no` is unreachable on the lines that carry no options, and a `param` default swallows it

**Problem.** `Statement::exports()` returns true when a statement has no options
(`statement/mod.rs:530-541`). `use`, `exclude`, `intersect`, `-pkg`, `param`, `NAME = VALUE`
and a bare expression are exactly those lines. Worse, `parse_param` takes everything after the
first `=` as the default (`parse.rs:368-395`), so the option is not refused — it becomes part
of the value.

**Example.**

```
use editors @export=no        # error: "`use editors @export=no` names more than one thing"
- vim @export=no              # parses as Subtract("vim @export=no")
param gpu = none @export=no   # default IS the string "none @export=no"
```

**Proposed design.** Make `@export=no` a line modifier parsed before the statement body, like
`-` — `use editors` and `param gpu = none` both gain it, and the option tables stop carrying
the exception at `validate.rs:616-618`. Alternatively refuse `@export` anywhere it is not a
real option list (the `param` case above must at least stop swallowing it).

**What it costs/breaks.** A modifier position for `@`; the exception in
`validate_extra_options` goes away.

**Ruling conflict.** None (II.94 says the opt-out exists; it never limits it to option-carrying
kinds).

---

### 9. The block form's supported kinds are a hand-written list that contradicts the option tables

**Problem.** `merge_options` (`mod.rs:647-676`) decides which statements take a `{ }` body with
a `match` written by hand. It puts `Repo` and `Generate` in the "this statement takes no
options" arm (`:661-664`), while `repo:` takes `@url` (`validate.rs:222`) and `generate:`
accepts `@export=no` through the short form (`validate.rs:616`).

**Example.**

```
repo:apt:ppa:deadsnakes/ppa {
  url = https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu
}
# error: "this statement takes no options"

generate:./bin/pick.sh { export = no }   # refused, while generate:x @export=no is accepted
```

**Proposed design.** Ask `Statement::options()` (`statement/mod.rs:498-521`) whether the kind
carries options (or the option table, finding 2), instead of restating the list. A kind whose
options are empty still refuses, with the same message.

**What it costs/breaks.** None; the hand list is deleted.

**Ruling conflict.** None.

---

### 10. `RESOURCE_BACKENDS` does not contain `firewall`, while `listed_as` answers `firewall:`

**Problem.** `Statement::RESOURCE_BACKENDS` is `["service", "link", "setting"]` (`statement/mod.rs:952`),
with a doc comment saying it is pinned to `listed_with_options`, but
`listed_with_options` returns `Some((("firewall", name), o))` (`:966`). The guard consults the
constant, not the method (`app/sync/guard.rs:263`), so a `firewall:` name that is not
declarable alone (a `default/incoming` policy, which needs `@value=`) falls through to
`is_declarable` (guard.rs:266) and gets the "no line can hold this name" sentence that
RESOURCE_BACKENDS exists to prevent. The test that claims to pin the list
(`tests/config/grammar/statement/tests/the_resource_prefixes_are_one_list.rs:10-21`) enumerates
only `service`, `link`, `setting` and never asks about `firewall:`.

**Example.**

```
firewall:default/incoming @value=deny
```
On a machine that lists it, `shall protected` answers about `firewall:default/incoming` with
the undeclarable-package sentence.

**Proposed design.** Add `firewall` to the constant and to the test's enumeration (which the
test's own docstring says checks "in both directions"), or derive the constant from the
match arms so a kind added to `listed_with_options` cannot be missing from it.

**What it costs/breaks.** None.

**Ruling conflict.** None.

---

### 11. `@scope=system` and `@user=NAME` can be written on the same line, and the word "user" means two things

**Problem.** `@scope=user|system` (U19, `model/scope.rs:1-14`) says which domain the store is
in; `@user=NAME` (U71, `decisions.md:9860-9895`) says which account the line belongs to. Both
are legal on `link:`, `setting:` and `shim:` (`validate.rs:181-200`), and no rule refuses the
pair, even though `@scope=system` means "every account" and `@user=alice` means "alice's".
`validate_scope` (`validate.rs:535-557`) checks only that the value is `user|system`.

**Example.**

```
setting:org.gnome.desktop.interface/color-scheme @value=prefer-dark,scope=system,user=alice
```
Parses, passes `check`, and the two halves mean contradictory things (alice's session key in a
machine-wide store).

**Proposed design.** Refuse `@scope=system` together with `@user=` at parse, naming both
(`a line is either the machine's or one account's`). Optionally rename `@scope` to `@domain`
so "user" is one concept (the account) and not two.

**What it costs/breaks.** Configs carrying both keys fail at `check` (they are contradictory
today anyway).

**Ruling conflict.** Yes on the spelling: U19 rules `@scope=user|system`, U71 rules `@user=`.
Keeping both keys but refusing the contradiction is compatible with both; only the rename
would amend them.

---

### 12. `when` predicate syntax has optional halves, two spellings for one fact, and no `not in`

**Problem.**

- `in [a, b]` and `in a, b` both work: `list_operand` strips brackets if present
  (`parser.rs:260`), and the spec and error hint both show only the bracketed form
  (`target-state.md:210`, `mod.rs:319`).
- `host` and `hostname` are two keys for the same value (`parser.rs:65`).
- `os == linux` and `os == "linux"` are both accepted (`Value::parse_literal`,
  `model/vars.rs:42-58`).
- There is no `not in`; `when os not in [windows]` fails with "invalid `when` predicate"
  (`parser.rs:184-188`), while `os != windows` works — so negation exists for one value and
  not for a list.

**Example.**

```
when os in linux, macos { apt:htop }       # accepted, undocumented
when os in [linux, macos] { apt:htop }     # accepted, documented
when os not in [linux] { scoop:git }       # error
```

**Proposed design.** Pick the documented spelling and refuse the other (`in` requires
brackets, list values require no quotes or always accept quotes — pick one); keep one of
`host`/`hostname` as the key and let the other be an alias with an error or drop it; and add
`not in` as the same operator with a negation flag.

**What it costs/breaks.** Files using the undocumented spelling fail at `check`.

**Ruling conflict.** None; II.2 documents `in [a, b]` and lists both `host` and `hostname`.

---

### 13. The `schedules` file is a full manifest, and file-context rules are one-directional

**Problem.** `schedule:` is refused anywhere but the `schedules` file
(`model/resolve.rs:972-980`), and `NAME = VALUE` is refused anywhere but `vars`, and `param`
anywhere but a module (`:989-1011`). But the `schedules` file is read with
`parse_document` and its statements are added to the set like a module's
(`resolve.rs:596-604`) — with no check that they are `schedule:` lines. A `link:` or
`apt:jq` written there is applied, and a `use editors` written there is parsed by the same
grammar (`parse.rs:19-27`) yet never expanded (the schedule file is not walked by the use
expander), so it ends up in the extras list.

**Example.**

```
# schedules
apt:htop                  # accepted and installed from the schedules file
use editors               # accepted, never expanded
```

**Proposed design.** Give every file a vocabulary the parser enforces: `schedules` accepts
`when` and `schedule:` lines; anything else is refused there with the same sentence as
`outside_the_schedules_file`. `modules` and `profiles` accept declarations; a `var` or
`param` or `schedule:` in the wrong file is refused where the line is read.

**What it costs/breaks.** Files that used `schedules` as a spare manifest fail at `check`.

**Ruling conflict.** None; it enforces II.2's own "a `schedule:` line belongs in the
`schedules` file and only there" in both directions.

---

### 14. "This runs after …" has two unrelated spellings, and only package lines can declare a prerequisite

**Problem.** `@requires=BACKEND:NAME` is a package-only option (`validate.rs:683-724`,
validated at `:1121-1134`), and no other statement kind can say what it needs first. Meanwhile
`exec:` has `@after=N` (`exec.rs:29`, validated `:110-135`), which is not a dependency but a
count of packages that moved. The word "after" therefore means "how many packages moved" in one
place and nothing at all in another, and the concept "run this after that" can only be written
for packages.

**Example.**

```
apt:jq@requires=apt:libfoo        # legal
service:nginx@requires=apt:nginx  # error: not an option on service:
exec:./setup.sh@after=5           # "after five packages moved", not "after X"
```

**Proposed design.** One ordering key on every statement kind that has a phase
(`@requires=BACKEND:NAME`), or at minimum on the ones whose phase depends on a package
(`service:`, `link:`, `shim:`, `setting:`); and rename `exec:`'s threshold to `@after-packages=N`
so the word "after" no longer has two meanings.

**What it costs/breaks.** A new key on four kinds; a rename of one key.

**Ruling conflict.** None; V.29 rules the shape of `requires` on packages, not that it is
package-only.

---

## What is already good and must be kept

- **One parser for `backend:name`** and one writer. `Statement::line()` (`statement/mod.rs:378`)
  and `declared`/`declarable_line` (`grammar/mod.rs:37-160`) are the only places that decide
  how a declaration is spelled; `key()` (`statement/mod.rs:329`) is the only statement identity.
- **The keyword table with typed roles.** `KEYWORDS` + `KeywordRole`
  (`statement/mod.rs:705-880`) plus the spec ratchet
  (`tests/review/grammar_table_matches_the_spec_tests.rs`) is the mechanism that stops a
  shipping prefix from being undocumented; the same design should be reused for option tables
  and file vocabularies (findings 2, 4, 9, 13).
- **Closed option keys per kind, exhaustive by enum.** `OptionKind` (`validate.rs:126-179`) with
  a `keys_for` that has no default arm (`:513-527`) makes a new kind a compile error, and
  `validate_extra_options` refuses an unknown key on every kind, including `repo:` and `priority`
  (`:603-650`, `model/priority.rs:92-96`).
- **`@export`'s closed vocabulary and the reason written next to it** (`validate.rs:655-673`):
  the model for every boolean in finding 3.
- **Two-form options with the limit stated out loud.** Short form is a comma list; block form
  is verbatim (`options.rs:110-201`, `:361-401`). The `#` rule and the "did you mean a comment"
  hint (`options.rs:387-393`), and the spliced-option lexer (`options.rs:292-345`) are real
  work that keeps a value from swallowing the next option.
- **Refusals that teach.** `keyword_is_not_a_package` (`parse.rs:184-206`), `include`'s refusal
  (`parse.rs:44-54`), `reject_leading_dash` (`parse.rs:532-549`), and the
  `is_declarable` round trip (`grammar/mod.rs:78-160`). Keep this tone.
- **Case as the module/profile distinction** (`Reference::classify`, `statement/mod.rs:110-130`)
  and the `$name` versus `name` sigil rule (`parser.rs:52-66`, IX.4) — both are one-spelling
  rules that already hold.
- **One block reader.** `strip_comment`, `block_header`, `when_predicate` (`grammar/mod.rs:340-370`)
  are shared by every file walker, and `gated::read` is one implementation for `active` and
  `priority` (`gated.rs:76-192`).
- **`Options` as a map of lists with `set` distinct from `insert`** (`options.rs:60-89`): the
  fix for finding 4 is a table on top of it, not a replacement.
- **Reserved backend names** `re`, `list` (`statement/mod.rs:15`) and the `re:` pin requirement
  (`parse.rs:615-660`): two spellings that would collide are closed at the grammar.

## Shortcuts taken that would be costly to reverse

None. Every finding is a change inside `src/config/grammar` and the readers beside it; none of
them needs a new file format, a compatibility path, or a data migration that could not be
written as a one-line rename.

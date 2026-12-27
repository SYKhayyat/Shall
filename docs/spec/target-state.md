# Part II — The target state

*[Shall v7](../SPEC.md) — the map is there; this is one part of it.*

## II.1 Files on disk

**Your repo** — `$SHALL_CONFIG_DIR`, else the platform config directory (`$XDG_CONFIG_HOME/shall` on
Linux, `~/Library/Application Support/shall` on macOS, `%APPDATA%\shall` on Windows). `HOME` alone
does not move it, and `--explain` names whichever variable did. **This is a git repo.**

```
modules/            your lists              lowercase names       *.txt
profiles/           your choices           Capitalized names
active              which profiles are on
priority            which backends, in order
vars                your own names for conditions
schedules           when Shall runs itself
adapters/           how to drive things Shall does not ship
  backends.toml       a package manager (XIII.2)
  settings.toml       a settings store (K17)
  bootstrap.toml      how to obtain a manager this machine lacks (7c)
  init.toml           an init system (U36)
  snapshot.toml       a snapshot/rollback provider (U27)
  secret.toml         a secret-decryption provider (U38)
  firewall.toml       a firewall (7o)
hooks/              a script per Shall event — on_drift, after_sync, … (7j)
locks/              what everything resolved to    one file per backend
preferences.toml    refusals and behaviour
```

**`adapters/` is one file per kind of thing Shall does not ship** — how to *drive* a manager, a
settings store, an init system, a firewall, a snapshot provider; and how to *get* a manager. All
of them are code the repo carries, so all of them go through II.12's approval ledger: they arrive
with a pulled config, and a config that can run a command on first sync without being read is the
whole reason that ledger exists. **`shall lock` approves every `*.toml` in `adapters/`, by
reading the folder, never a list named in the source** — a named list forgot `firewall.toml`
once, leaving it unapprovable and its rows refused on every sync (V.72), which is why the
assertion "every adapter file is approvable" is made against the directory rather than a sentence.

**A definition in `adapters/backends.toml` may take a built-in's name, and only by saying so
(Q6).** Adapters register last, and a name already in use is skipped — being named `apt` is not a
way to become `apt`. `overrides = true` on the definition replaces whatever holds the name,
built-in included, because a manager can change its CLI and the person on that machine has to be
able to correct it that day. **Two deliberate acts, never one:** the sentence in the definition,
and II.12's approval of the file it is in. Shall says so on every run that loads it, naming the
backend and the program it now runs, and `check health` answers for the replacement rather than
for the built-in it displaced. Snapshot providers, init systems and secret stores are unchanged —
they still never shadow a built-in.

**Every adapter table answers the same three questions the same way** *(Y13)*. A row says what it
is called, which OS it is restricted to (absent means any), and why Shall will not act on it —
and everything asked *about* rows is written once: the OS filter, the floor a row clears to be
acted on, the shipped-then-user merge, the search for the row that describes this machine, and
`{placeholder}` substitution. **A row type carries its own argv and nothing else is per-table**;
folding a firewall's `allow`/`deny`, an init's `start`/`stop` and a store's `read`/`write`/`reset`
into one schema would be a struct of twenty optional fields, which is the shape that makes a
table unreadable.

- **Every table can be confined to one platform.** `[[secret]]` could not, and it is the one
  table whose rows are handed a plaintext secret.
- **A second row claiming a name is refused and said out loud**, in every table that is keyed by
  name. `[[bootstrap]]` and `[[prereq]]` are keyed by *manager* and carry several rows for one —
  asdf needs a plugin per declared tool — so they pick with their own rule and do not deduplicate.
- **The shipped rows clear the same floor a user's row clears**, which is what K17/U1 has always
  said and what the built-in snapshot rows were not doing.
- **Writing the shared machinery a second time is a build failure**, not a review comment: the
  seven copies were each written by someone doing something reasonable in the file in front of
  them, and a ledger of tables would not have caught any of them (V.145).

**A definition in `adapters/backends.toml` may declare every capability a built-in has**
(U2, extended 2026-08-05 by `Q43`/`Q44`). `outdated_args` is the manager's own "what has an
update" verb; `machine_list_args` a machine-readable listing to prefer over `list_args`, with
`machine_list_parser` beside it. **Absent means *this backend cannot answer that*, never *the
answer is none*** — a definition with no `outdated_args` is asked per package, which is slower
and still an answer, while one that reported an empty set would mark the whole backend current.
A `machine_list_args` without its own parser is refused by name rather than read with the text
parser, which would hand JSON to a column reader and report an empty machine. And a definition
that declares an outdated verb is reachable through it **even with no `search_args`** — a
manager that lists updates but has no catalogue to search is an ordinary shape, and gating the
capability on search alone made its updates silently unreportable. `search` itself still refuses
by name when it was never configured.

**Extended again 2026-08-06 by `Y11`:** `clean_cache_args` is the manager's own way of emptying
its download cache, with `clean_cache_binary` for a manager that empties it with a different
program; `repo_remove_binary` for one that adds a source with one program and drops it with
another. Absent means *this manager has no such verb*, which `shall clean-cache` reports as
nothing to clear for that backend rather than as a success. Every field a built-in row gained
in that change is here too — that is what "a first-class peer of a built-in" has to mean, and
the reason `clean_cache` was worth a field at all is that when it existed only as Rust in six
modules, no definition and no row could say it.

**Every file above may begin with a byte-order mark, and it is read anyway** (Q22). Notepad
writes one by default and no editor shows it, so before this the three bytes became part of the
first name on the first line and the refusal named two strings that render identically. The mark
is stripped where text enters a parser — never where a file is read, because `edit.rs` reads
these same files in order to rewrite them and II.16 forbids Shall rewriting your files, encoding
included. **Only at the start**: a zero-width character anywhere else is still refused by name
(V.112).

**Where the repo is, in four answers and one rule.** `--config-dir`, then `$SHALL_CONFIG_DIR`,
then Shall's own settings file, then the platform default; `shall path --explain` says which of
the four won. **Every one of them must be an absolute path, and a relative one is refused by
name** — the flag, the variable, the stored value, and `shall path --set` alike. A relative root
means a different directory per invocation, and the refusal is the same sentence at all four
doors (V.125).

**Shall's data** — `$SHALL_DATA_DIR`, `--data-dir`, or the platform data dir, under the same
absoluteness rule. **Never in git. Never in a folder Shall scans.**

**`--config-dir` and `--data-dir` are a pair, and neither isolates a run alone.** Your files and
what Shall recorded about them are two directories; a fresh sandbox with only the first planned
seven removals against the real machine's managed state.

```
registry.json       what Shall currently owns
snapshots/          snapshot metadata, tagged with commit hashes
```

**Secrets** — the environment only. `GITHUB_TOKEN`. Never a file.

*This said `SHALL_GITHUB_TOKEN` until 2026-07-20, and the code never matched it. Ruled the
other way: `GITHUB_TOKEN` is the name `gh` and CI already set, so a machine that has one gets
the higher rate limit without being told to export it twice. The namespacing argument does not
apply to a value that is unambiguously a GitHub credential — and one name either way, never
both.*

**Facts about this machine** — **detected, never configured.** Core count, whether btrfs /
ZFS / Timeshift exists and where, which backends are installed. Shall looks; it does not
ask you to maintain them by hand on every machine forever. **One deliberate exception:
`max_parallel` (owner ruling, 2026-07-17).** The core count is detected and is the default,
but you may set `max_parallel` by hand to cap concurrency *below* it — a preference (spare the
machine while it works), not a fact Shall could look up. See V.41.

## II.2 Grammar

### Lines

A file is lines. A line is blank, a comment, a statement, or a block.

```
# whole-line comment                          anywhere
apt:curl                    # trailing        anywhere on a statement
```

**An unrecognised line is an error.** Not a package name. The error names the file, the
line number, and what was expected.

### Statements

```
NAME                          bare package — short for `list:NAME`
BACKEND:NAME                  this manager or nothing (a pin)
BACKEND,BACKEND:NAME          these managers, in this order, and nowhere else
BACKEND,list:NAME             these first, then the rest of `priority`
list:NAME                     every manager in `priority`, in order — then locked (II.7b)
BACKEND:re:PATTERN            regex — matches names in that backend. Must pin one
absent:BACKEND:NAME           declare it must not exist
repo:BACKEND:SPEC             a repository, for that backend
shim:NAME                     a shim
schedule:NAME                 a scheduled task (only in `schedules`)
service:NAME                  a service
link:SOURCE                   a managed file
dir:PATH                      a directory, created idempotently with ownership and permissions
invariant:NAME                a promise that a path has a copy elsewhere (`#74`, II.93)
setting:SCHEMA/KEY            a desktop setting (`@value=…`), read-before-write
dotfiles:PATH                 a folder mirrored into place, one file at a time
firewall:PORT/PROTO           a port; `firewall:default/incoming @value=deny` a policy
exec:PATH                     run a script the config carries — the one verb
generate:PATH                 a command whose stdout is declarations (U33), off by default
clone:HOST:OWNER/REPO         a checkout reproduced by cloning it (`@dir=PATH`, `@rev=SHA|latest`, `@on-dirty=` — `#215`, `C66`)
use NAME                      reference a module (lowercase) or profile (Capitalized)
```

**The last three arrived after this list was first written, and it did not notice them for two
days.** `exec:` is XIII.3 (built 7b), `dotfiles:` is U22–U25 (built 7n), `firewall:` is N1–N7
(built 7o) — all shipped, all in `Statement`, none of them here. **A grammar table that omits a
shipped statement is worse than one that is short: it reads as the closed set it is not.** The
authority is `config/grammar/statement.rs`'s `Statement` enum; this table is the human copy and
must be checked against it, not against itself.

**It was four, not three, and the fourth outlived the paragraph written about the other
three.** `generate:` shipped as U33, is a `Prefix` in `KEYWORDS`, has its own rule below — and
was still missing from this table on 2026-08-04, read past by every session that read the
sentence above it. A prose instruction to check a copy against its authority is not a check;
`tests/grammar_table_matches_the_spec_tests.rs` is, and it now fails the build if this table
and `KEYWORDS` disagree in either direction (Q29).

**The set is open, and that is the owner's sentence rather than an oversight** — *"i dont think
it is closed, no. we still might add"* — for a reason a freeze did not reach: `generate:` output
is merged *as if typed*, so it re-enters this grammar, and a generator can emit a thousand
computed lines but **cannot emit a statement kind that does not exist**. Generators expand
quantity, never kind, so freezing the kinds would close the one door `generate:` does not
reopen. The price is exactly the sentence above, and the test is what pays it (`V.129`).

**Computation is closed (owner, 2026-12-27, `#516`): all future computation goes through
`generate:`** — no more logic keywords and no fourth `vars` provider. The resource-kind set stays
open.

**`exec:` is the one statement that is a verb, and it bends the model in exactly one place.** A
false `when` on every other statement means *undo*; on `exec:` it does not, because a script that
succeeds makes its own condition false and treating that as removal would flap. What removing an
`exec:` line means is `@undo=` if the line carries one, and **dropping the record and nothing
else** if it does not (U3) — Shall does not invent an inverse for a script that has none, and
`plan` says so in those words.

**`exec:step/NAME` names a step Shall ships instead of a script you wrote (H8).** `step/` is a
reserved first segment: everything else after `exec:` is a path, and neither can shadow the
other. The rows are in `src/model/upgrade_steps.toml`, compiled into the binary — so, like
`builtin_backends.toml`, **they carry no approval question**, while a script of your own still
needs `shall lock`. You approve what you wrote; installing Shall approved the rest. Each row
brings its own `@on=` and `@runs=` defaults, a line may override either, and a step whose tool is
not on this machine is skipped rather than failed.

**Being a verb, it is also the only statement that has to say which verb runs it (H6).** `@on=`
is `sync` (the default), `upgrade`, or `both`. `upgrade` moves managed packages, which is the
one thing a package manager can be asked to do; everything else a machine needs brought
forward — firmware, a plugin manager, a tracked repository, `rustup` components — is a command,
and a command is an `exec:` line. **A step `upgrade` should run says so on its own line, and a
line that says nothing runs on `sync` alone.** The widening is per step and never inherited,
because the approval ledger answers *what* may run and says nothing about *which verb* may run
it.

`use` takes **a name. Never a path, never a URL.** A file from the internet is a fetch step
that puts a module on disk; then you `use` it by name like everything else.

### A bare word that is a keyword is not a package (Q16, ruled 2026-07-30)

Every word this grammar reserves, written alone on a line, is **a parse error** naming the two
ways to mean it. The authority is `config/grammar/statement.rs`'s `KEYWORDS` table — the same
table the parser dispatches on, so a prefix added later is refused bare without anyone
remembering — and it is, today:

```
# prefixes — written `word:`, each introduces a typed statement
absent  repo  shim  schedule  service  link  dir  setting  exec  generate  dotfiles  firewall
clone  invariant
# directives — this grammar's words, written bare
use  param  exclude  intersect  module  when
# the words people arrive with, refused so a typo cannot install a package
if  else  end  import  include
```

The three groups are `KeywordRole::Prefix`, `Directive` and `Foreign`, and the ratchet checks
each group against its own role rather than the twenty-three as one bag: promoting `if` to a real
keyword is a language change, and a check that only counted words would pass it.

The ruling was measured against thirteen of these; the other nine are the same sentence one
layer over — `exec`, `dotfiles`, `firewall` and `generate` are statement prefixes this document
also failed to list when they shipped, and `exclude`, `intersect`, `module`, `use` and `param`
are directives whose bare form fell through to the package parser by the identical route.
Refusing thirteen of the twenty-two it then held would have left the typo live for `exec`.

```
modules/dev.txt:4: `link` is a keyword, not a package name
  to link a file:            link:/path/to/source @target=…
  to install a package by that name:   list:link   (or pin one: cargo:link)
```

Every one of those words is a real package in a real index — `cargo:link`, `pip:absent`,
`scoop:shim`, `gem:if`, `npm:else` — so before this ruling a half-typed `link:` line declared a
package, resolved it, and `shall check` recommended the `sync` that would install it. A typo
that installs software is worse than a typo that stops.

**The escape hatch already existed and needed no new syntax.** A bare `NAME` is defined above as
short for `list:NAME`; writing `list:link` says *"a package called `link`, resolved through
`priority`"* and means exactly what the bare form used to. **No quoting is introduced** — V.10
rejected quotes because `"` needs `\"` needs `\\` needs a newline rule, and that reasoning is
untouched by this.

The rule binds the *word*, not the prefix: `link:` with its colon and nothing after it was
already a legible refusal and stays one.

### Options — two forms

**Short form.** `@key=value,key2=value2`.
**A comma in a value is an error**, not a guess: *"commas need the block form."*

```
apt:jq@version=1.6                    ok
apt:jq@version=>=1.0,<2.0             ERROR → "commas need the block form"
apt:curl@2.0                          ERROR → "did you mean @version=2.0?"
```

**Block form.** Everything after the first `=` to end of line is the value: **verbatim,
trimmed.** No escaping is possible and none is needed.

```
apt:nginx {
  after_install = ./setup.sh --flag=a,b
  requires      = apt:libfoo
  requires      = apt:libbar          # a key given twice makes a list
}
```

- **A value cannot contain a newline.** If you need one, that's a file, not an option.
- **`#` does not start a comment inside a block value.** The value includes it.
- A block value containing ` # ` triggers a hint: *"block values are verbatim — did you mean
  a comment? Put it on its own line."*

### Blocks

**The header decides what the body is.** `module` and `when` are keywords; their bodies are
lines. Anything else is a declaration; its body is options.

```
module fancy {          keyword → body is lines
  apt:neovim
}

when os == linux {      keyword → body is lines
  apt:htop
}

apt:nginx {             declaration → body is options
  after_install = ./setup.sh
}
```

**`when` gates the lines inside it. One rule, everywhere** — in a module those lines are
packages; in a profile they're imports; in `priority` they're backends; in `active` they're
profile names. To gate a whole file, wrap it. Keys: `os`, `arch`, `host`, `hostname`, `family`, `home`, `user`. Operators: `==`, `!=`,
`in [a, b]`.

**`os` is the kernel** (`linux`, `windows`, `macos`, `freebsd`, …); **`family` is the
distribution** (`debian`, `fedora`, `arch`, `suse`, `alpine`), read from `/etc/os-release` and
falling back to the OS name where there are no distributions to tell apart. They are two
questions and neither stands in for the other: `apt` is a `family == debian` fact, not a
`linux` one.

**A family that cannot be shown to be X makes `family == X` false — not an error** (U26). On a
BSD or any host without `/etc/os-release`, `family` is the OS name (`freebsd`), so `== debian`
is correctly false and `== freebsd` is true. The fallback is load-bearing: `family` is **never
empty**, because an empty family is exactly what would make every `when family ==` silently
take the else branch — the silent-wrongness this rule closes.

**`home` is the running user's home directory** (the same directory `~/` targets expand
through) **and `user` is the running user's login name** (`USER`, else `USERNAME`). Unlike
`family` they can be undetectable, and an undetectable fact is an error naming the fact —
`when home ==` on a machine with no detectable home refuses rather than comparing against
`""`, because an empty home makes every path silently relative, which is the failure the
fallback above exists to prevent in the other direction.

### Option keys

| key | meaning |
|---|---|
| `version` | exact or range |
| `hold` | never upgrade. **`@hold` + `@version=` is a contradiction → error** |
| `expires` | **absolute** datetime. Present now, absent after |
| `until` | **absolute** datetime, on `absent:` only. Absent now, present after |
| `requires` | `BACKEND:NAME` — install that first. **A bare name is an error** |
| `after_install`, `before_install`, … | a hook. Hashed and locked |
| `source` | on `shim:` — `BACKEND:NAME`, which provider this stand-in forwards to. **It is read when the shim runs, not when it is deployed**: a shim is the shall binary under another name and has nowhere to keep data, so the answer comes from the line itself, which the shim process has already loaded. Absent means the bare name, resolved through `priority` like any other. **V.152** |
| `cron`, `run`, `notify` | on `schedule:` |
| `enabled`, `persistent`, `jitter`, `elevated` | on `schedule:` — arm it, catch up a missed firing, spread a fleet, raise its privilege. **No scheduler expresses all four**, so each one either expresses the option or refuses it by name; an option nobody wrote is never refused. **V.192** |
| `target`, `content`, `template`, `decrypt`, `identity`, `backup` | on `link:` — one mode per line: inline `@content=`, a `@template=true` source file, a `@decrypt=` source, or a plain link (`#69`); a line naming two modes is refused, and `@template=` is `true` or `false` |
| `enabled`, `status` | on `service:` |
| `value` | on `setting:` (the value to write) and on `firewall:default/…` (`allow` or `deny`) |
| `target` | on `dotfiles:` — where the tree is mirrored. Absent means the home directory. **There is no per-file option**: the tree has no place to write one, which is why it never decrypts (U24) |
| `runs`, `undo`, `on` | on `exec:` — `runs` caps how many times one script *content* may run (`1` is the default, `always` opts out); `undo` is what removing the line runs (U3); `on` is which verb runs the step — `sync` (the default), `upgrade`, or `both` (H6) |
| `scope` | `user` or `system` — on `setting:`, `link:` and `shim:`, the three statements where "for me" and "for the machine" can differ (U19). Defaults to whatever the store does anyway, so it is written only to override. **Writing the default is not an error**: a config is allowed to state a thing it also gets for free |
| `formats` | ordered artifact preference. Repeated key makes the list. Backends that offer a choice only |
| `asset` | filename or glob narrowing the choice; `all` takes every match |
| `bin` | the executable inside an archive |
| `channel` | one version stream. Backends that publish channels only |
| `sha256` | checksum the resolved artifact must match. Not with `@asset=all` — one hash cannot verify several files |
| `allow_http` | bare flag: this URL may be `http://`. Downloading backends only (SEC2) |
| `unverified` | bare flag: nothing vouches for the bytes on this line. Legal wherever something otherwise would — Shall's own `@sha256` on a downloading backend, and a manager that verifies a signature itself (`helm`). Refused where the manager's signed index answers anyway. **Never implied by `allow_http`** — over HTTP the checksum is the only thing left (SEC2). **On a tool that does not verify at all, it is accepted in silence (Q14)** — see below |
| `health` | `port:N`, or a command that must exit 0. A failure **restores the pre-change snapshot** (XIII.5) |
| `url` | where a `helm:` plugin is installed from. **Required on every `helm:` line** (U39) |
| `shim` | bare flag: put a PATH stand-in for this tool in `[bin_dir]`. The form R3's ruling names — a shim asked for on the tool's own line, rather than as a separate `shim:` statement. **It declares the same resource that a `shim:` statement does** (V.111), so it is placed, counted, guarded and torn down like one: adding the option to an installed package creates the stand-in, and deleting the option removes it |
| `sandbox` | bare flag: the shim above, and `shall run` confines the process |

**A confinement that is not in force says so, at `warn!`, before the command runs** (H4, owner
2026-08-13; V.H4). `@sandbox` on a host with no mechanism does **not** refuse — the escape hatch
`sandbox.fallback_allowed` stays open and stays the default, because a feature here is built (V.203 covers what a mechanism owes the child it runs: an environment that starts empty)
fully rather than withdrawn for being misusable, and within reason people are smart. What it may
not do is degrade **silently**: the run is announced, the sentence names why, and
`sandbox.require_bwrap` (Linux) / `sandbox.windows_require_sandbox` (Windows) refuse outright for
an administrator who wants that — **both read, both outranking `fallback_allowed`.**

**One decision, carried as a value.** `Sandbox::decide` is the only place that answers *"is a
mechanism in force, and if not may this proceed"*, and its answer travels with the command as
`Confinement`. A caller holding a `Command` cannot otherwise tell a real `bwrap` invocation from
a bare one — they are the same type — which is how `run.rs`'s one user-visible warning became
unreachable and how a fallback that built no boundary came to log *"Falling back to PATH
isolation"*.

**A shim never resolves to itself.** `[bin_dir]` is on `PATH` *ahead* of the real binary — that
is the whole mechanism — so Shall looking up the shimmed name by bare name finds the shim, which
re-enters Shall, which looks the name up again. Every name Shall spawns is therefore resolved
through `PATH` **skipping any file that is the shall binary under another name**. The identity
question is asked of the file and never of the directory: `web:`, `github:` and `appimage:`
deploy real executables into that same `[bin_dir]`, and excluding the directory would hide them.
**V.152.**
| `classic` | bare flag: install this snap unconfined. `snap` only. **Converges (Q20):** adding it to an installed snap runs `snap refresh --classic`. `@classic=false` on a snap that is already classic is **refused** — snapd cannot narrow confinement, and only remove-and-reinstall can, which is the guard's call. Omitting the option manages nothing |
| `size` | the size a volume is created at. **Required on `lvm:`** — `lvcreate` has no default, so a line without one describes nothing that can be made. `lvm` only |
| `quota` | a cap on what a declared storage object may use. `btrfs` and `zfs` only |
| `mount` | where a declared storage object is mounted — recorded in fstab, so it survives a reboot, and taken out again when the declaration goes. `btrfs` and `zfs` only |
| `mount_options` | what the fstab entry's option field carries. `btrfs` only — ZFS keeps its mount properties on the dataset and has no such field — and **an error without `@mount`**, since there is then no entry for it to fill |
| `allow_shrink` | bare flag: a smaller `@size` may take space back off a volume that already exists. `lvm` only — a quota is a limit and lowering one destroys nothing — and **an error without `@size`**, since it then permits nothing (Q19) |

**A name may begin with `@`, and only the first character is special** (Q23). npm's scoped
packages are named `@scope/name` and every manager that has them prints them, so a name Shall
lists is a name Shall accepts: `npm:@angular/cli` is that package, and
`npm:@angular/cli@version=17.3.0` is that package pinned, because every `@` after the first
character of the name still opens the options (V.113).

**Changing an option changes the machine, or the line is refused with a reason** (Q21, ruled
2026-07-31). Every key above is a declaration, and a declaration that stops applying the moment
it is first applied is II.2's line-that-does-nothing arriving one layer in. **"Nothing happens"
is not a legitimate outcome of an edit**; neither is "it changed, and `sync` reports a change
again next run". Where the change cannot be applied at all it is refused **by name**, with the
by-hand path (`@size` shrinking, `@classic` narrowing) — never ignored. **An option the line
omits manages nothing**: absence is not a declaration of the default, or every config that never
mentioned a key acquires refusals it never asked for (V.107, V.108).

**The proof is per option, not per backend.** A lifecycle is install → list → remove and never
edits a declaration, which is exactly how five options stayed dead through thousands of green
checks.

**A key one family of backends reads is legal there and refused by name everywhere else** — the
same shape as `@url`, and for the same reason: `apt:curl@quota=10G` would read as the machine
having been told something when nothing anywhere would act on it. The authority is
`backends/capability.rs`, one table read by both the grammar and the install path, and a test
across the join asserts every key a backend reads is a key this grammar accepts (Q18). That
join is the rule, not the courtesy: five keys were read by code and refused by the parser at
once, which made `lvm:` unwritable, `snap --classic` unreachable, and shims — declarative-only
since R3 — impossible to declare.

#### `@unverified` on a tool that does not verify (Q16's sibling — Q14, ruled 2026-07-30)

`@unverified` means *"I accept a source nothing vouches for."* On a manager that verifies, Shall
emits that manager's opt-out flag. **On a manager that does not verify at all, the state the
line asks for is already the state the machine is in, so the line is accepted, no flag is built,
and nothing is said.**

Measured, and it is the ordinary case rather than the exotic one: helm 3.21.3's
`helm plugin install --help` documents exactly two flags, `--help` and `--version`. There is no
`--verify`, no `--keyring`, no provenance — helm 3 verifies *charts* (`helm install --verify`
exists) and does not verify *plugins*. Helm 4 added plugin verification, which is where
`--verify=false` comes from.

So the earlier reading — *"accepted, and does nothing"*, the class this register keeps closing —
was the wrong diagnosis. It is **accepted, and already true**, and refusing the line would
reject correct configuration and take away the only way to install a helm plugin on helm 3.

**What this must not become is a warning.** Withholding a flag the tool never had is not an
event; a `warn!` there teaches people that a working run has a problem in it.

**And it is what makes the drift gate possible rather than impossible.** The capability table is
asserted against what the installed tool *does*, in both directions: where the tool verifies,
`@unverified` must put a flag in the argv; where it does not, the argv must carry none and the
run must be quiet. A gate written as "the flag is always present" is red on helm 3 for a reason
that is not drift, which is exactly what it was blind to.

### A name is what the manager will still answer to (U39)

**A declaration names the package, never the thing its install command happens to take.** Where
a manager installs by one string and lists and removes by another, the *listed* one is the name
and the install argument rides in an option:

```
helm:diff @url=https://github.com/databus23/helm-diff
```

**A `helm:` line without `@url=` is refused, and the refusal names the fix.** Shall does not
derive the plugin name from the URL.

### `link:` and the file that was already there (T6, ruled 2026-07-23/26)

**A `link:` that replaces a file you wrote backs it up first, and removing the declaration puts
it back.** The backup is not a pile that grows: it exists to survive one replacement, and the
teardown restores it and deletes it. That is what dissolves the question of how many may
accumulate — **a backup that is put back cannot accumulate**, so there is no retention key and no
command to list orphaned backups.

**`@backup=no` opts one line out, and there is deliberately no machine-wide key.** The exception
is stated where the exception is. A setting that turned backups off everywhere would be copied
between machines and pasted from the internet like every other setting, and the file it silently
stopped preserving would be one somebody hand-wrote.

**A link is keyed by its destination, never by its source.** The teardown used to be handed the
declaration's source, so undoing a `link:` deleted the file in the user's own dotfiles repo and
left the deployed copy standing. Keying by destination also means editing `@target=` undoes the
old destination instead of orphaning it forever.

**Decrypt mode never backs up at all.** `backup_once` exists so a user is not silently robbed of
a config file they hand-wrote; a secret Shall itself decrypted a moment ago is not that, and the
copy would sit in plaintext under the ordinary umask beside a file that got `0600` (T1).

**A `link:` carries at most one content mode** (`#69`): inline `@content=`, a `@template=true`
source file rendered with the machine's facts (`OS`, `ARCH`, `USER`, `HOSTNAME`, `HOME`,
`FAMILY`), a `@decrypt=` source, or a plain symlink — in that precedence order, and the
grammar refuses a line naming two. `@content=` is substituted with `$name` (variables, then
facts) at resolve time; a template is rendered at apply time through the one shared context
the installer and the checker both use, so `check` reads a rendered template back rendered —
a destination holding the raw source is drift, not `unverifiable`. Only the plain mode places
a symlink; the managed modes compare bytes. (V.207)

**A `dotfiles:` tree is the `link:` lines it stands for, and gets every one of the rules above**
(2026-08-06, `Y10`). It is expanded once into those lines, and from there it is not a second
thing: the `link:` backend places each file, the extras ledger keys one row per placed file, and
the shared teardown restores the original through the removal guard. So a tree that replaces a
file you wrote backs it up, `--replace-existing` waives the refusal and never the preservation,
deleting a file from the tree removes its link and puts your file back, and deleting the line
does that for the whole tree. **A tree with its own placement loop had none of it** — it called
`remove_file`, and a file deleted from a tree left a dangling symlink for ever. **V.139.**

**A tree's removals count against `max_extra_removals` like any other resource's.** Deleting a
`dotfiles:` line with more files than the ceiling is refused by name, pointing at the setting to
change — the same refusal twenty-one `link:` lines get, out of the same budget, because a tree is
a pile of `link:` lines and nothing else. Exempting a tree would be the second teardown again.

**Ownership is what the ledger recorded, not what the filesystem looks like.** *Did Shall put
this here?* is answered by the row, in union with "is it a symlink" for anything placed before
the row existed. Asked as `is_symlink` alone it is wrong wherever the deploy falls back to a
copy: Shall called its own file a destination it did not create, and refused to touch the tree
containing it.

**A `link:` links, on every platform and every drive; a copy is what a missing privilege gets,
and it says so** (2026-08-06, `Q48`). Windows is not asked whether the source and destination
share a drive — a Windows symlink stores its destination as a string and resolves it on open, so
it spans volumes, and the check that claimed otherwise compared a verbatim `\\?\C:` prefix
against a plain `C:` and answered *different drive* for every path on every machine. The only
thing that genuinely varies is `SeCreateSymbolicLinkPrivilege`, so it is the only thing handled:
the symlink is attempted, and `ERROR_PRIVILEGE_NOT_HELD` — and no other error — falls back to a
copy under a warning that names Developer Mode and says edits will not propagate until the next
sync. **V.141.**

### Health checks (XIII.5, U7)

**Two scopes, one revert path.** `@health=` on a line answers *did this upgrade break this*.
A `health = [...]` list in `preferences.toml` answers *is the machine still working* — the
boot, the network, the thing two packages away, which no package can see. **They are not
alternatives**: both run after a change, and a failure of either restores the snapshot the
sync took before it started.

**Declared health checks with no snapshot provider are refused before the change starts** —
not after, when the upgrade has already happened and the check can only confirm the damage.

**Health is an open vocabulary (U31).** A check is a user-declared command (argv, exit 0 =
healthy) beside the built-in checks — a service on a port, a config that must parse, whatever the
user's machine needs. **A check that cannot run is a failed check, never a passed one** (fail
loud): if Shall cannot execute it, the result is unhealthy and the change rolls back. A check
command is argv a shared repo can carry, so it rides the II.12 hook ledger and is approved by
`shall lock`.

> **Half built (checked 2026-07-26).** The open vocabulary and the fail-loud rule are real —
> `model/health.rs::Probe::Command` takes any command, and `probe_ok` returns false when it
> cannot run. **The ledger sentence is not:** `verify_health` runs the command directly and
> consults no ledger, so an `@health=` arriving with a pulled config runs unapproved. It is the
> one runnable thing in the tree that II.12 does not see. Phase 7p, item 8.

```
apt:nginx@health=port:80          the port must answer after this installs
apt:nginx@health=systemctl is-active nginx
```

### Artifact selection (V.48)

`github:sharkdp/fd` names a repo, not a file. A release ships a `.deb`, an `.rpm`, an
`.AppImage`, a `.tar.gz` and a bare binary, and **a declaration that resolves to a different
file on two machines is not declarative.**

**`formats` is an ordered preference over a closed vocabulary.** First match wins; a later
entry is a fallback, never an addition. An unrecognised name is an error naming the legal set:

```
deb  rpm  appimage  tarball  zip  exe  msi  pkg  dmg  binary
```

**Arch and OS are not preferences.** The asset list is filtered to what this machine can run
*before* `formats` is consulted, from detected facts. There is no `@arch=`: a declaration that
requests an artifact your machine cannot execute is a footgun with no use case. A filename that
names a foreign OS or architecture is rejected; one that names neither is kept, because absent
evidence is not evidence of mismatch.

**When two assets are still equally legal, the tie-break is one rule in one place:** the format
you asked for first, then the asset that names this machine most explicitly, then the shortest
filename, then alphabetical. **The choice and what it passed over are reported and recorded in
the lock** — a guess that is printed and locked is not the guess that drifts.

**`@asset=` narrows; it does not select.** It takes a filename or a glob (`@asset=*musl*`, which
survives a version bump where an exact name does not). When the pattern still matches several,
the same tie-break applies. **`@asset=all` installs every match** rather than choosing.

**One artifact is deployed under the repo's name; several each keep their own.** A line that
resolves to one file puts it on `PATH` as the repo is called (`github:sharkdp/fd` → `fd`), and
`@bin=` overrides that as it always has. A line that resolves to several cannot: one name
cannot hold two files. Each then keeps the name of the program found inside it, and **two that
would land on the same name is an error naming both files** — never one overwriting the other.

**An archive is extracted and the executable inside it is shimmed**, reusing `shim:` rather
than inventing a second way onto `PATH`. The executable is guessed from the package name;
`@bin=PATH` names it when the guess is wrong, and turns the guess off rather than falling back
to it. **Finding none, or several, is an error listing what the archive held** — never a pick.

**Both keys are errors on the wrong backend.** `formats` is legal where one name resolves to
several downloadable artifacts; `channel` where one artifact ships in several version streams.
Everywhere else the ecosystem already decided, and **silently ignoring an option the user wrote
is how a config grows lines that do nothing.**

**`channel` is singular and unordered.** There is no "try edge, fall back to stable": a fallback
across version streams silently downgrades a machine, and the user asked for a stream, not a
best-effort.

**A changed `channel` is drift on every backend that has channels, and the repair is whatever
that backend's switch actually is** (D13; owner ruling 2026-08-09, `Y23`). snap refreshes in
place. flatpak has no switch at all — it installs branches side by side and keeps them — so the
declared branch is installed and `make-current` points the app at it, and **the branch that was
there is left installed**: removing it is a removal, and a channel edit did not ask for one.

**A channel Shall cannot read is left alone, and two branches is a channel it cannot read.**
flatpak's listing has no column saying which installed branch is current, so an app on two of
them reports no channel rather than one of the two. This is D13's rule and not a shortcut around
it: a guessed value schedules the same switch on every sync for ever, which is worse than the
drift it was meant to catch. **V.151.**

## II.3 Modules

- A module is a **list of lines**.
- **The filename is the module name, lowercased.** `Editors.txt` → module `editors`. A file
  with no `module` block is one module named after the file. Anything outside a block
  belongs to the file's own module.
- **A module can `use` other modules. A module can NEVER reference a profile.** The layering
  rule. **A `use` loop is an error** (II.7).
- **`modules/*.txt`. The folder decides.** Anything else in `modules/` is silently ignored,
  so a `README.md` costs nothing.
- **Shall only parses what the active profiles reach.** `shall check` parses everything on
  demand.
- **No `present:`.** A bare line already means present.
- `-` subtraction does not exist in modules. `absent:` does.
- **`generate:PATH` — a command whose stdout is declarations (U33), off by default.** With
  `allow_generators = true`, a generator runs through the II.12 ledger and its output is spliced
  into the stream before probing and collection, so it passes the same guard and removal preview
  as a typed line; a generator that fails is a failed resolution, never an empty set (V.79). It
  takes no options and is approved by `shall lock` (scanned first, because resolving runs it).
  The `exec:` half of U33 is the U4 amendment: `exec:` may now install software — a documentation
  change, since exec's per-script ledger approval is already its gate.
- **A module may take parameters (U32).** `param user` (required) / `param gpu = none` (with a
  default) at the top of a module; `use workstation(user=shaul, gpu=nvidia)` binds them. The
  values substitute through the existing `$name` machinery one scope wider — into `when` and into
  every value the global `vars` pass reaches — and a missing required parameter, or an argument
  naming no parameter, is a loud error, never a silent empty string (V.78). The expansion is
  ordinary declarations, shown in `shall eval` and the removal preview before anything runs. A
  profile takes no arguments: only a module declares `param`.

## II.4 Profiles

- Set math over modules and profiles: `|` union, `&` intersect, `\` difference, `-`
  subtract, parentheses. Directives `exclude` / `intersect`; **`use` is union** (V.46).
- **Set math produces packages, so a profile that uses it resolves to packages, not to
  modules** (V.46). It operates on lines, not on names, so **every surviving package still
  knows the file it came from** and `upgrade --module` still finds it.
- **Order is fixed: gather, then narrow by each `intersect`, then subtract. Subtraction
  always wins**, whatever order you wrote the lines in — otherwise `use gaming` below
  `-steam` quietly puts steam back.
- `intersect` narrows and never adds: a package only the other side has does not appear.
- **A profile MAY hold package lines directly.** Cost, accepted knowingly: a module can
  never reach them (layering rule), so they are unshareable, permanently.
- **Only profiles can be activated.** By name, in `active` — by hand or via `activate` /
  `activate -a` / `deactivate` (II.6).
- **A profile may reference profiles. A `use` loop is an error** (II.7).
- `absent:` does not exist in profiles. `-` does.

## II.5 Naming

- **Profiles are Capitalized. Modules are lowercase.** `(Work | gaming) & security` tells
  you what everything is with zero noise.
- `use` disambiguates a reference from a package. Case disambiguates profile from module.
- Filenames are lowercased into module names, so a filename can never mint a profile.
- **Error messages must teach the rule:** *"no profile named `Editors` — did you mean the
  module `editors`? Profiles are Capitalized, modules are lowercase."*

## II.6 The other files

**`active`** — a plain list of profile names, unioned. Answers exactly one question: *what
is this machine set to right now?* Nothing else goes in it.

**Names, never expressions.** The set math lives inside profiles (II.4). `active` is the one
file you read to know what is on, so it stays a list you can read at a glance. `when` gates
it like any other file (II.2).

```
Work
Gaming

when host == laptop {
  Travel
}
```

**Three commands write it. Nothing else does.**

| form | does |
|---|---|
| `activate NAME…` | `active` becomes exactly this list |
| `activate -a NAME…` | adds to the list |
| `deactivate NAME…` | takes away from the list |

All three **write the file and sync** — the same as editing it by hand, because the file is
the state. Each prints what it touched: `active is now Work, Gaming`.

- **`activate -a` and `deactivate` write names at the top level and never touch a `when`
  block.** A block is something you wrote; those two add to it and subtract from it by hand,
  or not at all. **`activate` is the exception, and it is the whole exception** — see the next
  bullet. *(This bullet used to say "the CLI" and applied to all three verbs, which
  contradicted the one below it. Owner decided 2026-07-17: the set form sets.)*
- **`activate NAME…` overwrites the file — blocks included.** It is the set form; it sets.
  **This is not a special case and gets no extra refusal** (V.44). It does not ask, because
  overwriting the list *is* the command's job — but **it is not silent** (S6): it names every
  block it removed. *"active is now Work, Gaming. Removed the `when host == laptop` block on
  line 4."* **Automatic and silent are different things, and only one of them is a decision
  the user gets to review after the fact.**
- **The asymmetry is the point, and it is the reason `-a` exists.** `activate` is the blunt
  verb: it makes the file say exactly what you typed, and a block is part of what the file
  says. If you want your blocks kept, you want `activate -a` or `deactivate` — the surgical
  pair. **Two verbs that both half-preserve blocks would be two ways to do one thing** (P1);
  one that replaces and two that edit is one way each.
- **`deactivate NAME` removes the name from the top level AND from every `when` block that
  applies to this host.** *"Deactivate" must mean it. A verb that removed the top-level line
  and left the name switched on by a block two lines down would be reporting a state it did
  not reach* — the same defect as `activate` "setting" a list that a block then contradicts.
  If that empties a block, **the block goes too, and it says so**: *"Removed Travel. Removed
  the now-empty `when host == laptop` block on line 4."*
- **A `when` block that does NOT apply to this host is never touched, and that is not an
  exception — it is the same rule.** On the desktop, `when host == laptop { Travel }` is not
  activating anything, so there is nothing there to deactivate. **`active` is a file you
  commit and share; reaching into another host's block from this one would change a machine
  you are not sitting at.** So it changes nothing and says why: *"Travel is not active on this
  host. `active` line 4 activates it when host == laptop — edit that by hand if you meant
  every machine."*
- **This is the one place `deactivate` edits a block and `activate -a` does not**, and the
  asymmetry is not arbitrary: **adding has a choice of where to put the name and removing does
  not.** `-a` appends at the top level because a block is a rule you wrote and it has no
  business joining it. `deactivate` has no such freedom — the name is where it is, and leaving
  it there would make the verb a lie.
- **`activate` with no names is an error:** *"activate needs a profile name. To turn
  everything off, edit `active` yourself."* An unset `$PROFILE` must not empty the machine.
- **`activate -a` on a name already listed, and `deactivate` on one that isn't, say so and
  change nothing.** Not errors — the end state is what was asked for.
- **A name that isn't a profile is an error, and it teaches II.5:** *"no profile named
  `editors` — profiles are Capitalized, modules are lowercase."*
- **`deactivate` removes packages, so it goes through the plan and the guard** like every
  other removal.

**`priority`** — an ordered list of backends, with `when` blocks.

```
when host == laptop {
  apt
  cargo
}

apt
dnf
cargo
snap
```

**Listed = available to Shall, in this order. Not listed = Shall does not use it at all** —
`snap:foo` errors with *"snap isn't in your priority list."*

**`vars`** — your own names for conditions, so `when $role == travel` reads intent where
`when host == thinkpad` reads a proxy for it. It has its own section: **II.6b**.

**`schedules`** — lines, with `when` blocks. **Being in the file means it's on.** No
active-list.

```
schedule:nightly {
  cron = 0 3 * * *
  run  = sync
}
```

`run=` is hashed and locked exactly like a hook. A `schedule:` may take `cron`, `run`,
`notify`, `enabled`, `persistent`, `jitter` and `elevated`, and its cron is validated where the
line is read, so a bad expression names the file and line rather than surfacing when the OS
scheduler is handed the job.
A cron is five fields, six with seconds first, or seven with a year last, or an `@` macro. Each
field is `*` (`?` in day-of-month and day-of-week), a value, a range, or a comma list of those,
each with an optional `/step`. Months and weekdays may be names, and both `0` and `7` mean
Sunday. The refusal names the field and what is wrong with it (C57, V.261).

**`shall schedule add`/`remove` edit this file and converge exactly that one timer** (II.72) —
the file is the state, so the edit IS the command, and the whole-machine converge stays `sync`'s. `schedule list`
reads it. **There is no second store**: the `[schedules]` config table these commands used to
write is deleted (II.17), because two stores could disagree about what this machine runs.

**`locks/`** — **generated. In git. Yours.** Records:

| | | state |
|---|---|---|
| version | `apt:curl → 7.81.0` | **built** (`locks/versions.json`) |
| **hook script hash** | `fonts:after_install → sha256:a3f1…` | **built** (`locks/hooks.toml`) |
| **resolved artifact** | `sharkdp/fd → fd-…-linux-gnu.tar.gz`, its URL, format and hash | **built** (`locks/github.toml`) |
| **resolved backend for an unpinned name** | `ripgrep → cargo` | **built** (`locks/bare.HOST.toml`) |
| **regex expansion** | `re:^texlive- → [312 names]` | **built** (`locks/regex.toml`) |
| **`exec:` script content already run here** | `sha256:… → 1` | **built** (`locks/exec.HOST.toml`). Keyed by **content**, while `locks/hooks.toml` is keyed by declared path — the two answer different questions (*has this already run?* vs *is this allowed to run?*), so a script edited after approval is both unapproved and un-run, which is the pair you want |
| **applied extras** | `service:nginx`, `link:<destination>`, `repo:apt:ppa:x/y` | **built** (`locks/extras.HOST.toml`). It is what makes *removing* a `service:`/`link:`/`shim:`/`repo:` line undo it — without a record of what was applied, deleting the last extra line is a change with nothing to diff against |

**`lock` and `unlock` name the axis they act on** (owner ruling, 2026-08-03, `Z2`):

```
shall lock   [versions|backends|scripts|all] [NAME…] [--list]
shall unlock [versions|backends|scripts|all] [NAME…] [--list]
```

| axis | the ledger | `lock` | `unlock` |
|---|---|---|---|
| `versions` | `locks/versions.json` | pin what is installed | drop the pins; sync takes what the managers offer |
| `backends` | `locks/bare.HOST.toml` | record what each unpinned name resolved to | forget it, so the next sync asks again |
| `scripts` | `locks/hooks.toml` | approve everything the config can execute, at its current hash (II.12) | withdraw approval, so a sync that reaches one refuses to run it |

**A bare `lock` or `unlock` is `all` three.** `NAME` scopes any axis and matches the whole ledger
key or its tail — `unlock versions curl` and `unlock versions apt:curl` both pick out `apt:curl`.
A name that picks nothing out warns, names the ledger, and changes nothing. **A name where the
axis goes is refused**, with the three axes listed: there is no bare-name form of either verb.

Both verbs took different, unrelated ledgers until this ruling, so `shall unlock` — the obvious
undo for `shall lock` — discarded a backend resolution and the next sync uninstalled a package
(V.127). The per-name and per-backend forms this section used to promise and then denied
(`lock <name>`, `lock --backend cargo`) exist now as `NAME` on any axis.

The one-file-per-backend layout has exactly one real instance: `locks/github.toml`, written by
the backend as it installs rather than by `shall lock`, because the artifact is only known at the
moment it is chosen. `github` asks `Layout::lock_file()` for that path rather than building it,
so there is one answer to where a backend's lock lives.

**Every path that deliberately moves a version forward re-records the pins it moved** — `upgrade`
in all its modes, and `sync --upgrade`. **Only entries already in the lock are refreshed**; a
package nobody pinned gains no pin, because an upgrade is not a `lock`. Without this an upgrade
did not stick: the pin still named the version that was replaced, and the next ordinary sync —
which converges to the lock — planned the package straight back down (V.127).

**`locks/bare.HOST.toml` is one file per machine, not one per backend** (owner ruling,
2026-07-22), which is this table's one exception to the layout above. Two reasons, and they
pull in different directions:

- *Not per backend.* The fact recorded is about a *name*; per-backend files would make a name
  that moves managers two writes — a delete from one file, an insert into another — for one
  fact changing, and would make *"what did `ripgrep` resolve to?"* a search.
- *Per host.* Which manager has `ripgrep` is a fact about a **machine**, and `locks/` travels
  with the config to every machine that shares it. One file would hold whichever answer synced
  last: the Ubuntu box writes `apt`, the Fedora box overwrites with `dnf`, and the two rewrite
  each other on every sync and collide in git forever. A file per host means each machine
  writes only its own, every file commits cleanly, and each machine still reproduces exactly.
  A hostname is sanitised to `[a-z0-9-]` before it becomes a filename, so a host called
  `../etc` writes inside `locks/` like every other host.

**An unpinned name is asked once and then frozen, and deleting the entry is how you ask again**
(owner ruling, 2026-07-21). Re-deriving the answer every run against whatever is installed
*today* is how an unedited line comes to mean a different package: install a manager that sits
higher in `priority` and happens to publish the same name, and `ripgrep` silently becomes
somebody else's `ripgrep`. A name nothing declares any more is dropped from the file; a name
frozen to a manager the line no longer accepts, or that this machine does not have, is re-asked
loudly rather than honoured — the lock exists to stop a line changing meaning, never to demand
a manager that is not here.

**`shall unlock backends [NAME…]` is how you ask again** (owner ruling, 2026-07-22; the axis
named 2026-08-03), alongside the text editor II.15 promises for regex. With no names it forgets
every name this host froze; `--list` shows them and changes nothing. It is what you run when a
better source appears:
`ripgrep` frozen to `cargo` because apt did not carry it yet moves to `apt` on the next sync
once it does — **and that sync uninstalls the cargo copy**, because the old one is a managed
package nothing declares any more, which is exactly what drift removal is for (V.34). Two
copies of one package is the state this avoids, not a state it tolerates.

*Both rows were once written here as though they were real, which cost the 2026-07-20 audit a
check. A target belongs in Part III or marked, not stated in the present tense.*

**`preferences.toml`** — refusals and behaviour. **Nothing writes to it but you.**

## II.6b `vars` — named conditions, typed values, and providers

**The problem.** `when` takes detected facts only (II.2): `os`, `arch`, `host`, `hostname`,
`family`. So "this is my travel box" has to be spelled `when host == thinkpad`, in every file
that cares, and a new laptop means editing all of them. **The hostname is a proxy for the
intent, repeated until it rots.** A variable names the intent once and binds it to machines in
one place — and it does **not** break "facts are detected, never configured" (II.1), because a
variable is not a new fact: it is a **name for a condition over the facts Shall already
detected.** The `vars` source is committed and identical on every machine; each machine derives
its own values. Nothing is typed per box.

### The statement, and the sigil

A `vars` line is `NAME = VALUE`, a statement legal **only** in a `vars` source — the way
`schedule:` is legal only in `schedules`. `when` gates it like everywhere else (II.2, *one rule
everywhere*). A variable is read back with a `$`:

```
role = desktop            # a default, always present
gpu  = none

when host in [thinkpad, x220] {
  role = travel
}
```
```
when $role == travel {    # anywhere `when` is legal
  apt:mosh
}
```

**The `$` separates two namespaces that must never merge** (V.52). `$role` is something you
decided; `family` is something the machine reported, and reading the condition tells you which.
Because a variable can never be spelled like a fact, Shall can detect one more fact — `distro`,
`init` — forever without silently changing the meaning of a file that named a variable the same
thing. Defining a variable that shadows a fact name (`os = …`) is legal and useless.

### Every variable is always defined (IX.3)

**A variable must have a top-level, unconditional definition. A `when` block overrides it; it
may never introduce a name.** Referencing a name `vars` does not define at top level is an
error. This is the rule that makes the rest work: without it, `role` set only inside
`when host == thinkpad` is *undefined* everywhere else, and `when $role == travel` on the
desktop would have to choose between erroring on every non-laptop and treating a typo as a
block that never fires and never complains. Requiring a default deletes that question. Two
matching `when` blocks that set one name to different values is an ERROR naming both lines
(II.7 rule 5), because the default is not a claim about this machine but two matching blocks
are.

### Values are typed (W2)

A value is one of the four JSON types — **string, number, boolean, list** — not text.
`gpu = true` is a boolean, `cores = 8` a number, `ver = 1.6.0` a string (a version is not a
number), `tags = [travel, work]` a list. `"quoted"` forces a string, which is the only way to
write the literal text `true` or `5`. **There is no cross-type coercion** (V.51): `"1" == 1` is
**false**, not an error and not a silent true. `==`/`!=` compare any two values; ordering
(`<`, `>`, `<=`, `>=`) is legal **only between numbers**, because `"10" > "9"` is false under
every string ordering and true under every intuition. `in` tests list membership under the same
no-coercion equality. **There is no truthiness:** a bare `when $flag` is a parse error naming
the fix (`$flag == true`), so `false`, `""`, `0` and `[]` never quietly differ (W3). One
recorded deviation: string equality is **case-insensitive**, preserving the behaviour
`os == LINUX` has always had.

A value that is exactly one reference (`alias = $tags`) inherits that variable's type; any
other value containing `$` is string interpolation and yields a string (`tier = ${role}-heavy`).
`$$` is a literal `$`; `${name}` ends a reference where a name character would otherwise
continue. Values may be **derived from other variables**, resolved in dependency order, and a
cycle is an error naming the whole loop (the same shape as a `use` loop, II.7). A `$var` may
also be expanded into a `link:` target, a `link:`'s `@content=`, or a `@version=`
(`~/.config/$role/init.lua`, `topdirs = ${home}/Documents`); an unknown
name there is an error, never left as literal text, and a list has no text form so it is refused
by name. **A name with no variable behind it falls back to the detected facts** (`os`, `arch`,
`host`, `hostname`, `family`, `home`, `user`) — a variable you decided always wins, so a fact
fills only a name that is undefined as a variable, and an undefined name today is an error:
no working file changes meaning, only errors become answers. The fallback is what makes
`$home` per-user without a `vars` entry per machine. (V.206)

### One contract, three providers

**A provider produces `name → value`. That is the whole interface**, which is why this is one
feature and not several:

| provider | filename | what it is |
|---|---|---|
| **line file** | `vars` | the `NAME = VALUE` file above, with `when` blocks |
| **embedded** | `vars.shall` | a script Shall runs itself, in a language it ships (Rhai) — nothing to install, resolves identically across a fleet |
| **external** | `vars.py`, `vars.sh`, `vars.js`, … | any executable, run by Shall, printing a JSON object or `name = value` lines; only works where its interpreter is installed |

**The kind is the filename, not a config key**, so what a file *is* is visible in the repo. The
external program is handed the facts as `SHALL_OS`/`SHALL_ARCH`/`SHALL_HOST`/`SHALL_FAMILY`/`SHALL_HOME`/`SHALL_USER` and
its non-zero exit is an error carrying its stderr — a provider that fails must never resolve
silently to nothing (P3). The embedded script reads the facts as the constants `OS`/`ARCH`/
`HOST`/`FAMILY`/`HOME`/`USER` and must end in a map of the four types. A fact the machine
could not detect arrives as the empty string to an external provider and is absent to an
embedded script — the two say "missing" the way each language says everything else.

**Several provider files may coexist; `[vars] source` in `preferences.toml` names the active
one.** One present and no `source` uses it; two present and no `source` is a **loud error
listing them**, never a precedence guess (V.53). A `source` naming a file that is not there, or
a name that is not a provider, is an error.

**The embedded standard library.** `vars.shall` is trusted the same as a hook (a script in your
own repo), so it gets every power an external `vars.py` already has, always on: the clock
(`now`/`today`/`weekday`/`hour`/`year`/`month`/`day`), the shell (`sh`, `sh_ok`), read-only
files (`read_file`, `path_exists`), the environment (`env`, `has_env` — **W7's escape hatch**
for a value no fact can derive, e.g. `env("SHALL_ROLE")`), the network (`http_get`), and
`parse_json`. The fail-loud split is deliberate: a function that **asks a question**
(`sh_ok`, `path_exists`, `has_env`) returns a value, so "no" is an answer; one that **fetches**
(`sh`, `read_file`, `http_get`) throws, because a fetch that silently returned nothing would
resolve a variable to the wrong value with no sign it failed.

**A `#rhai` hook gets this same library, from the same place (II.12, V.150).** "Trusted the same
as a hook" is a definition by reference, so the two cannot be different sets — and when they
were, the narrower one was the hook.

**The ledger is what makes "trusted the same as a hook" true (V.55).** Every provider that
executes — `vars.shall` and every external `vars.<ext>` — is hashed into `locks/` and goes
through **II.12's ledger**: first sight asks, a changed hash stops. The powers listed above are
`sh` and `http_get`, and the file carrying them resolves at step 0 of II.7 — **before** the plan
exists — so `status`, `plan` and `plan --dry-run` have all already run it by the time they print
anything. "I only previewed it" is not a state in which the script has not run. Under `-y`, or
with no terminal, an unapproved or changed provider is a **refusal**, not a skipped prompt;
`shall lock` shows the file and approves it. The `vars` line file is not hashed — it declares
values and executes nothing.

### Resolved once, and frozen into a plan (W4, W13)

A provider may read the clock or the network, so **a value can move between two commands** —
and a value that moves makes `plan` a lie: the preview resolves `$x` at 11:59:58 and shows
nothing, the `sync` you confirm at 12:00:01 resolves it again and removes forty packages the
preview never showed. So **variables are resolved exactly once per invocation** (before any
`when`, including `active`'s, is evaluated), and **a saved plan carries its resolved variables**;
the `apply` that executes a plan uses the plan's values, not fresh ones (V.54). Because a
`vars` edit feeds the desired state, which feeds the plan, which feeds the guard, **a one-line
`vars` change that removes a hundred packages hits `max_removals`/`protected` like any other
change** — potentially the most destructive edit in the repo, and it goes through the guard by
construction.

### Tooling

`shall vars` prints each resolved name, its typed value, its type, and the active provider.
`vars` (and every provider file) is part of `shall diff` and the git manifest views — otherwise
the one file that explains a change would be the one the change view could not show. `when $var`
works in `active` (`when $role == travel { Travel }`).

`shall check` lists any resolved variable no model file mentions, as a note and never an error.

**`shall why` names the variable behind a package.** Under `because:` it prints every `when` that
had to hold for the package to be declared — outermost first, across `active`, the profile and the
module — and what each condition's variables are now: *"`when $role == travel` at `active:2` —
`$role` is `travel`, set at `vars:1`"*. Only conditions that test a variable are listed: a
`when host == laptop` is already its own whole answer.

**`activate` and `deactivate` name a block with its variables' values** — *"`when $role == travel`
($role is desktop)"* — because `active` holds the condition and `vars` holds the value, and a
message pointing at the first without the second cannot be checked. **The plan names the variables
that changed** since the last successful sync, above the removals (W13).

**One rule about which facts:** every reader of a `when` — resolving, editing, or explaining — is
handed the facts that carry this run's variables. There is deliberately no form that detects its
own: an empty variable set does not make `when $role == travel` a block that fails to match, it
makes `$role` an unknown key, and a file that is correct is refused.

**`priority` is the one file read twice, and it has to be.** It says which backends exist, and
resolving variables needs that vocabulary, so neither can simply go first. The bootstrap pass takes
every backend `priority` names — `when` blocks included, matching or not — and **evaluates no
predicate**, which is why a variable is usable there at all; it produces a vocabulary and never an
order. The real pass runs against the resolved facts and decides both. A superset is safe in the
first pass because a `vars` file names no backend.

## II.7 Resolution

0. **Detect facts, then resolve `vars` → the variables, exactly once** (II.6b). This is before
   everything else because `active` itself may carry `when $role`, and the once-per-invocation
   rule is what keeps `plan` honest when a provider reads the clock or the network. The resolved
   set rides on the facts for the rest of resolution and freezes into a saved plan.
1. Read `active` → the profile names, unioned.
2. Resolve profiles → the module set. Profiles may reference profiles; modules may not.
3. Parse **only** the modules reached. Apply `when`.
4. Resolve each line. A line that pins one manager is that manager. Anything else asks its
   candidates in order (II.7b), honouring this host's lock when the line still accepts what it
   names and the machine still has it.
5. **Two active declarations that contradict = ERROR.** Stop, show both, name both files.
   Not first-wins, not file order.
6. **Dated lines:**
   - **A dated line stops counting once its date passes.**
   - **While it is counting, a dated line beats an undated one.** *(The only exception to
     rule 5.)*
7. Produce the desired state.

**A statement declares which phase of a sync its work happens in, and the order of the phases is
a type** *(Y13)*. The phases, in the order they run:

| phase | what runs in it |
|---|---|
| **resolution** | consumed while the desired state is computed — set math, `param`, `use`, a variable, `generate:`. Not work, and nothing downstream ever sees one. |
| **repositories** | `repo:`, before the packages: a package from a PPA cannot install until the PPA is there. |
| **packages** | the package transaction — `apt:jq`, `absent:apt:nano`. |
| **dependents** | `shim:`, `service:`, `link:`, `setting:`, `clone:` — each leans on the package plan having run. |
| **dotfiles** | `dotfiles:`, a tree standing for the `link:` lines it holds. |
| **firewall** | `firewall:`, after the packages, because a rule usually exists to let in something just installed. |
| **schedules** | `schedule:`, provisioned onto the OS scheduler. |
| **execs** | `exec:`, after the packages and dependents a script leans on. |

**A statement kind added to the grammar does not compile until it has been given a phase**, and
"is there work after the package plan?" is a comparison against the package phase rather than a
list of kinds. It was a list of kinds four times over — the dispatch, the dry-run branch's copy
of it, the per-kind accessors, and a chain of `||` — and each new kind was missed by one of them:
extras, then `exec:`, then `dotfiles:`, then `firewall:`. **A phase that is declared but
dispatched to nothing is a build failure**, and `repo:` is excluded from "work after the packages"
because it is phase 1, not because anybody remembered to leave it out (V.144).

**A plan states what it was computed over, and that decides what it may remove** *(Y12)*. The
removal set is `managed − desired`, so it is only as good as `desired`: a caller that hands the
planner something narrower than the machine's whole declaration set gets a removal planned for
everything outside it. **`None` used to mean both "do not filter" and "everything missing is
drift"** — unrelated facts, and one of them is a decision about deleting software — and five of
the eight call sites passed it (`V.143`). There are exactly three things `desired` can be, and a
caller names which:

| | what `desired` is | what may be removed |
|---|---|---|
| **whole** | the machine's whole declaration set | drift, bounded by the backends `priority` names |
| **narrowed** | one profile or module, filtered from the config | nothing |
| **just these** | a list that is not the config — a transient shell's requests | nothing |

**The whole case cannot be written without the list that bounds it.** The backends `priority`
names is a value the resolver mints from the file, not a list a caller assembles, because "not
listed means Shall does not touch it at all" (II.6) is a promise no caller can keep by
remembering to. `activate`, `deactivate`, `plan`/`apply` and `upgrade --canary` each broke it by
planning a removal with no list at all, and none of them had to hold one to do so.

**A package left alone because its backend is not in `priority` is reported, not dropped in
silence** — the same rule as a protected package (II.10).

### II.7a The setup a manager needs before it can install anything

*(Owner ruling, 2026-07-29 — Q10, Q11, Q13.)*

Phase 0 has two halves and they run in this order:

1. **A manager the configuration declares and this machine lacks** is offered, from a
   `[[bootstrap]]` row (7c).
2. **A manager that IS here and cannot install anything until something is set up** is offered,
   from a `[[prereq]]` row. `mix` needs Hex; `asdf` needs the plugin for the tool named on the
   line; `opam` needs a switch. Each of these made *every* install through that manager fail,
   with the manager's own message and nothing Shall could do about it.

**Ask, then do — with `--yes` as the flag that forces it.** Shall prints what is missing and the
exact command, and runs it only if you agree. `--yes` agrees in advance, because a run that has
already answered "apply the plan" has answered this too and a second yes-flag is one more thing
to pass. A non-interactive run without `--yes` says what it would have asked and changes
nothing. `--dry-run` says the same and changes nothing.

**A row must be able to tell whether it is needed.** Every row carries a `probe`; a row with
none would act on every sync. The probe's exit code is the answer, unless the row names
`probe_output`, in which case one line of the probe's output must equal it — `asdf plugin list`
exits 0 whatever it says.

**A row whose command names `{name}` is about one declared package**, and is offered once per
line rather than once per manager. That is read off the argv, not declared beside it.

Rows ship compiled in, and a repo adds its own in `adapters/prereq.toml`, which rides the II.12
ledger like every other `adapters/` file. The built-in file does not, for the reason
`snapshot_builtins.toml` does not: gating a first-party compiled-in asset would leave a fresh
machine unable to install through `mix` until `shall lock` had run.

**`check health` reports a manager whose manager-level prerequisite is unmet as degraded**, with
the reason and the command — never `[READY]`. Degraded rather than critical because its reads
genuinely work. Per-package rows are not health's question: it has no declarations to ask about.

### II.7b Which managers a line will accept

**The problem** (owner ruling, 2026-07-22). `apt:rg` says you want apt's ripgrep, and on a
machine with apt it should keep meaning apt however many other managers carry the name. But
wanting apt's here does not mean wanting *nothing* on the Fedora box, and before this a line
had only two settings: one manager forever, or a bare name whose answer got frozen to whichever
machine synced first. Neither is what someone with two machines means.

**So the prefix is a list, in preference order:**

| written | means |
|---|---|
| `apt:rg` | apt or nothing. A pin. Still apt on a machine that also has dnf. |
| `apt,dnf:rg` | apt, then dnf, and nowhere else. |
| `apt,list:rg` | apt, then every other manager in `priority`, in its order. |
| `list:rg` | every manager in `priority`, in order. |
| `rg` | the same thing — **a bare name is `list:` spelled short.** |

**A comma, not a hyphen.** Package managers have hyphens in their names (`nix-env`, `apt-get`),
so a hyphen separator stops working the day one of them becomes a backend and `apt-get:rg`
becomes a guess. A comma never can.

**`list` is reserved** (like `re:`, II.15) and **must come last**: it already means every
manager in `priority`, so anything written after it can never be reached, and syntax that
parses but cannot run is a line that lies about what it does. A manager named twice, an empty
slot (`apt,,dnf`), and a name that is not a backend are each errors — the chain is not a place
where C13's unchecked prefix gets back in.

**A pattern must still pin.** `apt,dnf:re:^fonts-` is an error: a pattern is matched against
one manager's catalogue and frozen in one regex lock, and a chain gives it neither (II.15).

**Only an unpinned line is locked.** `apt:rg` has nothing to record — the line already says
apt. A chain and a bare name record whichever manager answered, in this host's
`locks/bare.HOST.toml` (II.6), and are re-asked when that manager is gone or the line stops
accepting it.

**A bare declaration that would install software is asked before it runs.** `sync` and `apply`
ask after planning and before mutation; `--yes` answers yes in advance. Declining leaves the
declaration in place and installs nothing, while a non-interactive run without `--yes` refuses
with the same guidance. `plan`, `check`, `status`, and `--dry-run` never ask because they do not
perform the install; `watch` is unattended by definition and never waits for an answer. A
qualified declaration does not trigger this question: the
provenance is carried from the resolver rather than inferred from `locks/bare.HOST.toml`, which
is written only when resolution records a choice. (V.217)

**Two lines declaring one name with different lists is an error**, naming both. A name resolves
to one manager on one machine, so picking either list silently would make the other line a lie —
the same reasoning as rule 5.

**A manager whose own names carry a category answers about the bare half, and the plan then
names the whole** (owner ruling, 2026-07-17b, `J8`). Portage calls jq `app-misc/jq` and `qlist
-I` reports it that way, so a line reading `jq` and a machine holding `app-misc/jq` are one
package under two spellings. Such a backend declares `qualified_names`, and then:

- **the exact name still wins wherever it exists** — on that manager and on every other;
- **one matching atom resolves, and the resolved name replaces the bare one** everywhere
  downstream, so the set math, the comparison against the manager's own listing and the argv
  that reaches it are one string;
- **more than one matching atom is refused, naming them all.** Portage refuses the same bare
  `emerge jq` itself; taking the first would be choosing a package out of a list the manager
  declined to choose from.

**The lock freezes which manager answered, not how it spells the name.** The backend is a choice
between managers and belongs in `locks/bare.HOST.toml`; the atom is not a choice, so a locked
name is still asked of its one manager for the spelling. See **V.193**.

**A manager that could not answer has not said no** (owner ruling, 2026-07-22). Asking a
candidate has three outcomes, not two: it has the name, it does not, or **it could not be
asked** — a package index that was never fetched, a registry that timed out, a command that
failed. The name still falls through to the next candidate, so one broken manager does not
fail a sync. **But nothing is written down.** The lock records only a pick that every
manager ahead of it actually refused; a pick made past silence is a guess, and the next sync
asks again. When the silent manager comes back and turns out to have the name, the package
**moves there on that sync** — installed from the manager that has it, and the copy the guess
installed removed, because nothing declares it any more (the `unlock` migration, II.6).

**And when nothing has it either, "no such package" is a lie.** The error names which
managers could not answer and what they said, because a stale index and a misspelling look
identical from the outside and only one of them is fixed by editing the line.

### Cycles

**A `use` cycle is an error, at both layers.** `Work` uses `Gaming` uses `Work`. Module `a`
uses `b` uses `a`. **Self-reference is the one-element case** and is the same error.

**`@requires` cycles are the same error** — `apt:a@requires=apt:b` and
`apt:b@requires=apt:a`. Same graph, same walk, same answer: the planner orders by the
`@requires` edges, and a loop has no order. **It owes the same error as a `use` loop**: which
packages, and the file and line each edge came from.

**The error names every file and line in the loop, in order, and stops.** It does not dedupe
and carry on (V.45):

```
ERROR: profiles reference each other in a loop

  profiles/Work.txt:3     use Gaming
  profiles/Gaming.txt:7   use Servers
  profiles/Servers.txt:2  use Work
                          ^ back to Work
```

**A diamond is not a cycle.** `Work` and `Gaming` may both `use base`. Reaching a module
twice by two routes is not an error — sharing a module is what modules are for (V.2). Only a
path that **returns to where it started** is a loop. *(So the check is a path, not a set of
everything ever visited.)*

**`shall check` catches cycles no active profile reaches** — consistent with II.3: Shall
parses what the active profiles reach, `check` parses everything on demand. It follows `use` from
every module and profile in the folders, so a loop nobody activated is still found; it gates on
this host's facts like everything else, so a `when` arm written for another machine is parsed and
not walked.

**Ordering is the planner's job, never the file layout's.** Repos first → refresh indexes →
packages (`@requires` edges) → things depending on packages (services, shims, links).

**Within packages, the only ordering Shall imposes is the one you wrote.** A manager resolves
and installs its own dependency closure at install time, so Shall does not ask what a package
depends on and does not order by the answer. **V.115a.**

**What Shall may remove: what it manages and you stopped declaring. Plus `absent:`. Nothing
else, ever.**

### II.7c A manager this machine does not have is skipped, not failed

**One config, three machines** (owner ruling, 2026-08-06, `Y15`, `V.149`). A line pinned to a
manager this host does not have is **not a broken config — it is the half of the config that
belongs to a different machine.** It was an `Error::BackendNotFound` out of the planner's fan-out
before it was this, and the `?` carried it out of `plan()`: not the one line failing, the whole
file. `apt:ripgrep` beside `winget:ripgrep` beside `brew:ripgrep` is what a
portable configuration looks like, and each machine does the part it can.

So: **a declaration whose backend is not on this machine is skipped, named in the run's
`skipped` list with the reason, and the command still succeeds.** That holds for an install, for
a removal Shall had recorded through that manager, and for `absent:`.

**The two ways a manager can be missing are one answer to the user.** A backend this build never
registered (`apt` on Windows) and one registered here whose program is not installed are
different facts about the registry and the same fact about the machine: nothing to install
through, nothing installed to remove. `BackendRegistry::runs_here` is the single spelling.

**A name that is not a backend is still an error.** The typo check is the grammar's, against
`Vocab` — `brwe:ripgrep` never reaches a plan. Skipping is for names Shall knows; a config that
silently skipped its own misspellings would describe a machine nobody has. **This is the same
line `Q9` clause 3 drew** for a backend named in a command *argument* — a typo is the user's
mistake, a missing manager is a fact about the machine — and II.7c is that rule reaching the
declarations.

**Not knowing is not the same as knowing there is nothing.** A manager that is *here* and whose
listing failed is unanswered, and II.7b's "a manager that could not answer has not said no"
governs it — its removals are still scheduled and left to report their own failure. This rule is
only about a manager whose program is not on the machine at all.

**A package that fails still fails the command.** Absence is a property of the machine; a failed
install is a property of the run, and warning past it under a summary claiming success is what
`AU1` bans. `--keep-going` is the per-run opt-in for a caller that would rather take what it can
get; there is no file key for it, because a machine-wide setting that downgrades every future
failure to a warning is the destructive default nobody typed.

**An empty plan with a non-empty `skipped` is not `already up to date`.** A machine whose whole
config is pinned to managers it does not have has converged nothing.

## II.8 Commands

| command | does |
|---|---|
| `install PKG… [--into NAME]` | write the line, sync |
| `uninstall PKG… [--temp]` | remove the line from every active module, sync |
| `forget PKG…` | drop from the registry. Stays installed. Shall never touches it again |
| `adopt [PKG]` | take over the machine, or one package |
| `sync` | make the machine match |
| `plan` | show what sync would do |
| `check` | **the one looking command** (U9). Nine sections — `config`, `drift`, `unmanaged`, `absent`, `conflicts`, `health`, `security`, `approvals`, `adapters` — one line each by default, detail when a section is named |
| `heal` | **the one acting-on-what-check-found command.** `doctor --fix`'s repairs live here |
| `rebuild` | remove and reinstall what is declared, one backend at a time (II.11b) |
| `lock [AXIS] [NAME…] [--list]` | freeze one of the three ledgers, or all of them: `versions`, `backends`, `scripts` (II.6) |
| `unlock [AXIS] [NAME…] [--list]` | release one of the three, or all of them. `unlock backends` is the one that can move packages (II.6) |
| `purge-undeclared` | delete everything Shall doesn't manage |
| `remove-orphans` | the names each backend can say are orphaned — shown, guarded, removed (II.11c) |
| `clean-cache` | downloaded archives and build caches. Removes no installed package |
| `add SOURCE` | vendor someone else's module into your repo (U14) — it lands as a file you can read, never as a live reference |
| `try` | rehearse this config on a clean machine in a container (U12) |
| `eval` | print the resolved desired state as versioned JSON (U17). Takes no locks, changes nothing |
| `repl` | interactive prompt over the one resolver (U34): resolve a name here, evaluate `when`, `:vars`/`:eval`. Read-only |
| `vars` | print each resolved variable, its typed value, its type, and the active provider (II.6b) |
| `why PKG` | why this is declared: the gate chain, the variables behind it, and the commit that introduced the line (7l) |
| `diff COMMIT COMMIT` | the change in **packages**, not text |
| `teleport PKG BACKEND` | move a package to another manager: rewrite the line in place, sync |
| `shell` | throwaway shell. Outside the model |
| `bundle` | git bundle + artifacts + registry |
| `restore DIR` | put a bundle back — the other half of `bundle` (V.59) |
| `export FORMAT` | Brewfile / requirements.txt / package.json |
| `activate NAME… [-a]` | write `active` — the list, or `-a` to add to it (II.6), sync |
| `deactivate NAME…` | take away from `active` (II.6), sync |
| `snapshot restore` | pick a filesystem snapshot and go back to it (U42) — **the machine half of going back.** Named for its mechanism, not `undo`, because the other half is the manifest history |
| `history`, `rollback REF` | browse the manifest history, and go to a commit in it (II.13) — **the intent half.** A TUI and a CLI over one mechanism, which is an interface pair and not two vocabularies |
| `upgrade`, `list`, `profile`, `service`, `repo`, `hold` | as today, all reduced to file edits |

**A user may name a verb (U35).** A `[verbs]` table maps a name to a *sequence* of built-in
verbs — `refresh = ["sync", "upgrade --all"]` — the `defun` over the command surface, sibling to
`command_aliases` (which renames one command). It is **composition only**: every step must be a
built-in, a step that names anything else is refused and pointed at `exec:`/U33 (off by default),
a verb takes no arguments of its own, and a verb never shadows a built-in (V.77). One data lock
covers the whole verb, taken as a writer — the safe default for a sequence that may install or
remove.

**`status`, `doctor`, `unmanaged`, `absent`, `conflicts`, `insight`, `metrics` and `audit` are
gone, and they are gone rather than aliased** (U9, ruled 2026-07-24; built 7i). They were ten
ways to ask *how is this machine doing*, each with its own output shape, and the answer to "which
one do I run" was to run several. They are sections of `check` now. **The dividing line the whole
collapse rests on is `check` looks, `heal` acts** — which is why `heal` survived the collapse and
`doctor --fix` did not: a command that repairs is not a status command with a flag.

**A verb inherits the vocabulary of its mechanism (U42, V.86).** II.13 says going back has two
mechanisms — *"Git is your intent. Snapshots are your machine"* — and the command surface says
which one it is driving before it runs, not after. That is why the snapshot gallery is
`snapshot restore` and not `undo`: `undo` is the most natural word in the program and it pointed
at the less likely of the two meanings. **`undo` is retired rather than reassigned**, because a
word that already meant the wrong thing does not improve by meaning a second one.

**The command count is not the complaint, and a consolidation is checked against the running
program before it is made.** `uninstall`, `remove-orphans`, `purge-undeclared`, `unmanage`,
`reset` and `clean-cache` read like a cluster of synonyms and are not: two of them delete
software, two delete records, one deletes downloads, and no two can be swapped. II.17's list is
the only approved deletion; anything beyond it is a question, and a question answered from a
command list that was never run is how a real capability gets removed to fix an overlap that was
not there.

**What a run says about itself (U43, V.87).** **A command's answer goes to stdout. Only narration
goes to the log, and the log is off by default** — `warn` and above. `-v` adds the narration,
`-vv` adds debug, `-q` leaves only errors, and `-q` beats `-v` when both are given. `RUST_LOG`
outranks all of it.

The two halves are one rule and the order between them is load-bearing: **a result printed at
`info!` is a result nobody sees once the default drops.** `sync` on an up-to-date machine, and
everything `lock` and `unlock` report, were on the log channel with nothing on stdout — silence
there is worse than noise, because noise is ignorable and silence looks like a crash. **The level
is read from argv, never from the parsed CLI**: it must be live before the shim hijack, and a
filter configured before its flag is parsed is a flag that silently does nothing.

**`shell` must be honest about being outside the model:** it writes no module, and **stops
recording transient packages in the registry** — which is what lets a session's leftovers
look like managed drift later.

**One writer at a time (V.61).** State under `data/` is written under an exclusive lock on that
directory, and a second run waits or says who holds it — Shall is not the only thing that starts
Shall. The package-manager hooks (`DPkg::Post-Invoke` and its siblings) mean an ordinary `apt
install`, typed by someone who has never heard of this tool, spawns a process that rewrites
`registry.json` while a `sync` or a `watch` tick may be part-way through its own. The registry is
written whole; two whole writes are last-one-wins, and the entry that loses is a managed package
nothing declares any more, which is the definition of drift and the input to a removal.

**How long a command holds it is one of three answers, and the command says which (V.194).** The
enum is `LockScope` and `Commands::lock_scope()` is an exhaustive match on the subcommand, so a
new one does not compile until it has chosen:

| scope | holds the lock | who |
|---|---|---|
| `Writer` | for the whole run | `sync`, `install`, `remove`, `adopt`, `rollback`, the hooks — everything that converges a machine |
| `Deferred` | at each mutating action, and releases it in between | `watch`, `shell`, `run`, `history` |
| `Reader` | never | `list`, `check`, `plan`, `why`, `search`, `diff`, `info`, `config`, `edit`, `path` |

**`Deferred` is not a weaker `Writer`; it is the answer for a command that is mostly waiting.**
`watch` is an unbounded loop meant to be left running, and `history` opens a browser a person
reads at their own pace. Held for the run, either of them disables `install`, `sync` and the
`hook-reconcile` that a hand-typed `apt install` fires, for as long as the process is up — so the
user who followed the documented deployment bricked their own CLI. The waiting is over the write
and not over the reading, the typing or the sleep. What that costs is stated rather than hidden:
a `Deferred` command's *sequence* of actions is not atomic, only each action is.

**`Reader` takes nothing, and that is a decision about latency, not an oversight (V.195).** A
`sync` holds the lock for as long as the managers take, which is minutes; a `list` that queued
behind it would be a program that stops answering questions whenever it is busy. So a reader
never waits — it detects instead. See *"A reader sees one moment"* below.

**A reader sees one moment (V.195).** Each state file is written whole by atomic rename, so no
reader sees half of one; the exposure is *between* them, because `registry.json`, `journal.jsonl`
and the `locks/` ledgers are separate reads and a writer updates them one after another. A reader
that spans more than one file goes through `core::stable`: it notes the writer generation, reads,
and notes it again, and reads again if a writer committed in between. **The generation is bumped
by a writer when the lock is TAKEN, not on release (L3, reworded 2026-12-27, `#512`)** — a writer
killed before its destructor ran used to leave the count untouched, so a reader accepted a
straddling read after the kernel dropped its flock. The owner stamp is written before the bump,
so a reader never sees a moved count with no active writer. No setting restores bump-on-release.
Nothing waits, and on a machine with no writer
running — nearly every run — the whole mechanism is two reads of two tiny files. After
`stable::ATTEMPTS` tries it returns the last answer rather than an error: advisory output that
refuses to print is worse than output a moment behind.

**A `locks/` ledger is read and written as one step (V.196).** `LockFile::update` holds one data
lock across the load, the change and the save, and a caller states its change as a delta against
what is on disk rather than handing back a copy it read minutes ago. A lock around the save alone
would close nothing — the copy being written was read before it was taken — and a whole-file copy
carries another process's entries as absences, which is how they are lost. **The ledgers stay in
the config root**: they are generated, in git, and yours, and they travel with the config to every
machine that shares it. Whether the lock is already held is asked at runtime, because `Deferred`
takes and releases it repeatedly and a token proving otherwise would be stale by the time it was
read.

**`bundle` writes and `restore` reads, and they are one feature (V.59).** `bundle` already
packs the config root, `locks/`, the resolved package list, the git history as `config.bundle`,
and optionally the artifacts; `restore DIR` is that in reverse, and it is **a command, not a
README** — an instruction file cannot be tested, and a backup nothing has ever restored is a
guess. **`restore` refuses to write into a config directory that is not empty** unless told
otherwise, because the machine you reach for a backup on is usually one that still has
something on it.

This is the answer to **K9**: the backup command is `bundle`, finished — not a second archive
writer, which X.5 forbids. **It is also what a git-less machine has instead of history** (X.5),
so its end-to-end proof runs without git: bundle a config, restore it into a clean directory,
and assert the model parses and resolves to the same package set.

**Destroying a file you wrote** (e.g. `module create` over an existing file) is a **plain
refusal plus `--force`**, like every other tool. It has nothing to do with packages and must
not be wired to a setting about removals.

**Every command prints the file it touched:**
`Added jq to modules/imperative.txt (used by profile Work)`

**`--into` takes a module (lowercase) or a profile (Capitalized).**

**Three landing modules, named for how the package arrived:**

| module | arrived via |
|---|---|
| `imperative` | `shall apply` |
| `hooks` | `apt install`, caught by the hook |
| `adopted` | `shall adopt` |

The first time Shall writes to one, it adds `use <name>` to the active profile and **says
so**. A normal line you can read and delete. **Never implicit.**

**`uninstall` warns about inactive declarations:** *"jq is still declared in module
`gaming`, which isn't active. It will come back if you activate Gaming."*

**`uninstall PKG --temp` on an undeclared package is an error:** *"steam isn't declared, so
there's nothing for it to come back to. Did you mean a plain uninstall?"*

**`--backend` is allowed on read-only and upgrade; REFUSED on anything that removes.**
`plan`, `list`, `upgrade` → yes. `sync`, `purge-undeclared` → error: *"scoping a removal
isn't safe; use a profile."*

**`remove-orphans` goes through the guard** — ask the backend what it intends, check the list
against protection, refuse if it touches something protected. **Sync nudges:** *"3 packages are
now orphaned; run `shall remove-orphans`."* Want it automatic?
`schedule:tidy@cron=0 3 * * *,run=clean` — `clean` there is a schedule action, not a verb.

**A failed `install` withdraws the line it just wrote when that line can never succeed** (Q1,
owner 2026-07-27; V.90). `install` writes first and syncs second (S15), so a failure leaves a
line behind — and every later command parses the model, so one impossible line breaks `sync`,
`upgrade` and every install after it.

- **Withdrawn:** a failure that says **the name is not there** — `Error::says_a_name_is_absent()`.
  Three roads reach it: `Unresolvable` (no backend claims the name), `NoSuchPackage` from a
  backend that resolves names itself and knows which one it looked up, and a `CommandFailed`
  whose output matched that manager's own `absent_markers`.
- **Kept:** everything else. A dropped network, a held lock, a failed hook — you did mean it,
  and retrying is right.
- **Absence is not permanence, and withdrawal reads absence** (N-1, 2026-07-29; V.90). It used
  to read `CommandFailed { retry: Permanent }`, which is wrong in both directions: helm's
  `plugin already exists` is permanent about a name that is plainly there, and the 36 backends
  with no `ExitPolicy` could not answer `Permanent` at all — so the same typo wedged the config
  behind `npm:` and did not behind `scoop:`. `ExitPolicy` therefore answers two questions
  separately: `permanent_markers` for *would another attempt differ?* and `absent_markers` for
  *does the name exist?* Matching an absent marker implies permanence; the reverse never holds.
- **A transient marker outranks an absent one** (2026-08-02). Managers word "I could not reach
  the index" and "the index does not have it" identically — choco answers an unreachable feed
  with `The package was not found with the source(s) listed`, apt answers un-fetched lists with
  `Unable to locate package` — so an absent verdict is only worth reading when the same output
  does not also report a transient failure. Applies to `retryability` and to the withdrawal
  question alike. `permanent_markers` still outranks both.
- **An absent verdict from an index-based manager earns one refresh before it counts** (`C64`,
  2026-12-08). The sentence above is not always available to read: a fresh image's empty
  `/var/lib/apt/lists` produces `Unable to locate package` with no transient word anywhere near
  it, and every Debian and Ubuntu image boots that way. So the first absent verdict from a
  manager with `update_args` refreshes the index once per run and re-issues the install inside
  the same attempt; a line is withdrawn only on the second refusal. A refresh that could not run
  proves nothing — its failure is `Transient` and does not say the name is absent — so the line
  is kept and its advice is to try again.
- **A policy that forgives a non-zero exit must be able to contradict it.** `benign_exits`
  without `failure_markers` or `failure_line_prefixes` reports every run ending on a forgiven
  code as a success, including the ones that did nothing. Derived from the registry and
  ratcheted, because the pair that had it was found by reading the table by hand.
- **Never off `Error::retryability()`**, which also calls a refusal, a cancelled prompt and a
  bad config file `Permanent`. Deleting a declaration because someone answered "no" to a prompt
  is worse than the wedge.
- **Only lines the failure can be attributed to are withdrawn.** In a batch, the rest are kept.
  Attribution is the *one* thing a message may be read for — which of the lines this command
  wrote the manager was talking about — and never whether the name exists.
- **A backend with no `absent_markers` is a bound, not a bug.** An unclassified failure keeps
  the line, which is the safe direction; what is forbidden is the bound being *unstated*, so the
  set is derived from the registry and ratcheted.
- **A line kept on purpose names its file and how to remove it, and only an unclassified
  failure may suggest that trying again could work.** Each reason a line stays earns its own
  sentence: refused (*edit the line*), exhausted (*it already repeated*), a name absent
  elsewhere (*a name does not exist*), unclassified (*`sync` will try it again*). A wedge with
  an exit is not a wedge, and a promise the program has already disproved is not an exit.

**The model is packages *and* resources, and one evaluation yields both** (N-2, 2026-07-29;
V.90b). `link:`, `service:`, `setting:`, `shim:`, `schedule:` and `repo:` are declarations, so
every command that answers "does the machine match your files?" has to read them.

- **One computation.** `check`, `check drift`, `plan`, `apply`, `sync`'s summary and the guard
  read the same value. Five code paths each answering separately is how `check` came to report a
  match over a declared file that was not on disk while `--dry-run sync` named three teardowns on
  the same tree.
- **Including the loop that does the work** (round 4, 2026-07-30). Reporting from the shared
  value and *acting* from something else is the same defect with a longer fuse: the placement
  loop asked nothing, so `sync` re-placed all three links on every run and the second run left
  `<target>.shall-backup` files in the user's directory — backups of the copies Shall had made
  itself — while `check` called the machine converged and `plan` reported nothing to place. The
  probe decides in both places now, and it compares a `link:` by **content**, because the
  destination merely existing is what the ledger already knew.
- **Two questions, two sources.** *Has this ever been applied?* is the extras ledger's, and the
  answer is the same for all six kinds. *Is it still in effect?* is the machine's — a resource
  Shall placed and a user deleted is drift no record can see.
- **A resource that cannot be read back is named, not assumed converged.** "The machine matches
  your files" over something nobody looked at is the failure this rule exists to prevent, so the
  count and the keys are printed beside the verdict.
- **`plan` freezes resources and `apply` executes them**, through the same phase list `sync`
  runs. A plan that omits work `sync` would do is a review that reports nothing to see — and the
  guard's own refusal text sends the user to `shall plan` to see what would be undone.
- **And the packages go through the engine that executes every other plan** (2026-08-06, `Y14`).
  `apply` walked two serial loops of its own, so the one command named after review and
  deliberation was the one with no write-ahead log, no transaction, no rollback, no snapshot, no
  health check and one manager invocation per package — and a failure was a warning under a
  summary reading `Applied plan`. A frozen plan is a `SyncChanges`, and `SyncEngine::sync`
  executes one; **the freeze survives because the engine does not plan.** The guard `apply`
  used to call for itself is the engine's first act over the same graph under the same scope,
  which is one call rather than two that can disagree. **V.148.**
- **A frozen plan keeps the ordering it froze.** `@requires` is in the plan file, in the specs'
  own `requires`, and rebuilding the graph read it back as nothing — so an ordering held on the
  run that planned it and was dropped by the command that promises *the exact plan you inspect
  is the one you later apply*. One function wires those edges now, for the planner, `apply`,
  `rebuild` and `heal` alike: of the four hand-written copies, two had no edges at all.
- **A guard preview asks about the kind the items actually are.** `plan` merged resources into
  the package removal list and asked `RemovalKind::Package`, and `protection_of` opens by asking
  whether a package line could hold the name — which no `link:` key can. So `plan` predicted a
  refusal for undeclaring three dotfiles, `apply` performed it at rc=0, and the sentence a user
  read was about package names. Each list is inspected as its own kind, counting the other
  against the same ceiling, which is what `sync` already did.

**`check health` has four states, and "not installed" is one of them** (Q2, owner 2026-07-27;
V.91). A package manager the user does not have is **absent**, not critical:

| state | means |
|---|---|
| **ok** | it is here and it answers |
| **degraded** | it is here, it answers, something needs attention |
| **critical** | it is installed, or `priority` names it, and it cannot work |
| **absent** | it is not installed here and nothing asked for it |

**Absent is never counted as a failure and never decides the verdict.** Fail-loud is about
failures, and a manager nobody asked for is not one — `25 OK, 0 degraded, 23 critical` on a
healthy Windows box was the principle applied where there was nothing to report. **The rollup
and the detail view read the same tally**, because two counts of one machine will disagree.

**And the promotion that makes a tally is part of the probe, not part of a caller** (2026-08-13;
V.H1). *"Absent, and `priority` names it"* becomes **critical**, and that step lives inside
`probe_all_health` where both views meet. Sharing the probe is not sharing the verdict: the first
cure taught the rollup to count `Critical` and left the promotion in the detail view, so `check`
printed `Nothing needs you` and exited 0 while `check health`, on the same machine in the same
second, reported `8 critical`. A second copy of the promotion in a caller is how it came back.

**A `priority`-named manager that cannot be reached is a failure of the *run*, not only of the
report** (H1, owner 2026-08-13; V.H1). `sync` may not return `Exit::Converged` over a declaration
it was told to act on and could not: it exits **1**, per package, naming each. A declined
*removal* is the opposite fact and must not fail a run — the guard declining a protected package
is the ordinary state of every adopted machine — so the two kinds are distinct in the type
(`SkipKind`) rather than inferred from a sentence.

**A read-only command that finds work exits 2, and `plan` is one** (H2, owner 2026-08-13; V.H2).
`plan` answers the question `check` answers and writes the artifact a script consumes, over the
same condition `check` uses. `list --outdated` does not: a listing's subject is inventory rather
than a verdict.

**A usage error exits 1** (Q3, owner 2026-07-27; V.92). A mistyped subcommand or flag is
"failed — something went wrong", which is already in the table. It must not exit 2: that means
*a read-only command found work to do*, and a CI job branching on the published table would
read a typo as a drifted machine. **Every refusal exits 3** — a refusal raised with a generic
error instead of `Error::Refused` never reaches the mapping and is a contract violation, not a
detail.

**One verdict, every renderer, then the exit** (`C50`). A read-only command computes its verdict
once; the human text, the `--json` document and the exit code all read it. `--json` is a format,
not a different answer: `check --json` that writes `"ok": false` exits 2 like `check` does, and
so do `check drift`, `status`, `check security`, `check unmanaged`, `check approvals`, `policy`
and `fleet`. `fleet` counts *in sync*, *drifted* and *unreadable* apart and exits 2 on either of
the last two; a host nobody could ask is never green.

## II.8b `--dry-run` performs nothing, and the check is not a habit

**A preview writes no file the run would have written.** Not "each verb remembers to ask" —
that was the arrangement, and it produced two rounds of the same finding. Round 1 fixed
`uninstall`, `unmanage`, `module create` and `schedule add`. Round 2 measured `activate`,
`deactivate`, `lock`, `git init` and `config init` still acting, and `--dry-run activate Work`
left the machine on Work while printing nothing at all.

So the flag is a property of the run, read where the **write** happens:

- `core::dry_run` holds it, set once in `main` after the config merge and before dispatch;
- `utils::file::persist` is the writer **every file Shall owns** goes through — `active`, the
  profile files, `preferences.toml`, the settings file, all six ledgers under `locks/`, the WAL,
  and `data/registry.json`. It reports what it would have written, at a level the default filter
  shows, because acting silently was the worse half of the defect. **There is one writer, and
  that is the rule.** Round 4 found a second — a permissive `atomic_write` beside the
  preview-aware one — and the `save()` methods had reached for it: `--dry-run adopt` recorded 112
  packages as managed while the manifest declaring them was correctly not written, which is the
  one state the model reads as *the user deleted every line*. `atomic_write` is private now, so
  the shorter name is not reachable;
- `GitManager::init` and `commit_all` carry the same check, because a repository and a commit
  are the one case where the preview's residue is a permanent artifact rather than a changed
  file.

**One deliberate exception, and it is named rather than hidden.** `profile show` points `active`
at a profile, resolves, and puts the file back. That pair is scaffolding for a read, so it
writes directly through `swap_active_for_read`: honouring the flag there would make the first
write a no-op and `--dry-run profile show Work` describe whatever was already active — the same
silent-wrong-answer defect, moved.

**Checked over every subcommand, not over the ones with a bug report.**
`tests/dry_run_every_verb_tests.rs` snapshots **the whole fixture — config, data and the working
directory** — runs the command under the flag, snapshots again and requires the bytes to match
— **and requires the same command without the flag to change something**, so a case whose
fixture made the command a no-op fails as a broken case rather than passing as a clean one.
Every name in `--help` is either driven or exempted with a reason, and every exemption has to
name a command that still exists.

**An exemption says what the fixture cannot supply, never what the instrument cannot see.** The
snapshot walked only the config directory for two rounds, and three verbs were excused *because*
they wrote to the other one — "holds live in the data dir, not the config dir". `data/registry.json`
is the managed set: the file that decides whether the next `sync` removes a package. A reason of
that shape is not a reason, it is the finding, and it is why the gate named "every verb" could
not see B-1. `hold`, `unhold`, `heal` and `adopt` are driven; a host that cannot supply the work
(`adopt` with nothing unmanaged) is **skipped by name and counted**, never quietly passed.

### A command whose product is a file (Q15, ruled 2026-07-30)

**A file the user named as the command's destination is still a file the run would have
written, so `--dry-run` writes none of it.** `bundle` and `export` produce an artifact — a
restore set, a Brewfile — that outlives the run and can be carried to another machine. A
preview that manufactures one has produced the thing it was asked to describe.

**`plan` is the exception, and it is the whole exception.** Its product *is* the preview:
`--dry-run plan` that wrote nothing would be a command with no output. The distinction is not
"did the user name the path" — they name it for `bundle` too — but **whether the file is the
preview or the result**.

So: `--dry-run bundle` and `--dry-run export` print what they would write, to where, and write
nothing; `--dry-run plan` writes `shall-plan.json` exactly as `plan` does. A preview that
declines to write says so with the `[DRY-RUN]` marker every other verb uses, and never in the
past tense — `bundle` printed *"Bundle written to X"* about nine files it had genuinely written
under the flag, which is how this was found.

## II.9 Adopt

**Adopt takes manually-installed packages only. Never the dependency closure.**

**(measured)**

| Backend | Record | Result |
|---|---|---|
| apt | `apt-mark showmanual` | 103 of 579 |
| pacman | `-Qqe` | 11 of 173 |
| conda | `env export --from-history` | 4 of 88 |
| **winget** | `winget export` | **78 of 280** |
| choco / scoop | installs no dependencies — everything **is** chosen | exact |
| **pip** | **none.** No flag separates dependencies | **adopt nothing, say why** |

**A manager adopts only what it can put back** (2026-08-05, `Q36`). "Everything installed was
chosen" and "everything installed can be reinstalled" are two questions, and a manager may pass
the first and fail the second. `winget list` reports every Add/Remove-Programs and MSIX row under
an identifier winget invents from the registry — 186 of 280 on the measured host. `winget
uninstall` takes those; **`winget install` refuses every one of them**, and a third carry their
own version, so the name moves out from under the declaration when the package updates. A
declaration that can never converge is worse than an absent one: it fails every later `install`
in the same transaction (`Q34`). So adoption reads the manager's own export where one exists,
and where entries are dropped it says how many, why, and names some.

**Base-image packages ARE adopted** — `grub-pc`, `linux-image-generic`. They keep the
machine bootable, and `purge-undeclared` deletes what isn't declared.

**A bare `adopt` takes only what a manager can attribute to a choice** (2026-08-05, `Q39`).
The table above is the first half of that rule — a manager that cannot separate a dependency
from a decision adopts nothing. The second half is a manager that lists perfectly well, where
*being on the machine is not evidence anybody chose it*: an init reports the services that are
running and never who started them. Those are skipped, with the count, the reason, and the
command that takes them.

**Amended 2026-11-20 (`C38`): a backend is no longer skipped whole for that reason.** The cost it
was avoiding is a page of service lines; the cost it charges is a hand-written line for every
service somebody *did* choose, and the missing line fails silently while the noisy one is paid
once by the person with the editor open (`II.99`, `V.253`). So services are offered by a bare
`adopt`, and what narrows them is a flag: `--enabled-only` for the ones this machine starts on
its own, `--all-services` for the `plumbing` list — the names the OS authored, which is data
beside the init rows rather than a judgement in the runner. A backend that cannot answer
`--enabled-only` is still skipped and named rather than quietly widened back to everything.

**A launchd name that is one run of another job is recognised by what the machine says, never by
its shape alone** (2026-12-27, `C44`, `V.269`). A label with its own `<label>.plist` in any
LaunchAgents/LaunchDaemons directory is a real service and is never left out, whatever its name
looks like. Otherwise `launchctl print`'s top-level `original` names the job a run extends and its
`path` names the job's own plist; per-run shapes — a trailing UUID, an application's
`application.<bundle>.<n>.<n>` — confirm a run when no plist of that label was found and the
inventory is whole (every existing plist directory was read, or none exists at all), while a
plist directory that could not be read leaves the label offered rather than guessed at; a label
with no plist anywhere and no `original` is left out as well, because launchd holds it only
until the run ends. Every one of them is
reported under *found, but left alone* with its reason, and `--all-services` does not take them.

**`shall adopt <backend>` takes exactly that backend**, opt-out included — a skip is a default,
never a refusal. (V.134.)

**Output:** one `modules/adopted.txt`, grouped by backend with comment headers, sorted.
Header states: this is an estimate; deleting a line uninstalls, *except where the guard
refuses*; `shall unmanage <backend>:<name>` is the way out. A second section lists what was found and left
alone, commented out, with the count per reason.

**Adopt does NOT consult the guard — not `protected_packages`, and not OS-essential**
(2026-08-05, `Q47`). **And these packages are declared, not commented out**: the manifest used to
carry them in a second commented section on the reasoning that a live line is *"a line whose
deletion means uninstall"*, which was already false — `guard::protection_of` refuses to remove
what a backend reports as essential whatever the manifest says, so the comment character guarded a
deletion that could not happen, at the cost of 33 packages Shall had no opinion about (`V.137`). This resolves **E7**, where "protected" means two opposite things:
*never remove* in the guard, *never adopt* in `migrate.rs`. **Protection means one thing:
never remove.** So adopt takes every manual package including protected and OS-essential
ones; the guard then prevents their removal. This is a **change from what Stage 2 built** —
Stage 2 routed adopt's skipping through `guard::protection_of`, which unified the code while
keeping the word ambiguous. Adopting a guarded package is correct: it belongs in your file,
deleting that line is refused (V.26), and leaving it undeclared meant nothing in Shall had an
opinion about the packages that keep the machine running.

### II.9a A shell framework and a version manager, which are not packages

`oh-my-zsh`, `zinit`, `zplug`, `antigen`, `nvm`, `fnm`, `pyenv`, `rbenv`, `sdkman` and `rustup`
are the ten things a laptop's shell configuration loads and a package list does not describe
(`C42`, `C66`, `#215`). `adopt` finds one **by its directory** (`src/app/shell_managers.toml`) and
never walks into it: those are the tens of thousands of files a clone produced, not decisions, and
a manifest naming them would arrive as a declaration to delete every one.

**A git checkout is reproduced by cloning it.** `clone:HOST:OWNER/REPO @dir=PATH` places it, `@rev=<sha>`
is the commit `adopt` found (and `sync` checks out) with `@rev=latest` written out when the branch
is the intent, and `@on-dirty=` carries the decision below. **The teardown refuses** a checkout
that has uncommitted work or commits its address does not: the line owns what it placed, and
nothing else (`C42`).

**The person decides what `adopt` writes** (`C66`), in `[adopt]` and on the line, and every answer
is one of three verbs:

| value | what it writes |
|---|---|
| `checkout` (default) | a `clone:` line, when the checkout is honest — clean, a nameable forge, nothing its address lacks |
| `package:<backend>` | `<backend>:<manager>`, for a manager that is a package rather than a checkout (`rustup`, `fnm`) |
| `script:<path>` | `exec:<path>`, naming a script the config repo carries — for a manager with neither (`sdkman`) |
| `report` | nothing, and the reason under the manifest's "left alone" section |

```toml
[adopt]
managers = "checkout"          # the default for every manager without a row
dirty_checkout = "report"      # report | declare | run:<path>
[adopt.manager]
rustup = "package:cargo"
sdkman = "script:scripts/install-sdkman.sh"
```

**And when the checkout cannot be reproduced honestly** — uncommitted work, a fork with local
commits, a forge no line can name — `dirty_checkout` (or `@on-dirty=` on the line, which wins)
takes the same three verbs: `report` names it and writes nothing and is the default; `declare`
writes the line anyway, accepting that a rebuild gets what the address says; `run:<path>` runs a
**script the user supplied** from the config repo and writes the line only if the tree is honest
afterwards. The script is given the checkout's directory as its only argument and changes into it
itself — **Shall starts no shell to change directory** (`V.105`). A missing, non-file or
world-writable script is refused by name.

**A value nobody can act on is refused when the file is read**, not when `adopt` next runs: a
misspelling that parsed as "default" would be a config line that reads as a decision and behaves
as if nobody made one — the defect `[link] unattended_outside_home` was given an enum for.

## II.10 The guard — ten refusals, one function

| | |
|---|---|
| `protected_packages` | never remove this |
| `unprotected_packages` | …unless I say so. **Wins over everything, including OS-essential** |
| OS-essential | never remove what the OS says is load-bearing — and a manager that cannot answer the question has its removals refused for that run, not waved through (`M5`, V.200) |
| undeclarable | never remove a name no package line can hold — **not even `unprotected_packages` releases this one** |
| `max_removals` (default **20**) | never remove more than this many packages at once |
| `max_extra_removals` (default **20**) | the same for resource teardowns — its own budget (`Y20`) |
| `max_port_closures` (default **20**) | the same for ports closed because nothing declares them — its own budget (`N8`) |
| `max_installs` (default **unset**) | never install more than this at once |
| `max_total_changes` (default **unset**) | never make more changes of every kind together than this in one command (`N8`) |
| `deny_packages` | never install this |
| `pinned_only` (default **off**) | never install anything without an exact `@version=`: one release number (`1.6`, `v18.2.0`), not a range (`>=1.0`, `^3`), wildcard (`1.x`, `3.*`) or tag (`next`) (`C61`) |
| `version_patterns` (default **none**) | per manager, the `@version=` values it accepts: `version_patterns = { npm = '\d+\.\d+\.\d+\|next' }`. The pattern must match the whole version; one it does not match is refused before the run changes anything (`C61`) |
| `require_snapshot` (default **off**) | never change anything when no snapshot can be taken |
| `deny_vulnerable` (default **off**) | never apply when `audit` reports a managed package vulnerable |
| `audit_unavailable` (default **`"refuse"`**) | what `deny_vulnerable` does when the advisory database cannot be asked: `"refuse"` refuses the run (exit 3); `"warn"` lets it proceed unchecked and says so (`C50`) |

All in `[guard]` in `preferences.toml`. One decision function.

**The token carries the fact, and nothing else can mint it.** A `Reaped` is the guard's answer
handed to a removal: it names the command that asked (`scope()`) and **how many removals the guard
cleared** (`allowed()`), and `authorises(n)` is the question a removal path asks immediately
before it acts. Its fields are private and the only code that builds one is `guard.rs`, so a
caller who would rather not ask cannot get a token at all.

*What that replaced.* The type's own doc said the private field was load-bearing and "the token
cannot be minted by a caller who would rather not ask", and the module below it handed out
`Reaped::for_reason(scope, why)` to anyone who asked — with the reason string thrown away. It had
44 call sites. "Cannot be minted" was a convention every caller could decline, and a reason the
type never read is worse than no reason, because it reads like an argument the guard considered.

**A rollback asks the guard, and the question it asks is not `max_removals`.** A transaction
compensating its own failed work calls `enforce_own_work`, which checks `protected_packages`,
`undeclarable` and the OS-essential list — and **does not consult the ceilings or write to the
ledger**. Undoing what Shall installed thirty seconds ago is not a removal of the user's software,
and a compensation that could be refused for exceeding `max_removals` would strand a machine
half-changed. **All or nothing**: one protected package in the set refuses the whole unwind, so
the machine keeps everything the transaction installed, the refusal names the package, and the
transaction says it could not fully unwind. The alternative — removing something the user said
never to remove because Shall put it there a minute ago — is the guard's exact failure with a
sympathetic story attached.

**Tests ask too.** The library's own unit tests use a `#[cfg(test)]` constructor that is not
compiled into a build that ships; the integration suite, which links the release-shaped library
and cannot see it, **asks the guard for real** with a default config and an empty registry, which
runs no subprocess. `tests/a_removal_token_cannot_be_minted_tests` holds the property: no file
outside `guard.rs` may build a token in code that ships.

**A protection that changes the plan says so, in the same run.** A `protected_packages` rule on a
managed package nothing declares does not stop a `sync`; it removes that one removal from the
plan — and the plan then *names it and says why*, in `sync`, in the preview, in `plan`/`status`
and in `check`. `already up to date` is a claim about the machine and may not be printed over a
package Shall has just decided not to remove. The same holds for the other reason a drift removal
is dropped: a managed package whose backend has left `priority` (V.125a).

**Every removal path calls it, and the list of paths is `GuardScope`, not a sentence.** The
enumeration below is generated by reading the enum in `app/sync/guard.rs`, because that enum is
the thing a new caller has to add itself to; a prose list is a place a path can be missing from
without anything noticing, which is exactly how S24 survived thirteen sessions.

**And the enum is not enough either.** A path that never calls the guard has no scope to appear
under, so reading the enum answers "what do the callers say they are?" and never "who did not
call?". The resource teardown in `app/apply/extras.rs` and `shall repo remove` both deleted for
months without a `GuardScope` between them, under a paragraph asserting that none could.
`tests/removal_guard_enumeration_tests.rs` asks the other question: it counts the removal calls
in `src/` and fails on any that no ledger entry accounts for. **Both directions, or neither.**

**The guard covers resources, not only packages** *(owner ruling, 2026-07-28 — Q7)*. A `link:`,
`service:`, `setting:`, `shim:`, `schedule:` or `repo:` line that leaves the model is torn down
under `protected_packages` and against `max_extra_removals`, counted **once for the whole
command** rather than once per phase. That ceiling is its own (`Y20`), and since `N8` so is the
firewall's: software leaving a machine, a resource being torn down and a perimeter tightening are
three different events, and one budget for all of them would make the strictest govern all — a
server whose first `firewall:` line closes forty ports could not also remove a package. All are
answered by the same `--allow-mass-removal`, because "yes, that many, I meant it" is one
question. A `protected_packages` entry matches a resource by
its key and also by the final component of a path key, so `protected_packages = ["vimrc"]`
protects `link:/home/u/.vimrc` — a user names the thing, not the path Shall keys it by. The two
checks that do **not** carry over are OS-essential (no resource manager publishes such a list)
and undeclarable (no extras key parses as a package line, so applying it would refuse every
teardown forever).

**Two asks, one spend** *(audit fix, 2026-08-23 — R1)*. A command may ask the guard's question
before its confirmation prompt (`remove-orphans`, `purge-undeclared`) while the engine asks again
over the same pairs before carrying them out. The prompt-time ask is **`vet`/`vet_deliberate`**:
it refuses exactly what `enforce` would refuse and writes **nothing** to the ledger. The engine's
ask is the one that records. A prompt-time ask that spent measured `N + N` against a ceiling of
ten and refused a set the user had already confirmed. (V.201)

**Mutations the model cannot name are charged, not exempt** *(audit fix, 2026-08-23 — R2)*. An
`@undo=` shell command can be inspected for nothing, which made it the one mutation family with no
ceiling at all. Its batch answers `max_total_changes` as one charge before the first command runs,
through `charge_unmodelled`; `--allow-mass-removal` is what clears that refusal.

**A failed run reports what it did, not all-or-nothing** *(audit fix, 2026-08-23 — R3)*. When a
transaction dies part-way, its completed removals that stayed removed (the U41 leave-removed rule)
are counted onto the engine's metrics (`Transaction::executed_removals`), and their WAL entries
close as **Abandoned**, not Failed (Q33: Failed means an outcome was reached) — so both the
caller's summary and `heal` see exactly the work that never got an answer. (V.202)

```
Apply  RemoveOrphans  PurgeUnmanaged  Sync  Watch  Upgrade
Canary  Remove  ShellExit  ExpirySweep  Heal  Rebuild
```

**The scope is passed explicitly, never inferred** — every caller has to declare itself, so a new
deletion path cannot quietly inherit someone else's exemption, and a refusal can name what
refused in the words the user typed (`Remove` prints as `uninstall`, `Canary` as
`upgrade --canary`). `Sync`, `Rebuild`, `Upgrade` and the install paths also gate *installs* and
*changes*, so `max_installs`, `deny_packages` and `pinned_only` are reached from them too.

**And it is passed as the enum, never as its own label** (`S49`, V.154). A scope that is turned
into a string by one module and back into a scope by another is a scope with two vocabularies,
and the two do not have to agree — the firewall teardown's producer emitted
`"an unattended watch tick"` while its consumer matched `"watch"`, so both of that consumer's
named arms were unreachable and every teardown, including `N7`'s unattended tick, was guarded
and reported as `sync`. `GuardScope` is `Copy`. **The enum carries both vocabularies itself**:
`as_str` is the command to retype with a flag on it, `during` is what a refusal calls the run it
refused — each written out per variant, because the catch-all arm is what let one label answer
`sync` for nine of the twelve.

> **This sentence was false from the day the journal was written until 2026-07-23, and the
> eighth path is why the rule below exists.** `heal()` recovered an interrupted *install* by
> uninstalling the package first, before the plan, before the counts, before `-y` was
> consulted — and it ran `winget uninstall --silent Google.Chrome.EXE` on the owner's machine
> from a command whose argv was `install nimble:nimjson`. **The line is deleted, not guarded**
> (S24, V.64): the sentence is true again because the path is gone, which is the only repair
> that also covers the ninth path nobody has found yet. The enumeration above is still a list,
> and a list is still an assertion about what is absent — count the paths from the code.

**A recovery path may not remove** (owner ruling, 2026-07-23, S24). Anything that repairs,
retries, rolls back, or completes an interrupted operation reinstates what was wanted; it does
not delete to get there. `heal()` recovering an interrupted *install* re-runs the install — every
manager Shall drives can install over a half-installed state — and **never uninstalls first.**

**A rollback compensates by putting back what was there, and it removes only what it knows it
added** (owner ruling, 2026-07-27, U41). The transaction records, per node and before the node
runs, whether the package was already installed and at what version.

- **An `Install` node whose package was already present is compensated by reinstalling the
  previous version, never by removing.** A `@version=` or `@channel=` change schedules an
  `Install` for a package that is already there, so removing it turns a failed upgrade into an
  uninstall.
- **An `Install` node whose package was genuinely absent is removed — through the guard.** These
  removals are issued at execution time and never pass the plan-time gate, so this is the only
  place they can be checked. A guard refusal stops that one removal; the package stays, the
  rollback reports itself incomplete and names it, and the transaction is left partly applied
  rather than a protected package deleted.
- **A prior state the manager could not report is `Unknown`, and `Unknown` is never read as
  absent.** The package stays and is named. Guessing the other way deletes software this run
  never installed.
- **A rolled-back removal comes back at the version it left at**, so a restored package does not
  silently lose its pin.

**Remove-before-install is a per-backend capability, off by default.** A manager that genuinely
cannot recover without it declares so, and when it is used **the removal is an ordinary removal**:
it reaches the guard, it is counted, it appears in the plan and in `--dry-run`, and its failure
is an error rather than a discarded result. There is no removal in this system that the plan
cannot show.

**The reason it is a default and not a guard call is that the guard already failed here.** S24
was a removal on a recovery path that reached no guard for thirteen sessions while a sentence in
this file said it did. Routing it through the guard would leave a delete on the path nobody
watches and trust the check to catch it — which is exactly the arrangement that broke. Removing
the delete removes the class.

**A removal Shall cannot show you is a removal Shall may not make.** The guard, the plan and the
counts are one mechanism, not three, and a path that skips the first skips all of them —
whatever it removes is invisible in `plan`, invisible in `--dry-run`, and absent from the
history. That is the property S24 broke, and it is the reason S24 is filed as the worst bug in
this document rather than as one more row.

**A removal is always a list of names (V.56).** No path may hand a manager its own
bulk-removal verb — `apt autoremove`, `dnf autoremove`, and every verb like it — because the
set those verbs delete is chosen at execution time, *after* the guard has judged and after the
user has read the plan. There is nothing for the guard to hold and nothing for the plan to
show. **A backend that cannot say what it would remove does not remove.**

**A rate-limited host is named, not waited for** (owner ruling, 2026-07-23, S26).
`rate_limit_max_wait_secs` in `preferences.toml` caps how long Shall will wait out a rate limit —
**30 seconds by default**, one retry after it, then an error naming the host and the time the
limit resets. It is settable because the right answer differs between a laptop and a CI job; the
default is short because the old behaviour was to sleep up to an hour holding the data lock, and
a command that appears hung is the one people kill, which is what arms S24.

**`[guard]` holds three keys that are not among the ten: `confine_bin`** (default on), which
refuses a downloaded file a destination outside the backend's bin directory (SEC1),
**`require_signed_history`** (default off), which refuses a rollback to a commit git does not
vouch for (II.13), **and the list of commands that may not run unattended** (K13, ruled
2026-07-23), shipped as `rebuild` and `purge-undeclared` and edited by taking a name out. A
`schedules` entry naming a command on that list is refused, with the list named in the message
so the way out is in the error. The default preserves the refusal exactly as it was, so a config
that says nothing changes no behaviour; what the list adds is that **the set is the user's, not a
constant in the source**, and the next dangerous verb joins it by being written down rather than
by someone remembering to add an arm. All three are refusals in kind and none is in the decision function, for the
same reason: the fact each one needs — the deploy destination, git's verdict on one commit, the
verb at the head of a `run` line — exists only at the moment its own command asks. A
`confine_bin` check anywhere but a deploy would be checking a path nobody was about to write.
They live in this table's home because they are the same kind of promise, a refusal with one
deliberate opening. **Counting any of them among the ten would make "one decision function"
false**, and a table that quietly stops describing its own function is how the last one drifted.

**A confirmation asks; a refusal says no.**

| | `-y` |
|---|---|
| sync shows the plan and asks | **skips** |
| `max_removals` exceeded | **cannot skip.** `--allow-mass-removal` |
| `max_extra_removals` exceeded | **cannot skip.** `--allow-mass-removal` |
| `max_port_closures` exceeded | **cannot skip.** `--allow-mass-removal` |
| `max_installs` exceeded | **cannot skip.** `--allow-mass-install` |
| `max_total_changes` exceeded | **cannot skip.** either mass flag |
| hook script new or changed | **cannot skip.** `shall lock` |
| protected / OS-essential | **nothing overrides** |
| `purge-undeclared` | **cannot skip.** Typed confirmation |
| `pinned_only` / `require_snapshot` / `deny_vulnerable` | **cannot skip.** They are refusals (V.43) |

**The plan always leads with the counts** — not a threshold, not a warning, just the plan
being readable:

```
Plan: install 30,207 · remove 0 · upgrade 3
  30,102  re:^lib
      98  apt
       7  cargo
```

## II.11 `purge-undeclared`

**Two questions, two words** (2026-08-05, `Q31`). *Unmanaged* is what `adopt` would take:
installed, the manager attributes it to a choice, nothing declares it. **And every channel, not
the two oldest** (`C65`, 2026-12-08): packages, config files, repositories, settings, firewall
rules and schedules are one question with one predicate
(`Discovery::nothing_to_write`), so `check unmanaged`, its exit code and the `shall check`
summary row cannot answer it three ways — which they did, by two channels of six, for as long as
each carried its own copy of the test. *Undeclared* is every
installed package nothing declares, dependency closure and all — a strictly wider set, and the
one this command deletes. `check unmanaged` answers the first, `check drift` and this command
answer the second, and **no surface may use one word for the other set.** The verb is named
after what it deletes; it was `purge-unmanaged`, naming the set it does *not* act on — which
reached `check unmanaged` and the rollup but not `check drift`, not the readme and not the
command's own name, so the most destructive verb in the program was named after a set it never
touches (`V.138`).

**`sync` is additive; `purge-undeclared` is exclusive. This is the answer for every backend, and
no backend gets its own** (owner ruling, 2026-07-23, N1). A thing Shall declared and then stopped
declaring is removed by `sync`, because the ledger knows Shall put it there. A thing Shall never
declared is left alone by `sync` and removed by `purge-undeclared` — packages, links, services,
firewall rules, and whatever the next backend manages. **A backend that wants an exclusive mode
of its own is asking for a second `purge-undeclared`**, which is the two-of-everything failure
wearing a new name; the opt-in already exists and is this command.

- **The guard is a RATIO, not a count:**
  ```
  Shall manages 3 packages.
  This will remove 576, including python3, libc6, and bash.
  That looks like you haven't adopted this machine yet.
  Run `shall adopt` first, or --allow-mass-purge if you're sure.
  ```
- `max_removals` does **not** apply (it catches accidents; this is deliberate).
  `protected_packages` and OS-essential **always** apply.
- **Snapshots first**, automatically. **If none is available, say so loudly** — *"there is no
  undo for this"* is the most important sentence this command can print.
- **Shows the whole list.** 576 packages is 576 lines. The pain is the feature.
- Docs state the residual risk in these words: adopt is an estimate; if it missed something,
  this deletes it.

## II.11b `rebuild` (V.49)

**`sync` converges; `rebuild` asserts.** Convergence cannot repair state that is wrong while
the difference is empty (X.1). `rebuild` removes what is declared so it can install it again.

- **A bare `shall rebuild` warns loudly, then rebuilds everything** (K2, owner ruling
  2026-07-24). It does **not** refuse. *This rule reversed on 2026-07-24 and this file carried
  the old one for two days after the code changed* — it read "Scope is required. A bare `shall
  rebuild` errors and names the three forms", which is what `app/rebuild.rs` used to `bail` with.
  The owner chose warn-and-proceed: the failure mode being guarded against is **software missing
  from a machine**, and a refusal makes the repair harder to reach while doing nothing about the
  scope. The warning is the safeguard the refusal was standing in for, and it names the narrower
  forms (`shall rebuild <pkg>`, `shall rebuild --backend <name>`) in the same breath. See V.49.
- **Batch per backend, one backend at a time.** All of a backend's packages come down, then
  all of them go back up, then the next backend. Within a backend a dependency shared only by
  packages that all leave really does orphan, so the repair repairs; and a failure strands one
  backend's software, not the machine.
- **Foundation backends first**, then the rest, each tier in `priority` order. "Foundation" is
  `needs_root()` — a manager that must be root installs into the system. **The reason is
  dependency direction, not blast radius**: a crate can need a system compiler, and no system
  package has ever needed a crate.
- **Removal and reinstall are two transactions, not one graph.** The transaction engine runs
  independent nodes concurrently and there is no edge between removing a package and
  installing it.
- **It never touches undeclared software.** Everything it removes, it removes to put back.
  That is what separates it from `purge-undeclared` (II.11).
- **It never removes a protected package.** Those are dropped from the scope and named, along
  with anything declared-but-not-installed (`sync`'s job) and any package nobody declared.
  **The skips are printed, never silent.**
- **A failed reinstall stops the run.** It names the packages that are gone and does not start
  the next backend.
- **`rebuild` is not a mode of `sync`** and cannot appear in `schedules` (K13), because
  `schedules` runs sync unattended and a mode of sync is a mode a schedule can reach.

## II.11c `remove-orphans`, and what "remove" means

**It removes exactly the names it showed.** Every backend's orphan set is enumerated, printed
under "Planned changes:", judged by `guard::enforce` as one total (so the ceiling and the
protected list see the whole removal, not one backend at a time), confirmed, and then removed
through each backend's ordinary `remove`.

**A manager that cannot list its orphans is asked a different question, not trusted with a
blind one (V.56).** Where a dry run can produce the list — `apt-get autoremove --dry-run`,
`dnf autoremove --assumeno` — that is how the list is produced, and those backends join the
enumerated set like any other. Where nothing can produce it, the backend **loses orphan
removal** and `remove-orphans` says so by name. It does not fall through to the native verb.

**`remove` means remove, not purge.** A package's configuration in `/etc` is not the package,
and deleting a module line means *"stop installing this"*, which is not the same sentence as
*"destroy how I had it set up"*. Debian's `purge` is available and never the default:

| how | scope |
|---|---|
| `shall apply --delete --purge NAME` | this removal only |
| `[remove] purge = true` in `preferences.toml` | this machine, every removal |

Drift removal has only the second, and that is the constraint that shapes this: by the time a
deleted line is removed **the line is gone**, so there is nothing left to carry a per-package
option. A setting that can only be machine-wide must therefore be off by default, because the
alternative is a machine-wide destructive default nobody typed.

## II.12 Hooks and the supply chain

**The lock is the approval.** `locks/` records each hook script's hash. Hash mismatch →
**stop**:

```
module `fonts` (from github:x/y) changed its after_install script since you approved it.
  was: sha256:a3f1…   now: sha256:9c2e…
Run `shall lock fonts` to see the new script and approve it.
```

**Hash everything, including your own scripts.** One rule, no exceptions.

**A `vars` provider is one of those scripts.** `vars.shall` and every external `vars.<ext>` are
hashed and approved here too (II.6b, V.55). They run earlier than any hook — before the plan
exists, and on read-only commands — so for them the ledger is the only thing between a pulled
config and a shell.

**Three dialects, one language (V.150).** A hook's first line picks how it runs: a **shebang**
writes it to a file and executes it as a process, **`#rhai`** runs it in-process, and anything
else is **Lua**. All three stay (owner ruling 2026-07-20), and all three get the same things:

- **The same four facts** — `PKG_NAME`, `HOOK_TYPE`, `OS`, `ARCH`; a process gets them
  `SHALL_`-prefixed as environment variables.
- **The same standard library, for the two in-process arms.** A `#rhai` hook gets exactly what
  `vars.shall` gets (the clock, `sh`/`sh_ok`, `read_file`/`path_exists`, `env`/`has_env`,
  `http_get`, `parse_json`), because II.6b defines that file's trust *as* a hook's and a hook
  may not have less than the thing defined in its terms. Lua brings its own standard library.
- **The marker is consumed by whatever it selects.** `#rhai` is Shall's word and never reaches
  the engine — it is not Rhai syntax, and leaving it in is a syntax error on line 1. A shebang
  is the script's own first instruction and is kept.

**Shall reads the shebang; the kernel is not asked to (Y17).** The interpreter a `#!` line names
is looked up and put on the command line, on every platform — `python3 <script>`, not `<script>`.
Windows has no shebang mechanism at all, so a script handed to it directly fails whatever its
first line says, and every language a shebang names treats that line as a comment, so nothing has
to be rewritten to run this way.

- **An absolute interpreter that exists is used as written**, which on Unix is the same binary
  the kernel would have launched.
- **Otherwise the name is looked up on PATH**, because `/bin/bash` and `/usr/bin/python3` are Unix
  spellings and only the name travels. `/usr/bin/env` is dropped rather than launched: it *is* a
  PATH search, and that search now happens here.
- **A `python3` shebang finds a Windows `python`, then `py`.** The list is the same program under
  the name an OS gives it — never something merely similar.
- **A missing interpreter is refused by name, listing every spelling tried.** `#!/bin/bash` on a
  machine without bash cannot be made to work; it can be made to say so.
- **`env`'s environment assignments are refused, not half-honoured** — `exec:` runs through an
  executor with no per-command environment, and a form two of three callers support is worse than
  one none do.

**This is one answer for all three, and `exec:` and event hooks obey it too.** They ignored the
first line on both platforms before — `sh <script>` does not consult a shebang either — so a
`#!/usr/bin/env python3` event hook was broken on Linux as well as Windows.

**A `vars.<ext>` provider still chooses by extension, not by shebang (IX.6) — but it finds the
interpreter the same way.** `vars.py` named literally `python` on Windows and literally `python3`
elsewhere, so the one-spelling-per-platform assumption had been made twice, in opposite
directions, and each was wrong on the machine that had the other name.

**None of the three is sandboxed, and the ledger is why that is not a hole.** Lua loads
`os.execute`, a shebang is a process, Rhai has `sh`. Withholding a shell from one notation stops
nobody while the one beside it opens `#!`; what gates every hook is the approval below.

**Two kinds of hook, by when they run — both go through the ledger.** Whole-sync lifecycle
hooks live in the `[hooks]` config block (`before_sync`/`after_sync`, target `*`, run once
around the entire sync). Per-package hooks are attached to a declaration
(`apt:nginx { after_install = ./setup.sh }`) and fire inside the engine for that one package,
keyed per package (`after_install:nginx` ≠ `after_install:redis`). These are **not duplicates**
— a per-package hook cannot express "before the whole sync", so `[hooks]` stays (owner ruling
2026-07-17; that is why it is not on II.17's delete list).

**`plan` shows the trust, before anything happens:**

```
module `fonts` (github:x/y)
  adds repository  ppa:fonts/testing
  runs script      after_install: ./setup.sh   [approved]
module `dev` (local)
  runs script      after_install: ./build.sh   [CHANGED — needs approval]
```

## II.12b What reaches a command line (V.62)

**A package name is data, and every backend must say so.** Each manager invocation ends its
own options before the names begin — `apt-get install -y -- ripgrep` — so a name can never be
read as a flag. This is not defence in depth behind the grammar; it is the only layer that
holds, because the set of flags belongs to the manager and changes without us.

**A name that starts with `-` is refused at parse time**, wherever it appears — not only in the
`Subtract` position at the start of a line, which is the one place it was ever checked.

**A binary terminates its options when someone has run it and written down what it said.** Not
every CLI has a `--`, and a `--` a manager reads as a package name turns every install into a
failure — worse than the leading-dash refusal the grammar already made. So the default is *does
not terminate*, one table holds every binary with its answer, and each row carries either the
tool's own words or an admission that nobody asked. **The admissions are counted and the count
may fall, never rise.**

**Whether the terminator survives a version pin is read off the tokens, never off a label.** A
version that is an option (`-v 1.6`) is the one thing `--` cannot precede; a version that is an
operand (`1.6`) is protected by it like any other. Which one it is comes from the token — an
option starts with `-` — because a pin's *placement* and its *option-ness* are two facts, and
asking a backend author to declare the second is asking for the two to disagree.

**A validator with no caller is not a validator.** Every check the tree carries is called on the
path it names, or it is deleted. Two of everything is bad; one of everything, unwired, is worse
— it reads as a defence in the source and is absent at runtime.

**A backend that builds argv by hand is a backend that has to remember, and the record of what
it runs is checked against the table, not merely printed beside it** (2026-08-06, `Y11`,
V.142). The argv every backend produces is driven and recorded on every platform's CI; each
recorded invocation is now cross-checked against the terminator table, so an operand handed to
a program that ends its options at `--` without one fails the build. Recording an argv is not
checking it: `dnf install -y jq` sat in a green test directly beside `apt install -y -- jq` for
as long as both existed, and the two managers missing the hardening were the two that run as
root.

## II.12c What comes back from a command line (V.84, U40)

**Shall reads the output of every command it runs.** stdout and stderr are captured on every
path, on every platform, whether or not a terminal is attached. Capture is a property of the
call; it is never decided by what Shall's own handles happen to be, because a parser that works
in CI and not on a person's machine is worse than one that never works — only one of those two
gets reported.

**stdin is not shared with a child that is not given the terminal** (2026-11-01, `U72` — this
replaces `Q35`'s Unix half, and II.71 owns the other one). A child that is not handed the terminal
gets none at all, because every child leads its own process group and a group that is not the
terminal's foreground group is *stopped* at its first read rather than answered — an inherited
stdin was a handle a manager could only freeze on (V.221). The one prompt Shall allows itself is
`sudo -v`, primed once per run by a child that stays in Shall's own process group, and every
escalated command carries `-n` (`S88`), so no manager can ask either way (V.130). A read has
nothing to ask and nobody to answer it, so a read never takes the terminal. **This binds every
spawn in the tree, not only the executor's** (2026-08-02): a probe that captures both output
streams and leaves stdin inherited asks its question where nobody can see it and then waits for an
answer that cannot come. Ten sites outside the executor did exactly that, `git` among them.

**Captured is not hidden.** While a mutation runs with a terminal attached, its output is
mirrored as it arrives — to stderr, never stdout, because stdout carries Shall's own answer.

**Pagers are suppressed at the spawn.** `SYSTEMD_PAGER`, `PAGER` and `GIT_PAGER` are set on the
one environment map every spawn inherits, and every systemctl invocation carries `--no-pager`. A
pager waits for a keypress a captured child will never receive, and its escape sequences land in
the text a parser is about to read.

**There is no switch for any of this** — no config key, no environment variable, no flag. One
path. A switch here is a switch that turns the bug back on.

**A command that has gone silent is killed, and Shall names it** (2026-08-02). The bound is on
**silence, not duration**: a child that has printed nothing on either stream and has not exited
for `command_idle_timeout_secs` is killed, and the error names the argv and the dial. A build
that prints for an hour is never touched. That distinction is the rule — no wall-clock cap can
separate a working `cargo install` from a wedged one, because there is no number above the first
and below the second, and what does separate them is that working commands say something. The
bound applies to **every** command, not only those inside the transaction DAG; the DAG's
`total_timeout` covers the DAG, and every hang on record happened outside it. The number is a
dial and `0` removes the bound; **that a bound exists is not.**

**A download is bounded by the same silence** (2026-12-07, `C55`). A download has no wall-clock
cap — a release asset can legitimately take an hour — but a connection that has delivered nothing
for `command_idle_timeout_secs` fails, and the error says it timed out. Every HTTP client waits
at most 30 seconds for a connection to open (V.259).

**The bound covers the read of the output, not only the wait for the exit** (2026-08-05, `Q32`).
A command whose direct child has exited while something outside Shall's process tree still holds
its output pipe is bounded by the same clock, on the same silence: readers that have taken
nothing for `command_idle_timeout_secs` are abandoned and the command **fails by name**. A bound
that ends before the read ends is a bound a command can walk around, and the walk-around was
silent *and* returned the child's exit code — so the command reported **success** (V.131).

**A question about the whole machine is asked of each manager once, not of each package**
(2026-08-05, `Q44`). `list --outdated` asked every manager for one package's latest version at a
time — and `lookup` defaults to a whole `search`, so it ran one registry search per installed
package: **771.4s, against 2.9s for the `list` that fed it**. Nearly every manager answers the
entire question in one command, and where one does the manager's verdict stands — Shall does not
re-compare versions it was already told about, because `> 3.13.5` is a version winget really
prints. A manager with no such verb keeps the per-package path, **concurrently**. Measured after:
25.6s. **Not knowing and finding nothing stay different answers**, here as everywhere.

**Where a manager offers a machine-readable listing, Shall asks for it — and negotiates**
(2026-08-05, `Q43`). pixi, dotnet and scoop each print a listing drawn for a human and will hand
over JSON on request, but the flag that asks for it arrived in some version of the tool and Shall
does not choose which one is installed. So it asks, and a manager that refuses is read from its
text listing instead, once per run. **Never assume the flag.** An unsupported flag fails with a
usage message, which every reader here hands back as an empty result — so assuming it would
report an empty machine to exactly the users on older tooling, which is `Q40` under a new name.
Each machine-format parser is its own function, never the text parser made lenient: one parser
that accepts two shapes is how a malformed answer in one is silently read as the other.

**A read has its own bound** (2026-08-05, `Q42`). `query_idle_timeout_secs`, default 120, `0`
disables, never longer than the bound above. The number above is sized for `Checkpoint-Computer`,
a mutation legitimately silent for its whole run; a read takes seconds — `winget list` 1.5s here,
2.6s under sixteen-way contention — and a question that has said nothing for two minutes is not
about to answer. One number for both jobs meant a wedged listing cost fifteen minutes to learn
what two could have told you.

**A read that exits non-zero having said nothing at all has failed; it has not answered "nothing"**
(2026-08-05, `Q40`). A non-zero exit alone is not the verdict — "no such package" and "no
results" are ordinary non-zero replies that arrive with their reason on the page, so a read that
*printed* keeps what it printed — on either stream, since a complaint is something said, and
`Get-ComputerRestorePoint` exiting 1 with `Access denied` is for its caller to weigh. But silence
on both streams beside a failure is the one case that cannot be an
answer: a manager with nothing to report says so by exiting 0, or by printing a header. Returning
an empty listing there made `shall list --backend winget` print nothing and exit 0 on a machine
with 280 packages, and made `info` report an installed package as absent. **Absence and
unavailability are different answers, and no caller may collapse them** — not `list`, which names
the manager it could not reach and marks the listing partial; not `info`, which fails rather than
claim a package is not installed; not a hook, which says it recorded nothing and why.

**Retryability is classified from the exit code as well as from the output** (2026-08-05, `Q41`),
and **a read classified transient is retried** — `read_retry_attempts`, default 3. What a manager
says outranks what it returns, so the code is consulted only where the text classified nothing;
that is precisely the silent failure, whose haystack is empty by definition. Retry is for reads
and only reads: a read is idempotent, and a mutation retried on a guess installs twice.

## II.13 History

**Git is your intent. Snapshots are your machine.** Two jobs, two mechanisms, neither
pretending to be the other.

**A generation IS a git commit. Shall commits only on a successful sync** — so every commit
in your history is a state your machine **actually reached**.

- `git log` = where your machine has been.
- **`git diff` and `shall plan` are the same question.**
- Rollback can never take you somewhere that never worked.

**Order: snapshot → apply → commit.** On failure, restore the snapshot and don't commit —
files and machine agree, because the snapshot brought `registry.json` back with it.
**Tag the snapshot with the commit hash.**

**Rollback = `git checkout` + `sync`.** The registry is always current; its history is not
stored, because declaration + convergence reproduces it. **There is no generation format.**

**Snapshots are a preference**, default on if the machine can do it (btrfs, ZFS, or
Timeshift). Retention prunes — **one engine** (`retention`), not two.

> **The three rules below are BUILT, and the hardcoded `Vec` is gone (U27 Option A — session
> 2026-07-26).** There is no hardcoded provider list any more: the built-in providers (btrfs,
> timeshift, apfs, windows-restore, then zfs) are rows in `src/core/snapshot_builtins.toml`,
> compiled in and read through the same `ConfigSnapshotProvider` loader a user's
> `adapters/snapshot.toml` row goes through — so the mechanism is proven by the providers that
> ship (K17/U1). The built-in file is *not* hook-ledger-gated (a first-party compiled-in asset,
> and gating it would leave a fresh machine with no safety net until `shall lock` ran); the user's
> file still is, and registers last. lvm is the exemplar *user* row (no universal origin volume),
> not a shipped built-in. Windows is the one row beyond plain argv — `powershell = true` with the
> id typed as a `u32` (V.82). The live restore (zfs/lvm/btrfs) is still the only part exercised on
> hardware, not here.

**Snapshot providers are declarable (U27).** A provider is a row in an `adapters/` file — the
take/list/delete/restore argv as data — read through the same loader and hook ledger as a custom
backend, and the built-in providers are rows in it too, not a hardcoded list. **The row must
declare whether it can restore a running machine; the field is required and never inferred** — a
provider that does not declare live-restore is create-only and refuses the rollback (V.60). A
custom provider registers last and never shadows a built-in.

**The built-in providers use the same door (U27, Option A, owner 2026-07-26).** btrfs, zfs,
timeshift and lvm are argv rows in `adapters/snapshot.toml`, not a hardcoded `Vec`. **Windows
System Restore is a row too, but its id and label are typed placeholders, never free text** — the
loader substitutes the restore-point id only as a validated `u32` and the label only as the fixed
`SnapshotLabel` enum, so a declared Windows row can no more reach the elevated PowerShell with a
quote than the hardcoded path could (SEC5). A snapshot technology whose interface is typed cmdlets
is expressed as typed slots, not as a shell string; that is the one shape a snapshot row may carry
beyond plain argv, and V.82 says why.

**When several providers are available, a declared priority list picks the active one (U28)** —
the `priority` shape, an ordered list of names with a shipped default the user overrides, first
available in the list wins. The list chooses which provider; V.60 still governs what Shall
promises about it, and the pre-change notice states which kind of snapshot this machine takes, so
a create-only provider chosen first is a visible choice, not a silent weaker net. One active
provider; "snapshot with all, restore from the best" is a later question.

**macOS gets APFS as its provider (U29)** — `tmutil localsnapshot` / `diskutil apfs`, declared
**create-only** because an APFS restore needs a reboot into recovery (not a live undo, V.60). So
macOS is no longer without a net; it has a create-only one, marked as such (U6).

**Init systems are declarable the same way (U36).** `service:` speaks systemd, OpenRC, SysVinit,
launchd and Windows `sc` as rows in `init_providers.toml`, and a machine running s6/dinit/runit/
Shepherd adds a row to `adapters/init.toml` — through the same loader and ledger, registered
last, never shadowing a built-in. A row that cannot both start and stop is refused, not
half-used (V.73). This is XIII.33's one mechanism — a name, some argv, a way to read the result —
applied to the init surface rather than a new plugin system.

**Storage objects are one family, and destroying one goes through the normal guard (U30).**
`zfs:tank/data` and `lvm:vg0/data` join `btrfs:` as declared, sized, mounted objects — Rust, not
a `ManagerConfig`, because a volume has a size and a mountpoint, not a version. Because they are
ordinary backends, a deleted line becomes drift becomes a removal through the same guard as any
package: a volume is protectable (`[guard] protected_packages`), it counts against `max_removals`,
and `zfs destroy` / `lvremove` is previewed before the guard clears it (V.80). No special
escalation — normal is already the strongest gate there is.

**And a volume can be written with the size and the mountpoint this paragraph says it has**
(Q18, ruled 2026-07-31). `@size` on `lvm:`, `@quota` and `@mount` on `btrfs:` and `zfs:`,
`@mount_options` on `btrfs:` — see II.2's option table. Until that ruling this paragraph
described a declaration nobody could write: the option table permitted none of them, so
`lvm:vg0/data` was refused with a size and refused without one. A declared mount is recorded in
fstab, which is what makes it survive a reboot, and it is taken out of fstab **before** the
volume is destroyed — an entry that outlives its subvolume stops the next boot in the initramfs
(V.106).

**A declared geometry converges, and the one direction that can destroy a filesystem is written
on the line** (Q19, ruled 2026-07-31). An edited `@quota`, `@size`, `@mount` or `@mount_options`
is drift like any other: `sync` re-applies the quota, rewrites the fstab entry, and resizes the
volume. **`lvm:` grows with `lvextend --resizefs`; it shrinks only where the line carries
`@allow_shrink=true`, and refuses otherwise with both sizes named.** `--resizefs` in both
directions is the rule and not an implementation detail — it shrinks the filesystem before the
volume, so the flag permits a *resize* rather than a truncation, and a filesystem that cannot
shrink fails before the volume is touched (V.107). **`@allow_shrink` without `@size` is a parse
error**, the same one level in `@mount_options` gets.

**Every facet is compared, and comparison is by value in bytes.** The tools are asked for raw
byte counts (`zfs list -p`, `lvs --units b --nosuffix`, `btrfs qgroup show --raw`) so only the
declared side is ever parsed; and a backend reports three states, never two — a byte count, `none`
where it looked and found no limit, and **nothing at all where it could not look**, which is left
alone (D13). A geometry facet that is satisfied does not stop the others being checked: a line
carrying `@mount` and `@quota` has both read. **Dropping an option stops declaring it, and does
not lift what it declared** — deleting a word from a config file must not silently uncap a
filesystem.

**Secret decryption opens to declared providers, last and most carefully (U38).** `age` and
`sops` stay built in; any other decrypt tool (Vault, 1Password, a KMS, GPG) is a `[[secret]]`
row in `adapters/secret.toml` — a name and the argv that puts plaintext on stdout. It plugs into
the existing decrypt path, so it inherits the T-series rules unchanged (restrict-before-write T5,
no-backup T1, never-into-the-repo T2, the touch timeout T3). **A provider that does not declare
`stdout_only = true` is refused, not trusted** (V.81): Shall will not hand a secret to a command
that has not promised to keep it off disk and out of the logs. **A `[[secret]]` row may name an
`os`, like every other adapter row** — it could not, and it was the one table whose rows are
handed a plaintext secret (`Y13`, V.145). A row that names none applies everywhere.

**A restore that cannot restore says so, before it is needed (V.60).** Taking a snapshot and
restoring one are different capabilities and a provider may have the first without the second:
`btrfs subvolume snapshot SRC /` does not roll back a mounted root, whatever its exit code says.
So **a provider that cannot perform a live restore must refuse the restore**, and `doctor` and
the pre-change notice must say which kind of snapshot this machine takes. **No command prints
"rolled back" on the strength of an exit code** — the sentence is a claim about the machine, and
it is the one sentence a user cannot check for themselves at the moment they read it. There is
**one restore implementation**, not one in the provider and another in `snapshot restore`.

**No commit algebra.** Git covers what's real:

| you want | git |
|---|---|
| union of commits | `merge` |
| take that one change | `cherry-pick` — "roll back but keep the jq I added" |
| undo that one thing, keep the rest | `revert` |
| chained and nested | branches |
| **intersect of commits** | **nothing. No such operation, no use case found** |

**Integrity is `git commit -S`.** Shall checks that git says the commit is signed, and by
whom. **`locksig.rs`, `.shall-lock.key`, and the fail-open branch are deleted.**

**Shall commits as you.** It sets no identity of its own and forces no signing flag: whatever
your git config says is what the commit records. A commit signed by your key and authored by
`shall@localhost` would attribute a verified change to a person who does not exist, and a repo
with no identity configured is git's error to report, in git's own words (owner ruling,
2026-07-21).

**Git answers; Shall repeats the answer.** `git log` and `shall history` show each commit's
signature and signer, and a commit git will not vouch for — an untrusted, expired or revoked
key — is never shown as signed. **Nothing is refused by default:** a fresh repo signs nothing,
and a refusal that fired on every rollback would be turned off before it caught anything. With
`[guard] require_signed_history` on, `rollback` refuses to restore a commit git does not vouch
for, naming what git said about it.

## II.14 Version pins — precedence

1. **`@version=` in a module** — you wrote it. **It wins.**
2. **`locks/`** — generated; fills in everything you didn't pin.
3. **Nothing** — whatever's current.

A hand-written pin disagreeing with the lock is **not an error** (today it fails the run).
You wrote it, it wins, Shall regenerates the lock to agree and says so.

## II.15 Regex

**`re:` prefix. Frozen the first time it is seen; delete the entry to match again**
(owner ruling, 2026-07-21 — this replaces "live by default, lockable when you want it").

**The lock file IS the switch, and it writes itself.** The first expansion records what it
matched in `locks/regex.toml`; an entry is used as-is and no manager is asked. Deleting the
entry — in your editor, since the file is yours — matches again and records the new answer.
There is no `lock` command for it and no `unlock`: declaring the machine is Shall's job to do
automatically, and a prompt for something that is the command's own work is a prompt nobody
wanted (P1).

*Why freezing is the default and not the option:* `apt:re:^lib` was **(measured)** at 30,207
packages. Re-matched every run, that line grows the machine the day someone else's upload
happens to fit the pattern — nothing in your files changed, nothing was reviewed, and the plan
you approved is not the plan that ran. Frozen, the expansion is a file in git, so what the
pattern means is a diff.

**The pattern must name a manager.** `apt:re:^fonts-`, never a bare `re:^fonts-`: a bare name
can be probed ("who has `ripgrep`?"), but every manager has *some* match for a pattern, so the
first yes would be an accident of `priority` order. The grammar refuses it at parse time.

**Only a manager that can produce its whole catalogue** can be matched against — a new
capability, distinct from search, because a search matches descriptions and ranks results and
cannot answer "which names match this". The system managers can (`apt-cache pkgnames`,
`pacman -Ssq`); a language registry with millions of packages and no list endpoint cannot, and
a `re:` naming one is refused by name rather than expanded to nothing. **A pattern that matches
zero packages is an error**, not an empty expansion: it is a typo every time.

**`check` shows what each pattern means**, since that is the one thing not readable from the
line:
```
1 pattern(s), frozen in `locks/regex.toml`:
  apt:re:^fonts-               312 package(s)
  (delete an entry from the lock to match again.)
```
and `why` on a matched package says *"matched by `re:^fonts-` at modules/dev.txt:3"* rather than
sending the reader to a line that does not contain the package.

**(measured)** `apt:re:^python3-.*` → 4,447. `apt:re:^lib` → 30,207.

**Residual hole, accepted:** `texlive-foo` renamed to `tex-foo` silently drops one package.
One package, recoverable, snapshot has your back.

## II.16 Everything is a line

| Today | Becomes |
|---|---|
| `shall repo add` (**stores nothing**) | `repo:apt:ppa:deadsnakes/ppa` |
| `shall shim jq --source cargo:jq` (**`--source` discarded unread**) | `shim:jq@source=cargo:jq` — and the option is read: the shim provisions and runs *that* provider |
| `shall hold jq` (machine-local `registry.json`) | `apt:jq@hold` |
| hooks table in config | `apt:nginx@after_install=./setup.sh` |
| `shall schedule add` (**wrote config**) | a line in `schedules` — the command survives and now writes that file |
| `@lease=2h` (**inert today**) | `apt:jq@expires=2026-07-17T14:00` |
| `remove --temp` (**loses to sync**) | `absent:apt:jq@until=…` |
| `bloatware.txt` | `absent:apt:libreoffice` in a module |

A repo and the package needing it are **one fact**:
```
module python-latest {
  repo:apt:ppa:deadsnakes/ppa
  apt:python3.12
}
```

**Expired lines linger.** Shall must not rewrite your files. It mentions them, **naming the
exact file and line** — never vaguely. Only the dated line is dead; the undated one is doing
real work and must stay.

## II.17 Deleted

**Commands:** `prune` · `orphans` · `clone` · `migrate` (→ `adopt`) · `remove`, `install`,
`uninstall` (→ `apply`, and `apply --delete` for removal; ruled 2026-10-30 under `C7` — V.220) ·
`apply <plan.json>` (→ `execute`, same ruling: the declaration verb owns the word and a frozen
plan is the whole config, not one line) · `clean` (split in two: `remove-orphans` for what the machine no longer needs,
`clean-cache` for the downloads it kept — V.36) · `status` · `doctor` · `unmanaged` · `absent` ·
`conflicts` · `audit` (all six → `check <section>`, ruled 2026-07-24) · `undo` (→ `snapshot
restore` for the filesystem, `rollback` for the manifests) · `shim` (→ the line
`shim:jq@source=cargo:jq` — II.16, ruled 2026-08-09 under `Y18`; `--source` was discarded by the
command and `@source=` is read by the line)

**Flags:** `-g` / `--groups-dir` · `--no-global` · `--allow-regex-expansion` ·
`--backend` on removing commands

**Syntax:** `group:` · `include:` · `host-*.txt` · `_active_profiles.txt` · `local.txt`'s
special status · `-vim` in modules

**Config:** `[groups]` · `[hostname_packages]` · `[managed_files]` ·
`[schedules]` · `backend_priority` · `enabled_backends` · `hostname_backends` ·
`default_backend` · `prune_on_sync` · `prune_scope` · `purge_orphans` · `cache_ttl` ·
`confirm_destructive` · `protect_imperative` · `remove_bloatware` · `timeshift_path` ·
`config.snapshots` · `github_token` (→ env)
*(`max_parallel` was struck from this delete list by owner ruling 2026-07-17 — it stays as an
optional concurrency cap. See II.1 and V.41.)*

**Files:** `keep.txt` (→ `forget`) · `policy.toml` (→ `[guard]`) · `bloatware.txt` (→
`absent:`) · `.shall-lock.key` · `locks.json` (→ `locks/`) · `ghosts.json`

*(`[hooks]` was struck from the config delete list by owner ruling 2026-07-17. It is **not** a
duplicate of module hooks — the two are different features by *when they run*: `[hooks]` holds
whole-sync lifecycle hooks (`before_sync`/`after_sync`, target `*`), while `before_install`/
`after_install` are per-package hooks attached to a declaration. Deleting `[hooks]` would remove
the whole-sync kind, which modules cannot express. See II.12.)*

**Code:** `locksig.rs` · the generation format · `ManifestArchive` · `quick()` ·
`ScopedFilter::None` as a spare-everything switch · every legacy branch

## II.19 What Shall does at once

*(Owner ruling, 2026-08-02 — `Y1`–`Y4`. Shall's entire runtime is spent waiting on other
people's processes and other people's networks, so what it does at once is a rule about the
product and not a tuning detail.)*

**Nothing is built for a command that will not use it.** Registration runs for every subcommand,
so anything a backend constructs in its constructor is paid for by `shall path` as much as by
`shall sync` — and one rate limiter's clock cost **200 ms of a 210 ms fixed startup**, on every
invocation, for a GitHub API budget an offline run never spends. An expensive object is built
where it is *used*, not where it is declared. Registering all 48 backends is budgeted at
**120 ms** by `tests/startup_budget_tests.rs`, which is the only thing that measures the part of
a run that spawns no child (V.126).

**And what does not yield is polled last.** `try_join!` over four startup futures gives the
longest instead of the sum only if the ones that hand work to another thread get polled at all;
an `async fn` with no `.await` in it holds every future after it in the tuple until it returns.

**One command per manager per wave, not one per package.** Every install and every removal that
is ready at the same moment, for the same manager, with no `@requires` edge between them, goes on
**one** command line. A `@requires` edge splits the wave; an install and a removal are two
commands; the line is bounded so it fits (100 names, 6000 bytes). Rollback granularity is
unchanged: what each package looked like before is captured per package, and a batch that fails
fails every package in it — which is what a single node failure already meant, since any failure
rolls the transaction back. **V.115.**

**The telemetry says when packages shared a command.** Several packages reporting the same
duration to the millisecond is the truth about a batch and was a lie about a serialised run; the
line says which. **V.115.**

**Recovery finishes interrupted work, and runs on the same engine as everything else**
(2026-08-05, `Q33`). `heal` completes what a run that died left half-done — `InProgress` and
`Abandoned`. A **failed** attempt is not interrupted: it reached an outcome and reported it, the
package is not installed, and its declaration is still in the manifest, so the next `sync`
schedules it again. Retrying it in recovery was the same work twice. And recovery is a graph
like any other change: batched per manager, run in parallel, with the dependency edges the
journal's own specs carry. It differs from a `sync` in exactly two ways, and both follow from
what it is — it does not roll back, and one entry nobody can finish does not leave the others
unfinished. **V.135.**

**The log records what cannot be recomputed, and nothing else** (2026-08-06, `Y10`). A package,
an `exec:` script, an `@undo=` command — each written and flushed *before* the process starts.
Every other mutation a sync makes is a converge from a declaration: a `service:`, a `setting:`,
a `firewall:` rule, a placed `link:`. Killed halfway, the next sync reads the machine, sees the
line unmet and finishes the job, which is a **better** recovery than replaying a log because it
also corrects drift the log never saw. A variant for one of those would be durability theatre,
and adding one has to argue with this paragraph first.

**And the record is written wherever the mutation is issued, not only where the engine issues
it** (2026-08-06, `Y14`). Whether a package mutation is recoverable is a property of the
mutation, never of the verb that reached it: `apply`, `upgrade`, `remove-orphans`,
`purge-undeclared`, an expiring lease, a suspension restored on shell exit and `run`'s
auto-provision all reach a package manager, and each writes its entry and flushes it before the
manager is invoked. A write that fails aborts the mutation rather than letting it run
unrecorded. **A command that installs or removes and records nothing is a build failure** —
`tests/wal_enumeration_tests.rs` counts the mutation sites in `src/` on every run and requires
each to name what recovers it, so the sentence above stays a fact rather than a claim somebody
last checked. Nine paths reached a manager with no record at all while one review sentence
described one of them. **V.147.**

**Recovery replays a package and reports a script.** Reaching a state twice is reaching it once,
so an interrupted install is finished by installing. A script that got half way has no recorded
progress and no declared end state, so re-running it repeats the half that already ran: `heal`
names it, says the next sync will run it again from the top, and resolves the entry as **failed**
— not completed, because it did not complete, and not left open, because an entry that can never
be recovered but stays `InProgress` keeps `needs_recovery` true for ever. **V.140.**

**A failure names the declaration it happened for** (2026-08-05, `Q34`; converge half superseded
by `C7`, 2026-10-27). Not the manager, not the command — the `backend:name` and the file and line
it was written on. The sentence survives the ruling that removed its premise: `install` no longer
converges the whole configuration (II.70), so a failure inside an install is about what was asked
for — and the naming stays, because `heal`, `sync` and every other caller of the engine converge
more than one line and a failure that names only the command sends the reader to the wrong file.

**Nothing is fetched for a decision already made** (2026-08-05, `Q37`). A refusal that reads only
the destination is asked before the first byte, not after the artifact is on disk and unpacked.
`github:`, `web:` and `appimage:` all deploy onto the same shared bin directory and all ask the
same question through the same function. Where the answer genuinely needs the archive open — a
release whose several artifacts are each named after the program inside them — the download is
the price of the answer and is paid. **V.132.**

**A resource already in the state it declares is not work** (2026-08-05, `Q39`). Before applying
a resource, Shall asks the machine whether it is already in effect, and a resource that is gets
skipped — whatever the applied-resources ledger remembers, because the ledger records what Shall
placed and the question is what is *true*. What cannot be asked is applied, and named as
unverifiable rather than assumed converged. And where the machine answers by exit code instead —
`sc start` on a running service returns 1056 — that code is success for the verb that asked and
a failure for every other verb. **V.133.**

**A `setting:` is read back, and a read that fails is not an answer** (2026-08-16, `J2`). The
probe asks the store what the key holds and compares it with the declaration, through the same
function the installer calls before it writes — one question, not two, because two of them is how
the reporting half came to say *nothing to do* about a key the other half was rewriting. A read
only counts if it **exits clean**: a schema the store does not know, a hive this account cannot
open, or a `@scope=system` line against a store with no machine-wide commands is
`None`/unverifiable, never *not in effect*. A failed read reported as drift would rewrite the key
on every sync for ever and keep `check` permanently red on something nobody can see. **V.188.**

**Three knobs, because a core is not a socket and not a child process.** `max_parallel` bounds
concurrent **processes Shall tells to change something** and defaults to the core count.
`network_parallel` bounds concurrent **network requests** and defaults to 16, whatever the core
count. `spawn_parallel` bounds concurrent **child processes Shall only waits on** — a manager
being asked for an answer — and also defaults to 16, for the same reason: waiting on somebody
else's process is not work a core does. Nothing that fans out reads a number that is not one of
these three. **V.116**, **V.223**.

**Every wait states its bound, or it has none on purpose.** A `search` backend that has not
answered within twice the configured network timeout (floor 30s) contributes nothing and says
so. A `@health=` port probe gives up after 5s. A download has no whole-request timeout, because
a release asset can legitimately take an hour. **V.117.**

**`upgrade` serialises what shares a package database and overlaps the rest.** The managers that
`needs_root()` run one at a time; `cargo`, `npm`, `pipx`, `uv`, `yarn`, `pnpm`, `vscode`,
`emacs`, `krew` and `go` contend with nothing and run together. **V.116.**

**The pre-sync restore point starts first and is joined last.** It is a safety net rather than a
precondition, so it runs alongside the read-only pre-flight and is joined immediately before the
first mutating command — never after it. A refused sync stops it. **It announces itself**,
because a silent fifty-second pause reads as a hang. **V.118.**

**A manager is asked what it has installed once per run.** The answer cannot change while
nothing is being installed; a mutating command is what forgets it. **V.115.**

**And so is a question whose answer cannot depend on what it is asked about.** A backend's
`property_probes` row answers `npm prefix -g` to say where a package lives; `{name}` goes into the
probe's *template*, never into its argv, so twenty packages asked about are one question about one
prefix. Asked once per run, and a mutating command is what forgets that too. **V.115.**

**Variables resolve exactly once per invocation**, which II.6b has always said and which is now
what the code does. A vars provider is a program the user wrote, and running it three times runs
its side effects three times. **V.116.**

**A mutation forgets every manager's listing, unless the machine's owner says otherwise.**
`listing_invalidation` is `all` by default — that is Y6's ruling and it is not a default to be
improved on. Set to `mutated_manager`, a mutation forgets the listings of the backends sharing the
manager it ran, and keeps the rest. **The key is the manager, not the backend** (`pacman` and
`yay` are two backends over one database), and the only caller that narrows is the one handed the
lock key: a command position holds the *program*, and for a user-defined backend those are
different strings. The OS-essential set and the `PATH` memo are forgotten whole under both values —
the first refuses removals, so remembering less of it is less safe rather than faster. **V.120b.**

**A manager's answer may outlive its run, only if the machine's owner says so.**
`installed_cache_secs` is `0` — never — until set. When set, a listing is reused for that many
seconds; **any mutation drops it, in memory and on disk**, `--no-cache` bypasses it for one run,
and `clean-cache` forgets it outright. Every read failure is a cache miss and never an error: a
cache that cannot be read must not report an empty machine. **V.120.**

**And it answers a command that reports, never one that writes its answer down.** `list`,
`search`, `check`, `outdated`, `info`, `why` — those and no others. A stale reading is corrected
by the next run; a plan, an adoption or a saved plan built on one is a mistake with a life of its
own. An allowlist, so a command added later has to say it is a reader. **V.120a.**

**Every manager a run will ask is asked at once, not when a section gets to it.** A command that
crawls the whole machine warms every manager's listing before its first section runs; a plan asks
each manager it consults once, before it asks anything about a package. Neither adds a question —
the once-per-run memo already collapsed the duplicates — so what changes is when. A command that
consults three managers still wakes three. **V.122.**

**The registry comes out in an order a reader can predict.** Every walk of it — `available()`,
`all()`, and so every listing, every health table and every fan-out's first slots — is in the
same sequence on every run. A listing you cannot compare to yesterday's is not a listing.
**V.123.**

**A name a manager reports is a name that can be declared, and one with a space is quoted.**
`winget:"ARP\Machine\X64\Mozilla Firefox"`. The quotes are syntax and the name is what is inside
them; an `@` within them belongs to the name, and the options still open at the first `@` after
the closing quote. Prose is still not a package name, which is what quoting protects. One
function decides both whether a name can be written and how it is spelled, so a check and a
writer can never disagree. **V.121.**

**A running service is adopted as a line, and as the state it was found in.**
`service:AppMgmt@status=running`, uncommented, alongside the packages. The line carries only what
was observed: an init reports which services are **running**, never which you chose or how they
start, so no adopted line declares a start type — a bare `service:` line means *enable and start*,
and enabling rewrites the start type. The manifest header says what deleting a line does in the
words it does it in: a package is uninstalled, a service is stopped and disabled. **V.124.**

**A resource nobody declared is not something `purge-undeclared` may sweep.** That command deletes
installed packages the model does not name; a `service:`, `link:` or `setting:` is a state rather
than an artifact, and turning off a service you never named is not the promise it made. Refused by
that rule, asked of the backend and not of the name — and never again by a test about package
lines that happened to return the right answer. **V.124.**

**A user can ask where the time went, and the answer names the managers.** `--timings` reports
the wall clock, the summed child time and the ratio between them, then every command Shall ran,
slowest first. It is off unless asked for and goes to stderr, so nothing parsing stdout sees it.
The ratio is part of the rule and not decoration: it is the only place the rest of II.19's
claims about overlapping are stated as a number the user can check on their own machine.
**V.119.**

## II.18 The version, and the way in (V.58)

**The repo is `github.com/SYKhayyat/Shall`.** Everything that names a source names that — the
two install scripts, the README's one-liner, the release job.

**The version is one number, and three places say it** (2026-12-07, `C56`, V.260). The newest
`## [x.y.z]` entry in `CHANGELOG.md` names the version in `Cargo.toml`, which is what
`shall --version` answers. That entry reads `unreleased` in place of a date until the release
commit, which dates it and is the commit tagged `vx.y.z`; a dated entry has its tag, and every tag
has a dated entry. The next release is `0.9.0`. `tests/review/the_version_is_one_number_tests.rs`
checks all three. (This replaces *"the version is `0.1.0`, because nothing has been released"*,
which `v0.8.0` made false. "v7" is still the rewrite's name, in the CHANGELOG and Part VII, and
not a version.)

**The install path is a tested path.** `install.sh` and `install.ps1` end by offering to take
over the machine, and that step must name a command that exists — both called `migrate`, which
**II.17 lists as deleted** (→ `adopt`), so the documented first run installed the binary and
then failed on the only step that makes it useful. A rename sweeps the scripts and the docs in
the same change as the source, or it is not done.

---


## II.20 Legibility (V.128)

**A command that reports success while leaving the user with a false picture of their machine
has failed.** Not crashed, not exited non-zero — failed. This is a defect class with the same
standing as fail-loud, and it is measured by one question: *did the person understand their
machine more accurately after the command than before?*

Three rules carry it.

**1. "Nothing to do" is a claim about the world, and has to be earned.** `already up to date`,
`the machine matches your files`, `no changes` — these are the most confident sentences the tool
says, and silence is the only output nobody writes a test for. A path that drops something from
consideration appends to a reported list; **an empty plan with a non-empty skip list is not
convergence.** `Declined::reported` in `app/sync/planner.rs` is this rule for removals — the type
exists so "does the user hear about this?" cannot be answered by omission, and a variant added
later does not compile until it says its sentence. Every reporting path owes the same.

**2. Every mutation states where, not just what.** `created` and `kept` are true about a file and
say nothing about which directory received it. A path a command acted on is part of what the
command did.

**3. Absence is reported like presence.** Skipped, not found, declined, and not applicable are
output. A `--json` consumer that can only see the actions cannot tell a converged machine from
one holding a package nothing will ever remove.

The error messages already meet this standard — file, line, what is wrong, what to do, and what
the concept means. **This rule is that standard applied to success, to absence, and to history.**

---

## II.21 A command Shall names is a command Shall has (`F-2`, built 2026-08-05, never ruled)

**Every `shall <verb>` written anywhere a person reads or a machine runs names a live path
through the CLI.** Source strings, doc comments, backend data tables, the install scripts, the
container harnesses, the examples, and `readme.md`. Checked on every run against clap's own
command tree — names, aliases and nested subcommands — by
`tests/named_commands_exist_tests.rs`.

**The convention that makes it checkable: prose calls the product `Shall`.** A lowercase `shall`
that opens a line or follows a quote, a backtick or a shell operator is an invocation and is
checked; `the Shall binary` is a sentence and is not. Without that distinction the gate needs a
list of English words to ignore, and a list of words to ignore is one more thing that rots.

**`readme.md`'s verb tables are checked too**, by the same tree — a table whose first column is
backticked command paths is found by *what it contains*, not by where it sits, and the number of
such tables is pinned so one cannot rot past recognition and leave the gate in silence.

**`docs/` is checked against the Deleted register, not against the live surface.** It is a record
— a changelog, a bug tracker and a decision register — and a record has to be free to write
`shall doctor` when it is describing the day `shall doctor` was deleted. So the property there is
weaker by one clause: a dead command named in `docs/` must be one II.17 records as dead. A name
that is neither live nor registered is the finding. `readme.md` keeps the strict rule, because it
is the one document a user reads as instructions.

**The rule this generalises: a gate is drawn around the property, not around the artifact that
was under review.** See `why.md` for the six live defects that were sitting outside three
working gates when this was written.

## II.22 One path per backend, and a capability the machinery lacks is a field (`Y11`, V.142)

**A backend is a `ManagerConfig` row, or it is a module named in
`tests/backend_is_data_not_code_tests.rs` with what the generic machinery cannot express — and
with the line in that module which makes the claim true.** A reason is a claim (E29), and a
claim is checked against the code it describes. Length is not evidence: three exemptions
described code that was not in the module they excused, and the only assertion on them was that
they ran past sixty characters.

**Where a conversion is blocked, the machinery gains a field. It never gains a compromise.**
Eleven backends have come off the hand-written path this way, and every one of them cost a
field that is now available to all sixty-two: `extra_probes`, `upgrade_reinstall_args`,
`property_probes`, `SearchSource`, `VersionPin`, `CacheClean`, `DependsProbe`,
`OutdatedProbe::silence_is_none`, and the `{name_component}` placeholder. That is the
difference between converting a backend and deleting one.

**Two paths for one job is one path where a property is enforced and one where it is
remembered, and the second one loses.** It lost in both directions before this rule existed:

- the hand-written path lost the `--` terminator, on `dnf` and `pacman` — the two managers that
  run as root, and the only two backends in the tree that built install and remove argv without
  `core::argv::push_names`;
- the data path lost `clean_cache` entirely, because `ManagerConfig` had no field for it. All
  forty rows answered `Unsupported`, and `shall clean-cache` on a Debian machine printed *"No
  backend on this machine has a cache to clear"* over a full `/var/cache/apt/archives`;
- the data path also lost the exclusive lock, keying it on the *program* rather than the
  manager — so OpenBSD's `pkg_add` and `pkg_delete` took two different locks over one package
  database. Every hand-written module had keyed on the manager all along.

**A manager's exclusive lock names the manager, never the program.** A manager with two
binaries has one database and two names for it.

**A repository name that becomes a path segment is validated as one.** `{name}` is an argument
the manager parses; `{name_component}` is a segment Shall builds a path out of, and the
difference is that `../../etc/cron.d/x` is an ordinary argument and a directory escape. Both
managers that put a name in a path validated it by hand; the shared path did not, because until
they became rows no row did.

**Every verb that builds argv is driven by the drift gate, not only the ones it was written
for.** `clean_cache` and `list_orphans` produce argv from the same rows `install` does, and
neither was walked against a manager's own `--help` until 2026-08-06 — a subcommand only one
verb reaches is a subcommand upstream can delete unnoticed.

## II.23 A gate is not a gate until it has been watched to fail (`S48`, V.153)

**A check that scans the source carries an oracle, and the oracle drives the *same predicate the
check drives* — over an input it must catch and over every input it must not.** Not a
restatement of the predicate in a string literal beside it; not an assertion that a sample line
contains the substring the scan looks for. The question an oracle answers is *does the scan
still see*, and only running the scan answers it.

**So the predicate is a named function, not a block inside the walk.** A rule spelled as four
`continue`s inside a `for` loop can be checked only by reading it, and reading it is what every
one of these gates was already relying on. Three of them were nested one layer deeper still —
inside the test function — where nothing outside could reach them at all.

**The controls are the shapes that look like a finding and are not**, each one written because a
scan got it wrong: a commented-out arm, an empty body, the last alternative of an or-pattern, a
`stderr` read where the rule is about `stdout`, a definition line where the rule is about calls,
a wrap that sits *below* the call rather than above it, and the exemption list itself.

**And a scan that reaches nothing reports nothing, which reads exactly like a clean tree.** So a
source scan asserts a floor on what it visited — files walked, sites matched, ledgers found —
and the floor fails before the emptiness can be read as health.

**Ratchets are bidirectional.** A count that may only shrink is asserted `<= n` *and* `>= n`, so
slack that was lowered and never re-pinned is as red as growth.

**And the same floor has a presence direction, which is the one an absence-only instrument
cannot see.** A claim that something is *still* there is a presence assertion, and a system
that never touched the subject satisfies it whenever the machine already had one — so
`clean-cache did not remove the package` is proved by the image, not by the product, and *which
one it is depends on the host*: the same check reads PASS on a machine that already had the
canary and FAIL on a clean runner. A survival proof is therefore only a proof if the thing was
seen to **arrive** first, and "arrived" is a claim about this run's own history rather than
about the current state, which is why it cannot be answered by the predicate under test.

**So both directions are named predicates, and neither infers its subject from the state it is
asserting.** `witness`/`gone_ok` anchor a claim that something went away; `stays_ok` anchors a
claim that it is still here, and refuses to score either for a subject this run never saw
arrive. An absence with nothing behind it and a presence with nothing behind it are the same
defect read from two ends, and the instrument that only covers one end reports half a harness
as sound.

**And a check that NAMES a control must record it, or the control's own absence is a failure
reported in the vocabulary of a defect.** `gone_ok` refuses to score an absence for a subject
nothing was ever seen leaving behind, and it says so by name when the subject was never seen. That
is the control working — and it is indistinguishable, to a reader of a red build, from the
product having failed to create the thing. Measured: the container harness's `dir:` teardown named
a tag no `witness` ever recorded, so **eight distro legs reported the harness's own missing line
in the words of a broken sync engine**, while the creation check beside it passed. **So the
pairing is checkable and is checked**: every tag a control names is read out of the harness and
compared against the tags a witness records, in the same file, with a floor so a scan that
stopped matching cannot report "nothing is missing" as a pass (`V.153`).

**And a rule that declines to fire says so, on a channel that does not cost a user attention.**
"I looked and it was fine" and "I did not look" are different sentences and every instrument
in this repository has a way to decline — a budget that covers two classes out of four, a
fan-out too small to have an overlap ratio, a plan with one package, a run that never enabled
its own timings. Each of those was a bare `return`, so all four printed nothing and all four
were indistinguishable from a rule that had run and passed. **A single token carries the
distinction** (`shall-latency-unmeasured:`), so a build log answers *how many measurements were
declined* with one grep, and the text after the colon says which (`V.215`).

**The channel is part of the rule, because a marker nobody can see is not a marker.** The
default level is `warn`, these fire on most commands, and a person who typed a package name
would be shown a line about a budget that does not exist — which is not information for them and
is exactly how such warnings learn to be filtered into `/dev/null` along with the real ones. So
the marker sits below the default, and **what enforces it is a gate that drives each skip path
and fails if the marker is absent**, not the grep. A grep is a convenience somebody may forget;
the gate is the guarantee (`V.215`).

**And the check that answers a question nobody asked is a record, not an instrument.** The mock
executor keeps a ledger of every command that ran with no registered response. It was written on
every fall-through and read by nothing for its whole life, which made it an oracle that reported
without ever asserting — the defect this section is about, inside the test double that is
supposed to be immune to it. It has a reader now, and the reader is **per-test opt-in** rather
than global: a great many tests legitimately assert the argv or the state afterwards and do not
care what a command printed, so refusing outright would redden hundreds of tests that are
asserting something real. The measurement that decides this is in `V.215` — **66 tests with an
unanswered query, out of 172 that fall through at all** — and a rule whose threshold came from a
guess would be a different rule.

## II.24 A command says whether it writes; a list beside the enum does not (`S50`, V.155)

**How a run takes the exclusive lock on `data/` is answered by `Commands::lock_scope()`, an
exhaustive match on the enum itself.** Not by a list of names sitting near it. A new subcommand
does not compile until it says which of the three it is, which is the strongest form of "locked
by default" available — a runtime default that treats an unrecognised name as a writer is a
guess, and it is a guess nobody is ever prompted to revisit. `Commands::writes()` is the
one-bit question `main` asks before dispatch, and it is *derived* from the scope rather than
declared beside it: two exhaustive matches over the same enum are two places to forget.

**The lock is over the DATA directory, and that is the whole of the question.** `path --set`,
`config init` and `edit` write into the CONFIG repo through `utils::file::persist`, which is
atomic; they are readers here. `edit` is the reason the distinction is worth keeping: it blocks
on `$EDITOR`, and locking it once stopped every other Shall on the machine for as long as
somebody read a manifest in vim (AU6).

**`--dry-run` never exempts anything** (S25). A preview of a writer reads the state a concurrent
writer is rewriting.

**A command can be a reader that contains a writer, and the lock is taken where the writing
starts.** `history` opens a browser a person reads at their own pace; its rollback action
reaches the whole install/remove path. Locking the command would be the `$EDITOR` mistake;
leaving the action unlocked was the live one. So the exemption is at the command and the
acquisition is at the mutation, and neither is inferred from the other.

**A user verb takes the lock when any of its steps writes** — not when the first does, and not
unconditionally. One lock spans the whole verb, because two steps that have to agree about the
same registry must not have it released between them.

## II.25 A query answers about the machine; the catalogue answers a different question (`S53`, V.156)

**`Queryable::info` means *is this installed here, and at what version*.** `Some` is present;
`None` is absent; `Err` is *could not ask*, which is a third answer and never a synonym for the
second. `Searchable` is where *could this be installed* is asked, and nothing else may answer it
in `info`'s place.

**A backend whose query tool answers from a catalogue must find the installed record inside that
answer.** `brew info`, `snap info` and a marketplace endpoint all describe things that are merely
publishable. Each of those reports carries the local fact somewhere — `installed: []`, the
`installed:` line, the local CLI's own listing — and that is the part `info` is about. **The
version comes from the installed record too, never from `latest` or `stable`**: a drift check
compares the declaration against what is on disk, and comparing it against upstream's newest
build re-installs for ever the moment upstream publishes.

**The name a listing returns is the name an install was given.** State keyed by a URL is listed
by that URL; a subvolume created at `/mnt/data/vol` is listed as `/mnt/data/vol`. A name `list`
does not return is a package `sync` believes is absent, and it re-creates it on every run.

## II.26 A `--json` flag buys the shape of the answer, not the whole stream (`S51`, V.157)

**Manager output is read for the document inside it, never parsed from byte zero.** One reader,
`parsers::json_document`. It finds the first document and stops at the end of it, so a banner
above and a summary below are both survivable — and both are real: composer prints
`Changed current directory to …` ahead of every global command, and it is not the only one.

**A syntax error is not an empty machine.** A reader that answers `unwrap_or_default()` to
unparseable bytes reports nothing installed, which plans every declaration as a fresh install and
drops every removal — the `LX-1` failure again, one layer up. `json_document` returns `Option`
precisely so the caller has to say which of the two it means.

## II.27 A structured answer is judged by its container, not by its line count (`S54`, V.158)

**Every `--json` reader answers through `parsers::or_unrecognised_json`, and hands it the
container it went looking for:**

- **`Some(0)`** — the shape was found and holds nothing. That is a machine with none of these,
  which is true and common. `Ok(vec![])`.
- **`Some(n)`, nothing read** — `n` entries the reader could not get a name out of. A schema
  change. Refuse.
- **`None`** — the shape was not there at all, which includes the output not being a document.
  A schema change. Refuse.

**`None` and `Some(0)` are different answers and must be spelled differently.** A reader that
reports "no entries" when the key it wanted was renamed has turned a format change into an empty
machine, and `sync` answers an empty machine by installing every declaration and dropping every
removal.

**`or_unrecognised` is for text listings only.** Counting lines of a document asks a question
about a shape that has no lines, and the arm added to paper over that made the answer
unconditionally `Ok` for anything containing parseable JSON — which disabled `LX-1` for every
backend that reached it.

**One implementation, and it is the shared one.** Five files carried a private `unreadable`
helper building the same `Unrecognised` by hand, and seven sites carried the
`found.is_empty() && !container.is_empty()` literal. The correct rule living in six copies while
the shared helper held the weak one is how the five backends using the shared helper became the
unprotected ones.

## II.28 A ceiling is a budget for the command: one per kind, and one over all of them (`S55`, `Y20`, `N8`, V.159)

**One value per command counts what it has changed, and the `enforce*` family is the only thing
that reads or writes it.** Not a `usize` each caller assembles: a sync changes things in six
places, and a number three callers compute is a number one of them computes wrong.

**A count per kind, a ceiling per kind** (`Y20`, `N8`):

- **`max_removals`** (default 20) — packages. Software leaving the machine.
- **`max_extra_removals`** (default 20) — every resource teardown: `link:`, `service:`,
  `setting:`, `shim:`, `schedule:`, `repo:`, and a `dotfiles:` tree's files.
- **`max_port_closures`** (default 20) — a port closed because no `firewall:` line declares it.
  Reachability is its own axis: the run that first declares a perimeter closes more ports than a
  settled machine ever tears down resources, and it must not spend a teardown allowance to do it.

**And one ceiling over everything the command changes** (`N8`):

- **`max_total_changes`** (default **0**, off) — installs and upgrades, every removal of every
  kind, resources written, ports opened and closed. Nineteen packages, nineteen resources and
  nineteen ports pass all three per-kind ceilings and are fifty-seven changes; this is the number
  that objects. **Off by default**, because a machine that has not asked for a total must not
  start refusing the sync it ran yesterday.

**No kind spends another kind's budget**, and every budget is spent across the whole command, not
per phase — the failure that made this a rule was two phases each passing a limit the run
exceeded once.

**Every gate answers the total, including the ones that only add.** Installs go through
`enforce_installs`; resources placed and ports opened go through `enforce_additions`, which has
no ceiling of its own and exists so that a total is a total.

**A refusal names every ceiling it hit.** `[guard] max_removals` printed over a port closure
sends the reader to the wrong line; naming one of two sends them to raise a number and meet the
other on the next run.

**A refused set is not recorded.** A removal that was never allowed must not raise the total the
next phase is measured against.

**`--allow-mass-removal` answers every removal count and the total; `--allow-mass-install`
answers the install count and the total, and no removal count.** Both say "yes, that many, I
meant it", and a total is made of both — but the flag that means *install* that many must never
also mean *remove* that many. Protection remains a refusal (V.26): nothing overrides it, on any
kind.

**A refusal names every flag that answers it, and an allowance names the flag the run passed**
(`J9`). These are the same rule as *a refusal names every ceiling it hit*, applied to the way
out rather than to the wall: `max_total_changes` is answered by either flag, so a refusal
offering one of them tells a run that installs and removes nothing that the way to proceed is to
authorize mass deletion — and a per-kind refusal offering both would name one that does not
work. The line printed afterwards is the mirror of it: the ceiling comes off the objection that
was cleared and the flags off what the caller typed, never off a literal, so a run is never told
about a flag it did not pass.

## II.29 A kind is a type, and every dispatch over it is exhaustive (`S56`, V.160)

**`ResourceKind` is what a declaration declares.** `Statement::kind()` returns it; the extras
ledger's keys parse back into it; `Display` and `FromStr` are the only conversions to and from
the keyword a user writes.

**No dispatch over a kind may have a catch-all.** Not `_ =>`, not `other =>`. A keyword added to
the grammar must not compile until every path that acts on kinds says what it means — which
paths those are is the compiler's business, not a reviewer's.

**Where a kind genuinely has no work, the arm says so and says why.** An arm reading
`K::Firewall => Ok(())` beside a sentence explaining that the perimeter is reconciled as a whole
is a decision. The same `Ok(())` reached through `other =>` is an accident, and the two are
indistinguishable at the call site — which is the entire failure this rule prevents:

- **In a teardown, `Ok(())` means *done*.** The caller drops the key from the ledger, so a
  resource nobody knew how to remove is forgotten while still in effect, and no later sync looks
  at it again. The warning that accompanied it was below the default log filter.
- **In a probe, `None` means *unverifiable*, and unverifiable places.** A kind that falls through
  is re-applied on every sync, for ever.

**Backends that share one installed database are one package, and which of them the row names
depends on the package** (2026-08-16, `J3`). `pacman`, `yay` and `paru` are three clients of one
libalpm database, so every surface that enumerates installed software collapses them to one row
per database (`backends/shared_database.rs`). The surviving row names the **owner** for a package
its repositories supply and the **client** for one they do not, because a declaration has to
survive being deleted and put back: pacman removes an AUR package and cannot reinstall it, and
the helper does both. The foreign set is asked once per run, only where an owner and a client are
both present here, and a probe that fails leaves the owner speaking for everything. **V.189.**

**On NixOS, Shall writes the system configuration and lets NixOS execute it** (2026-08-16,
`J5`). `nix:` means `nix profile` on every host, NixOS included; `nixos:` means the system
configuration. Two prefixes and not one word whose meaning changes per machine — a NixOS user may
want both, and a config file shared across machines has to mean the same thing on each of them.

**Shall owns one generated file and never rewrites yours.** `shall-packages.nix` is a projection
of the model, rendered whole and sorted so an unchanged model produces no diff and no rebuild.
`configuration.nix` gains exactly one `imports` entry, **inserted inside the attribute set** and
only when `[nixos] manage_imports` says so; otherwise the line is printed to paste. **The
`pacman.conf` append precedent does not carry over** — Nix is an expression language, so a line
added after the closing brace is outside the set and nix refuses the whole file.

**Two layouts, named and never detected** (`C70`). A classic machine is one `configuration.nix`;
a flake is a `flake.nix` plus a module list and often no `configuration.nix` at all. `[nixos]
import_into` names the file the import is appended to, resolved against `config_dir`, defaulting to
`configuration.nix`; `[nixos] flake = "<host>"` changes the rebuild to
`nixos-rebuild switch --flake <config_dir>#<host>` and stops passing `-I nixos-config=`, which at a
flake names a configuration the flake does not build. A `flake` value that is not a host name is
refused at load, because it reaches an argv as part of an installable reference. **Nothing parses
Nix to find an `imports` list** — every version of that is text mangling over an expression
language, and the parse gate would only tell you afterwards. When there is no file to edit at all,
the refusal prints both forms of the line and the path of the module it wrote. **Both cores a
config builds take that layout** — the registered backend `apply nixos:<name>` drives and the
projection core `service:`/`firewall:` drive; a layout wired to one and not the other is a setting
that installs nothing (`S102`).

**An absent import is a refusal, not a warning.** Nothing declared reaches the system until that
line exists, so proceeding would rebuild the machine as it already was and report an install.

**The rebuild is told which configuration to read** (`-I nixos-config=`), or `NIX_PATH` sends it
to `/etc/nixos` regardless of `[nixos] config_dir`. **The generated file is placed through the
executor, not `std::fs`**, because `/etc/nixos` is root-owned and `needs_root()` governs commands
rather than syscalls.

**`sync` runs `nixos-rebuild switch` itself**, once per batch and not once per package, and
**restores BOTH files it changed when the rebuild fails** — the generated module and the
`configuration.nix` edit. Restoring only the first leaves an import pointing at a file that is
gone, which makes every later `nixos-rebuild` fail for reasons of Shall's making. **A failed
activation also rolls the system profile link back** (`/nix/var/nix/profiles/system`, through
`nix-env --switch-generation`): restoring the files while leaving `/nix/var/nix/profiles/system`
on the failed generation would leave the machine's active-system pointer disagreeing with the
configuration Shall just put back (`#291`). **A rebuild is skipped when the rendered file is
unchanged and the import is already there**, because the services and the perimeter are projected
on every sync whether they have converged or not. **V.190.**

**On NixOS a `service:` and a `firewall:` line are system configuration too**, not commands
(`J5`'s fourth answer: *everything*). `services.<name>.enable`, `networking.firewall.enable`,
`allowedTCPPorts` and `allowedUDPPorts` are written into the same generated module, and one
rebuild applies them beside the packages. The imperative paths are **not** taken as well: on
NixOS `systemctl enable` writes into a tree the next generation regenerates, and no `ufw` is
there at all — a NixOS box declaring `firewall:22/tcp` used to fail its whole sync on a missing
adapter.

**State is declared; a transition is performed.** `@enabled=` and `@status=running|stopped` are
the enable attribute, so they go into the file. `@status=restarted` is not a state any attribute
can express, so it still goes to the init — with the enablement trimmed off, because two owners
of one enablement is what this rule exists to remove.

**A line NixOS cannot express is refused by name, never approximated**: `@enabled=false` with
`@status=running` (one attribute, two answers), one service declared both on and off across two
modules, `firewall:default/outgoing` (`networking.firewall` filters incoming), and a
`default/incoming` policy that is neither `deny` nor `allow`.

**The lockout check, the removal guard and the addition ceiling all run on this path too.** A
port dropped from `allowedTCPPorts` closes on rebuild exactly as `ufw delete` closes it, on a
machine whose rebuild takes minutes to undo. **V.191.**

**A ledger key whose kind this build does not have is kept, not dropped.** It is left in place,
reported, and re-offered next run. Forgetting a row is the one outcome that cannot be undone.

**A `schedule:` is read back out of the scheduler that holds it, and a schedule already in force
is not work** (2026-08-16, `J6`). Each of the three schedulers answers in its own terms: systemd
and launchd compare the whole unit Shall would write against the file on disk, so every option
they can express is covered without anyone remembering to list it, and Task Scheduler — which
keeps no file — compares a canonical form built from its own trigger XML. **What Shall did not
write is `unverifiable`, never drift**: a trigger shape the reader does not understand, a second
trigger somebody added by hand, a query that could not be answered. Reported as a mismatch, each
of those would rewrite the task on every sync for ever and keep `check` red on something nobody
can see — V.188's rule, on a different store. **The ledger key is deliberately *not* widened to
carry `@cron=` and `@run=`**, which is where `J2`'s own fix does not transfer. **V.192.**

**A schedule declares more than when it runs, and an option no scheduler can keep is refused by
name.** `enabled` (provision it and leave it silent), `persistent` (run a firing the machine was
switched off for), `jitter` (spread a fleet around the scheduled moment) and `elevated` (run at
the highest privilege the account holds) are parsed and bounded in the model, and each
provisioner either expresses the option or says by name that it cannot. **An option nobody wrote
is never refused and never changes what the schedule does** — that is what keeps a portable model
file readable on every machine, and it is why each of these arrives as an `Option` rather than as
a default. **V.192.**

## II.30 `<kind>:<subject>` has one producer and one reader, and it is a type (`S57`, V.161)

**`ExtraKey { kind: ResourceKind, subject: String }` is the extras-ledger key.** `Display` writes
it, `FromStr` reads it, and the ledger on disk is a set of exactly those strings. Nothing else
formats one and nothing else splits one.

**The split is at the FIRST colon and the subject is not split again.** A `repo:` subject is
itself `backend:spec`, and that inner structure belongs to the repo backend. One type splitting
one string twice is how the second reader gets it wrong.

**`Statement::key()` is the display form of a line, not a wire format.** It produces two key
spaces — `backend:name` for a package, `kind:subject` for a keyword — and its type does not say
which. A reader that splits it on `:` and trusts the prefix reads `apt:jq` as the kind `apt`.
The extras ledger therefore builds its key from `kind()` and `subject()`, not from `key()`: that
the two agree today is true, and is not a promise anybody made.

**And the package half of that hazard already has its one parser** — the grammar
(`config/grammar/`, reached through `split_removal_target`). Anything that splits a package spec
on `:` by hand is a bug, including a `rsplit` that takes the tail: `web:https://x/y.deb` has
three colons and the last one is inside the URL.

**A row this build cannot parse is kept, reported, and re-offered.** The ledger deserialises as
strings and parses per row where it is used, so one unreadable row does not fail the file — and
the guard still counts and protects it, because only its *kind* is unknown and the guard does
not dispatch on kind.

## II.31 A capability the config describes is a capability the registry hands out (`S58`, V.162)

**If a manager's `ManagerConfig` says how to do something, its `BackendCapabilities` says it can
do it.** A config carrying `upgrade_args` and a builder without `.with_upgradable(…)` is a
manager that silently sits out `shall upgrade`: `as_upgradable()` answers `None`, and every
caller reads that as *this manager has no such concept* — the same answer a `link:` gives.

**Where the two must differ, the difference is listed with its reason.** Some `upgrade_args` are
not an upgrade-everything verb: `pip install --upgrade` needs names and fails without them,
`bun upgrade` replaces the runtime rather than the packages. Those are correct omissions and
they are indistinguishable from a loss until somebody writes down which is which — so they live
in a named exemption list, one sentence each, checked to still be needed.

**A capability matrix cannot be the only check, because it is written from the code.**
`assert_caps` pins what the registry *does* hand out, so an omission is pinned as correct on the
day it is made. The second test asks whether the config and the registration agree, which is a
question the matrix cannot express.

## II.32 One durable write, two preview policies, and nothing else reaches the disk (`S59`, V.163)

**A rename is atomic against a reader and says nothing about power loss.** The directory entry
can reach the disk before the bytes it points at, leaving a file of the right name and zero
length. So every write Shall performs is: bytes to a temporary file beside the destination,
`flush`, any permission change, `sync_all`, then rename. That sequence exists once, as
`utils::file::durable_write`.

**Two front doors, because there are two preview policies and both are correct:**

- **`utils::file::persist`** — the config repo (`active`, `preferences.toml`, a manifest, a lock,
  the WAL, the state registry). A dry run prints *would write …* and stops.
- **`CommandExecutor::write_atomic` / `write_secret`** — the machine (a systemd unit, a `link:`
  target, a backend's state). A dry run diverts the bytes into the VFS, so a previewed command
  can read back what a previewed command would have written.

**A permission change happens on the temporary file, before the rename.** A `chmod` afterwards
means the target path holds readable plaintext for however long that takes, and for a secret
"however short" is not an argument (T5).

**Anything else that renames a file into place is a fourth writer and is refused by a scan**,
unless it is listed with the reason it must be its own. There is one such entry: the
installed-listing cache, which is deliberately neither durable nor preview-aware, because a torn
cache file is a cache miss and an fsync per listing would be a disk barrier on the read path.

## II.33 Rollback does not undo work that moved the machine toward the declared state (`S60`, `U41`, V.164)

**One rule, both directions, and one function that answers it.** `plan_intends_present(backend,
name)` reads the plan being executed; the install arm skips its compensating removal on
`Some(true)`, the removal arm skips its compensating reinstate on `Some(false)`, and neither acts
on `None`.

- **An install that succeeded, of something still declared,** is not failed work. It is the goal,
  reached early, and removing it hands the next sync the same work.
- **A removal that succeeded, of something still undeclared,** is the same event from the other
  side. The fact that authorised the removal is still true when the rollback fires.

**The set is the plan's own `Install` nodes**, not a copy of the desired state assembled
elsewhere. `apply` and `heal` rebuild a plan from a file rather than from a model, so the graph
is the only source all three paths share — and a rollback deciding from a second copy of the
desired state is how the two drift apart.

**The removal half applies only to a run that is reconciling against the manifest.**
`GuardScope::reconciles()` is exhaustive over every scope; a scope added later must say which it
is, because inheriting `true` means inheriting *a failed run may leave your software deleted*.
Two are exempt: a `rebuild`'s removal phase is the first half of a reinstall of declared
packages, and an `uninstall` was typed by a person.

**What it costs is stated, not buried:** a package the user had, that a reconciling run removed,
stays removed after a failed transaction. **Generations and snapshots are the durable
put-it-back** — a restore point is taken before every sync — and a durable `Prior` in the WAL is
deferred, not rejected (`U41`).

## II.34 The shipping surface is checked like the program is (`S61`, `S62`, V.165)

**Every environment variable a bootstrap script documents is one it reads, and every one it
reads is one it documents.** `install.sh` and `install.ps1` are piped from the internet: their
header list is the whole interface, and a name in it that nothing reads is a promise, not a
comment.

**An installer installs a binary; compiling is the fallback** (`S79`). Both scripts promised a
*30-second first run* and both did `cargo install --git`, which resolves 448 crates and builds
them under fat LTO on a stranger's machine — so the promise in the header was contradicted by
the next twenty lines, and a toolchain was a precondition for using a package manager. The
published asset comes first; the source build runs when there is no asset for the platform, no
downloader, or no network, and only that path requires Rust. **A release asset is named for the
target it was built for.** Four build targets producing one filename upload as one asset that
three of them overwrite, which is a release page that looks complete and serves the wrong
binary to three platforms out of four.

**A gate whose input is missing must fail, not pass.** `grep -q "^$MSRV"` with an empty `$MSRV`
matches every line. Any check built from an interpolated value tests the value first.

**One number, one place.** A count of anything — crates, backends, refusals — is derived where
it can be and corrected everywhere when it cannot. Six files claiming three different dependency
counts is the failure a 226-line script was already written to prevent for a different number.

**A suppression is addressed to a tool that runs.** A `# shellcheck disable=` in a repository
with no shellcheck is a comment shaped like a gate. Either the linter runs — in CI, and softly
in both release scripts, so a developer meets it before a red push — or the directive goes.

**A release path is rehearsed before the release.** The job that publishes runs on
`workflow_dispatch` too, downloading the same artifacts and asserting the same files exist,
stopping before it publishes. A path whose first execution is the thing it exists for is
untested by construction.

**Shall is `MIT OR Apache-2.0`** (`Z1`). Both files are at the root, the SPDX expression is in
`Cargo.toml`, and Shall's own crate answers the same `cargo deny` licence gate as every
dependency.

## II.35 A rewrite leaves everything it was not asked to change (`S63`, `S64`, V.166)

**A file Shall edits keeps its line endings.** `str::lines()` drops the carriage return, so
rejoining with a bare newline converts a CRLF file to LF in full — one added package becomes a
whole-file diff, and the grammar accepts a BOM precisely because Notepad writes one, and Notepad
writes CRLF too. The ending is read from the file being rewritten, never from the platform.

**A teardown undoes what the declaration did, at the place it did it.** Where a declaration's
effect depends on an option — `setting:x@scope=system` — the ledger key carries that option,
because by teardown time the line is gone and the ledger is the only record left. Resetting the
default scope instead is not a smaller version of the right answer; it changes a different key
and reports success.

**A read command resolves the configuration once.** `shall why` is answering *from* your files;
resolving them again per match makes the cost of an answer scale with the answer's length.

**A comment justifying a check must be true, or the check dies with it.** Three source scans were
justified by "`verbs/` is private to the binary" — it is `pub mod verbs;` — and a scan resting on
a false reason is one the next reader deletes.

## II.36 A listing is shared, and a lookup keeps its matching rules (`S65`, V.167)

**The once-per-run installed listing is handed out as `Arc<Vec<Package>>`.** `Queryable::info` is
asked once per declared package and is list-then-find in thirteen backends; taking an owned `Vec`
there clones the whole listing to read one row.

**A cheaper answer that skips a matching rule is a wrong answer.** `info` is where each manager's
name rules live — choco and winget are case-insensitive, winget accepts a bare moniker for a
vendor-qualified id, go matches a module path by its trailing segment — and where the properties
`@channel` and `@classic` drift on come from. Replacing the call with a map lookup deletes all of
that; sharing the listing deletes only the copying.

**A whole-collection clone that filters nothing is not a filter.** The unscoped plan is the
common case and it borrowed nothing.

## II.37 The integration suite is one target, and the list is checked (`S67`, V.168)

**`autotests = false`, and `tests/main.rs` names every file as a module.** Cargo claims each
`tests/*.rs` as its own binary otherwise, and each is linked against the whole crate — 101 of
them, 36 of which never call the library API at all.

**Nothing moves to earn that.** Every file keeps its path, its name and its doc comment; only the
declaration site changes. A file gated by an inner `#![cfg(...)]` carries the gate on its `mod`
line, where it also stops the module being compiled off-platform at all.

**A file that is not in the list does not run**, which is the one real cost — so
`every_test_file_is_in_the_suite` compares the directory against the module list and fails when
they disagree. Without that check this arrangement is a way to lose a test silently, which is
worse than any link time it saves.

**Run one file with `cargo test --test suite <module>::`.** The module path is the filename.

## II.38 A test process sees the fixture and nothing else (`S68`, V.169)

**One `Fixture`, in `tests/harness/`.** It sets `current_dir`, `SHALL_CONFIG_DIR`,
`SHALL_DATA_DIR`, `HOME` and `USERPROFILE` into the fixture root, and closes stdin.

Every one of those is there because a copy that omitted it was measuring the developer's machine:
without `HOME`, a `link:` target under `~` writes to their real dotfiles; without `current_dir`,
the binary runs in the repository root where a stray `shall.txt` is a manifest the product reads;
without a null stdin, a prompt hangs CI instead of failing it.

**Per-file setup stays per-file.** A test that needs a `tree/` directory, or `use extras` in the
profile, keeps a free `setup(name)` built on `Fixture::new` — and a bespoke helper keeps its own
`impl Fixture` block beside the tests that use it, which an inherent impl in any module of the
crate may do. What is shared is only what was identical.

## II.39 One audit for every exemption table (`S69`, V.170)

**A scanning gate's exemption table is audited by `Ledger::audit` in `tests/ledger/`, not by
four assertions written out beside it.** The four are: the walk read at least its floor; the
predicate still matches something; every site found is in the table; every entry in the table is
still found, and still carries a reason of at least the stated length.

**The floor is required.** `Ledger::audit` panics on a floor of zero. A gate with no floor is a
gate that passes when its predicate stops matching, which is the failure this rule exists to
prevent and the one that got written three times when the four assertions were nine copies.

**The exemptions are subtracted by the ledger, never by the walk.** A finding set that arrives
with the excused sites already removed cannot tell a live exemption from a dead one, because the
subtraction only runs in one direction. The walk reports what is there; the ledger decides what
is excused.

**A site's own knowledge stays at the site.** *This exemption contradicts a row three lines
below it*, *this reason is long and is still a schedule*, *this excused name is not a backend at
all* — the ledger cannot check any of those, and each stays written out with a line saying
which failure the shared check would otherwise misreport. Where the order matters, the local
assertion runs first.

## II.40 A backend whose only Rust was a parser name is a row (`S71`, V.171)

**A built-in backend is a row in `src/backends/builtin_backends.toml` unless it needs something
a row cannot hold.** The five things a row cannot hold are listed in that file's own header;
everything else — argv, flags, root, exclusivity, version pins, repos, OS, capabilities — is
data, and was always data.

**A row names its readers; it does not describe them twice.** `reads`, `searches`,
`outdated_reads`, `machine_list_reads`, `essential_reads` and `depends_reads` name a function in
`src/parsers/named.rs`. Each resolver answers to one field — `outdated_reads` goes through
`probe`, `essential_reads` through `names` — and a name that resolves under the wrong one is a
row that loads and reads nothing. A named reader wins over a described `parser`; both is a row
that said the same thing twice, and the named one has a fixture behind it.

**A reader name that resolves to nothing is a defect, not a default.** The fields are `Option`
and `None` legally means *fall back to the described parser*, so nothing about a typo is
detectable at load. `every_row_can_read_what_it_asks_for` is the only thing between a misspelling
and a backend that reports an empty machine.

**A row with `search_args` and a named `reads` names a `searches`.** `NamedParser` substitutes
an empty-vector closure otherwise, and the capability is still advertised.

**Rows register before hand-written registrations**, so a name held by both is decided in favour
of the Rust, and `no_backend_is_both_a_row_and_a_registrar` fails rather than letting the order
of two calls decide it silently.

**Becoming a row does not end argv coverage.** Every row has a case in `argv_cases()`, checked
by `every_row_has_an_argv_row` — the other half of
`every_registrar_has_an_argv_row_or_a_written_reason`, which scans for registrars and cannot see
a row.

## II.41 A reader is registered with its manager's own bytes (`S72`, V.172)

**A row that can list carries a `[backend.fixture]`**: the stdout its manager printed, what the
row's reader must produce from it, and a `source` naming where the bytes came from. The suite
runs one against the other through `parser_for` — the same function that resolves the live
parser, so a fixture cannot pass against a second resolution of the same fields.

**`source` is part of the fixture, not a note on it.** Bytes typed from a README look exactly
like bytes captured from a tool. One that was not captured says `UNVERIFIED` and is counted;
the count is a ratchet that may fall and never rise.

**An empty listing is not an unreadable one.** A manager that prints only a table header, or
only `No archives currently installed.`, has answered *none* — and a reader that refuses it
stops every verb that needs the installed set. The header check belongs in the shared
noise-line rule, not in each reader's `filter_map`, because a header dropped from the packages
while left in the candidates is what makes the refusal.

**One reader per manager where the output differs.** A shape shared by eight managers is a
claim about eight tools; the fixture column is what tests it, and where it fails the answer is
a reader of that manager's own, not a wider guess in the shared one.

## II.42 A downloaded artifact is torn down in one place and named by its key (`S73`, V.173)

**`github:`, `web:` and `appimage:` remove through `artifact::teardown`.** The four steps —
hand the owning system manager its package back (D5), delete the deployed paths, drop the
cached download, put the record back on failure — are one function, and a backend that grows a
fifth downloader inherits them rather than retyping them.

**The cache is dropped only after everything else came off.** A cache emptied beside a file
that would not delete costs a re-download and buys nothing.

**The failure sentence says the thing is still there**, in both the words the three used before
they shared one: *still installed and still on disk*.

**Whatever a downloader's `fetch_installed` calls a package, its `remove` finds under that
name.** These three answer from a JSON file Shall wrote, so the identity is theirs to keep, and
getting it wrong is not a cosmetic bug: a reported name the state is not keyed by makes every
declaration read as absent and re-downloads it on every run for ever.

**A search that is an HTTP call is a `SearchSource`, not a bespoke capability.** npm's registry
and PyPI are both variants a row can name; neither is reachable only from Rust.

## II.43 One confirm, and it takes the unattended answer as an argument (`S74`, V.174)

**Every yes/no question goes through `core::prompt::confirm`.** There is one, and
`only_one_place_asks_for_a_yes_or_no` fails when there are two.

**A confirm has three outcomes.** Yes, no, and *nobody is there to answer*. The third is named
at the call site, never defaulted:

- `Unattended::Refuse(sentence)` for anything that changes the machine. The sentence names the
  verb, the flag that proceeds without a human, and the safe way to look first.
- `Unattended::Decline(sentence)` for an offer the run survives without. It prints and answers
  no; it does not fail the run.

**The default is no.** A confirm that defaults to yes fires on a stray newline.

**`Unattended::Refuse` builds an `Error::Refused`**, so it exits 3 and fires
`on_guard_refusal` like every other refusal. That conversion has a test of its own, matching on
the variant rather than on the message.

## II.44 A verb is handed the reader, and an absent flag is not a flag set to false (`S75`, V.175)

**`--json` becomes `core::Output` once, in `main`'s dispatch.** A handler takes `Output`, never
`json: bool`. `a_verb_is_handed_a_reader_not_a_flag` fails on any other signature; only
`args.rs` (where clap parses the flag) and `output.rs` (the one conversion) may name it.

**A printing site asks `out.is_human()`, not `!json`.** The affirmative is the point: the
question is whether a person is there, and two `--json` defects were written by answering the
negative one instead.

**More than one boolean in a signature gets a struct with named fields.** `SyncMode { locked,
upgrade }` rather than two adjacent `bool`s; `CliOverrides { .. }` rather than six positional
`Option<bool>`s, one of which was `allow_mass_removal`.

**A command-line flag with no `--no-` form only ever turns a setting on.** `dry_run`, `yes`,
`verbose`, `allow_mass_removal` and `allow_mass_install` exist in `preferences.toml` and on the
command line; the merge is `|=`, because an absent flag means *the file decides* and there is no
way for a user to spell *off* on the command line. Any new flag in that pair joins the table in
`config::tests::flag_pairs` — all five are asserted together, not one of them chosen.

## II.45 One predicate, one remover, one block reader (`S76`, V.176)

**A policy has one predicate for "does this delete anything".** `RetentionPolicy::prunes` is
it. A pin list (`keep`) is a veto inside a rule that is already on; it never turns deletion on
by itself, because pinning is how a user says *keep this*.

**A path is deleted by `utils::file::force_remove` or its async twin `remove_deployed_path`,
and neither follows a symlink.** They share `remove_by_kind`: a symlink is removed as itself
(file form, then directory form, because Windows needs both and reports a link as neither), a
directory recursively, anything else as a file. An already-absent path is a completed removal.

**A directory is created by `utils::file::ensure_dir` / `ensure_dir_async`**, which name the
directory in the error. `create_dir_all(p)?` on its own reports `Access is denied` and no path.

**`grammar::block_header` and `grammar::when_predicate` decide what opens a block**, everywhere
— reader, writer, REPL. `only_the_grammar_decides_what_opens_a_block` fails on a sixth copy.

**One `Writes`.** `model::Writes` is whether writes reach the disk, for every subsystem that
previews. A second enum answering that question is a second answer to it.

## II.46 A rule about this repo's files is a Rust gate (`S77`, V.177)

**A predicate that reads repo files as text belongs in `tests/`, not in a shell script.** It runs
in `cargo test`, where the other gates that read this repo run, and it fails on a developer
machine before a release script is reached.

**What stays in shell is what shell alone can answer**: lifting a harness function body and
running it under the interpreter CI uses. Reimplementing that in Rust would be testing a copy.

**Before writing a gate, look for the one that exists.** Gate parity had a Rust successor
already, stronger than the shell predicate being replaced; a third copy would have been the
defect the change was made to remove.

**An exemption list is audited by the gate that reads it.** A name in `NOT_GATES` that matches no
file is a claim about nothing, and it is how an exemption outlives the thing it excused.

## II.47 A way to extend Shall is a row in a table the program can read (`S78`, V.178)

**`app::adapters::SURFACES` is the list of extension surfaces**, and there is no other. A reader
that opens a file under `adapters/` without a row there is invisible to `shall adapters` and
absent from the docs; `every_adapter_surface_is_in_the_table` fails on it.

**`Layout::adapter_file` is the only way to name one.** No caller joins the path by hand — that
is how `firewall:` came to be the surface with no accessor, and a list built from the accessors
would have been a list with a hole in it.

**A user can ask what this machine has extended.** `shall adapters` reports, per surface, the
file, whether the approval ledger cleared it, and **how many rows are actually in force**. The
last is not the same question as *does the file parse*: a `[[backends]]` for a `[[backend]]`
reader parses perfectly and is read by nothing.

**A surface that cannot be used is reported by `adapters::cannot_use`**, which names the file,
what a row there teaches, how a row opens, and the command that lists all eight. A reader does
not write its own sentence.

**A malformed adapter file warns and is skipped; `check adapters` is where it is loud** *(owner
ruling, 2026-08-10)*. Refusing the whole `sync` was the alternative and it was rejected: the file
is optional, the failure fires mid-sync on a working machine, and a typo in an extension must not
stop you installing a package. So the sync degrades — and because a warning inside a sync is a
warning nobody reads twice, the same fact is a **non-zero exit** from `shall check`, where being
loud costs nothing because looking changes nothing. Note what a skip actually costs: the built-in
adapters still ship, so an unusable file does not switch a surface off — it silently returns you
to stock behaviour, which is worse to miss than an outage.

**The readme names every surface.** A plugin surface nobody can find is not one, and the docs
were the other place the list lived only by hand.

## II.49 An environment the OS owns is written into only when a line says so (`Q49`, V.179)

**A manager that refuses to write into a distro-owned environment is right, and Shall does not
argue with it.** Debian, Ubuntu, Alpine, openSUSE and Fedora mark their Python `EXTERNALLY-
MANAGED` (PEP 668); pip then refuses every install, `--user` included. Two package managers
writing one site-packages is how a system python stops booting.

**The refusal names what a declaration can do about it.** pip's own text is addressed to a
person typing `pip install` and offers venvs, `pipx` and a flag; Shall adds the two answers a
*manifest line* can hold — `pipx:<name>`, a backend it already drives, and `@system=true`.

**`@system=true` is per line and splits the batch.** It says *write into the OS-owned
environment*, and one line's permission is never handed to the packages beside it. A batch
containing both forms becomes two commands.

**The flag is asked of the tool before it is sent.** `--break-system-packages` arrived in pip
23.0.1; an older pip answers `no such option`. A flag emitted blind trades a refusal the user
can act on for an argv defect they cannot.

**`@system` is legal on the backends that have such a notion and refused by name elsewhere.**
`capability::OS_OWNED_ENV` is the one table.

## II.50 `heal` clears a manager lock it can prove nothing holds (`Q50`, V.180)

**A killed run leaves the manager's lock behind, and every later run fails.** `heal` is the
command whose subject is *a run was interrupted*; clearing that lock is its work.

**`heal` only, never `sync`.** Deleting another package manager's file is a repair asked for by
name, not something a converge does on the way past.

**Only locks whose existence IS the lock.** pacman's `db.lck`, dnf's `metadata_lock.pid`,
zypper's `/run/zypp.pid` are created around a transaction and removed at its end. **apt's and
dpkg's are not**, and they are rows of the same `stale_lock::MANAGER_LOCKS` table carrying a
`never_remove_because` rather than being left out of it: those files exist permanently, are held
with `flock(2)` — which the kernel releases when the holder dies — and deleting one deletes what
the next `apt` expects to lock. A reason that travels with the paths it is about cannot be
re-admitted by someone extending a table who never read the other one.

**Staleness is proved, not assumed.** A lock naming a pid is stale when that pid is not running;
a lock naming nothing is stale when no process of that manager is running at all. Anything else,
including a pid file with nothing readable in it, is left alone.

**Every removal is reported by name and with its reason**, and a removal that fails is reported
too — a lock Shall could not clear is one the user can now clear themselves.

## II.51 Shall waits for another package manager rather than failing (`Q51`, V.181)

**Two package managers on one machine is not an error, it is a Tuesday.** An `apt upgrade` in
another terminal, an unattended-upgrade timer, a GUI updater, or a manager orphaned by a run that
was killed and still finishing its transaction. The manager says so plainly, and Shall used to
answer with four retries over three and a half seconds and the sentence *"this is not the
transient failure its output looks like"* — which was false in precisely the case that printed it.

**The manager's words say a lock is taken; the machine says which kind.** Three states, three
answers, and collapsing any two of them is the original defect:

- **held by something live** — wait for it, announcing the holder;
- **on disk with nothing holding it** — fail at once, naming `shall heal`, because waiting on a
  lock nothing holds never ends;
- **free** — the holder let go between the failure and the question, which is an ordinary race
  and gets the ordinary backoff.

**Bounded, and the bound is one budget across the whole retry loop.** `manager_lock_wait_secs`,
default 300 seconds, `0` to opt out. Sized for the *other* manager's transaction rather than for
Shall's patience: a `dnf upgrade` of a hundred packages legitimately runs that long, and a wait
that expires before the ordinary case finishes is the same failure with delay in front of it.

**The wait announces itself when it starts.** A wait with no reason given is indistinguishable
from a hang, and a hang is what people kill — which is the interruption that leaves the machine
II.50 exists to repair.

**Nothing is scanned unless the manager already said the word.** The `/proc` question is asked
only after a failure whose text matched that manager's own phrasing for a taken lock. A
successful install never pays for this, and a missing package never waits on it.

**No lock file on disk, no lock.** A running `pacman` with no `db.lck` is a `pacman` doing
something that is not a transaction. Asking the process list before the filesystem inverted this,
and the cost was not theoretical: the `/proc` scan answers *yes, something is running* on a
machine that has no `/proc`, deliberately — for **clearing** a lock that is the safe direction —
so every row read as held on Windows, where none of these files exists.

**And `heal` settles the locks before it judges them (II.50).** A survey is a snapshot, and `heal`
was acting on one: it looked once, correctly left a lock alone because a manager was alive, and
then that manager — an orphan of the very run `heal` was recovering from — exited during the
recovery. By the time the lock was stale, the only step that could clear it had run, and `heal`
finished by telling the user to run `heal`. So a live holder is waited out first, under the same
budget and announced the same way. An orphan finishing the interrupted run's transaction is the
most interesting thing on that machine; waiting for it *is* the repair.

**Backends that drive one manager take one lock.** `pacman` and `yay` both write
`/var/lib/pacman/`; `apt` and `apt-get` share dpkg's; `dnf`, `yum` and `microdnf` share dnf's.
Keyed by their own names they were several locks over one database, and Shall contended with
itself. The families live in `stale_lock::MANAGER_LOCKS`, because *which backends share a manager
lock* and *which lock is left behind when one is killed* are the same fact.

## II.52 Every process Shall starts belongs to Shall (`Q52`, V.182)

**A child is asked to stop before it is killed.** SIGTERM, a grace period, then SIGKILL only for
one that will not go. SIGKILL cannot be caught, so a package manager stopped with it never rolls
its transaction back and never unlinks its lock — Shall was manufacturing the wedged machine
II.50 repairs. And Shall's child is usually `sudo`, which forwards a SIGTERM and dies alone under
a SIGKILL, leaving the real manager running as root with its parent gone.

**A signal to Shall reaches what Shall started (`#229`).** Every child leads its own process group,
so a terminal's Ctrl-C never reaches it, and a signal's default disposition ends Shall running no
destructor — so no `Stopping` either. `core::interrupt` owns SIGINT, SIGTERM and SIGHUP on a thread
of its own: the first stops every live child group the way `Stopping` does (SIGTERM, the grace,
SIGKILL), says so on stderr, and exits `128 + signal`; a second skips the grace. It does not run
the rollback — the journal's `InProgress` rows heal on the next sync, which is the recovery a kill
Shall never saw already gets. A command that must restore the machine itself (`bisect`) claims the
first signal instead.

**Three doors, and no fourth.**

- `executor::supervised_output` — captured, bounded by `command_idle_timeout_secs`, stopped on
  every exit including an abandoned future. For a tool nobody is watching.
- `executor::supervised_status` — streams inherited and no idle bound, because a program waiting
  for someone to type is not a hung one. Still owned: an editor holding the terminal after Shall
  has gone is nobody's idea of finished.
- `blocking::command_output` / `command_status` — for a `std::process::Command`, whose hazard is
  the opposite one. It cannot be abandoned, so it holds a runtime worker until the child exits.

**Blocking waits do not sit on a runtime worker.** A confirm at a prompt, a TUI event loop, the
data-directory lock's two-minute poll: each of them parked a tokio worker for its whole duration.
`core::blocking` is where that is decided — `on_the_terminal` where the call cannot move,
`off_the_runtime` where the work can.

**A gate, not a sweep.** `tests/a_spawned_child_has_an_owner_tests.rs` fails on a `Command` that
reaches `spawn`/`output`/`status` outside the executor unless it goes through a door or sits in
an exemption table with a sentence. Fixing seventeen sites fixes seventeen sites; the gate is
what stops the eighteenth — and it found ten of the seventeen on its first run.

## II.53 A version is recorded everywhere and replayed only where it can be (`Q53`, V.183)

**A lockfile does two jobs and only one of them works on every manager.** *Reproduce* needs the
manager to accept a version as an install argument; *detect drift* only needs it to report one.
So `shall lock` records what it observes on every backend, and a recorded version becomes an
install argument only for a backend that can take one.

**The report that reads those records is `check`'s own, not the planner's.** The planner answers
*what would a sync change*, and a sync changes nothing on a manager it cannot tell which version
to install — so leaving version drift to the planner would report none at all for Homebrew,
pacman, snap and the rest, which are exactly the managers whose record is the only place the
movement is visible. `check` compares the lockfile against what is installed and **names** what
moved: a count sends the reader off to diff two files by hand.

**A version Shall recorded is never fed back to a manager that cannot replay it.** Doing so is
what killed a release: brew's observed `tokei 14.0.0` was read back as `@version=14.0.0`, built
into `tokei@14.0.0`, and Homebrew answered *No available formula with that name* — because
`name@version` there is a different formula's **name**, not a version selector. The sync failed
permanently on a pin nobody typed.

**A pin somebody typed that cannot be honoured is refused by name, before anything runs.** Not
dropped, not attempted. `sync` names the manager, the pin and the reason, skips that package and
continues; `sync --locked` treats the same fact as fatal, because a run whose purpose is to
reproduce a machine must not report success over a package it resolved freely. Silently
installing a different version is the one outcome worse than either honouring the pin or refusing
it.

**Whether and why are separate, and are checked against each other.**
`Installable::pins_version` answers whether, and defaults to **false** — a backend that says
nothing refuses a pin it might have honoured, which is a message, where the opposite default
installs the wrong version and reports success, which is not.
`capability::CANNOT_PIN_VERSION` answers why, in the words the refusal prints. Neither is derived
from the other: `a_version_pin_is_honoured_or_explained_tests` fails on a backend that cannot pin
and has no reason recorded, **and** on a reason left behind by a backend that has since learned
to pin. A backend may be unable to pin. It may not be silently unable.

## II.54 Nothing outside Shall may ask a question Shall cannot answer (`S88`, V.184)

**A password prompt is not read from stdin.** `sudo`, `git` and their credential helpers open
`/dev/tty` directly, so closing a child's stdin does not stop one waiting — it only guarantees
nobody sees the question. A mistyped sudo password, and a terminal with nobody in front of it,
each cost Shall the full command idle bound: fifteen silent minutes, indistinguishable from a
slow package manager, every night for six nights.

**So the asking happens in exactly one place, or not at all.** Credentials are primed once per
run with a bounded, interactive `sudo -v`, and **every escalated command then runs `sudo -n`** —
which can refuse, and cannot wait. With no terminal to ask on, Shall says so immediately instead
of waiting to be told what it already knows. git is given `GIT_TERMINAL_PROMPT=0` and
`GCM_INTERACTIVE=never` for the same reason, and ssh is deliberately left alone: silencing it
means overriding `core.sshCommand`, which would break every working custom transport to fix a
misconfigured one.

**A password bound is not a command bound.** A package manager may legitimately work in silence
for minutes; a prompt cannot — either somebody is typing or nobody is there.
`sudo_password_timeout_secs` is its own number for that reason.

## II.55 A download is bounded before it fills the disk, and never truncates what is installed (`V.185`, `V.210`)

**A response body is streamed to disk, never buffered whole.** All three download backends read
the entire body into memory before writing it, so a URL answering with something enormous
exhausted RAM before the disk was ever touched. Chunked writing bounds the memory to one chunk
whatever the server sends.

**And it is counted against a ceiling.** `max_download_bytes` is generous — AppImages are
legitimately large — and movable, and `0` removes it. A declared `Content-Length` over the
ceiling refuses before a byte moves; a server that declares nothing, or lies, is caught by the
running count. A body that goes over takes its partial file with it, because a half-downloaded
artifact left on disk is one a later run can find and treat as complete.

**And the bytes are staged beside the destination, not written onto it.** Nothing reaches the
artifact path until the body is whole, its length matches what the server declared, the
caller's checksum has been checked and any permission change is made — the commit is a `rename`,
which is atomic against a reader, and the staged file is a **sibling** of the destination so the
rename is on one filesystem and cannot degrade into a copy. The staged name is fixed
(`<name>.shall-part`) rather than pid-suffixed, because `shall.lock` is held for a run and two
runs cannot share a destination; a staged file left by a `SIGKILL` — the one exit a `Drop` cannot
cover — is removed when the next attempt at that same artifact starts.

**A failed download leaves the artifact that is already there, and says so.** A dropped
connection, a body that stops early, a full disk and a checksum that does not match all fail
while the previous file is untouched, and the error **names the surviving artifact**: a user told
only that "the transfer failed" cannot tell a machine with no binary from one still running the
last good version. The two-phase shape is one function's contract (`core::download::stage_capped`
returns a `Staged`, and `Staged::commit` is the rename), not a habit one backend has and the
others do not — `appimage:` was the one that staged by hand, and its copy is gone.

**A streamed body is its own durable writer, and the scan knows that spelling.** `durable_write`
takes the bytes as a buffer, so a download cannot use it without reintroducing the whole-body read
II.55 exists to remove. It is therefore the third entry in the rename scan's table of sanctioned
writers, with that impossibility as its reason — and the scan itself was widened, because it only
knew `fs::write` and `NamedTempFile` and so had never seen the one hand-rolled atomic write in the
tree.

## II.56 The manifest owns what the registry forgot, and a removal that removed nothing says so (`S87`, `Q54`, V.186)

**The ownership registry is not durable, and what it records can be lost.** It is held in memory
through a run and serialised once, at the end, and only when the whole transaction succeeded.
Every crash between an install landing and that final write leaves a package installed and owned
by nobody — and nothing downstream notices, because the package is present so no sync reinstalls
it and nothing about it is interrupted so no recovery replays it.

**So ownership follows the declaration, and the registry is a view of the manifest.** A package
this machine declares and already has is Shall's, whether Shall installed it or the user did.
Before every sync, and on `shall heal`, every declared package the registry does not carry and
the manager still holds is recorded as Shall's, and **the machine says so** — taking ownership
is what makes a package removable when its declaration goes, so it is announced rather than
done quietly. Three limits are part of the rule: only `present` declarations count (an `absent:`
line says the package must *not* be here, and claiming it would adopt something Shall is under
orders to remove), a manager that cannot be asked leaves its packages unclaimed (assuming they
are there would have Shall issue removals for packages the machine does not have), and a preview
records nothing.

**The boundary: declared is the whole of it.** A package on the machine that this configuration
does not declare is never claimed, however it got there. An installed set is not a manifest.

**And this repair is not gated on anything being interrupted.** `needs_recovery` asks about
entries that are still open; an unrecorded package has nothing open about it.

**A package the user told Shall to forget stays forgotten.** `unmanage` drops the registry entry
*and the manifest line*, and leaves the package installed. Dropping the line is what makes the
forgetting stick: ownership is read from the declaration, so a package that is no longer declared
is no longer a candidate. The log is not consulted for ownership at all, and `unmanage` therefore
leaves it alone — a package being forgotten is not a reason to lose the evidence that one of its
installs never completed.

**Second: a removal that removed nothing does not report success.** `uninstall` deletes the
declaration and lets the sync take the package away as drift — and drift removal only removes
what Shall manages, so a name Shall does not own plans no change. When the command ends with a
package it named still installed, and Shall has no record of installing it, it says exactly
that, names `adopt` and `--absent`, and fails. The question is asked only of names the registry
did not carry when the command started, so an ordinary uninstall costs nothing extra.

**Third: `--absent` removes what Shall does not own, by declaring it.** `uninstall PKG --absent`
undeclares the package, writes an `absent:` line, and lets the ordinary converge do the removal
— the same guard, the same plan, the same counts, because `absent:` is already the declaration
that reaches outside what Shall manages (II.2). The line stays: ownership is the record an
unowned removal lacks, and a declaration is a record. It conflicts with `--temp`, which says the
opposite about the same package. A bare name resolves to the manager that *holds* it and is
refused when no manager does — resolving it the way `install` does would write a permanent line
naming a manager that never had the package. A survivor after the sync is still reported, since
a package that outlived an `absent:` line is a failed removal, not a refused one.

## II.57 A version Shall recorded is not a decision the user made (`J4`, V.187)

**What `lock` and `unlock` freeze is a list, and the list is granular.** Nine kinds —
`versions`, `backends`, `hooks`, `events`, `adapters`, `exec`, `generate`, `health`, `vars` — in
three groups: `everything`, `packages` (the first two) and `scripts` (the other seven). A bare
`shall lock` freezes all three axes — all nine kinds — unless `[lock] freeze`/`except` narrows
it. The
first positional takes a comma-separated list of either, `--except` subtracts from it, and both
sides accept `kind:qualifier` to narrow below the kind: `versions:apt`, `backends:cargo`,
`hooks:after_install`, `events:pre-sync`. Package names come after the scope and intersect with
it, so `lock versions:apt curl` pins apt's curl and not cargo's.

**The manager scope is in the word, not on a flag.** `--backend apt` reads well until you want
`--except`, and then it cannot be written at all: *everything except cargo's pins* has no
spelling as a flag. It also has to be inferred from nothing — `apt:apt` is a real package on
every Debian machine, so `lock versions apt` must keep meaning the package, which is exactly why
the class cannot be a bare word either. `kind:qualifier` is one grammar that reads the same in
an inclusion and an exclusion, and there is one of it rather than two.

**A kind that does not subdivide refuses a qualifier and says what to type instead.** Only
`versions`, `backends`, `hooks` and `events` have anything below them. Accepting `exec:anything`
and ignoring it would leave a user believing they had narrowed a command that did everything.

**Every part of this has a name in `preferences.toml`.** `[lock] freeze` and `[lock] except`
narrow what a bare `lock` freezes, in the same words the command takes; `[lock] versions` names
which managers get pins; `[lock] replay` says whether an ordinary `sync` installs recorded
versions. All default to the shipped behaviour. A `[lock]` block that will not parse falls back
to freezing everything and reports the mistake — the preference narrows a default, and a typo in
it must not be the thing that stops a machine approving a script. `shall check config` reads the
same parser, so the mistake is findable before the `lock` run that trips over it. `replay` had
no name at all before: a sync replaying the lockfile was hardcoded, so the only way to decline
it was `--upgrade` on every invocation for ever, and a preference the program holds but no user
can write is not a preference.

**The manager filter is enforced where the file is written, not where the command is typed.**
`heal` reconciles `locks/versions.json` too. A filter on the `lock` command alone would have
`heal` quietly put back every pin the configuration said not to write.

**A manager that cannot get a pinned version says where the pin came from.** It names
`locks/versions.json`, says Shall recorded it, and gives the four ways out — `upgrade`, `unlock
versions`, `sync --upgrade`, `[lock] replay = false`. The provenance is **derived from disk at
the moment of failure**, by asking whether the version the manager quoted is the one recorded
for that package. No bit is carried on the spec; II.53's ban on a `was_hand_written` flag stands.
Advice is withheld when the failure does not quote the pin, so a dead mirror is never blamed on
a lockfile.

**A version somebody typed still fails hard.** That is the line, and it is the same one II.53
draws: a version you typed is a decision, and the tool must not walk past it. A version Shall
wrote down on your behalf is not a decision you made, so it may not brick every future sync
without saying so.

## II.58 A failure Shall cannot name is Shall's, and an excuse for one has a date (`M1`, V.197)

**A manager's exit policy is how Shall has an opinion about what went wrong, and `Unknown` is
not a safe default — it is Shall saying nobody looked.** Everything downstream then has to
guess, and the integration harness guesses `defect`, which is how a working backend came to be
reported as broken by an upstream key rotation.

- **A repository or index that cannot be verified or reached is classified `Transient`.** Not
  `Permanent`: that promises the package can never install, and it is false the moment the trust
  anchor or the mirror is repaired. The transaction's `falsify_transience` retries it, gets the
  same answer, and reports `Exhausted` — which is the honest claim, that somebody tested it and
  it did not clear.
- **A transient marker outranks an absent one in the same output.** A manager that could not
  reach its index has not looked the name up, and several of them say so in the words they use
  for a name that never existed — `luarocks` prints the same summary either way, `mix` answers
  from a stale cache. Withdrawing a declaration on that deletes a line whose package is real.
- **An absent marker comes from running the manager, never from reading about it.** Once online
  and once with the network removed, because the second run is what shows which lines separate
  the two cases. A backend with no marker is a **named** entry in
  `tests/absent_marker_coverage_tests.rs`, not an unremarked default.
- **The harnesses excuse an unmeasurable lifecycle only against a dated line.**
  `drift <host-class> <backend> <YYYY-MM-DD>` in `scripts/lifecycle-floor.txt`.
  Unregistered, the backend does not count toward the floor and
  the run prints the line to add. An excuse nothing ages is `|| true` with better manners.
- **An image asserts the setup steps its managers cannot work without.** An index fetch behind
  `|| true` does not degrade to a soft skip; it degrades to a backend the nightly calls broken,
  under the wrong name, forty minutes later.

## II.59 A drifted ecosystem is not a broken plan (`M2`, V.198)

**`sync` stops at a failure that says the plan is wrong, and carries on past one that does not.**
The distinction is Shall's own classification and nothing else — which is why II.58 had to come
first: a program that answers `unknown` to everything cannot draw this line at all.

- **`Transient` and `Exhausted` carry on.** A held lock, a rate-limit window, a registry that
  rotated a signing key. The rest of the plan is attempted, what failed is named, and the
  command still exits non-zero — continuing is not succeeding (`G1`). The key is
  `[sync] continue_past_transient`, and it is **on**: converging the machine is what `sync` is
  for, and a flag the user must already know about is that job half done.
- **`Permanent`, `Refused` and anything unclassified end the run.** `Permanent` says the request
  itself is wrong and the rest of the plan is built on it. `Unknown` means nobody looked, which
  is not a licence to continue.
- **A round carries on only if every failure in it was classified passing.** One `Permanent`
  among the transients stops the transaction; without that the mode is `--keep-going` renamed.
- **`--keep-going` outranks the key rather than combining with it.** The flag is a per-run
  instruction from somebody at a keyboard; the key is what the machine does when nobody said.
- **The library default stays all-or-nothing.** `TransactionConfig::patient()` is what recovery
  and every hand-built transaction start from, and only `from_config` reads the key — a default
  that drifted here would make every plan built on it quietly best-effort.

- **A batch that fails for a passing reason is narrowed, not written off** (`M3`). Packages
  heading for one manager share a command line, and a manager fails one as a unit, so the
  members are asked again in halves. `[sync] batch_recovery` — `bisect` by default, `off` and
  `every` beside it. Narrowing stops when BOTH halves fail, because one bad member can only be
  in one half and two failing halves is the manager. It does not fire on a `Permanent` failure,
  on an all-or-nothing run, or under `--keep-going`, which already batches at one.

This does not touch `Y15`'s ruling beside it: a backend this host does not have is still not a
failure at all (II.7c), and a package that genuinely fails still fails the command (`AU1`).

## II.60 A summary carries what its members were (`VI.11`, `M4`, V.199)

**A run that carried on past failures ends by raising one error about all of them, and that one
error is the only thing downstream can read.** Two facts travel on it and both used to be dropped
at that last step:

- **The class.** `shall-failure-class:` is computed from the top-level error, so a summary built
  unclassified answers `unknown` for a run whose every failure Shall named. A summary's class is
  the **least optimistic** of its members' — `Permanent` > `Unknown` > `Exhausted` > `Transient`
  — because the question it answers is *will running this again succeed?*, and one member that
  cannot decides it for all of them.
- **The refusal.** A run in which *every* member was refused is a refusal and keeps exit code 3
  (`U21`): a refusal is a decision, and a script that retries the failure code must not be handed
  one for it. A single genuine failure among them and the run did fail — 1 is then the honest
  answer.

**The same rule binds every aggregate**, not only `sync`'s: `heal` raises one over the operations
it could not recover, and it goes through the same function. And **anything that wraps an error
preserves its variant, not merely its text** — appending the pin advice used to rebuild a
classified failure as `Transaction`, which is `Unknown`, so explaining an impossible version pin
was what erased the `Permanent` verdict of the failures it fired on.

## II.61 A script's permissions are read before its content is (`R6`, V.204)

**An `exec:` script the config carries is judged by its mode word under `[exec] trust` before
its bytes are hashed or run.** Three levels, spelled in `preferences.toml` beside the repo
that names the script:

- `trust = "owner-only"` - group or world write is a refusal.
- `trust = "not-world-writable"` - **the default.** World write is a refusal; group write is
  tolerated, because it is the umask most real checkouts have.
- `trust = "warn"` - nothing is refused; wide writes are reported and the run goes on.

The gate lives in the one resolution the preview and the run share, so a plan cannot bless a
script the sync would refuse. It refuses as `Error::Refused` - exit 3, never retried. On
platforms with no mode word (Windows ACLs are not reachable through std) the same enforcement
point runs and accepts: the gate's *shape* is universal even where its data is not.

## II.62 A pin binds everywhere but the command meant to move it (`R6`, V.205)

**A `@version=` typed on a manifest line is honoured by the planner on converge, by a
targeted upgrade, and by install - and the native whole-system upgrade refuses while one
exists**, naming each pinned package, with `--ignore-pins` as the explicit escape. A
lockfile record is not a pin for this purpose: records are observations, the whole-system
upgrade is exactly the command allowed to move them, and it re-records where things landed -
so the gate reads only declarations, never injected records.

## II.63 A declaration can act for a named account, and what a platform cannot do is a refusal (`U71`, V.208)

**A manifest names an account, and the machine is asked which one.** One shared Linux repo has
to describe a laptop, a build box and a second person's account on it, and the account is a
value the machine reports rather than a path each line spells out.

### The two scoping forms, and the six kinds

`use user:NAME { ... }` and `@user=NAME` on one line. **The block scopes exactly `link:`,
`dir:`, `shim:`, `setting:`, `service:` and `schedule:`** — the six statements that can mean
something in somebody else's world. A statement the block cannot scope is a **parse error
naming its own line and its kind**, a nested block is refused by name, and **an inner `@user=`
overrides the block's**: the block fills a `user` the line does not carry, so one exception
inside a scoped block is scoped to itself rather than being an error. `@owner=` is a separate
key, legal without `@user=`, and is the owner wherever a line carries only `@user=`.

### The account, and what it changes

An account is the machine's own answer: `getpwnam_r` on Unix and macOS, and on Windows the SID
from `LookupAccountNameW` with the home read from that account's `ProfileList` entry. **No
subprocess parses a helper's output to decide it**, and an account that does not exist is
refused where it is resolved, once, so every operation afterwards works from a value known to
exist.

- **`link:`, `dir:`** — `~` in the destination is that account's home, and a template renders
  `USER`/`HOME` as that account through the one context the installer and the checker share.
  **Source paths stay config-root-relative**: the file comes from your repo, the destination
  goes to the account's home, and a `link:` that names `@user=` still needs a `@target=`.
- **`shim:`** — the named account's own `~/.local/bin`, not the configured `bin_dir`, owned by
  them.
- **`setting:`** — the store command **runs as the account**, with that account's home, name,
  XDG and session-bus variables in the environment. **The bus address names the account's own
  runtime directory whether or not a socket is there**, because an inherited address is the
  *invoking* account's and a tool that reached it would answer about the invoking account. When
  this process cannot become another account, the run **refuses** rather than writing this
  account's value under the other's declaration. On Windows a `setting:` is addressed as
  `HKEY_USERS\<SID>`, because `HKCU` cannot name another account.
- **`service:`** — the per-user domain is **data in `init_providers.toml`**
  (`user_enable`/`user_disable`/`user_start`/`user_stop`/`user_restart`, `user_list` and its
  reader, `user_status`), and **the argv being present is the capability**. systemd and launchd
  carry it; openrc, sysvinit and Windows `sc` carry none, and a `@user=` line there is refused
  by name.
- **`schedule:`** — `~/.config/systemd/user` units and `~/Library/LaunchAgents` plists, the log
  in that account's data directory, and the read-back asked of the same domain the unit was
  written into, because a comparison that resolves the account twice cannot be relied on to
  resolve it the same way twice.

### A capability this platform lacks is a refusal, and it is asked late

**A parse failure would be the wrong shape.** The same manifest is read on Linux, on macOS and
on Windows; refusing it at parse time would make one machine's declarations unreadable on
another, which is the portable-config answer `Y15` gives, not this one. So the question is asked
where the action would be taken, and each answer is **a refusal by name, before anything is
written**: a `service:` at an init with no per-user domain, a `schedule:` for a named account on
Windows (`schtasks /Create /RU` needs that account's password), a `dir: @mode` on Windows, a
schedule whose account has no reachable user manager, a `setting:` Shall cannot run as. **None
of them falls back to the machine-wide domain** — the fallback is the failure this rule exists
to prevent, because it produces an action that is placed, reads back as converged, and belongs
to somebody else. On Windows ownership **is** supported; a mode word is not, and a row that asks
for one there is refused by name.

### Ownership is the deployed object, and never a file in your repo

A plain `link:` is a symlink, and **the symlink is what Shall placed**, so that is what it
owns: `lchown`, and the reparse-point handle on Windows. A `link:` that wrote content — with
`@content=`, `@decrypt=` or `@template=true` — is owned at the file it wrote. **A plain link's
source is a file in your config repo, and Shall never changes its ownership.** Parent components
Shall itself creates for a `@user=` target are created one at a time and owned by that account,
so the path is reachable by the person it is for. An owner is only applied when it differs.

### `dir:` is idempotent, path-resolved, and converges on mode and owner

**Mode and owner are convergence axes, not install-time trivia**: a directory that is already
there is re-chowned and re-chmodded when they differ, so an edited `@mode=` is work rather than
silence. A `dir:` whose path holds something that is not a directory is **refused**, never
replaced. Parent creation is gated by `[link] auto_create_parent_dirs` (default `true`).

### The extras ledger is schema 2, and a `dir:` records who made it

Rows are typed — `{kind, subject, user?, created?}` — and `locks/extras.HOST.toml` carries its
`schema`. **Schema 1 is refused by name, not migrated**: `applied = [...]` cannot say whether
Shall made a thing, and a migrated row would arrive claiming a provenance nobody wrote down.

- **`link:` and `dir:` are keyed by the path they resolved to**, which already says whose home
  it is in; they carry no account field, because a second copy of the account is a second thing
  to keep agreeing with the path.
- **`shim:`, `setting:`, `service:` and `schedule:` are keyed by `<subject>@user=<name>`.** One
  name in two accounts is two resources and two rows, and the teardown name carries the account
  through the same codec that wrote it. A `setting:`'s `@scope=` stays in the subject, so scope
  and account are four distinct rows rather than one. **A row whose account cannot be read back
  is kept and reported, never acted on** — acting on it would mean choosing an account to
  change.
- **A `dir:` row records `created = "shall-created" | "pre-existing"`, and undeclaring removes
  only a Shall-created directory, and only an empty one.** A directory that cannot be emptied
  is **an error naming it, with its row kept**, so the next sync tries again; a row carrying no
  answer is treated as the user's own. A preserved directory is **not a removal**, so it is not
  charged against `max_extra_removals`.

## II.64 A backend's standing comes from what was driven and seen, not from what was never exempted (`P1`, V.209)

**`check health` marks a backend unproven unless a harness has driven it and its listing output
has been captured from the manager itself.** The roster line says which of the two it is:
`no harness has run it` or `its listing bytes were never captured`.

### The polarity is positive

`src/backends/proving.rs` holds two lists, and only one of them is the answer.

- **`DRIVEN` is the claim.** A name is in it because a `case` label in
  `docker/integration/run-in-container.sh`'s `canary()` or `dependent_lifecycle()`, in a
  `primary_manager_image()` row, or in `scripts/integration-windows.sh` drives a real
  install → list → binary-on-PATH → remove through it.
- **`UNPROVEN` is the exemption, with a receipt** — why a harness *cannot* do that one. It is
  not the list of everything else.

**A backend in neither list reads unproven.** A new backend therefore lands on the answer that
says less, and `is_proven` is a positive test rather than the absence of a complaint.

### Two reasons, and they are not the same doubt

A harness that never ran is one claim. A harness that ran, over a row whose
`[backend.fixture] source` still says `UNVERIFIED:` — listing bytes written from documentation
rather than captured from the tool — is another, and the manager's list, search and remove are as
unseen as its lifecycle is untested. **Both are unproven**, and the roster says which, because
telling a user that no harness has run `slackpkg` over a manager the slackware image drives every
night is a false sentence that teaches people to stop reading the line.

**So: a row stamped `UNVERIFIED` may not read proven**, and the fix is to run the manager and
paste what it printed, which retires the stamp and lowers `UNVERIFIED_CEILING` in
`tests/a_backend_is_a_row_tests.rs`.

### What the gates hold it to

`tests/lifecycle_coverage_union_tests.rs` reads both harness tables and holds `DRIVEN` to them in
**both** directions — a row claiming a lifecycle no harness drives fails, and a canary nobody
claims fails the other way — and every name outside `DRIVEN` must carry a receipt in `UNPROVEN`.
`tests/a_backend_is_a_row_tests.rs` joins the two ledgers: every `UNVERIFIED` row reads unproven
**in those words**, and at least ten rows with captured bytes *and* a lifecycle read proven, so
the first check cannot be satisfied by refusing everything.

## II.65 A path guard asks where the path lands, not where it was written (`#76`, V.211)

**Two gates compare a path the user wrote against a directory Shall has a rule about, and both
now resolve the symlinks in the path's existing prefix first.**

- **The in-repo refusal (T2)** — a `link:@decrypt=` destination inside the config repo is
  refused, because the repo is git and `sync` commits it, and a secret in git history is a
  rotated secret rather than a deleted one.
- **The outside-home confirmation** — a destination outside the account's home is placed only
  after the user is asked.

**Why the resolution is the rule.** A path can be written one way and land in another.
`/tmp/shortcut/token` reads as outside the config repo and lands inside it the moment
`/tmp/shortcut` is a symlink into it — the ordinary shape for a `link:` target whose parent
somebody made a shortcut. The old in-repo guard canonicalized the destination **only when the
file already existed**, and the case where it does not is a first install, so exactly the case
that needed resolving was the one comparing strings.

**Resolved means the deepest existing ancestor, canonicalized, with the rest kept on the end.**
Not the whole path (it does not exist yet) and not the string (it says nothing about where the
bytes go). Every intermediate prefix is checked too, because a *future* `sub/shadow` is as
forbidden as a present one.

**A guard that cannot look answers by refusing.** `Validator::resolves_within` returns an error
rather than `false` when either side will not resolve, and both callers treat an error as a
refusal: a gate that answers "not inside" because it could not tell is a gate that has stopped
gating.

**One implementation.** The resolution is the one `core::validator` already used for forbidden
system paths, and it is where it stayed: it is also where the comparison that makes a prefix
match work on Windows lives (`canonicalize` answers `\\?\…`, and `Path::starts_with` compares
prefix *kinds* before anything else, so a `starts_with` on two canonicalized Windows paths can
miss — V.165's bug, in the same file).

## II.66 `watch` watches the whole config repo, by content, and names what it saw (`#77`, V.212)

**`watch --on-change` reacts to a change in any file of the config repo — `modules/`,
`profiles/`, `active`, `priority`, `groups`, `schedules`, `vars/`, `adapters/`,
`preferences.toml`, the hooks, and anything else that is there — and to nothing else.**

It fingerprinted `modules/*.txt` by **size and mtime**, so a profile switch, a `priority`
reorder, a `vars/` edit, an adapter row and `preferences.toml` all changed the machine's
behaviour and none of them woke the daemon. A watcher that misses the edit is indistinguishable
from a watcher working, which is the one thing a watcher cannot be.

### By content, and over the whole root

- **A hash of the bytes, not `(len, mtime)`.** Size and mtime is a fingerprint that misses an
  edit preserving both — a `checkout` of a branch whose file is the same length, a filesystem with
  a coarse timestamp. A hash also makes a `git pull` that brought nothing new a non-event.
- **The root, not a list of inputs.** A hand-kept list of the files Shall reads is a list that
  rots: `Layout`'s own comment records that this one said *three* names for as long as there were
  *eight*, and nothing noticed. Anything in the repo counts, so a new input surface is covered
  without a second edit.
- **Two folders are not inputs and are excluded by name**: `.git/` (a `pull` rewrites it every
  tick) and `locks/` (**generated by the sync this daemon is running** — hashing it would make
  every tick see the previous tick's writes and reconcile for ever). `locks` is read from
  `Layout` rather than spelled, and a test holds the two together.
- **A symlink is hashed as the pointer, not as what it points at.** Following it would make a
  change outside the repo a change in the repo; re-pointing one is a change to what the repo
  declares.
- **A removed file is a change.** Deleting the last profile, or the whole `adapters/` directory,
  is a change to what Shall does.

### The user's own list, in a language that is a subset of a format they know

`.shall-watchignore` in the repo: one glob per line, `#` for a comment, a trailing `/` for a
directory, `**` across directories, `*` within one. A leading `/` — or any `/` inside the
pattern — anchors it to the repo root, as `.gitignore` does; a pattern with no slash matches a
basename at any depth. **No negation, no character classes, no escapes**, and a line that is not
a pattern is **said and not honoured**: a pattern the reader does not understand is a file it will
not apply, and applying the rest while skipping that one is how an ignore list quietly stops
meaning what it says.

### It says what it reacted to

`watch: active, profiles/Work changed — reconciling.` — up to five names, then `and 12 more`. A
pull that brings forty files is one event, and an event that prints forty paths is a line nobody
reads.

## II.67 A manager that could not be asked costs its own declarations, not the plan (`#78`, V.213)

**One unreadable manager does not fail a sync.** II.7b already says a manager that could not
answer *has not said no*; this is that rule on the planner's read, where it was not implemented.

### Three answers to "is it installed", and the middle one is not the default

- **Installed and satisfying the line** — nothing to do.
- **Not installed** — schedule the install or the change.
- **Could not be asked** — **schedule nothing, and name it.**

Read as *absent*, a failed read schedules an install for every package that manager holds. Each
of those is a no-op success in the transaction's history, so one later failure rolls back across
the whole set — and the machine ends up where it started with a WAL full of successes. Read as
*installed*, a failed read silently leaves a declaration uninstalled with nothing said. So the
third answer is its own thing: a row in the same list a missing manager's declarations go in
(II.7c), under its own heading and its own advice, because the two are fixed differently —
**"install the manager" is wrong advice for a manager that is installed and having a bad
moment.**

**The count is in "declarations this run could not act on."** `not_installed` counts both kinds,
so `sync` and `watch` cannot report a clean result over declarations they never looked at.

**The removals half is unchanged, and that is deliberate.** A manager that cannot be listed is
read as *present*, so its removals stay scheduled and the removal reports its own failure. The
two halves are the same question with opposite costs: guessing "absent" schedules pointless
installs, guessing "not installed" leaves software nobody can account for. The removal side keeps
the direction that cannot delete silently.

### `[query] retries` — a number, default 0

How many times to ask a manager again after it could not answer, for the planner's reads: one
`list_installed` per manager and one `info` per declaration. **`0` is the default, and `0` means
one ask in total.**

**A knob rather than a behaviour, because the right answer is a property of the machine.** A
manager holding a lock for a moment should be asked again; a manager that structurally cannot
answer will be asked again for every declaration on every run, and `brew`, `snap` and `nixos` are
each asked **per package**, so a retry there is a real subprocess per declaration. The same count
applies to the per-manager listing, where it costs one subprocess and buys a real answer for
`is_installed`.

**It is about reads only.** A *write* that fails is a different question, and
`[sync] continue_past_transient` is already that answer.

## II.68 A catch is a verdict that reproduces, and a flake is not a verdict (`#116`, V.218)

**A mutation may only be credited as caught when the failing test fails again on an immediate
re-run.** A test that fails and then passes is not evidence about the code; it is evidence about
the host. The gate's own summary calls this the difference between a *survivor* and a *catch*,
and the difference is the whole point of the gate: a catch means somebody wrote a test, and a
flake laundered into a catch means nobody will.

**So the question is asked of the runner, not of the exit code.** `cargo mutants` reports a
mutant caught when the test command exits non-zero, which cannot tell "this test failed because
of the mutation" from "this test failed because the machine was busy". The mutation job therefore
runs the suite under a runner that **re-runs a failed test and reports it as flaky when it
passes** — a flaky run exits 0, so the mutant is **not** credited: it survives, it reaches the
survivor list, and the gap is visible to whoever reads the list.

**Both directions of the hazard are the same mechanism.** A flaky *baseline* used to print
`ERROR cargo test failed in an unmutated tree, so no mutants were tested`, which is a shard that
answers nothing; a flaky *mutant run* launders a catch. The retry answers both, because in both
cases the question is whether the failure reproduces.

**And a retry is cheap where a re-run of the suite is not.** Only the failing test is re-run, so
a genuine catch — which fails every time — pays one test's duration twice, not a second run of
three thousand.

**A laundered catch must also be visible.** The runner prints a `TRY n FAIL` line for every test
that failed an attempt, and the job keeps that output as an artifact beside the survivor list —
because a gate that is honest by accident is not a gate: the property has to be visible where a
reader will look, and the policy has to be asserted, because a policy nobody checks is a
convention.

**The runner's isolation is part of the same bargain.** One test per process means the tests
cannot contaminate each other's verdicts inside the mutation job — which is a whole family of
hazards closed here rather than one test made robust. **And it is not free**: the same 3,017
tests took 165 s under the new runner against 148 s under the old one, about 11%, and that is
the price of the property.

## II.69 A src file owns the folder its tests live in, and the tree mirrors the tree (`#120`, V.219)

**`src/a/b/c.rs` owns `tests/a/b/c/`.** The tree mirrors `src/`; the *names* inside stay
assertion-shaped, because a test file is named after the claim it makes and not after the file it
exercises. A subject that spans several src files is still one file, with one owner — the rule
constrains where a test *lives*, not what it may talk about.

**A `mod.rs` owns the folder beside it.** `src/a/b/mod.rs` owns `tests/a/b/`, and
`tests/a/b/mod.rs` is the module file that declares the files in it. **Seventeen files in this
tree are `mod.rs`**, and the rule has to say what happens to them or it is not a rule: a folder
with no `mod.rs` above it and a file with no owner are both untidy trees waiting to happen.

**A src file with no tests gets no folder.** An empty mirror is a directory that says "there is
something here" and means nothing, and the gate that checks every folder has an owner would
have to know the difference.

**Three kinds of test, and the distinction is what the test drives.** A test that spawns the
`shall` binary or drives the `Fixture` harness is an **end-to-end** test and lives in
`tests/e2e/`; a test that reads the `src/` tree and asserts a property of the *code* is a
**review** test and lives in `tests/review/`; a test that drives the library's own API belongs to
**the src file that owns the behaviour**. The three are different *kinds*, and the folder says
which kind a test is — a test that spawns the binary but is about one src file's behaviour is
still end-to-end, because the folder says how it drives and the filename says what it is about.

**A test that needs `cfg(test)` stays inline, and that is an exception with a reason.** A test
crate links the library *without* `cfg(test)`, so a test that must see a private item, or must
use a constructor that must not ship, has nowhere else to live. **The exception is a table, and
each row carries the reason it is a row** — the same shape as every other exemption table in this
repository, audited in both directions, so a row that is earned back is deleted.

**And the move widens visibility rather than rewriting the test.** A relocated test sees the
crate's public API, so a test that needed a private item needs that item to be visible — and the
repository's rule is that a `pub fn` reached only from tests is not a defect to be policed but a
cost to be paid, with the reason written down where the item is declared.

## II.70 `apply` makes exactly the declaration it names true (`C7`, V.220)

*(Owner ruling, 2026-10-27 — `C7`, extended 2026-10-30 to one verb. Supersedes the converge
half of `Q34`/V.136, and `install`/`uninstall` as separate verbs.)*

**`apply X` writes X's line and applies exactly X** — the named specs and their `@requires`
chains, or the one resource the line declares — and nothing else. **`apply X --delete`** removes
the declaration and the thing it declared, and nothing else. Neither reaps: a package the config
no longer declares is `sync`'s finding, not theirs, and a narrowed run that scheduled removals
would make `apply` the mass-removal verb.

- **One verb, two directions.** There is no `install` and no `uninstall`: they were `apply` with
  the direction hidden in the word, and the direction is what `--delete` says. A second verb for
  the same mechanism is two paths for one word.
- **A line is a line.** `apt:jq`, `absent:apt:nano`, `dir:~/scratch`, `link:~/.vimrc @target=…`,
  `service:nginx`, `firewall:22/tcp` — the grammar says which phase owns it, and that phase's own
  applier does the work. `apply` is not a package command that grew a resource arm.
- **S15's order stands.** The write comes first, so every refusal on the write lands before
  anything is applied, and Q1's withdrawal still takes back a line that can never succeed.
- **The whole-machine converge is `sync`'s, unchanged.** After `apply`, the rest of the config
  is pending — a first-class state `check drift` and `plan` already see — and `apply` says so in
  one line rather than converging it.
- **Chaining is the shell's**: `shall apply apt:jq && shall sync`. The comma keeps its one
  meaning (a backend fallback chain inside a spec) and nothing reuses it for verbs.
- **The siblings narrow with the verb.** `retarget` moves one package — apply under the new
  backend, remove the old copy — and converges that move and nothing else. `apply --absent`
  enforces the one absence it wrote. `rollback` keeps its whole-machine converge: its subject is
  the whole config, not a package, and the saved-plan executor is `execute`, not `apply`.
- **`absent:` is a package declaration.** It keeps a *name* off against a manager that could put
  it back; a resource line has no second source, so `--absent` on one is refused rather than
  written as a line nothing reads.
- **The guard applies as always.** The scoped changes still go through the sync engine under
  `GuardScope::Sync`; narrowing the plan narrows nothing the guard checks.
- **V.136's apology machinery is deleted.** A failure inside a narrowed run is about what was
  asked for, so "that failure is not about X" cannot fire and its code does not stay to prove it.

## II.71 A child given the terminal owns it; a child not given it gets none (`#132`, V.221)

*(Owner ruling, 2026-11-01 — `U72`. The counterpart every `process_group(0)` needs.)*

**Passing a child the terminal's handles is not passing it the keyboard.** Every child Shall
starts leads its own process group, so `Stopping` can signal the whole tree — and a group that is
not the terminal's **foreground** group is stopped by the kernel at its first *read* of that
terminal (`SIGTTIN`), not failed. So the two halves are one rule:

- **A child that is given the terminal becomes its foreground group for exactly as long as it
  runs**, and gives it back when it is done. That is every caller of
  `supervised::supervised_status` — `shall run`, the ephemeral `shall shell`, `$EDITOR` and
  `cargo install` — because those are the doors that exist to be typed into.
- **A child that is not given the terminal is given no terminal at all.** A mutation's child runs
  with its stdin closed. It could never read a terminal it does not own, so `inherit` was a
  handle it could only freeze on; closed, the same read is an EOF — a failure the manager reports
  in its own words, immediately, instead of a command that appears to go quiet for the idle bound
  and is then reported as one.
- **`sudo -v` is the one prompt, and the one child left in Shall's own process group.** `S88`
  puts `-n` on every escalated command, so no manager can ask; the password is read once, by a
  child that is the foreground group because it never left it. Grouping that spawn would turn the
  one prompt Shall allows itself into the same silent stop.
- **No terminal, no handover.** A terminal this process is not the foreground group of (Shall
  started with `&`), or a `tcsetpgrp` that refuses, means the child is left exactly as it was —
  never half-handover.
- **A read that arrived just before the handover is resumed, not lost.** The child is sent
  `SIGCONT` once the terminal has changed hands: a child stopped by that race restarts its read
  as the foreground group, and one that never stopped is unaffected.
- **Given back by a `Drop`,** so a caller cannot forget and a path added later inherits it.
- **Ctrl-C belongs to the child; Ctrl-Z has nowhere to go.** The foreground group is where
  `^C` lands, which is the point — the person is looking at the child. `^Z` stops the child and
  there is no job table here to resume it from, so it waits until it is signalled out; job control
  is a shell's, and inside `shall shell` it is that shell's.

## II.72 A `schedule` edit converges the schedule it named (`#130`, V.222)

*(Owner ruling, 2026-11-02 — `C8`. `C7`'s rule, applied to a resource instead of a package key.)*

**`shall schedule add X` writes X's line and provisions X; `shall schedule remove X` takes X's line
out and deprovisions X. Neither converges anything else.** The whole-machine converge is `sync`'s,
unchanged, and after either verb the rest of the config is pending — the same state `apply` leaves,
said in the same sentence.

- **One phase table.** The verb calls the same `apply_one` / `undo_statement` pair `apply` calls
  for a `schedule:` line: the schedules phase is asked about one timer, not about the machine.
  A second converge written for this verb is how the two come to disagree about a phase.
- **A line that is not this host's is named, not armed.** `when` decides which machine a
  declaration belongs to; a `schedule:` inside a condition that does not match here has nothing to
  provision and nothing to take off, and the verb says that rather than converging or failing.
- **The file is still the state.** The write comes first (S15). A `schedules` file that no longer
  parses does not block a removal — the line comes out, the machine half is skipped out loud, and
  the next `sync` reads the repaired file.
- **`schedule list` is unchanged** and asks no scheduler: it reads what this host's files declare
  (`J6`).

## II.73 A child Shall only asks is not a core (`#111`, V.223)

*(Owner ruling, 2026-11-03 — `C9`. `Y2`'s argument, applied to the other kind of wait.)*

**`spawn_parallel` bounds every fan-out whose children are managers being *asked* for an answer —
a listing, a probe, a version — and it defaults to 16, not to the core count. `max_parallel`
bounds the children Shall *tells* to change something, and still defaults to the core count.**

- **The axis is what the child does, not what it is called.** `list`, `check`, `plan`, `sbom`,
  `export` and `adopt` ask; the transaction engine, `upgrade`, `remove-orphans`' deletions, a cache
  clean and a metadata refresh tell. The first kind is a spawn and a wait; the second competes for
  a package database and a lock.
- **A read is a read wherever it happens.** `sync`'s own reads — the planner's per-spec "is it
  installed", the resolver's fallback chain, the removal guard's essential lists — read the same
  number, because they are the same kind of child. What the engine owns is its *writes*: one
  number, `max_parallel`, for every child that changes a package.
- **One future per manager, and one program at a time per database.** `pacman`, `yay` and `paru`
  are three programs over one database; `app::stale_lock::lock_key` is the one place that knows,
  and a fan-out groups by it. The budget is spent on managers that can answer at once, never on
  two futures waiting for the same listing.
- **The reporter names the budget it measured against.** `report_if_over` is handed this number,
  so a run says *"16 slot(s) for child processes and used 3 of them"* rather than the width alone,
  which is the reading `#107` had to give up. A one-wide run is still the collapse verdict's, not
  a slot reading — one defect, one sentence.
- **A `generate:` command is the user's program, not a manager.** The resolver's fan-out over
  them stays on `max_parallel`: it is not an ask, its cost is unknown, and it runs on every sync.

## II.74 A listing row is not an installation (`#135`, C10, V.224)

**A package counts as installed when the manager's own state says installed, and at no other
time.** A listing that carries a state word is read for that word: `xbps-query -l`'s `ii` alone is
installed, `uu` (registered, unpacked, configure never ran), `hr` (a removal that stopped part
way) and `??` (a state this manager does not know) are not. `dpkg`'s `${db:Status-Status}` is the
same rule one manager over, and scoop's dropped `failed`/unversioned rows are the third.

- **The vocabulary is exhaustive and written down**, as `DPKG_STATUS_WORDS` is: a state a manager
  grows tomorrow is an unreadable row, not a silent "installed".
- **A row read and dropped for its state is an answer, not a shape this file could not read.** A
  machine whose every registered package is half-installed is a real machine, and its installed
  set is empty — reporting that as unrecognised would turn "nothing usable here" into "unknown".
- **One reader per manager, however many shapes its listing has.** `xbps-query -m` prints a bare
  pkgver with no state, and every row there is installed by construction; a reader that demanded
  a state word would answer the manual listing with nothing.
- **What a crash leaves is read, not assumed.** A kill between a manager's register and its
  configure leaves a package the plan must install, and the plan gets it from this rule rather
  than from a guess about what the crash probably did.
- **The instrument asks the same question.** The container harness's witness for xbps reads `-l`
  and prints the state word itself; asking `xbps-query <pkg>` answers from the repository index,
  which says a package exists, not that it is on the machine.

## II.75 A removal that leaves the name answering is said out loud (`#136`, C11, V.225)

**Shall removes what the manager will remove, and reports what the manager left.** After a
removal succeeds, every entry in the manager's own executable directories whose name is exactly
the package's name, or the package's name followed by a dotted extension, is named with its path
and with the fact that the name still resolves on PATH. The file is not deleted.

- **The rule is name, not glob.** `pv` must not accuse `pvx.cmd`; a directory that cannot be read
  is skipped rather than turned into a warning about a file nobody can point at.
- **Only after a removal that succeeded**, and only for packages this run removed. A failed
  removal has its own report, and its leftover is still the package's.
- **The directories are the same ones the unreachable-install warning reads**
  (`app::reachable::user_bin_dirs`), so a manager whose directory is decided by the tool itself
  (`yarn global bin`, `npm prefix -g`) is answered by the tool rather than by a constant.
- **Shall deletes nothing a manager wrote.** An uninstall that finished by removing files the
  manager's database does not know about is a deletion nothing can undo or account for.

## II.76 The self-hold question is asked of the directory (`#138`, C12, V.226)

**Whether this process is already inside the lock is a fact about the directory, and it is asked
of that directory.** Every lock this process holds is recorded under its canonical path, and the
door for a write that cannot know whether its caller holds the lock (`DataLock::for_this_write`)
asks whether *the directory it is about to write under* is in that set — never whether the process
holds a lock somewhere.

- **Per directory, not per process.** A lock taken on one data directory is not a lock on
  another, and a write into a directory nothing has locked takes its own lock.
- **The recorded key is the removed key.** The canonical name a lock was recorded under is kept
  on the handle and removed on drop, so a directory renamed underneath a running command cannot
  leave the process recorded as inside a lock it has released.
- **The re-entrant write door refuses at once, by name, when the lock is this process's own.**
  The contention is visible from the owner stamp naming this process's pid; the answer says the
  lock is this process's own and points at `for_this_write`. It is an error, not a wait — the
  release it would wait for is the code that is standing there. **A direct `acquire` keeps
  waiting**, because another thread of this process may be about to release it (`watch` takes the
  run's lock that way), and refusing that wait would turn a legitimate hand-off into an error.
- **The wait is for another process, and it is unchanged.** `WAIT_SECS`, the announcement of the
  holder, and the refusal that names the live holder's stamp stay exactly as they are.
- **The held set is never the reason a release panics.** Its mutex is read ignoring poisoning:
  the drop path is where it is touched, and a panic elsewhere must not become a second panic
  while unlocking.

## II.77 A download's status is classified by its code (`#139`, C13, V.227, V.228)

**A non-success HTTP status from a download is classified from the status, not from whether it
was mentioned.** 5xx is the far end failing to serve and is transient; any other non-success
status is the request being wrong and is permanent. `429` keeps `Error::RateLimit`'s own verdict.

- **One constructor.** `github:`, `web:` and `appimage:` build this error through
  `Error::http_status`, so a status is classified once where it was received.
- **The status travels on the error**, so `retryability()` answers from the code rather than
  from a substring of a message a future caller may rewrite.
- **A note does not re-classify.** `with_note` attaches to the detail and leaves the status
  intact; the verdict survives the `while applying` line.
- **A manager's wrapper sentence is read for what it wraps.** scoop prints `URL <url> is not
  valid` inside the `catch` around its download call, naming a URL that is usually fine; a
  manager's sentence about a transfer is therefore transient evidence, and the marker lists say
  so. **The widening is bounded on both sides**: a name the manager could not find, said alone,
  stays permanent and absent, and when both facts arrive in one breath the transient one wins,
  because an absent verdict is a claim about an index the manager has just said it could not
  read.
- **A gate's per-attempt ceiling clears one contended attempt, not exactly one solo attempt.**
  A mutation shard's timeout is derived from an unmutated baseline measured alone; the shard runs
  two mutants at once, each running the whole suite, and re-runs every test a mutant broke. The
  ceiling therefore takes a lower bound, and a timeout stops reading as a hang. What this does
  **not** change is what counts as caught, or what the leg measures.
- **A failed install that Shall classed as passing is not lost coverage.** The harness counts
  such a backend toward its real-lifecycle floor and names it, exactly as it counts one a dated
  `drift` line excuses. Only a backend no classification and no register line accounts for stays
  uncounted.

## II.78 A ceiling bounds the work, a preview asks in the enforcer's order, and a release path is one relationship (C14, V.229)

**`Transaction`'s concurrency ceiling never makes the coordinator wait on itself.** The permit is
taken inside the spawned task, so the loop reaches `join_next` on the same pass it dispatches and
a finished batch is recorded when it finishes rather than when the next permit frees. The limit
itself is unchanged: a task without a permit runs no work.

- **A closed semaphore is a shutdown, and it is reported per member.** A batch that could not get
  a permit because the run is shutting down says so for every member, through the same shape a
  skipped node uses, rather than running unbounded or vanishing from the summary.
- **The arrangement is load-bearing, and its failure mode is a hang.** Asserting it is the only
  way to keep it: restored to the coordinator's side, the run deadlocks rather than failing a
  test, which is louder than an assertion and less likely to be dismissed as flake.

**The four files that decide what a user downloads agree with each other, and the agreement is
checked where every push sees it.** The build matrix, the release job's asset naming, `install.sh`
and `install.ps1` are each reasonable alone and none can see the others; the only run that would
show a disagreement is the tag push.

- **Nothing is built that is not published, and nothing is published that is not built.**
- **Every target an installer asks for is one the release publishes**, and every published target
  is reachable from a documented install line. The `-linux-gnu` rows are exempt because the
  installer's own header publishes them as an opt-in rather than a default.
- **The asset name shape is pinned once**, in both the release job and both installers, because a
  set comparison can stay equal while the URL stops resolving.
- **A local "ready to ship" must measure at least what CI does.** `release-check.sh` carries the
  release-metadata check and the decision-count check, so a local GO cannot ship a tree whose
  documented counts disagree with the register or whose release publishes an uninstallable target.

**A preview asks its questions in the enforcer's order, and leading with a later phase is the
defect.** `preview_refusals` answers what the engine would refuse without doing anything, so it
must ask what the engine asks, in the engine's order — removals before the install ceiling.

- **The order decides the name a refusal carries**, and a preview leading with the install
  question names a phase the run would never have reached; the user fixes the wrong ceiling.
- **It decides the count as well**, because every phase spends against one `Reaping` budget and a
  phase asked out of order spends out of order.
- **A tripped ceiling has a refusal naming its own setting**, so one refusal cannot stand in for
  two, and **a run inside every ceiling says nothing at all** — a guard that refuses a clean run
  blocks every sync.

## II.79 An unclosed block is refused where it opened, and a test measures the product and not the host (C15, V.230, V.231)

**A parser that refuses a body for running out names the header that opened it, and a refusal
never cites a line the file does not have.**

- **The opening origin travels with the body**, not a flag saying only that it is nested. A
  `bool` decides whether `}` ends a body; it cannot name anything to a reader.
- **The line named is the header's, not the last line's** — pointing at the end of the file sends
  the reader to a body that is fine instead of to the `{` that is not.
- **Line 0 is not an answer.** A number looks like knowledge, so a refusal citing a line the file
  does not have costs more trust than a vague sentence would.
- **A `when` whose body runs out is refused, not accepted.** Accepting it keeps every line's gate
  as written, so conditions meant to be scoped silently become global — a file that parses and a
  run that proceeds, which is the failure direction nobody sees.

**A test asserts the product, never the host.** A fixture that can only run where it was written
measures the developer's machine.

- **A fixture names a backend, a path or a program that exists on every platform the suite runs
  on**, or the rule it tests is a rule about that platform and says so.
- **A harness scores a known leftover as named, not as missing.** A manager's own uninstall that
  leaves its launcher is the manager's behaviour; what the product owes is that the removal names
  the file, and the verdict asks that question of the removal's own output.
- **A step whose failure would cost a whole leg to a rolling index is retried**, because a mirror
  caught mid-rewrite is weather and not a defect — and the arms that are meant to fail loudly keep
  failing loudly.
- **A timing budget is stated against the machine's own measured pace, not in milliseconds.** A
  fixed count of milliseconds is a statement about the host (V.233).

## II.80 A stale session stops protecting and reaps nothing (C16, V.232)

**A package an ephemeral session installed is the session's while that session runs. When the
session is gone, the protection is relaxed — the packages are not removed.**

- **Staleness is a fact about a row, not about the machine.** The question is not "is the active
  session alive" but "is the session that stamped *this* row alive", asked per row, because a
  session killed mid-flight leaves the global stamp set while its process is gone.
- **The check may relax a protection and may never authorise a deletion.** The removal a relaxed
  protection exposes is proposed by the ordinary drift rules, goes through the removal guard, is
  shown by `shall plan`, and can be refused. No pid check deletes anything by itself.
- **Unanswerable means alive.** A missing stamp, an unparseable one, or a platform whose process
  table cannot be read leaves the rows protected. The two errors are not symmetric: relax wrongly
  and the user sees it in a preview, remove wrongly and a running shell loses its software.
- **A session's pid is written before any package it installs**, under the data lock, so a stamped
  row never exists without the answer to whether its session is running.
- **A refusal or skip naming a live session names the session**, because exiting that shell is the
  action that makes the removal available and no other surface says so.

## II.81 A document a script reads carries the action, not only the situation (C18, V.234)

**Every row a machine-readable document reports about work it did not do carries what to do about
it, as its own field.**

- **`reason` says what happened; `advice` says what to do.** They are separate fields because a
  consumer that logs the situation and acts on the fix needs both, and one sentence cannot be both.
- **The advice is derived from the kind, never stored per row.** The terminal's heading, the
  terminal's advice sentence and the document's advice field all come from one source, so they
  cannot drift into telling a script and a person different things.
- **A script never has to parse English.** An enumeration that identifies a situation is not an
  answer to "what should I do"; a consumer that must map the enum itself, or scrape the reason
  sentence, is reading prose that was never promised to be stable.

## II.82 A value a sandbox document interpolates is escaped by a function the suite can run (C19, V.235)

**Every user-derived value pasted into a generated policy document is escaped, and the escaper is
reachable from a test on any host.**

- **A path is user input, and a path is where a quote can be.** The macOS profile is a Scheme
  program; a mount path containing `"` or `\` closes the string literal it sits in and everything
  after it is read as policy. A directory named `x") (allow default) ("` grants everything.
- **The escaper lives at module scope, outside every `cfg`.** An escaper nested inside a
  `#[cfg(target_os = "windows")]` function is invisible to every test on every other host, so the
  part of the sandbox that protects the document is the part the suite cannot exercise.
- **Escaping is not dropping.** The hostile text survives as data inside the literal. An escaper
  that removed it would be silently discarding a user's path, which is a worse failure than the one
  it prevents.

## II.83 A fast verification tier says what it skipped, and a release surface is checked before the tag (C20, V.236)

**A verification command between a compile check and a release gate reports three numbers — passed,
failed and skipped — and every skip names its reason.**

- **A silent skip is indistinguishable from a pass in a log nobody reads closely.** The number of
  checks that *ran* is a claim about the tree; the number that did not is a claim about the run,
  and a summary reporting only the first cannot tell a clean tier from an empty one.
- **The release/install surface is compared with itself in the fast tier, not only on the nightly.**
  A drift between `ci.yml`'s matrix, its release job, `install.sh` and `install.ps1` found on the
  nightly is found after the tag.
- **A tier that exercises nothing is not a pass.** When the named module set matches no tests, the
  command says so rather than exiting zero with a green banner.

## II.84 Panic sites are counted, classified, and the count may only go down (C21, V.237)

**Every `unwrap`/`expect`/`panic!` in `src/` is classified by whether it is inline test code, the
production count is bounded, and a raise is a written decision rather than a side effect.**

- **A triage starts with a list.** A grep cannot separate a poisoned-lock `expect` from a refutable
  assumption on a user's config, and the difference is the whole question. The inventory prints
  file and line so a reader judges each one.
- **A ceiling, not a target.** Every site above the floor was read and is one of: a `Lazy<Regex>` on
  a literal pattern, a poisoned lock, or an invariant the types do not express. A new one means a
  new assumption nobody was asked about, and raising the ceiling in the same change is how the
  decision gets written down.
- **A classification that excludes nothing is broken.** The test asserts the excluded total is the
  larger number, which can only be true while the `cfg(test)` cutoff does something.

## II.85 A check whose name claims an effect is followed by a look for that effect (C22, V.238)

**An `ok` whose description names what a command *printed* is followed, on the next check, by an
assertion on what it printed — and the witness names the same subject.**

- **The mutation instrument runs the whole harness against a do-nothing `shall`.** A check that
  passes under a `shall` which installs nothing, removes nothing and rebuilds nothing is measuring
  the image, not the product. About fifty checks in the command surface had this shape and were
  satisfied by a command that printed nothing at all.
- **A pattern is read off a real backend's output, per command.** `search`, `info`, `why` and `lock`
  answer differently on `apt`, `dnf`, `pacman`, `apk`, `xbps` and `emerge`; a pattern that holds for
  one and not another reddens the matrix for being wrong about the image.
- **Some effects are not printed.** `activate` writes a file and says nothing, so its witness is
  that file's content. A command with no printed evidence and no effect is not a check, it is a
  smoke test wearing a name that claims more.
- **The bare share may only shrink.** Three survivors are allowed, each asserting an effect the exit
  status does not carry; a fourth is a question, and the count is bounded relative to the section.

## II.86 A fall-through ledger is readable only when its measurement can be taken (C23, V.239)

**The suite can be asked which tests leave a command unanswered, without any test opting in, and
the answer separates a probe from a query.**

- **`SHALL_AUDIT_UNSTUBBED=1` reports; it never fails.** The conversion is incremental and a global
  deny would redden a quarter of the suite for having no opinion. Audit mode exists so the number
  is measurable at all, at `Drop`, once per mock, ahead of every early return — an arm placed after
  one is hidden exactly by the tests it measures.
- **A probe is not a query.** `command -v X` falls through by design: `check_command` answers `true`
  so an unopinionated test does not report every backend unavailable. `sudo -n timeshift --list`
  falls through because a test asserted against an empty string it never wrote. Only the second is
  a defect, and the ledger has to be able to say which is which.
- **The fixture seeds what the tests assume.** Every probed manager name is seeded once, which
  states the assumption rather than changing a verdict — and because it changes what the ledger
  holds, the measurement is retaken afterwards rather than assumed.

## II.87 A record nobody reads is cut, and a citation is what keeps one (C24, V.240)

**A dated session, grade or audit essay stays only while a living document cites it.**

- **`Y21`'s economics, one family further on.** A record organised by session is for a reader who
  has sessions; an agent does not. `Y21` cut `docs/archive/`, `docs/spec/proposals/`,
  `history.md` and `INEFFICIENCIES.md` on that reasoning and missed the dated essays, which are the
  same kind of file.
- **A citation is a reader being sent somewhere.** Twenty-three of twenty-six were cited only by
  each other, which is a chain of readers sending each other to nothing. The three cited from
  `docs/spec/decisions.md`, `docs/spec/bugs.md` or a review test stay.
- **Deletion is recoverable and says so.** The essays are in git; the note that removes them names
  the commit and the command, so a record is cut from the tree and not from history.

## II.88 A schedule runs Shall with its arguments, and a `run` that names the program is refused (owner ruling, 2026-11-10, `#158`, V.241)

**`run =` is the argument list the OS scheduler hands to the Shall binary.** A `run` whose first
word *is* the program — `shall`, `shall.exe`, or a path ending in either — is refused where the
line is read, naming the file and line and the spelling that works.

- **The same place and the same argument as `cron`.** A bad expression is refused at parse time so
  it names the file and line rather than surfacing when the scheduler runs it (`II.16`), and a
  command that can never run is the identical failure one option over. It sits beside
  `never_unattended` (`K13`), which is the other rule about what a `run` may say.
- **It is the word, not the line.** `shall-notify` and `notify-shall` are other programs, and a
  quoted path with a space in it is one word because the quote is what the scheduler would see.
- **No provisioner has to know.** systemd renders `ExecStart=<binary> <run>`, launchd the
  `ProgramArguments` array and Task Scheduler `/TR <run>`, so all three prepend the program; a rule
  enforced in the model is enforced for all three at once.
- **Any other program is refused the same way (`#329`).** `run = systemctl start x` hands
  `systemctl start x` to Shall as though it were one of its own arguments, and that fails on every
  firing exactly as a doubled `Shall` would. The first word has to be a subcommand, a `[verbs]` or
  `[command_aliases]` name, or a flag; the refusal gives the spelling that works,
  `run = run -- systemctl start x`.

## II.89 A schedule the files stopped declaring is taken off the machine (owner ruling, 2026-11-10, `#158`, V.242)

**`sync` asks the scheduler what it holds, and removes the ones Shall wrote that no `schedule:`
line names any more.** Every other arm of the schedules phase starts from a line and asks the
machine about it; a unit whose line is gone is invisible to all of them.

- **Only what Shall wrote.** The provisioner lists by its own prefix — `shall-` on systemd,
  `com.shall.` on launchd, `Shall_` on Task Scheduler — so a task a person registered by hand is
  never a candidate, however similar its name looks.
- **A scheduler that could not be asked contributes nothing.** An unreadable listing is not an
  empty one, or a converge would walk away from units it simply could not see — the rule
  `Reading::Unreadable` already states for one declaration, asked of the whole set.
- **The removal asks the guard.** A schedule that starts a service is not a smaller removal than
  a package: the keys go through `enforce_extras`, and the removal happens only if the token
  authorises the whole set.
- **Said out loud, at the level a change is said at.** `warn!` when it happens and `would_warn!`
  in a preview, the pair `extras.rs` uses for the same kind of change — a real removal reported
  below the default log level is the defect `#153` was.

## II.90 A concurrent question carries its subject, and a plan installs what it judged missing (owner ruling, 2026-11-11, `#151`, V.243)

**The answer to a question asked about a declaration travels with that declaration.** A fan-out
over a set of subjects may answer in any order; it may not leave the answers in an order the
caller has to reconstruct, and no caller may pair a collected answer with a second, separate walk
of the same set.

- **The subject is in the value, not in the index.** `(spec, verdict)` rather than `Verdict` and a
  `zip` against a re-iteration — the second form is correct only when the stream's completion
  order and the map's iteration order agree, which is a coincidence on any machine whose manager
  is slower for some names than others.
- **What a plan installs is exactly what it judged absent.** A plan that schedules an installed
  package and leaves an absent one alone has asked about each declaration and then acted on
  another's answer; `sync` then reports success over a machine it has not converged, which is the
  failure `check` exists to name (`II.31`) arriving through the front door.
- **Ordered where order is meaning, unordered where it is not.** `buffered`/`FuturesOrdered` where
  the stream's order is the answer (`ask_the_chain`), and a carried subject where it is not: this
  rule is about pairing, not about which combinator to prefer.
- **A failure in the harness names the names.** A count of planned changes cannot distinguish a
  plan that lost the missing packages from one that kept them and whose install did nothing, so
  the crash section prints the plan's package names beside its counts (`II.85`).

## II.91 A bare declaration is installed only as far as `[declare] install` allows (owner ruling, 2026-11-11, `#94`, V.244)

**`ask` (the default), `always` and `never` are the three answers to one question: may a bare name in a
manifest put a package on this machine?** The question is asked on the sync/apply path, immediately
before execution, and never by a read-only command.

- **Three readings, because a flag can only say one of them.** `--yes` answers "do it without asking";
  nothing a command line can carry means "and do not even do it". A machine that mirrors another
  machine's intent and a CI image that installs whatever it names are both ordinary, and they need
  opposite answers to the same prompt.
- **`never` outranks `--yes`.** The flag answers a question; `never` says there is no question to
  answer. A run that passed `--yes` to skip the prompt still gets nothing installed, and is told
  which setting declined it and how to change it — the refusal names a fact a person wrote months
  ago and will not remember.
- **A decline leaves the declaration in the file and the package owed.** `II.16` is untouched —
  Shall appends whole lines and never rewrites a person's manifest — so the count of what the machine
  still owes includes what a policy declined. What that does to the exit code is `II.92`, not this
  rule: the declaration is owed, and a run doing what its owner configured is not a failure.
- **The vocabulary is closed.** A word that is not one of the three is refused at the file with the
  three that work, rather than falling back to `ask`: a typo that silently restores the prompt reads
  as the setting not working at all.
- **Every reconcile reads the policy, including the one that cannot ask.** `watch` is `sync` with
  nobody watching, so it is the command that most needs the answer its owner wrote down; a run that
  cannot put a question to a person still honours an answer already given (`#164`, V.246).

## II.92 A decline by policy is a warning and exit 0; a decline by a person is a failure (owner ruling, 2026-08-02, `#161`, V.245)

**When a run installs nothing because the configuration says not to, the run succeeded.** `sync` on
a machine whose `[declare] install = "never"` covers the only pending declaration does what its owner
configured it to do, and reports it at exit **0**.

- **It is a warning, not silence.** The line is printed on every such run, at the same volume as
  before, prefixed `WARNING:` and naming the setting: a package that never arrives is exactly what a
  log reader has to be able to find. Only the *classification* changed, never the fact.
- **The count is unchanged and the attribution decides the exit code.** A policy-declined
  declaration is counted as owed (`II.91`) and subtracted again by name from the failure count, so
  `Reconciled` distinguishes "did not arrive" from "did not arrive because this machine is
  configured not to install it".
- **A decline answered by a person is still exit 1.** A run that asked and was told no was asked to
  do something and did not do it, which is the same failure a manager that could not be reached is.
  The distinction is the source of the answer, not the size of the shortfall.
- **Gating is not weakened, because it never depended on this.** `check` and `plan` report the same
  missing declaration and exit 2 (`U21`); a job that must fail on drift gates on those, not on
  `sync`'s exit code.
- **A configuration's answer is never inferred from a flag.** `--yes` does not turn a policy decline
  into a failure or a success — it answers the prompt and nothing else (`II.91`).

## II.93 An invariant is a promise the files make and `check` measures against the tool's own listing (owner ruling, 2026-11-11, `#74`, V.247)

**`invariant:NAME @path=…,backed-by=ADAPTER:TARGET,max-age=N…` declares that a copy of a path
exists somewhere else** — a library, a photo archive, a keyring backup. It is the one declaration in
this grammar that **no sync can converge**: a copy exists because something took one, so there is no
phase, no placement, no ledger row, and nothing to undo.

- **`check durability` is where it is answered, and the exit code is 2 when it is not kept.**
  `U21`'s rule, unchanged: a read-only command that looked and found work. `shall check` prints one
  more line in its summary, and a machine that declares no invariant gets `ok` with `0`, not silence.
- **The answer comes from the backup tool's own listing, never from a receipt Shall wrote.** A
  receipt would report the copy it made and would report it just as confidently on the machine whose
  repository password expired three weeks ago. `check` runs the adapter row's `list` argv and reads
  the newest moment in the answer. A `~` in `@path` is expanded through the same account helper
  `link:` uses before the tool is asked — a backup tool cannot read a shell's shorthand.
- **Three failures, never merged.** A copy older than `@max-age`, no copy at all in the target, and
  **nothing on this machine could answer** — no such adapter, the tool is not installed, the tool
  refused, or its output could not be read. The last is reported with its reason and is never a
  pass: a promise nothing checked is the only outcome this section must never print as green.
- **`@max-age` is required, and takes `d`, `h` or `m`.** An invariant with no deadline is satisfied
  by a copy of anything from any year. A unit the grammar does not know is refused where the line is
  written, naming the three it does.
- **The adapter is a row in `backup_adapters.toml`**, through the same mechanism every adapter table
  uses (`K17`): `detect`, the `list` argv with `{path}` and `{target}`, and the field of its JSON
  answer that carries the time. A `@backed-by` naming a row this machine does not have is reported
  by name beside the ones it does — never silently skipped.
- **A row must be able to say *which paths a copy covers*, and that is why the built-in set is
  one.** `restic` is shipped because `restic snapshots --json --path P` answers exactly the
  question. `borg`'s listing names archives and times and never which paths an archive holds, and
  `timeshift` excludes `/home` unless it was configured otherwise — a row for either would turn "a
  copy exists" into a guess about a repository nobody looked inside.
- **`sync` never acts on it, and `watch` does not either.** A 3am `restic backup` is a decision, and
  an unreachable repository would redden every sync on the machine — the cry-wolf `II.92` removed.
  The promise rides along in `DesiredState::invariants` and is deliberately outside
  `total_declarations`: a line `sync` cannot apply must not sit in `sync`'s own numerator.

## II.94 An export refuses what it cannot represent, a line may opt out, and `--best-effort` is the only road to a partial script (owner ruling, 2026-11-13, `#66`, `#67`, V.248)

**`shall export` turns declarations or a live scan into a standalone script in one of three
formats.** The formats are not equally expressive — a NixOS module cannot write a `gsettings` key,
and a shell script cannot express "this package's version is pinned by the manager" everywhere — so
the verb owes a reader an honest answer about what it left out. Three rules, and they are one
mechanism:

- **Unrepresentable by default is a refusal, and no script is printed.** Every line the format
  cannot carry is named, in the file and at the line it came from, and the exit is **2** (`U21`).
  A script that silently covers 80% of a machine reads as "this reproduces my machine" while it
  does not, which is `#151`'s shape one verb over: a true statement taken as a stronger one.
- **`@export=no` on a line is the opt-out, and it is the file's business, not the flag's.** Any
  statement that carries options takes it, in the closed vocabulary `yes`/`no`; anything else is
  refused at the line naming both words. An opted-out line is **still a live declaration** —
  `sync` applies it, `check` reports on it — it is simply not something the export must be able to
  say. This is what makes a Nix export possible on a NixOS machine: the one key a NixOS module
  cannot hold is marked once, where it lives, instead of being worked around in the exporter.
- **`--best-effort` is the only way to a partial script**, and it says so twice. Every omission
  becomes a warning on stderr *and* a comment in the script at the point it would have gone, so a
  reader who greps the artifact sees the hole. The file is still written and the exit is still
  **2**: "I made it, and it is not complete" is one answer and it must not be mistaken for the
  other. An export that exits 0 has covered everything.
- **An opted-out line is never an omission.** It is not counted, not warned about and not a
  failure in either mode — the distinction between "the format cannot say this" and "I do not want
  this exported" is the whole reason the option exists, and a run that conflated them would make
  the opt-out useless.

**Shipped 2026-11-13 — the bash artifact from the declarations.** `--from-declaration --format
bash` writes `bootstrap.sh` (or into `--out`). One mechanism below this rule closes it:

- **The commands are the run's own.** `Installable::planned_installs` is the same builder
  `install` runs through, read instead of run; the artifact cannot disagree with the tool about
  an argv (`#151`, `#162`). An export never touches the machine, and never runs an install to
  describe one.
- **Every declared package is exported, not only the ones missing here** — the artifact is for a
  fresh machine, where none are installed; a script built from this machine's differences would
  print nothing where it matters. Backends are ordered as a sync orders them (foundation first,
  then priority).
- **Resource lines are not exported yet.** `link:`, `service:`, `setting:`, `shim:`,
  `schedule:` and `repo:` are refused — a path Shall knows how to act on but has not yet given an
  exit, in the sense of this rule: refused by default, `@export=no` to say the machine doesn't
  need one here, `--best-effort` to get what packages will give.
- **Secrets are refused, not worked around.** A `link: @decrypt`/`@identity` and an `exec:`/
  `dotfiles:` line carry ciphertext and plaintext that live in the config and keyring, not in a
  file other people run.

**Shipped 2026-11-13 — the same artifact from a scan (`#66`).** `--from-scan --format bash` asks
the discovery `shall adopt` uses and renders it through the identical argv builder, so the two
sources cannot disagree about how a package is installed. A scan reports the machine, never the
declaration files; a scan that finds nothing `adopt` would claim writes nothing and exits 2,
because an empty script reads as "nothing to reproduce" when the truth is "nothing was found".

**Shipped 2026-12-18 — the Ansible and Nix script formats (`#167`, `C37`).** Route 2 of `#167`:
the `Step` stays `Command`, and `Format::Ansible` / `Format::Nix` project the same guarded,
origin-carrying shell step sequence as `playbook.yml` (one `ansible.builtin.shell` task per step,
`executable: /bin/bash`) and `bootstrap.nix` (a `pkgs.writeShellScript` expression). These are
command sequences, not idiomatic Ansible modules or a NixOS module; the native `export --format
nix` manifest stays the NixOS module and is chosen when no source flag is given. The refusal rule
above applies to all three script formats alike.

## II.95 `adopt` offers a config path only when it is a symlink into version control (owner request, `#59`, V.249)

**`shall adopt` puts a person's existing dotfiles under management**, so a machine configured by
`stow`, chezmoi or a shell script for years does not have to be re-declared from memory. The
evidence is one specific thing, and everything else in `$HOME` is not it:

- **A candidate is a symlink whose target is inside a git working tree.** `.git` is looked for by
  walking up from the canonical target — a directory in a plain clone, a file in a worktree or
  submodule — and the roots scanned are `$HOME` (one level), `~/.config`, `~/.local/share` and
  `~/.ssh`, two levels deep, never descending into a link. `~/.cache`, `~/.local/share/Trash` and a
  plugin manager's own tree are state, not declarations, and are skipped by name.
- **A plain file in `$HOME` is an application's output, not a decision.** So is a file's age, its
  size and its being edited recently. Nothing but the link is evidence, because everything else is
  what every program on the machine writes on its own.
- **A link whose target is inside `$HOME` is a rearrangement, not a dotfile.** `~/.config/x ->
  ~/.local/state/x` points at nothing a second machine could reproduce.
- **A broken link declares nothing.** Its target is gone, so the line would name a file nobody has,
  and `sync` would refuse it by name on the next run.
- **A path this config already speaks for is not offered again** — neither a destination a `link:`
  line owns, nor anything under a `dotfiles:` tree, nor a line `adopt` itself wrote last time
  (`II.9`: the manifest is overwritten, so its own links must be re-emitted and not treated as
  somebody else's declaration).
- **The line is `link:` with a `~` target and an absolute source**, so it is readable on another
  machine, and it is spelled by the grammar's own round trip rather than by a second `format!`.
- **A bare `adopt` takes links; naming a backend on the command line does not.** Naming is how a
  person says which manager this run is about, and a link belongs to no manager.
- **No interactive selection.** The manifest is the selection: a link you do not want is a line you
  delete, exactly as with an adopted package.

Shipped 2026-11-13 — `src/app/dotfiles.rs` (the scan), `Discovery::links` and
`Adopter::discover_links` (the offer), `AdoptedOutside` (what already speaks for a path), and the
manifest's `Files you link into a repository` section. Measured on a host with one such link:
`adopt` wrote `link:/…/repo/app/app.conf@target=~/.config/app/app.conf`, `check config` read it back
green, and `sync` recognised the link as already in place.

## II.96 An advisory drift job records the number it measures, and nothing ratchets it (C32, V.250)

**The newest-Rust job answers one number — how many lints current stable adds — and writes it beside
the version that produced it. Nothing on the board is gated on that number.**

- **Paid when the pin moves, not on a calendar.** There is no per-release triage item. The job is
  `continue-on-error`, so it blocks no merge; between pin bumps its obligation is to report, not to
  schedule. A dated backlog entry the owner never opens is maintenance that protects nothing.
- **The report is the same command as the gate**, one `--message-format` apart, so the count cannot
  describe a different run from the one that failed.
- **The number is written even when the job fails**, because a failing run is exactly when the count
  matters.
- **`|| true` on the write, and no ratchet.** A report that reds a job is a gate wearing the wrong
  name; and a ceiling on a report nobody reads adds a second file to keep in step with the first.

## II.97 An export carries a declared removal as a removal, and a backend that cannot say is a named hole (#67, V.251)

**A spec's `present` flag decides which sentence the artifact writes, and neither sentence may be
silence.**

- **`present: true` is an install; `present: false` is a removal.** They are two different
  commands in two different places in the script, not one filtered list. The removal comes **after**
  the installs: a bootstrap installs what the declaration wants and then takes away what it does
  not, so a failed install leaves the package present rather than the machine with neither.
- **A backend that cannot name its removal argv is a hole, not a skip.** `planned_removals`
  answers `None` for a manager with no uninstall verb, and `None` becomes an `Omission` naming the
  `absent:` line — never an empty list. A quiet drop here describes a machine that still has the
  package.
- **One argv builder per direction.** `remove_commands` builds the removal line and both `remove`
  and the exporter run through it, so the artifact and the tool cannot split a batch at different
  points. This is `planned_installs`'s rule on the other side, and it is why the export needed a
  trait seam rather than a second description of "how apt removes a package".

## II.98 The schedule sweep removes what this run wrote, and names what it leaves (owner ruling, 2026-11-18, `#182`, V.252)

**One config's sync may not retire another config's schedules.** The command line each held task
would fire is read back and classified (`schedule_origin`):

- **A recorded root that is not this run's root is `AnotherConfig`** — never removed, and named
  with its reason on every sync, because a sweep that silently skips is a sweep nobody can trust
  to have looked. A root with no flag means the declaring run used that root's OS default, so a
  task that forgot a flag is only ours if this run used that default too.
- **A task with no roots at all is judged by its binary.** Every task registered before
  `c7dd0b67` has exactly one surviving token of its author: the binary in its argv. `Ours` only
  when that binary is this binary — `#158` must keep working for upgraders — and `ForeignBinary`
  (never removed) when it is not.
- **A task whose line cannot be read falls back to the store's own word.** systemd's unit file
  and launchd's plist with Shall's prefix in them certify authorship; Task Scheduler, which has
  no file and answered nothing, does not.
- **The Windows `/TR` carries the roots flags too.** `#192` wrote them into the systemd and
  launchd renderers and into the Windows *spec comparison* but not into the `/Create` line
  itself, so a non-default-root Windows task re-registered on every sync and never recorded
  which config declared it. The declaring run must be readable wherever a firing task is stored.

## II.99 `adopt` offers everything the machine can name, and every narrowing is a flag the person passes (owner ruling, 2026-11-20, `#60`–`#65`, V.253)

**`adopt` is an input, and its job is a complete declaration.** It reads the machine and writes the
file, so its default is the widest honest answer for each resource it can see — packages, services,
firewall rules, repositories, schedules, shell managers, settings — and **the manifest is the
selection**: a line you delete is a thing Shall stops managing, and a line you keep is a thing it
will recreate on the next machine.

**No narrowing by guesswork.** Services arrive whether this machine starts them at boot or merely
has them running; repositories arrive whether the distro shipped them or a person added them;
schedules arrive whether the user or root registered them. The reading behind the old conservative
default — that a running service is not evidence of a choice — is true and is not a reason to omit
it: the cost of a noisy manifest is paid once, by the person adopting, and the cost of a missing
line is paid every time the machine is rebuilt and nobody can see what never came back.

**Every limit is a named flag.** `--enabled-only` (services: the ones this machine starts on its
own) exists today; each resource adds its own narrowing flag as it is built — `--user-added` for
repositories, `--user` for schedules, `--inbound` for firewall rules, `--schema` for settings — and
none of them is the default. A limit that cannot be spelled is a policy hidden in the default,
which is what this rule exists to end.

**Three things are still refused, and none of them is a limit.** A shape no line can hold is
**refused by name** with the reason (`C41`: a one-shot timer, an `EventTrigger`); a store that
cannot be read is reported **as unreadable, not as empty**; and a name the grammar admits but the
validator refuses is held back with its validator's own sentence. Refusing what cannot be expressed
is honesty about the format. Refusing what merely looks unchosen is the bug this rule removes.

## II.100 A gate lives where every path reaches it (owner rulings, 2026-12-07, `#239`–`#241`, `#246`, `#256`, `C51`, `C52`, V.255, V.256)

**What `sync` refuses, every other path that acts, rehearses or advises acting reads from the same
place.** `Objections` is the one producer: the `[guard]`'s desired-state rules, and every
`@owner=`/`@user=` no account on this machine answers to. The one composer
(`full_changes_of`) returns it beside the changes and never raises it, so each command says what
an objection means to it:

| Command | On an objection |
|---|---|
| `sync`, `plan`, `execute`, `apply` | refuse before anything is written (exit 3 for a `[guard]` rule) |
| `activate`, `deactivate` | write `active`, then converge through `sync` itself, gates included |
| `apply --dry-run` | print the whole preview, then say the real run will be refused, and exit as it would |
| `check`, `check drift`, `status` | report the refusal in the drift row and send the user to the declaration or the rule, not to `sync` |
| `bundle` | ship no plan, because there is none `sync` would carry out |

**SEC3 asks about the destination, not the verb.** A `link:` whose target lands outside the
account's home is asked about by `sync`, `execute` and `apply <line>` alike, before the line is
written; `--yes` (or `execute <plan> --yes`) is the consent, and a shell with nobody to answer is
refused with the command that consents. The listing and the question go to stderr, beside the
prompt, so a `--json` document on stdout stays whole.

**Nobody is there to answer an unattended run** (`C52`, `#256`). `watch` without `-y` reports the
lines and leaves them unplaced, and the rest of the tick converges, as `N7` has it do with a
revert it cannot make safely. A held line is still declared, so the teardown does not undo it.
`[link] unattended_outside_home = "refuse"` (default `"skip"`) fails the whole tick instead,
naming the setting and `shall -y watch`. There is no value that places: saying yes is `-y` on the
command that runs.

**`active` is written only when what it names resolves** (`#258`). `activate`, `activate -a` and
a `deactivate` that changes the file all resolve the new body offline first, and on failure leave
`active` as it was. A `deactivate` that removes a broken name is not stopped by the breakage, so a
broken `active` can always be mended.

**A value no machine can satisfy is refused when the line is read.** `@mode` is up to four octal
digits and `@sha256` is 64 hex digits, so both are judged by the grammar. An account depends on
the machine, so it is judged by `Objections` instead.

**`@version` is judged in two layers** (`C61`, `#273`, V.262). The grammar holds every manager to the
shape they share: one word, not starting with `-`, and an operator (`>=`, `<=`, `==`, `!=`, `~=`,
`>`, `<`, `=`, `~`, `^`) followed by a number (`v1` counts), so `>=next` is refused and `next` is
not. Which tags and ranges a manager accepts is the manager's, and the user states it per manager
in `[guard] version_patterns`; a version a pattern refuses is an objection, raised before anything
in the run changes. Shall ships no patterns of its own.

## II.101 Only Shall's own writes are replaced, and there is one home (owner rulings, 2026-12-07, `#228`, `#231`, `C53`, `C54`, V.257, V.258)

**A change Shall did not make is kept, never destroyed** (`C53`, `#228`). When a managed
target differs from both the declaration and Shall's own last write, the change moves to the
next `<target>.shall-backup.<n>`, the declared version is placed, and `plan` and `sync` name the
kept file. Removing the line does the same before restoring the original. `.shall-backup` holds
only what was there before Shall.

**Home is `$HOME` when it is set and absolute, the passwd entry otherwise** (`C54`, `#231`). That
is `core::account::home()`, the only definition, used by `~` in targets and by `$home` in
content alike. Another account's home comes from its passwd entry.

## II.102 The preview can skip a task, not change its manager (owner ruling, 2026-12-07, `#255`, `C62`, V.263)

The interactive preview before a `sync` lists the plan and lets the user leave tasks out. It does
not offer to install a package through a different manager: that is a change to the declaration,
and `shall teleport` is the command that makes it, so the file and the machine stay in step.

## II.103 A command that changes the machine and no file leaves a record in the history (owner ruling, 2026-12-07, `#188`, `C35`, V.264)

`heal` is the command that changes the machine without changing the file: it removes a wedged
manager's lock and finishes or undoes operations a killed run left behind. When the config root is
a git repository with at least one commit, every `heal` that did either writes a commit there,
`shall heal: N repairs`, with one line per repair. A preview and a `heal` that changed nothing
write none.

The commit carries no file, so a manifest edit the user has not synced stays uncommitted. It is
built from HEAD's own tree rather than with `git commit`, because `git commit` takes the index and
Shall's auto-commit adds the whole working tree first; either would file an unsynced manifest edit
under a commit titled for a repair. The same record is written by a `sync` that heals on its way
through, since the sync's own commit appears only when a manifest changed. The history browser
shows such a commit by its body, which is where the repairs are.

## II.104 The file is the declaration, and input and output meet only there (`#166`, `P9`, `C75`, V.265)

**The file is the declarations a person wrote**: modules, profiles, `active`, `priority`, `vars`,
`schedules`, adapters and `preferences.toml`. Generated records (`locks/`, the registry, journal,
snapshots and receipts) are output's records, not the file. Output may write those records and
commit them (`C47`), but never a declaration; input writes declarations and never the machine; a
compound verb is input followed by output. The named exceptions are `heal` (with its history
record, `C35`), ephemeral `try`/`shell`/`run`, and the history/snapshot/rollback/bisect family.
The command-by-command classification is `docs/AUDIT-2026-11-17-command-classification.md` and
its gate `tests/review/every_command_is_classified_in_the_audit_tests.rs`; the directory layout
stays vertical (`verbs/`, `app/`, `model/`, `backends/`) and the boundary is held by review,
that audit table and the boundary tests rather than a directory move.

## II.105 A command the shell could not find may be declared by an opted-in handler (`#124`, `C45`, V.266)

`[declare] on_miss` is off unless written. Off, `shall on-miss <name>` writes nothing, runs no
manager and fails, and `shall hooks shell-init` prints no command-not-found handler because
defining one replaces the distribution's own. On, `shall hooks shell-init bash|zsh|fish` adds
`command_not_found_handle`, `command_not_found_handler` or `fish_command_not_found`, which calls
`shall on-miss -- "$1"` and, when that succeeds and the command now resolves, runs it with its
arguments. The shell runs the command, not Shall, so the writer lock is not held across it.

`on-miss` is `apply` with the name as a bare declaration, composed not copied: the line lands in
`modules/imperative.txt`, the manager is the first in `priority` that has a package of that name,
the questions are `apply`'s (under `install = "ask"`, the bare-declaration question and the plan),
and `install = "never"` declares nothing. A miss that does not end in an install takes its own
line, module wiring and bare-name lock entry back. A program already on PATH is refused and
pointed at `adopt`; present-but-undeclared recording on every command is not a feature
(`unmanaged`/`adopt` cover it deliberately). A program name whose package is differently named
is mapped by the read-only provider query each manager really has (`apt-file`, `dnf provides`,
`pacman -F`, `brew which-formula`) written as argv data in its definition, never by a guessed
name: candidates are shown, `apply`'s confirmation is still required, several different package
names are refused rather than chosen between, and a manager with no such query says so.

## II.106 The search-index workflow ships as a checked composition, not a new noun (`#73`, `C79`, V.267)

`examples/modules/search.txt`, `examples/modules/recoll.conf.tmpl`, `examples/profiles/Search.txt`
and `examples/schedules` are the recoll workflow end to end: a bare `recoll` package, a templated
`link:` rendering `~/.config/recoll/recoll.conf` from the machine's home, and the periodic and
boot `schedule:` timers that run `shall run -- recollindex` under `recoll`'s own indexer. No
`search:` statement is added; the four nouns compose to the workflow and teardown follows each
line. `tests/e2e/the_search_index_example_is_a_composition_tests.rs` and
`tests/review/every_example_is_checked_tests.rs` parse the files, render the template with a test
home and build both schedules, so the composition cannot rot. `check` verifies the declared
pieces (package, rendered config link, timers) through ordinary drift; index-file age itself is
not yet a `check` promise because no freshness declaration exists.


## II.107 A manager or channel that could not be read keeps its previous manifest lines and warns (`#505`, `C84`, V.268)

A manager that could not be listed has said nothing, not "it has none". During `adopt`, a manager
whose listing failed (`services::manual_listings`: `list_manual`, or an enabled-only listing that
could not be asked) or a channel that could not be read (repositories, settings, the firewall,
schedules) is recorded as unanswered, and the previous manifest's lines belonging to it are
carried over verbatim into the rewritten manifest rather than treated as vanished. The run warns,
naming the manager or channel. `--dry-run` reports the unanswered manager or channel too. The
manifest is still overwritten whole; the carried lines keep the declaration equal to the file the
run could not re-answer. `export --from-scan` treats an unanswered manager or channel as making
the scan partial and says so: the artifact is refused or marked with that hole like any other
line the format cannot carry. `II.9`'s "the machine as it is now" does not read an unread manager
as an empty one.

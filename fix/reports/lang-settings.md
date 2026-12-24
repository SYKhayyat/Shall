# Lens: settings and overrides

Scope: every place behaviour is configured — `preferences.toml`, adapter TOML
(`adapters/*.toml`), per-line `@options`, the `priority` file, and CLI flags.
Read-only review; every claim cites the tree as it stands at `509f3b24`.

## What is already good and must be kept

- **One file for behaviour, one file for location.** `settings.rs:16` (`ONLY_KEY = "config_root"`)
  and `settings.rs:88-100` refuse any other key in `shall.settings.toml` by name and point at
  `preferences.toml`. The reasoning (`settings.rs:4-9`) is right: a key inside the repo cannot
  say where the repo is.
- **Unknown keys are refused, not shrugged at.** `Config` is `#[serde(deny_unknown_fields)]`
  (`declaration.rs:753`), every sub-table too (`sync.rs:14`, `declaration.rs:653,695,753`), and
  `parse_hint` (`declaration.rs:1716-1741`) distinguishes unknown-field / bad-value /
  duplicate-key instead of giving one advice for all three.
- **Per-line options are a closed vocabulary, checked at parse time.**
  `PACKAGE_OPTION_KEYS` + `validate_options` (`validate.rs:683-733`, `validate.rs:1043-1070`)
  refuse a key nobody reads; `is_package_option_key` (`validate.rs:735`) is the single predicate
  the lexer and validator share. `@lease=2h` cannot come back.
- **Two spellings of a splice mistake are caught**, not just the one that happened to be typed:
  `spliced_option` (`options.rs:293-345`).
- **Every refusal is one home.** `[guard]` holds protection, ceilings and rules together
  (`declaration.rs:66-160`); the refusals name the key that clears them, e.g.
  `guard.rs:445,455,467` ("`[guard] unprotected_packages`"). One override name, spelled the
  same in seven places.
- **Some things are deliberately NOT keys.** `[link] unattended_outside_home` has no `place`
  value (`declaration.rs:735-738`), `allow_mass_removal` / `allow_mass_install` /
  `replace_existing` are `#[serde(skip)]` (`declaration.rs:829-840`) so a repo cannot carry a
  permanent "delete anything" switch. That is the right side of the safe-by-default ruling.
- **Closed vocabularies are refused at load**, not at use: `[adopt]` policies
  (`declaration.rs:712-724`), `[sync] continue_past` kinds (`sync.rs:169-176`),
  `[declare] install`'s three words (`decisions.md` C26).
- **`--config <path>` must exist** (`declaration.rs:1660-1672`), instead of silently running on
  defaults. This is the single best error message in the file.

---

## Findings, ranked by impact

### 1. A CLI flag can only turn a setting ON, never OFF

**Problem.** `merge_cli_overrides` ORs every boolean into the file's value
(`declaration.rs:1811-1820`: `self.dry_run |= cli.dry_run`, same for `yes`, `verbose`), and
`--quiet` is applied the same one-way way (`main.rs:1356-1358`). So a file that says
`dry_run = true` (or `verbose = true`, or `[guard] pinned_only = true`) cannot be overridden for
one run by any flag. There is no `--no-dry-run`, `--no-verbose`, `--no-yes`.

**Example.**
```toml
# preferences.toml
dry_run = true
```
```console
$ shall --dry-run sync      # fine
$ shall sync                # still a dry run; no way to say "actually do it"
```
The mirror case is `verbose = true` in the file and `-q` on the command line: the two are
separate keys (`declaration.rs:893` and `897`), so the run is both verbose and quiet and no error says
so.

**Proposed design.** Every boolean that has a file key gets a tri-state on the command line
(`--dry-run` / `--no-dry-run`, `--verbose` / `--no-verbose`), merged as `cli.unwrap_or(file)`.
`verbose` and `quiet` become one `--output` enum (`quiet|normal|verbose`) stored under one key,
so "which wins" cannot be a question.

**What it costs.** Every `Config` boolean field needs `Option<bool>` at merge time or a
`TriState`; the shell completion and help text grow a `--no-*` for each. Roughly a day of
mechanical work, no behaviour removed.

**Ruling conflict.** None. `decisions.md` C26 rules that `[declare] install = "never"` outranks
`--yes`; a `--no-*` flag is the same idea in the other direction and does not touch that.

---

### 2. `[sync] continue_past_transient` and `[sync] continue_past` are two keys for one decision, and one is silently dead

**Problem.** `sync.rs:40` (`continue_past_transient: bool`) and `sync.rs:63`
(`continue_past: Option<Vec<ContinueKind>>`) answer the same question. The doc says so openly
(`sync.rs:56-61`: *"Set it and the boolean is not read at all; that is the one place in this
file where two keys are allowed to mean the same thing"*). This breaks one-spelling-per-concept
and is exactly the "silently ignored key" the lens asks about: a user who writes
`continue_past = ["transient"]` and later flips `continue_past_transient = false` sees no change
and no message.

**Example.**
```toml
[sync]
continue_past_transient = false   # ignored — no warning
continue_past = ["transient", "exhausted"]
```

**Proposed design.** Delete `continue_past_transient`. `continue_past` keeps a default of
`["transient", "exhausted"]` (which is what the boolean means today), `permanent` stays available
and off. If a config still has the old key, `deny_unknown_fields` names it and the hint says
"write `continue_past = [...]`" — the no-legacy rule already allows that break.

**What it costs.** One line deleted from `SyncSettings`, one arm deleted from
`continue_kinds()`, the example file and `CONFIG_TEMPLATE` updated. Every config that wrote the
boolean stops loading until edited — acceptable under the no-legacy ruling, and the error names
the replacement.

**Ruling conflict.** None; `decisions.md` has no ruling on this key.

---

### 3. `[backend_settings]` is the one table whose unknown keys are silently ignored

**Problem.** `backend_settings: HashMap<String, HashMap<String, String>>`
(`declaration.rs:1094`) is free-form. `resolve_settings` (`generic/config.rs:159-197`) refuses a
*missing* placeholder (`{setting.env}`) but says nothing about a key nobody reads. Every other
table in `preferences.toml` is `deny_unknown_fields`; this one turns the whole file's promise
("Shall refuses a setting it would otherwise silently ignore", `declaration.rs:1724-1727`) off
for one block.

**Example.**
```toml
[backend_settings.npm]
regsitry = "https://registry.example"   # typo: ignored, default registry used
[backend_settings.nmp]                  # whole block ignored, npm defaults used
scope = "user"
```
Both parse, both do nothing, both exit 0. `[backend_settings.flatpak]` is the exception that
proves it — `flatpak.rs:84-110` validates its own keys by hand, because the table gives it no
help.

**Proposed design.** Each backend declares the keys it reads (one `const KEYS: &[&str]` beside
its capability row, or reuse `capability::SCOPED_OPTIONS`), and load checks every written block
against that list: unknown backend → refused and named; unknown key → refused with the list of
keys that backend takes, the same sentence shape as `validate.rs:641-646`.

**What it costs.** A key list per backend (about 12 backends have settings today), and a
validation pass after `validate_safety_settings`. Adapter-defined backends read their keys from
`{setting.KEY}` in their own argv templates, so those are discovered rather than declared.

**Ruling conflict.** None.

---

### 4. `--keep-going` and `[sync] continue_past*` are two names for near-identical behaviour, with opposite powers

**Problem.** `keep_going_this_run` is `#[serde(skip)]` (`declaration.rs:1216-1227`) with the
argument that a machine-wide "downgrade every failure to a warning" is a destructive default
nobody typed. Yet `[sync] continue_past_transient` is that same machine-wide key with a file
form (`sync.rs:17-36`), on by default. The two are defended at length and neither's doc admits
the other exists. A user who wants "keep going" finds two answers and has to read 60 lines of
prose to learn that one of them exits non-zero and the other does not.

**Example.**
```console
$ shall --keep-going sync         # per run, all failures
```
```toml
[sync]
continue_past = ["transient", "exhausted", "unplaceable"]  # machine-wide, 3 of 4 kinds
```
Both make a *sibling* of a failed declaration get attempted. The names share no word.

**Proposed design.** One concept, one word. Keep the file key (`continue_past`, from finding 2)
and make the flag its per-run override: `--continue-past transient,exhausted` or
`--continue-past none|all`. Delete `--keep-going` or keep it as an alias in `command_aliases`
form, not a second flag.

**What it costs.** One flag renamed in help, docs and scripts; no behaviour removed, since
`--keep-going` today can be expressed as `--continue-past all`.

**Ruling conflict.** The doc comment at `declaration.rs:1218-1226` is a design argument, not a
`decisions.md` ruling.

---

### 5. Three shortcut maps with three names, and one of them cannot be revoked

**Problem.** `aliases` (`declaration.rs:756`), `command_aliases` (`declaration.rs:762`) and
`verbs` (`declaration.rs:771`) are three maps that all answer "let me name a thing". The code
says what each is, the file does not: a person who writes

```toml
[aliases]
up = "upgrade --all"     # silently a backend rename, not a command shortcut
```
gets an entry in the backend alias table (`declaration.rs:756`, `HashMap<String,String>`) that
never fires because no backend is named `up`. Nothing refuses it — `aliases` is free-form like
`backend_settings`, and an alias whose target is not a backend is never checked.

**Proposed design.** One `[shortcuts]` table with a typed shape, or at minimum validate that each
`aliases` target names a known backend at load (the way `verbs` refuses a step that is not a
built-in, `declaration.rs:766-770`; and `src/app/vocab.rs:31` only adds alias names to the
vocab, never checks a target is a backend). An alias that can never fire is the same defect as an
option nobody reads.

**What it costs.** A check at load plus a renamed table if the rename is taken; existing configs
with `[aliases]` need a one-line edit, which the no-legacy rule permits.

**Ruling conflict.** None.

---

### 6. Nothing tells the user which of the five places a setting belongs in

**Problem.** Behaviour is configured in (a) `preferences.toml`, (b) `shall.settings.toml`
(`config_root` only), (c) `priority` (backend order, `when` blocks), (d) `adapters/*.toml`
(backends, settings stores, bootstrap), (e) per-line `@options`, (f) CLI flags. That division is
defensible, but the only map is a comment inside `CONFIG_TEMPLATE` (`setup.rs:445-468`) — seen
only by a user who ran `config init` and reads the top of the file. There is no `shall config
where <thing>` and no rule in the docs that says "per-host → `when` block", "per-backend →
`backend_settings`", "per-package → `@options`".

**Example a user would get wrong.**
```toml
# preferences.toml
[priority]            # refused (unknown field) — good
apt = 1               # also refused, and the hint points at the priority file — good
[apt]                 # ...
max_removals = 20     # WRONG: belongs under [guard]; refused, and the refusal is toml's
```
The last one is the shape that matters: the toml error says "unknown field `max_removals`", not
"`max_removals` lives in `[guard]`".

**Proposed design.** A `shall config where <key>` (or fold into `shall config show`) that answers
"this key is in `[guard]`, this one is per-line `@version=`", plus a one-line pointer in
`parse_hint` when the key exists elsewhere at a different nesting level. The index in
`CONFIG_TEMPLATE` is already 70% of the data — lift it out of the comment into a table the code
reads, so the index and the struct cannot drift apart.

**What it costs.** One lookup table that must be kept beside `Config`; a test asserting each
index entry names a real field (a cheap check, same shape as
`tests/unit/test_codebase_map.py`).

**Ruling conflict.** None.

---

### 7. A refusal whose only override is a flag with a different name from the setting

**Problem.** `[guard]` ceilings are set in the file (`max_removals`, `max_extra_removals`,
`max_total_changes`, `declaration.rs:99,121,146`) and cleared for a run by
`--allow-mass-removal`. `[guard] max_installs` is cleared by `--allow-mass-install`
(`declaration.rs:1101`). Two ceilings, two flags, one word ("mass removal") covering four
different guard members (`max_removals`, `max_extra_removals`, `max_port_closures`,
`max_total_changes`, plus protection-class refusal). Someone who has set `max_total_changes = 60`
and hits it does not know which flag clears it from the name.

**Example.**
```toml
[guard]
max_total_changes = 60     # "authorises sixty"; the refusal names --allow-mass-removal, not this key
```

**Proposed design.** Either one flag `--allow-over-ceiling <kind>` naming the guard member, or
keep the two flags and make every refusal message print the *setting* name beside the flag (the
way `guard.rs:445` already does for `unprotected_packages`).

**What it costs.** Message text in `guard.rs` only, if the second option is taken.

**Ruling conflict.** None.

---

### 8. `[lock]` has three ways to say what is frozen, and only one of them is a kind list

**Problem.** `freeze` (`declaration.rs:490`), `except` (`declaration.rs:497`) and `versions`
(`declaration.rs:503`) plus `replay` (`declaration.rs:513`) work on the same "what does a bare
lock freeze" question. `except` is the negation of `freeze`, documented as preferable to listing
eight of nine kinds (`examples/preferences.toml:209-211`) — a user asking "is a kind frozen"
must evaluate `freeze − except`, then check `versions` for the managers, then `replay` for
whether sync uses the pins. That's three questions to answer one thing, and the CLI has its own
spelling on top (`shall lock <kind>`, `freeze = ["everything"]`).

**Proposed design.** One expression: `freeze = { kinds = [...], except = [...], versions = ["*"] }`
and derive "is X frozen" in one place (the config already does this for `continue_kinds` in
`sync.rs:130-146`, which is the right pattern — one accessor per question).

**What it costs.** Table shape change in one place plus the examples; no behaviour change.

**Ruling conflict.** None.

---

### 9. `priority` — the one config file that is not TOML

**Problem.** Behaviour is configured in TOML everywhere except the `priority` file, an ad-hoc
line language (`when host == server-01` / `apt` / `end`), and its `when` blocks are the *only*
place a host condition can appear. Per-host packages live in modules with `when` (a different
syntax, in a different file, in the same language family — see `examples/preferences.toml:245-252`
which has to *explain* this). So the file that says "which backends this host uses" is not
parsed by the grammar the rest of the repo's conditional blocks use, and a `when` mistake there
is caught by a different validator.

**Example.**
```text
when host == server-01
apt
end
```
vs the module form
```text
when host == server-01
apt curl
end
```
Same word, same idea, two files, two parsers. That is the "is it predictable which of these a
thing belongs in" question answered "no".

**Proposed design.** Either make the `when` block one construct shared by the priority file and
modules (one parser, one error), or state the ruling clearly in `decisions.md` and in
`shall config where` (finding 6). It must not stay implicit.

**What it costs.** A shared `when` parser; nothing else changes if the current spellings are
kept.

**Ruling conflict.** `decisions.md` II.6 rules the priority file's existence. It does not rule its
syntax, so a shared block does not conflict.

---

### 10. `[adopt] managers` and `[adopt.manager]` differ by one letter, and by type

**Problem.** `managers` is a string policy (`declaration.rs:697`) and `manager` is a map keyed by
manager name (`declaration.rs:701`). One letter apart, one is the default for every manager, one
is the per-manager override. Nothing refuses
```toml
[adopt]
manager = "checkout"          # a string where the map is expected — toml says "invalid type", fine
```
but the reverse — a user who writes `managers = { rustup = "package:cargo" }` — is refused by
type, and the error will not say "you meant `[adopt.manager]`".

**Proposed design.** `[adopt] default = "checkout"` and `[adopt.per_manager]`, or `[adopt] managers`
kept but the per-manager map folded into it as an inline table. One letter apart is a typo magnet.

**What it costs.** One rename in the struct and the example; existing configs fail loudly and
name the new key.

**Ruling conflict.** None.

---

### 11. `[nixos]` is the only table that refuses keys at a later time than load

**Problem.** `config.nixos.validate(path)?` (`declaration.rs:1700`) is a separate pass. Every
other table is checked by serde at load. That works, but it means the `[nixos]` errors are shaped
differently from the rest — and a user reading "why did this key fail" gets two error shapes for
one file.

**Example.**
```toml
[nixos]
flake = "desktop"        # allowed
host = "desktop"         # refused by the second pass, not by serde
```

**Proposed design.** Fold the validation into `Deserialize` via `try_from`, or into the same
`parse_hint` pass, so every key in the file fails the same way.

**What it costs.** Move one function; no behaviour change.

**Ruling conflict.** None.

---

### 12. `@export=no` is the one per-line option with a closed two-word vocabulary — and no refusal names the alternative

**Problem.** `validate_export` (`validate.rs:652-670`) refuses anything but `yes`/`no`. Good. But
an unknown option key (`validate.rs:1062-1075`) prints the full `PACKAGE_OPTION_KEYS` list, while
an unknown `@export=` value prints a 2-line hint. Both are fine, but the *unknown option* hint
is 30 keys long (validate.rs:683-733) and will wrap a terminal. Not a correctness bug; a
usability one for a language whose whole promise is "one spelling per concept".

**Proposed design.** A no-argument form: an invalid option key prints the key families and "…and
N more — see `shall options`", with a command that lists the table with examples.

**What it costs.** One read-only command and a shorter hint.

**Ruling conflict.** None.

---

## Short version, ranked

| # | Finding | Impact |
| --- | --- | --- |
| 1 | `|=` merge — CLI can only turn a boolean on | highest: a guard/behaviour key with no way out |
| 2 | `continue_past_transient` is silently dead beside `continue_past` | high: silent-ignore |
| 3 | `[backend_settings]` free-form — unknown backend/key silently ignored | high: silent-ignore |
| 4 | `--keep-going` and `continue_past` are the same concept with two names | high: one concept, two spellings |
| 5 | `aliases` entries are never checked | medium |
| 6 | No way to find where a setting belongs | medium |
| 7 | Guard ceilings vs `--allow-mass-*` names | medium |
| 8 | `[lock] freeze/except/versions` | medium |
| 9 | `priority` has its own `when` syntax | medium |
| 10 | `adopt.managers` vs `adopt.manager` | low |
| 11 | `[nixos]` validates in a second pass | low |
| 12 | Long option-list hint | low |

## What I checked, and what I did not

Verified by reading: `src/config/declaration.rs` (whole `Config`, `CliOverrides`,
`merge_cli_overrides`, `parse_hint`, `from_named_file`), `src/config/sync.rs`,
`src/config/settings.rs`, `src/config/grammar/options.rs`,
`src/config/grammar/statement/validate.rs`, `src/backends/generic/config.rs`,
`src/main.rs:1295-1360`, `examples/preferences.toml`, `src/verbs/setup.rs` template.

Not checked: the adapter TOML loaders under `src/backends/*.toml` (only their example block in
`preferences.toml`), the `when` parser for the priority file, and `docs/spec/plan.md` — findings
6, 9 and 10 rest on the doc comments and example file, not on the parsers themselves. No
command was run, no file was edited.

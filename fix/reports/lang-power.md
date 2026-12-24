# Shall configuration language — expressive power review

Read-only review. I read the code, the spec and the decision register; I ran no build and no
command that changes the machine, and I edited nothing in the Shall repository.

Lens: **expressive power**. What the language can and cannot say, what it forbids, what a user
would guess but be wrong about, and which powers would be a mistake to add.

Every code citation is `file:line`. I report the code's actual behaviour, not only the docs;
where the docs disagree with the code I say so.

---

## 1. The twenty-five setups, and where each one lands

These are real shapes, not toy cases. "Works" means I could write it with today's grammar;
"awkward" means it works only by duplicating lines or by a workaround; "impossible" means no
configuration can say it.

| # | Setup | Verdict | Where it breaks |
|---|---|---|---|
| 1 | One repo, three Linux hosts, different package sets | Works | `when host`, `when` in `priority`/`active`, `vars` |
| 2 | One repo shared by Linux, macOS and Windows | Awkward | `when` in `active`/`priority` takes one predicate and refuses nesting (`src/config/grammar/gated.rs:164-169`); a client that needs `os == linux` **and** `arch == x86_64` must duplicate the whole block or split files. OR across two keys (e.g. `os == linux or os == macos`) has no spelling (`src/config/parser.rs:156-185`) |
| 3 | Different pin per host (`apt:jq@version=…`) | Works | `@version=$jqver` with a `vars` entry (`src/model/resolve.rs:695-699`); or `when` arms |
| 4 | Base module, one host adds `@hold` to a package | Works | additive merge of option keys (`src/model/conflict.rs:45-70`) |
| 5 | Base module pins `@version=1.6`, one host needs `1.7` | Awkward | two active declarations with different values are a hard error (`src/model/conflict.rs:47-58`); the only ways are `when` arms around the whole line or a variable in the base |
| 6 | Behaviour differs per host (generators on the build box only; different `[nixos] config_dir`; different guard ceilings; different `vars` provider) | **Impossible** | `preferences.toml` is a flat TOML struct with `deny_unknown_fields`, no `when` (`src/config/declaration.rs:650-653`, `:1681`); the only external settings file holds one key (`src/config/settings.rs:16-19`) |
| 7 | Team-shared base plus a personal overlay of variables | **Impossible** | exactly one `vars` provider is active (`src/model/vars_provider.rs:68-116`); `vars.d/` is ignored (`src/model/vars_provider.rs:45-47`) |
| 8 | Several accounts on one machine, each with own links, dirs, settings | Awkward | `use user:NAME {}` works for six kinds (`src/config/grammar/statement/validate.rs:311-318`), but there is no loop: every account is a hand-written block |
| 9 | Same module twice with different arguments (two web roots, two users, two ports) | **Impossible, silently wrong** | the first reach wins; the second argument set is discarded with no error (`src/model/profiles.rs:61-70`, `src/model/resolve.rs:553-559`) |
| 10 | Install the packages named by a list variable (`tools = [jq, rg, fd]`) | **Impossible** | list values can only be tested with `when x in $list`; no iteration construct exists anywhere in the grammar (KEYWORDS, `src/config/grammar/statement/mod.rs:767-896`) |
| 11 | Per-distro package name (build-essential vs gcc) | Works, verbose | `when family` arms duplicating the line |
| 12 | Take one package out of a module for a profile | Works | `use base` + `-vim`; subtraction always wins (`src/model/resolve.rs:826-835`) |
| 13 | Reusable "base minus X" that several profiles share | Awkward | modules cannot use `exclude`/`-` (`src/model/modules.rs:14-26`); only profiles can compose, and profiles cannot take parameters (`src/config/grammar/statement/parse.rs:315-331`) |
| 14 | A link/service that exists for two weeks then goes | **Impossible** | `@expires` is a package-only option key (`src/config/grammar/statement/validate.rs:683-705`); `LINK_OPTION_KEYS` has no date (`:183-185`) |
| 15 | A file or service another tool owns must NOT exist | **Impossible** | `absent:` only accepts `backend:name` (`src/config/grammar/statement/parse.rs:79-97`); no negative form exists for any other kind |
| 16 | A templated config file that uses a `vars` value or module parameter | **Impossible** | Tera context carries only OS/ARCH/HOSTNAME/FAMILY/USER/HOME and `aliases` (`src/backends/link.rs:712-736`); `$var` is not passed there |
| 17 | Secret into a web config through `link:` | Works | `@decrypt` or `${secret:name}` in a link source/content (`src/backends/link.rs:743-750`, `:799`) |
| 18 | Secret into a `setting:` value or `exec:` argument | **Impossible** | the `${secret:…}` pre-pass exists only on the link/nixos path (`src/backends/link.rs:743-750`, `src/backends/nixos.rs:121`) |
| 19 | Custom manager whose binary path differs per host | **Impossible** | adapter rows can only be filtered by `os` (`src/backends/onboarder.rs:459-461`); no host/var predicate |
| 20 | `link:` then `service:` ordering | Works | dependents are applied in declaration order (`src/app/apply/dependents.rs:25-31`) |
| 21 | A step that must run before packages, or wait on one link | **Impossible** | phase order is fixed (`src/config/grammar/statement/mod.rs:626-660`); `@requires` only connects packages (`src/app/sync/planner.rs:632-670`), `@after` only counts moved packages (`src/config/grammar/exec.rs:34-36`) |
| 22 | Cron time / schedule user computed from a variable | **Impossible** | `expand_vars` skips every `Schedule` field (`src/model/resolve.rs:727-734`) |
| 23 | Per-host backend priority | Works (one predicate) | `priority` supports `when` but nesting is refused (`src/config/grammar/gated.rs:164-169`) |
| 24 | Two active profiles that use one module with different parameters | **Silently wrong** | first reach wins (`src/model/resolve.rs:553-559`); the wrong binding is not an error |
| 25 | Passing a list or a host fact through a module parameter | **Impossible** | parameters are single unsplit strings (`src/config/grammar/statement/parse.rs:339-366`); a `$var` argument is stored as literal text so a `when $p …` inside the module sees the string `"$role"`, not its value (`src/model/modules.rs:238-256`) |

The pattern is clear: **conditions are the strongest part of the language; composition and
iteration are the weakest.**

---

## 2. Findings, ranked by impact

Each finding: the problem, a concrete config that would fail, a proposed design, what it costs,
and whether it conflicts with an existing ruling.

### 1. `when` has no boolean algebra, and `active`/`priority` cannot even nest

**Problem.** `eval_when` recognises exactly one comparison, or one membership test
(`src/config/parser.rs:156-185`). There is no `and`, `or`, `not`, parentheses, or `else`.
Modules and profiles can condense to AND by nesting `when` blocks
(`src/config/grammar/mod.rs:313-324`), but `active` and `priority` refuse a nested `when`
outright (`src/config/grammar/gated.rs:164-169`), and no file can express OR across two different
keys or NOT on a non-scalar. A user who wrote `when os == linux and family == debian {` gets
"invalid `when` predicate"; a user who wrote `when not $denied` gets the same.

**Example (cannot be written).**
```
# cannot be said: priority on arm64 Linux only
when os == linux and arch == aarch64 {
  cargo
}
# cannot be said: run unless CI (two-key) without duplicating the body
when os == windows or host == builder {
  github:owner/tool
}
```
The current shape forces the whole body to be copied into two `when` blocks; if the two blocks
both match the same host, a declaration they share with different values becomes a conflict
error instead of a union.

**Proposed design.** Extend the existing predicate grammar (one parser) with `and`, `or`,
`not`, parentheses, and make `active`/`priority` accept nested blocks like modules do. Add an
optional `else { }` arm to a `when` chain so the common "one value, default the rest" case is
written once rather than as two complementary guards.

**Cost/breaks.** Only the predicate parser and the line-level gate reader change; files that do
not use the operators are unaffected. `else` adds a block keyword. Error hints must keep naming
the allowed keys.

**Ruling conflict.** W3 ("no truthiness", `docs/spec/decisions.md:3220`) stands; no ruling
forbids boolean operators. Q16 lists `else` as a **foreign** keyword deliberately refused
(`src/config/grammar/statement/mod.rs:878-895`), so making `else` real reverses that half of
Q16 and needs an owner note.

### 2. No setting can differ by host in a shared repository

**Problem.** `preferences.toml` is one flat serde struct with `deny_unknown_fields`
(`src/config/declaration.rs:650-653`, parsed at `:1681`) and the one file outside the repo is
restricted to `config_root` by a parser (`src/config/settings.rs:16-19`). There is no `when`, no
host-keyed file, and no overlay. A repository shared across machines cannot say that one host
allows generators, has a lower guard ceiling, uses a flake NixOS layout, or selects a different
`vars` provider (`src/model/vars_provider.rs:68-116`). Worse, a repo that has both `vars` and
`vars.py` cannot choose per host at all: `[vars] source` is one global value.

**Example (cannot be written).**
```toml
# preferences.toml — no way to say "on the build server only"
allow_generators = true            # would turn it on on every machine
[vars]
source = "vars.py"                 # one answer for the whole fleet
```
A build host cannot have a generator while the laptop stays gated if both share the repo.

**Proposed design.** Add a machine-local overlay read beside the repo preferences (e.g.
`preferences.local.toml` in the data dir, or `<config_root>/preferences.<host>.toml`), applied
key by key over the committed file, with an explicit "machine-local, never committed" rule; and
allow `when`-gated fragments in the committed file for the keys whose value is a predicate
(`allow_generators`, `vars.source`, `nixos`, ceilings). Everything a person types remains the
override; the default stays safe.

**Cost/breaks.** A new file and a precedence chain to explain in `shall path --explain`; guard
keys become more configurable than one committed file, so the guard's own message must name
which file set the ceiling. The `deny_unknown_fields` guarantee is preserved by validating both
files with the same type.

**Ruling conflict.** K11 (`docs/spec/decisions.md` index, "settings file holds only the repo
path") is a deliberate parser-enforced limit on the **outside** file; an overlay inside the repo
or data directory would need that ruling revisited.

### 3. A module is single-instance, and a second use with different arguments is silently ignored

**Problem.** `ProfileLoader::reach` keeps the first reach and discards a later argument list
(`src/model/profiles.rs:61-70`); the top-level resolver does the same
(`src/model/resolve.rs:553-559`). There is no `for` or list expansion in the grammar. So a module
that stands for a pattern ("a web root", "a user", "a service instance") can be used **once**.
If it is used twice, the second parameter set is dropped with no diagnostic, and the plan shows a
plausible but wrong expansion.

**Example (silently wrong).**
```
# module webapp: param port; param root
profiles/Site:
use webapp(port=8080, root=/srv/a)
use webapp(port=8081, root=/srv/b)
```
8192 is never created; the second `use` is discarded at `src/model/profiles.rs:67-68`.

**Proposed design.** Two health fixes, one informed by the other: (a) a repeated `use` with a
different argument set is an **error** naming both call sites, never a silent first-win; (b) give
a module instance an identity (module + argument tuple) so two distinct instances both expand.
As the only repetition construct, an explicit `for name in $list { … }` over a list variable
(cf. finding 1) would cover users, ports, and sites without a general-purpose language.

**Cost/breaks.** Module identity currently keys everything downstream: set-math keys, scope
attribution, `upgrade --module`, the modules cache. That is the real cost and needs a planned
change, not a patch. The error-only half (a) is cheap and can ship alone.

**Ruling conflict.** None. U32 (`docs/spec/decisions.md:1198-1228`) granted module parameters
but did not rule that a module is single-use; II.4's set-math keying is a consequence, not a
contradiction.

### 4. Variables cannot be composed, and the ruling register contradicts the code

**Problem.** Exactly one provider is active (`src/model/vars_provider.rs:68-116`), several
provider files are a loud error rather than a merge, and `vars.d/` is ignored
(`src/model/vars_provider.rs:45-47`). There is no include inside a provider file. A shared base
of variables (submodule or team file) and a personal or per-host addition cannot be expressed.
And the code resolves variables in dependency order with cycle reports
(`src/model/vars.rs` `resolve_value`/`interpolate_all`), while the register still says
"Variables do not reference variables — RULED: no" (W10, `docs/spec/decisions.md:1852`). The
spec's II.6b says the opposite. Neither the user nor the next implementer can tell which is
authoritative.

**Example (cannot be written).**
```
# team.vars — wanted, not possible
role = desktop
# local.vars — wanted, not possible
extra = $role-heavy        # supported inside one file today, but cannot be layered
```

**Proposed design.** Define an ordered, explicit composition: a list in `preferences.toml`
(`vars.sources = ["vars.team", "vars"]`, later wins), or `include` lines in the `vars` file, with
the same "one name, one winning definition or a contradiction" rules. Record W10's real status
in `docs/spec/decisions.md` (reopened by the implementation or reverted in the code); one of the
two must move.

**Cost/breaks.** Multiple providers need readable provenance in `shall vars`/`why` (which file
won); the ledger must hash every executing provider, not one.

**Ruling conflict.** W6 ("one `vars` file — RULED single, `vars.d` ignored",
`docs/spec/decisions.md:2905`) would be reversed or amended by the owner. W10's contradiction is
itself a defect to resolve.

### 5. Interpolation is present in some values and absent in others, with three syntaxes

**Problem.** The `$name` pass runs over most resource names and all their option values, but:
- **not** over a package selector (`src/model/resolve.rs:695-699` expands only options, so
  `apt:$pkg` is not possible);
- **not** over a `schedule:` at all (`src/model/resolve.rs:727-734`), so `@cron=$backup_cron` and
  `@user=$owner` stay literal;
- **not** into the Tera context for `@template=true` files (`src/backends/link.rs:712-736`), so
  a template cannot read a `vars` value or a module parameter, only the six facts and aliases;
- a module parameter passed as `use m(user=$role)` becomes the literal string `"$role"` inside
  the module's `when` evaluation (`src/model/modules.rs:238-256` then `bind_params` at 291).

Meanwhile there are three unrelated substitution languages in one file: `$name` (Shall) in
values, `{{ … }}` (Tera) in `@template` sources, and `${secret:name}` (pre-processed)
(`src/backends/link.rs:743-750`, `:799`). A user naturally writes `$role` in a template and gets
literal text; the error, if any, comes from Tera, not from Shall's hint.

**Example (all wrong today).**
```
apt:$pkg                                  # `$pkg` becomes part of the package name / error
schedule:nightly@cron=$cron,run=sync      # "$cron" is not a cron expression
# in modules/template.tmpl rendered by @template=true
role = {{ $role }}                         # Tera error: $role unknown
```

**Proposed design.** One substitution model and one moment: `$name` resolves in **every string
a declaration reads** (selector, name, every option value, `@template` context, schedule fields
other than `run`, where `$` stays the shell's). Pass the resolved `vars` and the current
parameter scope into the Tera context. Document the three syntaxes on one page with a Why line
per one, and make the Tera context missing-variable error name the `vars` file, not Tera.

**Cost/breaks.** A package name that legitimately contains `$` (Windows share names, some
formulas with `$` already handled by `$$` in `declarable_line`, `src/config/grammar/mod.rs:62-70`)
needs the existing `$$` escape and an error pointing at it. Expanding schedule fields requires a
rule for `run` (keep `$` shell data). Template expansion adds one context construction.

**Ruling conflict.** W9 (`docs/spec/decisions.md:1827-1837`) was reopened **only** for value
positions by `#69`; widening to names and schedule fields is a new ruling. Fact fallback in
values (V.206) is a precedent in favour.

### 6. `absent:` and exclusive ownership exist only for packages (and, per the separate f-excl task, the firewall)

**Problem.** `absent:` requires a package backend:name (`src/config/grammar/statement/parse.rs:79-97`)
and is refused in profiles (`src/model/profiles.rs:164-173`). No line can say "this service must
not be enabled by someone else", "no file at `~/.config/foo`", or "remove the scheduled task
another tool created". `sync` is deliberately additive and only removes what Shall's extras
ledger says it placed; the only exclusive verb, `purge-undeclared`, today deletes packages only
(`src/verbs/cleanup.rs:343-353`). Every resource kind other than `firewall:` (where the
f-excl task adds `@exclusive`) has no exclusive semantics at all. A user who writes
`absent:service:cups` gets "does not name a backend"; a user who expects `sync` to mean "only
these services are enabled" is wrong.

**Example (cannot be written).**
```
absent:service:cups          # parse error: no backend
absent:link:~/.config/foo    # no such statement; only `link:` creates owned files
```
And on a machine where another tool enabled the unit, deleting the line from the config does
nothing, because Shall did not place it.

**Proposed design.** Extend `absent:` to the typed prefixes that are safe to remove: adopt the
same spelling `absent:service:NAME`, `absent:schedule:NAME`, `absent:setting:SCHEMA/KEY`,
`absent:firewall:22/tcp`, `absent:dir:PATH`. Route them through the existing guard, extras
ledger, preview, and confirmation; leave `absent:link:` for a file Shall does not own only if
the owner wants a general destructive eraser. Give each kind an explicit `@exclusive=true`
equivalent or a `purge-undeclared --kind` only after a ruling, because "exclusive services" is a
machine-breaking default.

**Cost/breaks.** `absent:` must become a first-class resource statement in the resolver, the
planner and the guard; the removal ceilings and protected lists must see exact-prefix lines;
`purge-undeclared` needs to cover non-package channels (the f-excl task covers firewall only).

**Ruling conflict.** II.11/N1 says `sync` is additive and "no backend gets its own exclusive
mode" (`docs/spec/target-state.md:2050-2062`, `docs/spec/decisions.md:2422`); the f-excl task
already records one exception for `firewall: @exclusive=true`. Any wider exclusive mode needs
that ruling amended. V.7 explicitly allows `absent:` to reach outside what Shall manages because
you named it, which supports the typed extension.

### 7. Dates are package-only

**Problem.** `@expires` and `@until` live only in `PACKAGE_OPTION_KEYS`
(`src/config/grammar/statement/validate.rs:683-705`); every other kind's key table lacks them
(link at `:183-185`, schedule at `:190-200`). The dated-line rule ("while counting it beats an
undated line; when it lapses it stops counting", `src/model/dated.rs:5-50`) is written only for
packages. A temporary `link:`, `service:`, `setting:`, `firewall:` rule, or `exec:` cannot be
dated, so people delete it by hand at the wrong time or leave it for ever.

**Example (cannot be written).**
```
link:./config/staging.conf@target=~/.config/app/mode
# wanted: @expires=2026-12-31T00:00 — refused as "not an option on link:"
service:staging-api@status=running
# wanted: @expires=2026-12-31T00:00
```

**Proposed design.** Make `expires`/`until` universal options on every stated kind that carries
options (they are already single-valued keys, `SINGLE_VALUE_OPTION_KEYS`), with the same
`dated.rs` classification; a lapsed resource line stops counting and its teardown goes through
the extras ledger and the guard like any removed line. `until` on non-`absent:` typed lines
can mirror packages: absent now, present after.

**Cost/breaks.** The planner must date resources (not just packages) and the removal preview
must show a teardown at the date; `@until` on a typed line creates the resource later, which is
a second timing path.

**Ruling conflict.** None in the register; II.2's dated rule is written for "lines" in general
(`docs/spec/target-state.md:1050-1060`), so extending it aligns the code with the wider wording.

### 8. A second declaration can add an option but cannot change one: no override precedence

**Problem.** Two active declarations of the same package whose option values differ are a hard
error (`src/model/conflict.rs:47-76`; II.7 rule 5, `docs/spec/target-state.md:1054`). Only
"one adds a key the other omitted" merges (`:63-76`). So a base module and a host module cannot
refine an option value; the base line must use a variable or be duplicated in `when` arms. The
rule protects against disk-order determining meaning (correct), but it also prevents layered
defaults, which is what users expect ("the specific module overrides the base").

**Example (error today).**
```
modules/base.txt:   apt:jq @version=1.6
modules/build.txt:  apt:jq @version=1.7
# "`apt:jq` is declared two different ways, and both are active"
```

**Proposed design.** Add an explicit precedence operator rather than implicit order: e.g.
`apt:jq @version=1.7 @override` (or `override apt:jq @version=1.7`) that makes the refinement
intent visible in the file and in the conflict message. Only an override can replace a value;
two ordinary declarations still contradict and error. The winner is the unique override, not
"the last file read".

**Cost/breaks.** The package key merge, the scope attribution (`origins`), and `upgrade --module`
must remember both the deposed and the winning origin; an override of one key keeps the other
keys merged. The error message for two ordinary declarations stays.

**Ruling conflict.** II.7 rule 5 and V.5 (`docs/spec/decisions.md`/`why.md`) deliberately refused
first-wins. An explicit `@override` does not reintroduce file-order precedence, so it fits that
ruling rather than reversing it, but the owner should confirm.

### 9. Typed module parameters were ruled and are not implemented

**Problem.** U32 ruled: "the user decides per parameter whether it is typed … a named set of
legal values, whose error lists them" (`docs/spec/decisions.md:1216-1228`). `parse_param`
accepts only `param NAME` and `param NAME = DEFAULT` (`src/config/grammar/statement/parse.rs:368-396`);
`bind_params` accepts any string and only errors on a missing or unknown parameter
(`src/model/modules.rs:291-360`). There is no syntax for a type, so a typo in a parameter value
is accepted until a `when` silently compares false.

**Example (cannot be written; typo silently accepted).**
```
# module workstation
param gpu: [nvidia, amd, intel]
# call site
use workstation(gpu=nvdia)     # no parse error; no error anywhere today
```

**Proposed design.** `param NAME: [a, b]` (a closed set) or `param NAME: string|number|bool`,
validated at bind time with an error listing the legal values; a bare `param NAME` stays free
text. Since parameters are inserted as typed `Value::parse_literal` into the facts
(`src/model/modules.rs:241-244`), a typed list fits the existing representation.

**Cost/breaks.** Parser, bind_params, error text, and `use` argument shape; typed defaults need
validation too. No downstream change.

**Ruling conflict.** None — it is the unbuilt half of the U32 ruling.

### 10. Secrets are confined to `link:` and nixos, not `setting:` or `exec:`

**Problem.** `${secret:name}` is pre-processed only in the link template/content path
(`src/backends/link.rs:743-750`, `:799`) and the nixos config text (`src/backends/nixos.rs:121`);
the T-series rules constrain plaintext (T2 never in the repo, T5 permissions, T1 no backup).
Consequently a secret cannot be put into a `setting: @value=`, cannot be an environment
variable to an `exec:` step, and cannot be a package parameter. The only route is to write a
template file, which is heavy for a token and impossible for a setting key. T7 (runtime
injection) was reopened and is unbuilt (the code has no injection path to `run`/`exec`).

**Example (cannot be written).**
```
setting:org.example.mail/account.pass @value=${secret:NAME}   # literal text today
exec:./scripts/login.sh @env=TOKEN=${secret:NAME}               # no @env option at all
```

**Proposed design.** A single in-memory secret substitution step at the value boundary for
those kinds whose output never enters git or the plan, with the same T-series guards
(stdout-only provider, stdout-only log redaction, never in the plan document). Keep the current
refusals for `exec:` unless the owner accepts T7's shape; at minimum support `setting:` and a
named `@env=` map on `exec:` whose value is a secret reference and whose output is redacted.

**Cost/breaks.** Redaction in every plan/eval/why output; the command that runs a setting write
must not log the value; the ledger hashes what may contain a reference, not the plaintext.

**Ruling conflict.** T2/T5 (`docs/spec/decisions.md:2559-2590`) are constraints, not
prohibitions on new paths; T7 (`:1709`) is reopened but unbuilt. Adding a general injection path
would answer T7; a narrow `setting:`/`@env` path is a new ruling to record.

### 11. Custom backend rows can be gated by OS only, never by host or variable

**Problem.** `CustomBackendDef` exposes `os: Option<String>` and nothing host-like
(`src/backends/onboarder.rs:401-461`), and every adapter row (`[[secret]]`, firewall, init,
bootstrap, settings) follows the same `only_on()` shape. A shared repository cannot have the
same manager with a different binary path on the build server, or a custom backend on one host
only; it must either work everywhere or be filtered by OS.

**Example (cannot be written).**
```toml
# adapters/backends.toml — wanted: this row on the build host only
[[backend]]
name = "internal"
binary = "/opt/internal/bin/pm"   # path differs per host
```
`host = "builder"` is an unknown field; the whole file is ignored if present, not refused
(`src/backends/onboarder.rs` is deserialized with `deny_unknown_fields`? the row is loaded by
`adapters` and unusable rows are skipped with a wave; see `src/app/adapters.rs`).

**Proposed design.** Add one optional `when`-style predicate per row (or a small set of fields:
`hosts = [...]`, `os`, `when = "…"`), evaluated against the same `HostFacts` and variables as
every other gate. This makes adapter selection honestly per-host while keeping the single
`approval` ledger.

**Cost/breaks.** The row selection must happen at the same point `only_on` is asked, before
registration, and approval must cover the file as it is hashed.

**Ruling conflict.** Y13's "each adapter row says name, OS, why unusable" would grow one field;
no ruling forbids it.

### 12. Ordering exists only inside the package graph and the fixed phase order

**Problem.** A statement's position in the sync is a property of its kind
(`src/config/grammar/statement/mod.rs:626-660`); `@requires` accepts only `backend:name`
(`src/config/grammar/statement/validate.rs:1118-1128`) and is wired only among packages
(`src/app/sync/planner.rs:632-670`); `@after` on `exec:` counts moved packages, not statements
(`src/config/grammar/exec.rs:34-36`). Within the dependents phase, lines are applied in
declaration order (`src/app/apply/dependents.rs:25-31`), which is useful but implicit and only
inside one phase. You cannot say "run this `exec:` before the first package" or "this `service:`
needs that `link:`" across phase boundaries.

**Example (cannot be written; only a workaround via `exec:`).**
```
exec:./scripts/stop-app.sh        # fixed phase: after dependents, cannot be before packages
service:app @enabled=true         # cannot say "requires link:... "
```

**Proposed design.** Add `@requires=` to resource statements as a name reference to another
declared line (`@requires=link:/etc/app.conf`, `@requires=service:db`), resolved to a DAG edge
inside its phase and across phases where the order allows; or, more conservatively, one
`@before-packets`/`@after-packages` marker on `exec:`. Keep the built-in phase order as the
default and report a `requires` cycle the way the package planner does
(`src/app/sync/planner.rs:993-994`).

**Cost/breaks.** A second graph over extras, with keys that must match what the ledger names
(`src/app/apply/extras.rs` keys); more cycles to diagnose.

**Ruling conflict.** None; it grows the plan DAG. II.7's fixed phase order stays the default.

### 13. `when` inside an options body is illegal; per-host option differences need a copy or a variable

**Problem.** D8 ruled `when` inside an options body illegal (`docs/spec/decisions.md:1737`) and
the parser implements it: a `{}` declaration body is only `key = value`
(`src/config/grammar/options.rs` `parse_block_line`). A user wanting one option to
apply on one host must either duplicate the whole declaration inside a `when` block or make the
value a variable. With two options varying independently (e.g. version and hold), duplication
multiplies.

**Example (cannot be written).**
```
apt:jq {
  when family == debian { version = 1.6 }
  hold
}
```

**Proposed design.** Keep D8's refusal for a nested `when` block, but add a single-expression
option value form (`version = when family == debian { 1.6 } else { 1.7 }`) only if the owner
wants it; otherwise document the `when` duplication as the intended spelling and make the error
for a stray `when` line in an options body point at the `when` wrapper.

**Cost/breaks.** A conditional expression in values is a new grammar production and a second
place `when` is evaluated; it may be better to leave D8 alone and only improve the message.

**Ruling conflict.** D8 is a standing ruling; this is a proposal to keep it rather than amend
it, unless the owner specifically wants the expression form.

### 14. String equality is case-insensitive for user-defined variables too

**Problem.** `Value::equals` compares every string with `eq_ignore_ascii_case`
(`src/model/vars.rs:69-76`). That was meant for `os == LINUX`, but `$user`, `$dir`, and `$role`
are user values where case matters. `when $user == Alice` matches `alice`; `when $dir == /Users/Me`
matches `/users/me`. A user who relies on a path or account condition gets the wrong branch with
no warning. It is also the only place the docs say so in passing
(`docs/spec/target-state.md:929-933`).

**Example (wrong branch).**
```
who = alice
when $who == Alice { ... }    # fires, although the value spelled differently
dir = /Users/Me
when $dir == /users/me { ... } # fires
```

**Proposed design.** Make equality case-sensitive for strings in variables and comparisons,
and retain case-insensitivity only for the detected fact keys (`os`, `family`, `arch`), or add
explicit `iequals` if anyone needs the old behaviour. This is a break, and the ruling register
must record it.

**Cost/breaks.** Any config relying on `$role == TRAVEL` vs `travel` changes behaviour; the
`when` error message must state the comparison is exact.

**Ruling conflict.** W2 (`docs/spec/decisions.md:3220`, target-state `:932`) explicitly ruled
case-insensitive string equality; changing it needs an owner decision.

### 15. Expressions in values are silently strings, and facts do not work where variables do

**Problem.** `Value::parse_literal` falls back to `Value::Str` for anything not a quoted string,
bool, list or decimal number (`src/model/vars.rs:38-56`; `parse_number` at `:134-151`). So
`cores = 4 + 4` is a **string**, not an error; `when $cores > 6` then fails later with an
ordering error, or worse, a comparison of strings is false. There is no arithmetic or expression
language (there is a Rhai script provider, so computation is possible only by leaving the file),
and a value in the `vars` file cannot use a detected fact: `home_dir = $home` fails with
"`$home` is not defined" because the vars-file interpolation only consults variables
(`src/model/vars.rs:360, 409-440`), while the same `$home` **is** expanded in a `link:` target
(`src/model/vars.rs:542-580`). Both are user-visible surprises of the same substitution model.

**Example (not an error, but not what it reads as).**
```
vars:
  cores = 4 + 4            # string "4 + 4"
  home_dir = $home         # error: $home is not defined
```
While `link:./x@target=$home/file` works.

**Proposed design.** Make an unquoted value containing whitespace or an operator (`+`, `/`, `*`
in a position that is not a number/date/path) a loud error with a hint to quote it, and allow
facts in `vars` values by the same fallback rule used by `expand`. Arithmetic itself may be
deliberately refused, in which case the error must say so ("a value is a literal; use a
`vars.shall` provider to compute one").

**Cost/breaks.** Values like `cmd = echo a + b` must be quoted; existing configs with unquoted
spaces in values would now fail (they might be wrong anyway). Facts in vars makes `$home`
available in the one file that says "how this machine is named".

**Ruling conflict.** None; it tightens W2/W3 without reversing them (typed values stay typed).

---

## 3. What is already good and must be kept

These are the parts that make the language worth extending rather than replacing. Keep them as
you add the powers above.

1. **One parser and one keyword table.** `KEYWORDS` in `src/config/grammar/statement/mod.rs:767`
   is the one list the parser dispatches on, the "unknown line" error names, and the bare-word
   check reads. The spec ratchet compares the table with the documentation
   (`docs/spec/target-state.md:180-222`). No second backend:name parser exists.

2. **An unrecognised line is an error, never a package name.** `src/config/grammar/mod.rs`
   `unrecognised()` and the `KEYWORDS`/`bare_keyword` refusal (`src/config/grammar/statement/parse.rs:233-260`)
   are what stops a typo from installing software. Keep.

3. **Foreign keywords are refused with an explanation.** `if`, `else`, `end`, `import`,
   `include` (`src/config/grammar/statement/mod.rs:880-896`), including the `include NAME` ->
   `use NAME` redirect (`parse.rs:53-64`). This is the right way to teach a grammar.

4. **Typed values, no coercion, no truthiness.** `Value` has four JSON types, equality is
   same-type, ordering is numbers only, and a bare `$flag` is a parse error with the fix
   (`src/model/vars.rs:30-119`, `src/config/parser.rs:179-188`; W2/W3). This is a language that
   tells you what it means.

5. **Every variable is defined on every machine.** A top-level default is mandatory, a `when`
   may only override, two matching overrides that disagree are an error, and a cycle names the
   whole loop (`src/model/vars.rs:235-290`, `:235-290`). This removes the "silently never
   fires" class entirely.

6. **Conflicts are errors, not file order.** `src/model/conflict.rs:31-78`; the only exception is
   a dated line while it counts, and a lapsed line stops having an opinion
   (`src/model/dated.rs:5-50`). Keep; finding 8 only asks to add an explicit override, never
   implicit order.

7. **One variable-provider contract and one active provider.** Line file, embedded `vars.shall`
   and external `vars.<ext>` are one interface (`src/model/vars_provider.rs`), the provider is
   hashed and approved like a hook, and two providers with no `source` is a loud error rather
   than a guess (`select`, `:68-116`). Keep the contract; finding 4 asks for composition, not a
   second mechanism.

8. **Resolution happens once and freezes into a plan** (W4/W13) — values cannot move between
   the preview and the run. `HostFacts::with_vars` carries the same set everywhere
   (`src/config/parser.rs:100-119`). Keep.

9. **Profiles are expressions; modules are content; case tells them apart.** `use` union,
   `exclude`/`intersect`, subtraction wins, modules may not reference profiles, and `use` takes a
   name, never a path or URL (`src/model/modules.rs:70-108`, `src/model/profiles.rs:120-180`,
   `parse.rs:278-337`; II.4/II.5). Keep the layering rule exactly as it is.

10. **Options are closed, validated and refuse repeats.** `OptionKind`, the per-kind key
    tables, `SINGLE_VALUE_OPTION_KEYS`, and `validate_extra_options`
    (`src/config/grammar/statement/validate.rs:82-130`, `:170-260`, `:350-410`, `:600-660`)
    make a line that does nothing a parse error. This is the main reason the language is
    trustable; findings 6/7/10 extend the tables, they do not soften them.

11. **Safety defaults are explicit and gated.** `generate:` off by default behind
    `allow_generators` (`src/config/declaration.rs:1102-1107`), scripts hash-locked (II.12),
    `@allow_http` and `@unverified` separate and refused on backends that cannot act on them
    (`validate.rs` `validate_opt_outs`), secret providers must declare `stdout_only`
    (`src/model/secret.rs`, the required `stdout_only` field). Keep this "safe by default,
    explicit opt-in" spine for every new power.

12. **Phases are a type, and a new statement kind does not compile without a phase.**
    `Phase` with `next()` and `Phase::all()` (`src/config/grammar/statement/mod.rs:626-670`) —
    finding 12 extends it, but the invariant is the model.

13. **Applied in declaration order inside a phase**, so writing a `link:` above the `service:`
    that reads it is honoured (`src/app/apply/dependents.rs:25-31`). Worth documenting as a
    promise.

14. **User scoping is one block and six kinds, with a named refusal elsewhere.**
    `use user:NAME {}` and `USER_SCOPABLE_KINDS` (`src/config/grammar/statement/validate.rs:311-355`,
    `src/config/grammar/mod.rs` parse_items) — a clear boundary, and refusals name what is
    missing. Finding 3's iteration would make it scale; the boundary stays.

15. **Error messages quote the file and line and teach the rule.** `Origin` and `GrammarError`
    carry the line, a hint, and the likely fix (`src/config/grammar/error.rs`), and `why`
    explains a package's full gate chain and its variables (`Gate`, `src/config/grammar/mod.rs:194-225`).
    Every proposal above must keep this quality.

---

## 4. Powers that would be a mistake to add

I recommend saying **no** to these, with reasons:

- **General-purpose expressions in the declaration language** (arithmetic, string functions,
  comprehensions, `if` in values). The value of this model is that a module can be read and
  known; `vars.shall` (Rhai) and `generate:` already give computation, each behind the approval
  ledger and an explicit key. Put the line at "literals and `$name` interpolation" and keep it.
- **A loop that emits declarations unasked** (`for … { … }` over a list) without the same
  approval/hashing and preview as `generate:`. A loop with no guard would let a one-line change
  produce hundreds of deletions. If iteration is added (finding 3), it must be visible in
  `eval`/plan and pass the same guard as typed lines.
- **Per-line switches that switch off a guard rule or the removal ceiling** (`@allow-removal`,
  `@no-guard`). The guard is machine-wide by design; a config line a pull request can add must
  not be able to lift it. The existing CLI flags are the right place.
- **`@exclusive` for every resource kind, especially `service:`**. "Only these services are
  enabled" on a live system disables the unit that answers the SSH connection and every
  distro-managed service. At most one kind at a time, behind an owner ruling, with preview and
  the session-lockout check (as the f-excl task did for firewall).
- **Generic `absent:` for anything beneath a path** (a recursive delete). A file or a service
  you named is one thing; a tree someone else owns is a different power. Keep `absent:` for a
  single named object and `purge-undeclared` for the sweep.
- **`use` from a URL or a path.** A fetched module is `shall add` with the ledger; a line that
  pulls code from the internet at resolution time is the supply-chain hole the ledger exists to
  close (`parse.rs:300-315` already refuses).
- **`when` inside an options body** (D8). It creates a second block kind inside a declaration
  and makes the line unreadable; a value variable or a `when` wrapper is enough. Improving the
  error (finding 13) is better than adding it.
- **`active` expressions.** `active` is deliberately a list of names you can read in one glance
  (II.6); set math belongs in profiles. Keep `when` as the only conditional there.
- **Automatic inheritance of module parameters** (a param whose default is `$role` or `$gpu`
  from global vars). It would make the meaning of a module depend on where it is used; bind it
  explicitly at the call site or use a `vars` reference in the module's own value.
- **A shadowing rule for facts named like variables.** `$role` vs `role` is already a clear
  sigil (V.52); merging them to save a `$` would make adding a detected fact change the meaning
  of a working file.

---

## 5. Answer in one paragraph

The strongest single improvement is to give `when` real boolean structure and nesting everywhere
(finding 1), because it unlocks per-host variation in `active` and `priority` today with no new
concepts. The next are the ones that block shared, multi-host repositories: per-host settings
(finding 2), composable variables (finding 4), and a second use of a parametrised module that is
an error or a second instance rather than a silent discard (finding 3). The remaining findings
are mostly about orthogonality — one interpolation rule, universal dates and negatives for
resource kinds, an explicit override, typed parameters as U32 already ruled, and secrets outside
`link:`. None of the proposals needs a compatibility shim: each can be a breaking change with
the existing `deny_unknown_fields`, loud-error and approval-ledger spine kept intact.

No conflicts with a ruling were left undecided in this report: each proposal says which ruling
it touches. The two that require an owner ruling before code are finding 4 (W6/W10) and finding
14 (W2, case-insensitivity); finding 6/12 touches N1 and the firewall exception already recorded
by the f-excl task.

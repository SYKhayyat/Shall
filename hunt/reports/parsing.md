# parsing — bug hunt report

Task: parsers, config, model, backend definitions — stubs with realistic manager output and weird manifests.

---

### wrong-result — a module parameter written `${name}` is not substituted and silently resolves to a global variable or a detected fact instead

- Repro:
  ```
  # run/parsing/home/.config/shall/modules/p.txt
  param user = someone
  link:/home/${user}/.vimrc@target=/etc/vimrc

  # run/parsing/home/.config/shall/profiles/Main
  use p(user=shaul)

  # run/parsing/home/.config/shall/active
  Main
  ```
  ```
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl eval
  ```
- Observed:
  ```json
  {
    "schema": 1,
    "vars": {},
    "present": [],
    "absent": [],
    "extras": [
      {
        "kind": "link",
        "name": "/home/u/.vimrc",
        "source": "modules/p.txt:2"
      }
    ],
    "lapsed": []
  }
  ```
  Replacing the line with `link:/home/$user/.vimrc@target=/etc/vimrc` (same file, same `use p(user=shaul)`) gives `"name": "/home/shaul/.vimrc"`.
  With no `user` fact available the same line fails with `` `$ver` is not defined `` (tried with `param ver` / `use inner(x=${ver})`).
- Expected: `use p(user=shaul)` binds the parameter, and `${user}` is the same reference as `$user` — the braced form exists precisely so a reference can end where a name character would continue (`src/model/vars.rs`, `split_reference`: *"`${name}` exists so a reference can end where a name character would continue"*). So the link name should be `/home/shaul/.vimrc`. The decisions entry for module parameters (U32, `docs/spec/decisions.md:1222`) says params are substituted through the existing `$name` machinery, which accepts both spellings.
- Cause: `substitute_params` (`src/model/modules.rs:362`) only scans `$` followed by `is_alphanumeric() || '_'` and never handles a leading `{`, so `${user}` is left verbatim. It then survives to `vars::expand`, which *does* understand the braced form and resolves it against `facts.vars` / detected facts (`user` = `u`), so the wrong scope wins silently — or, with no fact of that name, a misleading "not defined" error.
- Note: `when ${param} == …` has the same gap (`HostFacts::value_for` strips a literal `$`).

### wrong-result — `apt:libc6:i386` can never match the installed listing, so `sync` reinstalls it forever

- Repro:
  ```
  # run/parsing/home/fixtures/dpkg_list.out  (the shape dpkg-query emits for a multi-arch host:
  # the repo's own comment in src/parsers/mod.rs:267-268 says ${Package} prints the bare name)
  installed libc6 2.39-0ubuntu8.4
  installed libc6 2.39-0ubuntu8.4
  installed coreutils 9.4-3ubuntu6

  # run/parsing/home/.config/shall/modules/a.txt
  apt:libc6:i386
  apt:coreutils

  # run/parsing/home/.config/shall/profiles/Main
  use a
  ```
  ```
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl list -b apt
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl plan
  ```
- Observed:
  ```
  apt          libc6                            2.39-0ubuntu8.4
  apt          libc6                            2.39-0ubuntu8.4
  apt          coreutils                        9.4-3ubuntu6
  Wrote plan to shall-plan.json — 1 install(s), 0 removal(s), 0 resource(s) to place, 0 to undo.
  ```
  and the plan contains
  ```json
  "installs": [ { "name": "libc6:i386", "backend": "apt", ... } ]
  ```
- Expected: no change. `apt:libc6:i386` is a legal declaration — the grammar documents the name shape explicitly (`src/config/grammar/statement/parse.rs:596`: *"a name may carry colons of its own — `libc6:i386` …"*), and the i386 package is installed. `sync` must converge.
- Cause: the apt listing format is `dpkg-query -W -f='${db:Status-Status} ${Package} ${Version}\n'` (`src/backends/registry/system.rs:53`). `${Package}` prints the architecture-less name, so both arms come back as `libc6` (as the repo states in `src/parsers/mod.rs:267-268`, and `parse_bare_names` even strips the `:i386` suffix `apt-mark showmanual` prints so the two compare). `${binary:Package}` is the format specifier that carries the qualifier. Nothing in `apt::read_row` (`src/parsers/apt.rs`) can recover the arm, so a declared qualifier matches no row the listing can produce.

### misleading — `gem list --local` on an empty gem set is reported as a parser format change

- Repro:
  ```
  # stub `gem` printing the real empty listing
  printf '*** LOCAL GEMS ***\n\n' > run/parsing/home/fixtures/gem.out
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl list -b gem
  ```
- Observed:
  ```
  Error: `gem` could not be listed, so Shall cannot tell you what it has: `gem` answered with 1 line(s) this parser does not recognise, the first being `*** LOCAL GEMS ***`. Its output format has probably changed. This is not read as an empty machine: that reading would plan every declared package as a fresh install and drop every removal.
  ```
  (`shall check health` the same way: `gem — says it is ready but cannot list`.)
- Expected: zero packages, no error. The banner is the listing's own heading, and the parser already knows it: `parse_gem_list` filters `l.starts_with("***")` (`src/parsers/language.rs:391-394`). A machine with no gems is an answer, not a format drift — the exactly wrong case `or_unrecognised`'s own doc describes in reverse (`src/parsers/mod.rs`).
- Cause: `language::parse_installed` passes `crate::parsers::data_lines(&clean)` as the candidate set (`src/parsers/language.rs:78` → the fall-through `or_unrecognised` at the end of the function). `data_lines` only excludes blank lines and `is_prose_line` lines; `*** LOCAL GEMS ***` is neither, so the banner counts as one candidate the reader "failed" to read.

---

## Checked and fine

- npm/pip/pipx/conda/dotnet/composer/winget/scoop/pixi JSON readers with a warning line on stdout before the document, and with an empty answer (`{"name":"lib"}`, `[]`, `{"venvs":{}}`, `{"data":[]}`) — all parse, no false "format change".
- Scoped npm names end to end: `@angular/cli` parses from `npm list -g --json`, is written/read by the grammar as `npm:@angular/cli`, and survives the `export --format bash` guard and its `sed` filter.
- Version pins carrying `:` / `+` / `~` (`apt:jq@version=1:2.3-1`, `1.2.3+dfsg-1`, `1.1~rc1-1`) parse, validate and reach the spec intact.
- dpkg epochs in the listing (`installed bsdutils 1:2.39.3-9ubuntu6.5`, `2:6.3.0+dfsg-2ubuntu6.1`) and pacman epochs (`ffmpeg 2:7.0.2-1`) are kept whole.
- Empty installed listings for apt, pacman, apk, xbps, brew, npm, pip, pipx, composer, conda, dotnet, cargo — all return an empty set, not an error.
- xbps half-states (`uu`, `hr`) dropped without being counted as unread; zypper header recognised by position so a localized `S | Nom | Résumé | Type` header is not a package (`zypper search --installed-only`).
- Module cycles (`a use b`, `b use a`), profile↔module layering, a diamond (`a use b`, profile uses both), duplicate declarations of one package, `apt:jq` vs `absent:apt:jq` conflicts, and duplicate top-level `vars` — all produce the documented answer/error.
- `when` gating with `$var`, typed comparisons (`true/false`, `> 3`), `in [..]`, `in $list`, var-to-var aliasing, `$param` inside a module `when`, and nested `use inner(x=$ver)` argument substitution (`$ver`, unbraced) all resolve as specified.
- Localized zypper listing (`S | Nom | Résumé | Type`) yields `curl` and `jq` and no phantom `Nom` row.
- Nothing else in the parser/config/model probes produced a wrong package set.

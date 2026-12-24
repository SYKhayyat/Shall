# Config language: a rough sketch

Status: **proposal, nothing here is ruled or built.** Written 2026-12-24 from reviewer reports on
the grammar, expressive power and settings, and on shtar. Each theme gives alternatives and a
recommendation. An answer goes in `spec/decisions.md`; then this file can be deleted.

The shape asked for: cohesive, intuitive, very powerful; safe by default, and a power user who
really wants something can say so.

## The one rule that would make it cohesive

**Whatever Shall reads, it either understands completely or refuses.** Most of the findings below
are places where it half-understands: the line is accepted and means something else.

## 1. Silent misreadings (defects, fix whatever else is decided)

| Written | What happens today |
| --- | --- |
| `when os == linux and family == debian` | compares `os` with the text `linux and family == debian`: false |
| `service:nginx @enabled=ture` | anything that is not true/yes/1 **disables** the service |
| `service:nginx @status=runnning` | ignored |
| a second `use` of a module with other arguments | the second set of arguments is dropped |

Proposed: a typed option table (flag, bool, word from a list, count, text), one bool vocabulary
everywhere, one declared cardinality per key, and a refusal that lists the legal values. Refuse
leftover words in a `when`. Refuse two `use`s with different arguments, naming both lines.

## 2. Conditions

- **A. `and`, `or`, `not`, parentheses** inside `when`. Recommended: it is what people write
  first, and it replaces nesting and duplicated blocks.
- **B. Keep one comparison per `when`**, nesting for "and", `in [..]` for "or". Smaller, but
  there is still no "not in".
- **C. An expression language.** Not recommended: the config stops being readable as a list of
  what the machine has.

With A or B: add `else`, and allow nesting in `active` and `priority` as modules do (`else`
there revisits part of the Q16 refusal).

## 3. Settings that differ per machine

`preferences.toml` is flat and there is one vars file, so no setting can differ by host.

- **A. A local overlay** (`preferences.local.toml`, a second vars file), later wins, and
  `shall why` says which file won. Recommended: small and predictable. Reopens W6.
- **B. `when` sections inside preferences.** One file, but TOML has no natural spelling for it.
- **C. An ordered list of sources** (team, then personal, then host). The most power, and the
  most to explain.

## 4. Reuse

- Module instances: **A.** refuse differing arguments (cheap, do first); **B.** make
  `module + arguments` an instance that expands twice (needs identity changes in set math,
  `upgrade --module` and the modules cache).
- `for name in $list { .. }` as the only repetition, or none. Recommended: none until B exists.
- Typed parameters, `param gpu: [nvidia, amd, intel]`: already ruled (U32), not built.
- Refining a base module: **A.** an explicit `@override` on the refining line (no file-order
  precedence); **B.** keep the contradiction error and use a variable. Recommended: A.

## 5. Ownership, and the power-user doors

`sync` adds; `purge-undeclared` is exclusive (II.11). What is ruled now:

- `sync` should close only ports Shall opened.
- `firewall:default/incoming @exclusive=true` makes the port list exclusive. This is a recorded
  exception to "no backend gets its own".

The open question is whether `@exclusive` is a one-off or **the** way to say it:

- **A. One-off** for the firewall. Least surface.
- **B. One modifier**, accepted only where exclusivity is meaningful and safe (firewall first;
  others each need a ruling). Recommended, so a second case does not invent a second spelling.

Related: `absent:` works only for packages. Extending it to `service:`, `schedule:`,
`setting:`, `firewall:` and `dir:` would let one line say "this must not be here", through the
same guard, preview and ledger.

## 6. One spelling per idea

- Set operations have word, symbol and function spellings: keep one.
- `@url` means a repository address in one place and an install source in another: rename one.
- `exec:` `@after=N` is a package count while `@requires` is an ordering: rename `@after`.
- `$name` is not expanded in selectors, schedule fields or templates: expand it in every string
  Shall reads, keeping `$` in `run` for the shell.

## 7. Smaller gaps

- `@expires` / `@until` only on packages; the dated-line rule could cover every line.
- `${secret:..}` only in `link:` and nixos; `setting:` has no way to take one.
- Adapter rows filter by OS only, not by host or variable.
- `firewall` is missing from the list of resource backends.

## 8. Settings and flags

- A flag can only turn a setting on: with `dry_run = true` in the file, no flag makes one real
  run. **A.** a `--no-` form for each boolean with a file key; **B.** one generic per-run
  override of any key. Recommended: A, plus one `quiet|normal|verbose` setting.
- `continue_past_transient` and `continue_past` decide the same thing, and the first is silently
  ignored when the second is set. Keep `continue_past` only.

## 9. shtar

shtar's config is Lisp, so power is there; the gaps are safety and scope.

- The config is evaluated before every command, and its vocabulary includes `sync-all` and
  `forget`, so reading it can change the machine. **A.** give those verbs only to named commands
  run on request; **B.** refuse them at top level while reading. Recommended: A.
- Policy (`:when`, `:retry`, `:timeout`) is per backend only. A `with-policy` form around
  statements would give one line its own.
- `defbackend` quotes its values, so a template built by `let` or a loop cannot be passed.

## Suggested order

1. Section 1 (defects; no new syntax).
2. `and`/`or`/`not`, then typed parameters.
3. The local overlay.
4. `@exclusive` as the one modifier; typed `absent:`.
5. The renames in section 6, all at once, with no old spelling kept.

## Questions for the owner

1. Conditions: A, B or C?
2. Per-machine settings: A, B or C?
3. Is `@exclusive` a one-off or the one modifier?
4. `absent:` beyond packages: yes or no?
5. `@override`: yes or no?
6. `--no-` flags, or a generic override?
7. shtar: move the writing verbs out of config reading?

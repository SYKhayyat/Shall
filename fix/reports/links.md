# fix/links report

Worktree: /home/shaul/shall-hunt/fix/w-links (branch fix/links, from 509f3b24).

## Shall-379 — FIXED — 2a8ff587

`README.md`: the grammar block's `link:./dotfiles/vimrc` line now carries
`@target=~/.vimrc`. Added
`tests/config/grammar/statement/tests/the_readme_grammar_block_is_made_of_lines_this_grammar_accepts.rs`
(listed in that folder's `mod.rs`), which parses every statement line of the README's
"The grammar" fenced block; it would fail on the old line with "`link:` requires @target=".

Sibling sites checked: `examples/modules/*` and the other README `link:` examples already
carry `@target=`. `docs/spec/target-state.md:162` also shows `link:SOURCE  a managed file`
as the prefix row, which is the generic placeholder form, not a copyable example; left
alone.

Unsure: none about compiling. The test parses `invariant:` / `use` lines in the block too;
if any of those were refused by the grammar in a way I could not run, the test would show
it — no cargo was run (task rule).

## Shall-336 — FIXED — 338cb99c

`src/backends/link.rs`: new `refuse_target_that_holds_home_or_repo(config, source,
resolved, user)` called in `LinkInstallable::install` right after the target is resolved,
before any parent is created or any backup is written. It refuses (Error::Refused) when the
resolved target is the account's home or an ancestor of it, and when it is the config repo
root or an ancestor of it. Comparison is `Validator::resolves_within` on resolved prefixes,
so a target reached through a symlink is caught as well.

Sibling sites checked:
- all four `link:` modes (content, decrypt, template, plain) go through the same point in
  `install`, and the guard is before the mode dispatch;
- `@user=` resolves that account's home via `resolve_target_for_user`, and the guard is
  given the same `user`, so ``@target=~,user=alice`` is refused against alice's home;
- `dotfiles:` never generates a target equal to its root (every placement has a file name),
  so its `@target=~` shape is unaffected; verified the guard is not wired into the dotfiles
  path;
- `dir:` does not remove existing directories, so it was not guarded.

Tests: `tests/backends/link/a_link_target_that_is_the_home_directory_is_refused.rs` — home,
home's parent, `/`, the repo root and the repo's parent are refused; an ordinary file target
and a directory under home still place; and an install at `~` changes nothing.

Unsure: the refusal is a run-time `Error::Refused` (exit 3, like `refuse_target_in_repo`),
not a `check config` grammar error — `check config` will still say OK for `@target=~` while
`sync`/`plan` refuse it. The repo-ancestor half also refuses a plain `link:` targeting
`~/.config` or the config repo root, which was previously allowed (it would have deleted the
config repo).

## Shall-341 — FIXED — d500aa7c

`src/backends/link.rs` `ensure_parent_dir_for_user` now takes the declaration label, walks
up with `symlink_metadata` instead of `exists()`, and refuses (Error::Validation) when the
first existing ancestor is not a directory (a file, a broken symlink or a symlink loop),
naming the declaration, the path being made and the component that stopped it. A failing
`create_dir` names the same three. `src/backends/dir.rs` passes `dir:<name>` and wraps its
own `create_dir` failure the same way.

Sibling sites: the only two callers of `ensure_parent_dir_for_user` are `link.rs` and
`dir.rs`; both updated. `link:` under a loop is covered by its own test as well.

Tests: `tests/backends/dir/a_dir_through_a_symlink_loop_names_the_declaration_and_the_path.rs`
and `tests/backends/link/a_link_under_a_symlink_loop_names_the_declaration_and_the_path.rs`.
Both use a real self-symlink on unix and a plain file as the not-a-directory parent on
Windows (the same message either way).

Unsure: the `dir:` dry-run branch still prints "would create" for a loop path instead of
refusing (the refusal needs the real `create_dir` path); unchanged from before, not fixed.

## Shall-342 — FIXED — 6425fcf9

`src/model/dotfiles.rs` `walk`: a file name that is not valid UTF-8 is now refused with an
`io::Error` of kind `InvalidData` naming the directory that holds it, instead of going
through `to_string_lossy`; `src/app/apply/dotfiles.rs` maps that kind to a
`Validation` error naming the `origin` and `dotfiles:` declaration. A dotfiles tree expands
into `link:` lines that are text, so the name cannot be carried; it is now reported as such
rather than as "not there" with a U+FFFD path.

Sibling sites: `links_of` and the dry-run loop still use `display()` on Path, but the plan
refuses the tree before either runs. The adopt scan (`src/app/dotfiles.rs`) is a different
reader and only reads names with `to_str`, skipping others; out of scope.

Tests: `tests/model/dotfiles/a_name_that_is_not_utf8_is_refused_as_such_not_as_missing.rs`
(unix builds the name from bytes; windows uses an unpaired surrogate; macOS cannot create
the file, so the control there is that an empty tree plans).

Unsure: on Windows the unpaired-surrogate filename creation may fail on some
filesystems/APIs; the test handles that (falls back to the empty-tree control) rather than
failing.

## Shall-378 — FIXED — cc89a5d0

`src/verbs/sync.rs`: new `missing_link_sources(config, state)` (link lines that read a
source, i.e. no `@content=`) is folded into `Objections` as a third field `links`.
`Objections::of` now returns `Result<Self>`; `print`/`refuse`/`is_empty`/`lines` cover it.
A missing source is now refused before anything is applied — so a sync with a valid link
and a missing source places nothing and prints no "Placed" summary; `plan` and `apply` also
refuse over it, and `check` reports it as an objection. `src/verbs/plan.rs` and
`src/verbs/apply.rs` updated for `of(...) -> Result`. The per-resource
`resolve_existing_source` check inside `LinkInstallable::install` is kept.

Sibling sites: `apply.rs` computes its objections before writing the line, so an
`apply link:<missing>` is refused before the config edit. `enforce_policy` constructs
`Objections` with `links: Vec::new()`. `check`/`plan` read `FullChanges.objections`.

Tests: `tests/e2e/a_sync_with_a_missing_link_source_places_nothing.rs`.

Behaviour change to note: a `link:` whose source is an absolute path created by a package
installed earlier in the same sync is now refused before the package is installed. No
existing fixture does that; flagging it because it is a real ordering change.

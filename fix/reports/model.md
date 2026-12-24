# Model worktree report (fix/w-model)

## Shall #339 — FIXED
- Commit: `e5fceff2` ("an unreadable module or profile is named as a read failure, not as missing (#339)")
- Cause: `ModuleLoader::read` and `ProfileLoader::resolve` discarded every `read_to_string` error and synthesized the missing-file message and suggestion.
- Fix: only `NotFound` takes the `no module named` / `no profile named` path; every other read error is reported as a read failure with the file path as its origin and a hint not to guess at the file's contents.
- Siblings checked: `vars` line file (`model/resolve.rs::load_vars_linefile`) and `active` already distinguish `NotFound` from unreadable; no change needed. `available()` deliberately tolerates unreadable directory entries (not a manifest read).
- Regression tests: `tests/model/modules/a_module_that_cannot_be_read_is_not_reported_as_missing.rs`, `tests/model/profiles/tests/a_profile_that_cannot_be_read_is_not_reported_as_missing.rs` (non-UTF-8 files).
- Unverified: no build/test run per the task rules.

## Shall #343 — FIXED
- Commit: `4b025644` ("a braced parameter reference like ${user} resolves in the module scope (#343)")
- Cause: `substitute_params` only scanned `$` followed by selector chars and never handled `${name}`; `HostFacts::value_for` stripped `$` but not the braces for `when` predicates.
- Fix: `substitute_params` now uses the shared `vars::split_reference` (made `pub(crate)`) so `${name}` and `$name` are one reference, with the param scope resolved before globals/facts; `value_for` accepts `${name}` for `when` comparisons and `in` lists. `$$` escaping and unknown references left verbatim are preserved.
- Siblings checked: nested `use` arguments share `substitute_params`; `when ${param} == …` goes through `eval_when` → `value_for`; global `vars::expand`/`referenced_names` already understood braces. `schedule:` is deliberately excluded from substitution.
- Regression tests: `tests/model/modules/a_braced_param_reference_is_substituted.rs` (link target, `when`, nested `use`, unknown braced ref preserved).
- Unverified: no build/test run per the task rules.

## Shall #376 — FIXED
- Commit: `9a49f426` ("apply --delete link: matches @target so only the named link is removed (#376)")
- Cause: `Statement::Link` keyed only by source; `@target=` (and `@user=`) were dropped, so `apply --delete` matched every link sharing that source.
- Fix: `Statement::key` now folds `@target=` and `@user=` into the link key, as `clone:` already folds `@dir=`.
- Siblings checked: `Statement::key` for `Clone` already includes destination; package/service/setting/dir/shim kinds have their identity in the name itself. `extras_lock::extra_key` already keys links by resolved destination. `subject()` and display paths inherit the key through one function.
- Regression test: `tests/model/edit/a_link_with_another_target_is_a_different_line.rs`.
- Unverified: no build/test run per the task rules. User-visible change: diagnostics/export lines naming a link now include `@target=`/`@user=` (more specific; existing tests build expectations from `key()`/`subject()`).

## Shall #377 — FIXED
- Commit: `c13c7bba` ("profiles with an extension like Work.txt load instead of reading as missing (#377)")
- Cause: `Layout::profile_file` allowed only alphanumeric, `_` and `-`, while `ProfileLoader::available` lists filenames verbatim, so `Work.txt` listed but mapped to the invalid sentinel.
- Fix: allow `.` in profile filenames while still rejecting empty names, `.` and `..`; path separators remain excluded, so no escape from `profiles/`.
- Siblings checked: `ModuleName` keeps its stricter rule (modules are addressed as `<name>.txt`, so a dot is not part of a module name and the existing test locks that); `Reference::classify` and `parse_use` already accept dotted profile names; `active` uses the same layout join.
- Regression tests: `tests/model/layout/a_profile_name_may_carry_an_extension_and_cannot_climb_out.rs`, `tests/model/profiles/tests/a_profile_named_with_an_extension_loads.rs`.
- Unverified: no build/test run per the task rules.

## Shall #380 — FIXED (docs/example; behavior is intended)
- Commit: `bff9fd2f` ("base.txt example no longer names backends a fresh init cannot list (#380)")
- Decision: `priority` listing only detected managers is intended (`V.15`, `V.41`, `tests/model/priority/only_what_this_machine_has_is_listed.rs`); `examples/modules/base.txt` falsely claimed an unlisted explicit backend skips silently. Fixed the example rather than the behavior: replaced the platform-specific explicit lines with chains ending in `list:` (managers are filtered by `priority`), moved explicit-backend/`absent:`/scoped-npm examples into comments that state the real rule.
- Siblings checked: all shipped examples are parsed by `every_shipped_example_is_something_shall_can_actually_read`; no other example uses an explicit backend that a fresh init cannot name. Added a dedicated Linux-fresh-init parse test for `base.txt` so the false claim cannot return.
- Regression test: `tests/review/every_example_is_checked_tests.rs` (`the_base_example_is_readable_on_a_fresh_linux_init`).
- Unverified: no build/test run per the task rules.

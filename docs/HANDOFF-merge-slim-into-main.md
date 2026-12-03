# HANDOFF — merge `shall-slim` into `Shall` (for the next AI)

**Start at: `/home/shaul/ink-land/shall`, branch `merge/slim-into-main` (commit `284547ff`).**

## Goal (user-approved)
Consolidate Shall + shall-slim into **one GitHub repo: `SYKhayyat/Shall`**. Merge slim's 14
commits into main with full history, **keep the test suite** (slim deleted it to fit a file-count
limit), land straight on `main` (no PR). Leave dependabot PRs alone. File gh issues for what we find.

## Verified facts
- GitHub main SHAs match the local clones: Shall `1f7343b5`, shall-slim `96eb9f9e` (checked via API + ls-remote; https had transient failures, retry if seen).
- Both repos share root `e8f8d410`, diverged at `dbc4cd1f`. Shall main = +22 audit commits; slim main = +14 commits (scheduler work `#217`, auto-declare `#124`, boundary-audit docs, `url` bump).
- Trial merge: only conflict is `PLAN.md`; a plain merge silently deletes `tests/` (2963 files) **and the `[[test]] suite` target in Cargo.toml** — both were fixed below.
- No local unpushed commits, no stashes, no lost work (dangling commits are dependabot/ink-snapshot, already on GitHub).

## Done
- Branch `merge/slim-into-main` created from `main`; merged `slim/main` (slim added as remote via `git fetch https://github.com/SYKhayyat/shall-slim.git main:refs/remotes/slim-github/main`; local `~/ink-land/b-shall` also available as remote `slim`).
- Resolved PLAN.md conflict: **union** of both sides (the 2026-12-01 audit findings list from shall, the boundary-audit paragraph from slim) — they were two different sections landing at the same spot.
- Restored `tests/` wholesale from `main` (`git checkout main -- tests/`). Verified: the 43 shared fixture files have **identical content** in both repos (slim's 43 others are new additions — anacron, schtasks, launchd fixtures).
- Removed `FARM-NOTE.md` ("no test suite" — false on merged main).
- Fixed `Cargo.toml`: re-added the `[[test]] name="suite" path="tests/main.rs"` block that slim's `farm:` commit deleted.
- Amended the merge commit → `284547ff`; worktree clean; `cargo fmt -- --check` passes.

## Next (in order)
1. **Fix 3 failing test call sites** (clippy errors, old signatures in kept tests — slim changed the fns without updating deleted tests):
   - `tests/app/pm_hooks/shell_wrappers_wrap_known_managers_and_add_learn_helper.rs:5` — `shell_wrappers` now takes `on_miss: bool` (see `src/app/pm_hooks.rs:361`, callers pass `config.declare.on_miss`).
   - `tests/model/schedule/add_line_writes_a_block_and_refuses_a_duplicate_name.rs:5,8` — `add_line` now takes `user: Option<&str>` (see `src/model/schedule.rs:318`; src callers pass `None`/`user`).
2. Add a decision entry for the merge (the repo keeps a decisions ledger in `docs/spec/decisions.md`; PLAN.md already has both sides' content).
3. Run the gates: `cargo fmt -- --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `cargo build --all-targets`, then the full suite (`cargo test --locked --no-fail-fast`, 3406 tests — run in background with a log; long jobs policy: never sleep >3 min, poll).
   Watch: `cargo test --test suite -- review::` has its own gates; the review gates are picky (whole-tree owners, doc links, mutation ratchet).
4. `git commit --amend` the fixes into `284547ff` (or a follow-up commit — either is fine), then:
   - push: `git push origin merge/slim-into-main:merge/slim-into-main`, verify, then fast-forward `main` (`git checkout main && git merge --ff-only merge/slim-into-main && git push origin main`).
5. Make `shall-slim` point at Shall: update its README/FARM-NOTE to say "canonical repo is `SYKhayyat/Shall`, this is a checkout-only mirror", push, then **ask the user** whether to archive/delete the slim repo (user's earlier answer covered the merge, not the repo's fate).
6. Tidy: the stale local clones (`~/ink-land/shall-farm` is 13 behind, `~/ink-land/b-shall` becomes redundant) — candidate for a note, not deletion without asking. Stale local refs (`macsd`, `mac-shall-slim*`) are already fully merged on GitHub, safe to prune.
7. File gh issues (draft titles):
   - "Merge slim → Shall: slim's farm commit deleted the `[[test]] suite` Cargo target; restored" — evidence of the file-count-limiting practice silently disabling the suite.
   - Anything the suite/review gates surface; the failing `x86_64-pc-windows-msvc Run tests` CI job on main looked infra (linux/mac/musl/nixos/VM legs all green).

## Constraints
- Machine `desktop` (nixos). Rust 1.95 on PATH. `gh` authed as SYKhayyat. Network to github.com flaked once — retry on 443 timeouts.
- Task list: `comtai ls` (#8 merge, #9 verify, #10 push). Keep it current.
- Don't touch the other ~60 repos (ksav/chive/girsa/etc.) — separate projects, separate repos.
- User instruction: "leave dependabot alone"; land on main; keep the tests.
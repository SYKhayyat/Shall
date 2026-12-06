# HANDOFF — Shall consolidation (state as of 2026-12-03, after the merge landed)

**Start at `/home/shaul/ink-land/shall`, branch `main` (= `origin/main`), HEAD `2f657b19`.**

## Done (2026-12-03)

- **The merge landed.** `shall-slim`'s 14 commits were merged into `SYKhayyat/Shall` with full
  history (`284547ff`), the tree was fixed (`2f657b19`), and `main` was fast-forwarded and
  pushed. `main` is `2f657b19`.
- **The suite stayed.** `tests/` (2963 files) and the `[[test]] suite` Cargo target were
  restored from main; slim's `farm:` commit had deleted both, and a plain merge repeated the
  deletion without a conflict anywhere near it. `FARM-NOTE.md` was removed as false.
- **Three kept test call sites** were updated for the signatures slim had changed
  (`shell_wrappers` gained `on_miss: bool`, `add_line` gained `user: Option<&str>`), both new
  parameters now covered on both branches.
- **`#223` is closed**: a `before_install` refusal now names the backend and the package
  (`before_install hook failed for brew:kg-bad: ...`). The ruling ships with it as `C49`.
- **`C48`** records the merge itself: one canonical repository, `SYKhayyat/Shall`, with the suite
  in it; `shall-slim` is a checkout-only mirror, and a checkout's file-count limit never removes
  a gate.
- **`shall-slim` was archived, then deleted.** Its README and `FARM-NOTE.md` were made to say
  where the canonical tree is (`d7e8960f`), it was archived, and then it was deleted: every one
  of its commits is in `main`, and the only thing it held that `main` did not was dependabot's
  own branches — of which one (`hostname` 0.4.2) is recorded in `#269` so the bump does not
  vanish with the mirror. Shall's own dependabot branches and PRs were left alone, as
  instructed.
- **Redundant clones deleted**: `ink-land/b-shall` and `ink-land/shall-farm`. Stale local refs
  (`macsh/main`, `ink-farm/2026-11-28-fixes`) pruned, and the three remote branches that were
  ancestors of `main` (`merge/slim-into-main`, `ink-farm/2026-11-28-fixes`,
  `ink-mac/2026-11-30-shall`) deleted. The dependabot branches are untouched.
- **Issues filed**: `#266` (43 fixtures from slim that no test reads, deleted, and where they are
  in git), `#267` (two adopt-services tests fail on the windows-msvc leg of CI on main — a real
  failure, not infrastructure), `#268` (eight shall-slim worktrees exist only on the unreachable
  Mac).
- **Gates run**: `cargo fmt -- --check`, `cargo build --all-targets`, `cargo test --locked
  --no-fail-fast` (3407 passed, 0 failed), `cargo clippy --all-targets --all-features --locked
  -- -D warnings`. **`scripts/unix-check.sh` was NOT run** — this host has no docker or podman,
  so the container that compiles the 45 `cfg`-gated blocks could not run. That step is
  unverified here; CI's Windows and macOS legs are the ones that cover it.

## Left open (for whoever picks it up)

1. **`scripts/unix-check.sh`** on a host with a container runtime — the only local step that
   compiles the `cfg`-gated blocks.
2. **`#266`** — wire slim's captured fixtures to assertions, or decide they are not worth a test.
   They are in git at `284547ff`.
3. **`#267`** — the Windows leg's two failing adopt-services tests (pre-existing, on `main`).
4. **`#268`** — the Mac: restore the SSH key or send `clones.tgz` and `jobs.tgz`
   (`ink-land/ASK-FOR-ZIP.md`).
5. **`#269`** — the `hostname` bump dependabot opened on the mirror, which Shall's own
   dependabot has not opened here.
6. **The salvage backups for Shall are gone** (`ink-land/_salvage/shall*.bundle`,
   `shall*.patch`, 71 MB). Every commit in them was verified against `main` first: the only ones
   `main` did not hold were twelve dependabot branch tips and six ink-snapshot commits — one of
   which was the `retry.rs` change now landed as `C49`, one a WIP that slim's later commit had
   evolved past (no function in it is missing from `main`), and four empty or index-only
   snapshots. The bundles for the other projects on this machine were left alone.

## What was ruled, and where

- `C48` — one canonical repository; a checkout's file-count limit never removes a gate.
- `C49` — a hook refusal names the backend and the package, in the grammar the program uses for
  the pair.

## The inventory behind it (checked, not assumed)

- GitHub state matches local: `Shall` main = `2f657b19`, `shall-slim` main = `96eb9f9e` before
  its mirror commit.
- Four salvage bundles fetched and diffed against both repositories: every commit was already on
  GitHub except six ink-snapshot commits. Two of those held real work — one WIP state slim's later
  commit had evolved past (not a loss), and the `retry.rs` error message, which was the last
  unmerged change anywhere and is now landed as `C49`.
- Fifteen `shall*.patch` files tested with `git apply --check`: fourteen no longer apply (their
  content landed), one applied and was the same `retry.rs` change.
- Eight of the 29 `_mac-jobs/` entries point at `shall-slim*` worktrees on the unreachable Mac
  (`#268`).
- `/home/shaul/ksav*` and `ink-land/ksav` are the **ksav** project, not Shall — out of scope.

---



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

**Start at `/home/shaul/ink-land/shall`, branch `merge/slim-into-main`, HEAD `03a54228`
(merge commit `284547ff`). Worktree clean. NOTHING PUSHED — the branch does not compile yet.**

## Mission (user-approved)
One canonical repo: `SYKhayyat/Shall`. Merge shall-slim's 14 commits into main with full
history, **keep the test suite**, land straight on `main` (no PR), leave dependabot PRs alone,
file gh issues for what we find, ask the human before deleting or archiving anything.

## What I verified this session (all checked, not assumed)
- GitHub state matches local: `Shall` main = `1f7343b5`, `shall-slim` main = `96eb9f9e`
  (checked with `git ls-remote` on both). No local unpushed commits besides this branch.
- **Clones**: `ink-land/shall` (canonical, Shall.git), `ink-land/b-shall` (shall-slim.git,
  main = `96eb9f9e`, clean), `ink-land/shall-farm` (shall-slim.git, **behind 13** — its tip
  `1d785475` is an ancestor of slim main, so it holds no unique work).
- **Salvage bundles**: fetched all four (`shall.bundle`, `shall-slim.bundle`,
  `shall-slim-alt.bundle`, `shall-slim-dev.bundle`) into a scratch repo and diffed every commit
  against both GitHub repos. Every commit is already on GitHub **except six ink-snapshot commits**
  (see "Unmerged work" below).
- **Salvage patches**: tested all 15 `shall*.patch` with `git apply --check`. Fourteen no longer
  apply (their content already landed; the PLAN.md/docs hunks are stale). **Exactly one applies**:
  `_salvage/shall-slim-alt-20261130-060541.patch` — the same change as the retry.rs ink-snapshot.
- **Mac jobs**: 8 of the 29 `_mac-jobs/` entries point at `shall-slim*` worktrees
  (`job.31evbqcy`→shall-slim-lab, `job.afzoqbnd`→shall-slim-alt, `job.h_ln6_e4`→shall-slim-next,
  `job.ihcv0boe`→shall-slim, `job.jw0dlve3`→shall-slim-main, `job.m3jm66je`→shall-slim-dev,
  `job.pztblktm`→shall-slim-work). They are symlinks to `/Users/sou/work/...` on the Mac, which
  is unreachable — see `ink-land/ASK-FOR-ZIP.md`. Nothing else in there is shall.
- `/home/shaul/ksav*` and `ink-land/ksav` are the **ksav** project (a paste artifact of that
  repo) — out of scope. `ink-land/NEXT-AI-HANDOFF.md` is about **girsa**, not shall.

## Unmerged work — exactly one content change survives anywhere
`src/core/transaction/retry.rs` — the `before_install` hook failure message names neither the
backend nor the package:

```rust
- .map_err(|e| format!("before_install hook failed: {}", e));
+ .map_err(|e| format!("before_install hook failed for {}:{}: {}", b_name, name, e));
```

It exists in **two independent** salvage artifacts (bundle ink-snapshot `b81a7b79`, patch
`shall-slim-alt-20261130-060541.patch`) and is **not** in Shall main, slim main, or the merged
branch. Decide: land it as a real commit (with a test), or file it as a gh issue and drop it.
It is a behaviour a user notices (an error message), so the repo's "ask when behaviour changes"
rule applies.

The other unmerged snapshot, `60a214d4` (`model/edit.rs`, `config/mod.rs`, `model/schedule.rs`,
`model/profiles.rs`, `verbs/apply.rs`), is a **WIP state that slim's later commit `ffd8b644`
("work in progress from the recording session") evolved past** — slim main has since extracted
`line_ending_of` into `config/mod.rs` and restructured `Editor::rejoin`. Not a loss; do not
re-land it. The two `26056bba`/`67250fad` snapshots are empty.

## Remaining work, in order
1. **Fix 3 failing test call sites** (slim changed the functions but deleted the tests that
   called them, so the kept tests no longer compile):
   - `tests/app/pm_hooks/shell_wrappers_wrap_known_managers_and_add_learn_helper.rs:5` —
     `shell_wrappers` now takes `on_miss: bool` (`src/app/pm_hooks.rs:361`; callers pass
     `config.declare.on_miss`).
   - `tests/model/schedule/add_line_writes_a_block_and_refuses_a_duplicate_name.rs:5,8` —
     `add_line` now takes `user: Option<&str>` (`src/model/schedule.rs:318`; src callers pass
     `None`/`user`).
2. **Decision entry** for the merge in `docs/spec/decisions.md` (ledger of open questions).
   PLAN.md already carries both sides' content.
3. **Gates** (repo rule: "unverified is not done"). Never run these in the foreground:
   `cargo fmt -- --check` → `cargo build --all-targets` → `cargo test --locked --no-fail-fast`
   (3406 tests, ~20 min) → `cargo clippy --all-targets --all-features --locked -- -D warnings`
   → `scripts/unix-check.sh`. Fast tier while editing: `./scripts/smoke.sh`.
4. **Commit and push**: `git push origin merge/slim-into-main:merge/slim-into-main`, verify,
   then `git checkout main && git merge --ff-only merge/slim-into-main && git push origin main`.
5. **shall-slim repo**: update its README to say "canonical repo is `SYKhayyat/Shall`; this is a
   checkout-only mirror", push, then **ask the human** whether to archive/delete the slim repo
   (the earlier approval covered the merge, not the repo's fate).
6. **Tidy (ask first)**: `ink-land/shall-farm` (13 behind, no unique work) and `ink-land/b-shall`
   (redundant after the merge). Stale local refs (`macsd`, `mac-shall-slim*`) are already merged
   on GitHub and safe to prune.
7. **gh issues to file**:
   - slim's `farm:` commit deleted the `[[test]] name="suite"` target from `Cargo.toml` and the
     whole `tests/` tree to fit a file-count limit — a merge that looked clean silently disabled
     the suite. (Evidence: `1d785475` + `git checkout main -- tests/`.)
   - The `before_install` hook error message (if not landed).
   - The failing `x86_64-pc-windows-msvc` CI job on main looked infrastructural (linux/mac/musl/
     nixos/VM legs green) — confirm before filing.
   - Mac SSH access lost (`ink-land/ASK-FOR-ZIP.md`) — 8 shall-slim worktrees are only on the Mac.

## Open questions for the human
1. Land the retry.rs error-message change as a commit, or file it as an issue?
2. Archive/delete `SYKhayyat/shall-slim` after the merge, or leave it as a mirror?
3. Delete the redundant local clones (`shall-farm`, `b-shall`)?
4. Anything on the unreachable Mac that must be rescued (ask for `clones.tgz`/`jobs.tgz`)?

## Constraints
- NixOS host `desktop`; Rust 1.95 on PATH; `gh` authed as SYKhayyat; network to github.com
  flaked once — retry on 443 timeouts.
- Task list: `comtai ls` — #8 merge, #9 verify, #10 push. Keep it current.
- Do not touch the other ~60 repos (ksav/chive/girsa/etc.) — separate projects, separate repos.
- User instruction: "leave dependabot alone"; land on main; keep the tests.

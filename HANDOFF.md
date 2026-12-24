# Handoff, 2026-12-24 ~06:50 EST

This branch is notes only (no code history). Delete it when done.

## How we work: the free-pi workers

**Claude plans, reviews and lands. Free-pi writes all the code.** Ask for this with "use
exclusively freepi workers". free-pi is free for the owner, so use it for anything bounded.
Claude's own subagents are not used for this.

**The worker.** `free-pi-cli --new --model deepseek-v4.1-flash` (npm global package
`free-pi-cli`, state in `~/.free-pi`). `hunt/drive.py TASKFILE DONEFILE LOG [minutes]` runs one in
a pty: it pastes "read this file and do the task", resends if the prompt was swallowed, keeps the
current version at the update prompt, picks "Continue without pausing this session" at the
40-turn pause (the owner allowed that), and stops after 25 silent minutes.

**The sandbox.** `hunt/crew` wraps it in bubblewrap: the whole disk read-only, `~/.ssh` and
`~/.config/gh` hidden, only `~/shall-hunt`, `~/.cache` and `~/.free-pi` writable. So workers can
commit locally but cannot push.

**Starting a round** (from `fix/`): write `tasks/NAME.md`, then `sh run.sh NAME...`, in the
background. Reports come back as `reports/NAME.md`, with `reports/NAME.done` as the finish flag.
Logs are `logs/NAME.drive` and `.bin`. Some workers exit without a report: check their diff.

**A good task file** names the worktree and branch; says to follow the repo's `CLAUDE.md`; states
the ruling and the exact behaviour; says what must not change; asks for stub-only tests that pass
on Linux, macOS and Windows; forbids touching the real machine; gives the build commands; says
commit by path, do not push, write a report. `fix/tasks/f-skip.md` is an example. For reviewers
or short deadlines, give a hard time limit and ask for an early report.

**Parallelism.** One git worktree per worker, non-overlapping areas. On this 11 GB machine only
builds are expensive: tell several writers not to compile, then gate the lot once. One cargo
build at a time (`flock` on a shared lock), `CARGO_INCREMENTAL=0`, one shared target directory,
watch `df`.

**Landing.** Claude reads the diff, then gates outside the sandbox (writers cannot write the real
home): `cargo build --all-targets`, `cargo test --no-fail-fast`, `cargo clippy --all-targets
--all-features --locked -- -D warnings`, `cargo fmt --check`, `sh scripts/windows-check.sh`
(see `fix/gate-shall.sh`). Push to `main`, then read CI's conclusion for that exact sha.
`windows-check` only compiles; container, macOS and Windows failures show only in CI. CI can be
run on a branch with `gh workflow run ci.yml --ref BRANCH`.

**shtar** works the same way (branch `main`, repo `SYKhayyat/shtar`, its own worktrees). Gate with
`make test` (needs SBCL) and `shellcheck -S warning install.sh shtar backends/pipe.sh scripts/*.sh
demo/run.sh docker/*.sh test/*.sh`, which `make test` does not run. It has a line budget
(`make budget`). macOS CI uses bash 3.2, where `case` inside `$( )` needs `(pat)`. `sync --prune`
in a test without `--backend-dir` uninstalled real packages once: always point tests at stubs.

**Safety.** Never run `sync`, `purge-undeclared`, removals or firewall commands against the real
machine; stubs and temp HOME/XDG directories only. `hunt/box` runs release binaries in a
throwaway sandbox; `hunt/vm/` scripts drive a Debian VM for real apt.

**Bug-hunt rounds** use the same runner: hunters write reports, skeptic workers re-check them,
Claude rechecks serious ones before filing issues.

**Setting up the other laptop.** Clone Shall and shtar into `~/shall-hunt/`, copy this branch's
`hunt/*` there and `fix/` to `~/shall-hunt/fix`, install `free-pi-cli` and bubblewrap, and sign
free-pi in. Paths are hardcoded to `/home/shaul`; `crew` and `box` point at a local bwrap build
(`bin/bwrap-root`), so change that to the system `bwrap`. `box` also has Nix store paths.

## VMs, notes, logs

In the **private** repo `SYKhayyat/shall-handoff` (its README has the restore commands): Claude's
memory notes, the global agent rules, the VM scripts and key, and, as release `2026-12-24`, the VM
disks, worker logs and release binaries. Not copied anywhere: the free-pi install and login (sign
in again) and build output.

## State

| Where | What | State |
| --- | --- | --- |
| Shall `main` c02cdaaf | design sketch, `docs/LANGUAGE-SKETCH.md` | docs only; check its CI run |
| Shall `main` 067c6b72 | protected package refuses bare `-y purge-undeclared` | full local gate and push CI passed |
| shtar `main` 50ad466 | bash 3.2 test fix | CI passed |
| Shall `dec/skip-protected` | `purge-undeclared --skip-protected` | **never built or tested**; worker stopped mid-gate |
| Shall `dec/firewall-exclusive` | sync closes only owned ports, `@exclusive=true`, purge covers ports | **does not compile** (CI run 51574393944); no new tests |

Other pushed `fix/*` and `dec/*` branches are leftovers from the fix round, pushed so nothing is only local.

## Firewall branch: known compile errors

- `src/verbs/cleanup.rs` ~416, ~501, ~571: `purge_undeclared` given a `HashMap<String, Vec<PackageSpec>>`, expects `&DesiredState`.
- `src/app/apply/firewall.rs` ~473: type error on `record.key().map(|k| k.subject)`.
- There may be more once these are fixed. Task: `fix/tasks/f-excl.md`; report: `fix/reports/f-excl.md`.

## Owner rulings this session

1. Shape: safe by default, a power user can still do it.
2. Add `purge-undeclared --skip-protected`.
3. Firewall: close only ports Shall opened; `@exclusive=true` on `firewall:default/incoming` for the rest.
4. Config should be cohesive, intuitive, very powerful: see the sketch's questions.

## Next

1. Gate `dec/skip-protected` (build, test, clippy, fmt, `sh scripts/windows-check.sh`), then merge. Expect a `cleanup.rs` conflict with the firewall branch.
2. Fix the firewall branch, add stub tests, gate, merge.
3. Answer the sketch's questions.
4. Not yet asked: a non-UTF-8 filename in the dotfiles tree aborts all resolution (suggest: skip with a warning).
5. Unverified: Windows firewall on real Windows. `target-state.md` has stale spots (old user-row rule near lines 41-48, option table lacks `replace_whole`, N5 vs `keep_open`, II.28 ceiling text).

## Files here

`fix/` = fix-round tasks, reports, runner scripts. `hunt/` = bug-hunt crew, tasks, reports. Paths assume `~/shall-hunt`.

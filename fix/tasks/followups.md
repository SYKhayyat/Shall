# Two leftovers from the fix round

Work only in /home/shaul/shall-hunt/fix/batch (git worktree, branch fix/batch, pushed to main). Read CLAUDE.md first.
Fix the whole family; no legacy. No code from guesswork: confirm each problem in the source first, and if it is not real, say why.

1. Issue fix/issues/Shall-338.md (in /home/shaul/shall-hunt). The fix records each placement as it happens
   (`extras::record_placed`), but firewall openings are still only recorded by `reconcile`, so a firewall apply that
   fails partway leaves the already-opened ports unrecorded and never closed. Record them as they are opened.
2. Issue fix/issues/Shall-341.md. A `dir:` dry run on a path under a symlink loop (or whose parent is a file) still
   prints "would create" although the real run refuses. Make the dry run report the same refusal, without creating anything.

Add a regression test for each. Cargo env: CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/shaul/shall-hunt/fix/target.
You are the only one running cargo. Run build, the relevant tests, clippy (--all-targets --all-features --locked -- -D warnings)
and fmt. Commit by path, subject ending in (#338) or (#341). Do not push. Write fix/reports/followups.md.

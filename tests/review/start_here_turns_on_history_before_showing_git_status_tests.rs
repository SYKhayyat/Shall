//! **"Your first change" ended at `shall git status` without ever turning history on.**
//!
//! `shall init` scaffolds the config and never runs `git init`; `shall git status` in a fresh
//! config prints "Not a git repo yet. Run `shall git init` …", and `sync` only auto-commits
//! inside a repository. The step-by-step sequence has to include `shall git init` before the
//! first change for the promised commit view to exist.

#[test]
fn start_here_turns_on_history_before_showing_git_status() {
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/start-here.md"))
        .expect("docs/start-here.md");
    let steps = page
        .split_once("## Your first change")
        .expect("start-here's first-change section moved")
        .1;

    let init = steps
        .find("`shall git init`")
        .expect("the first-change sequence never runs `shall git init`, so its `shall git status` prints \"Not a git repo yet\"");
    let status = steps
        .find("`shall git status`")
        .expect("the first-change sequence no longer ends at `shall git status`");
    assert!(
        init < status,
        "`shall git init` has to come before `shall git status` in the first-change sequence"
    );
}

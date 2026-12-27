//! **Every command Shall builds is argv, and a shell is the exception with a reason** (`C63`).
//!
//! A shell turns text into code, so the question for each place that starts one is *whose text
//! reaches it*. This table answers that once per file, and the test fails on a file that starts a
//! shell without a row — which is how the next one gets its reason written down rather than
//! inherited by habit. A row whose file no longer starts a shell fails too, so the table cannot
//! keep exempting a site that has gone.

use std::path::{Path, PathBuf};

/// File (relative to `src/`) → whose text the shell is handed.
const SHELL_SITES: &[(&str, &str)] = &[
    (
        "app/ui/history.rs",
        "the history browser's `:!` line: typed at the terminal, echoed before it runs",
    ),
    (
        "app/bisect.rs",
        "`bisect --test`: the oracle command the user typed on the command line",
    ),
    (
        "app/sandbox.rs",
        "the Windows Sandbox feature probe: one fixed `Get-WindowsOptionalFeature` command \
         written in Shall's own code, so no manifest or package text reaches it",
    ),
    (
        "app/apply/execs.rs",
        "an `exec:` script from the user's own manifest, gated by the approval ledger",
    ),
    (
        "core/rhai_stdlib.rs",
        "`sh()` in a user's Rhai script: their committed file, gated by the ledger",
    ),
    (
        "model/script.rs",
        "a hook script file the user wrote, run by path under the approval ledger",
    ),
    (
        "backends/registry/system.rs",
        "Shall's own repo-file edits; the only substitutions are `{url}` and `{name_component}`, \
         which `reject_shell_meta` vets before they are spliced",
    ),
    (
        "backends/generic/install.rs",
        "the `presence_guard` script for a generic backend row: manager argv and package names \
         are shell-quoted by `shell_word`, and the script only runs the row's own `list`, a fixed \
         filter from `parsers/installed_names.rs` and grep",
    ),
];

/// The spellings that start a shell. A new one is a new row here, which is the point.
const SPAWNS: &[&str] = &[
    "new(\"sh\")",
    "new(\"cmd\")",
    "new(\"bash\")",
    "new(\"/bin/sh\")",
    "new(\"/bin/bash\")",
    "new(\"powershell\")",
    "new(\"pwsh\")",
    "new(\"cmd.exe\")",
    "\"sh\".to_string()",
    "Some(\"sh\".into())",
];

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn a_shell_is_spawned_only_where_a_reason_is_on_the_table() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&src, &mut files);

    let mut spawning = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        if SPAWNS.iter().any(|s| code.contains(s)) {
            let rel = f
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            spawning.push(rel);
        }
    }

    let unlisted: Vec<_> = spawning
        .iter()
        .filter(|f| !SHELL_SITES.iter().any(|(s, _)| s == f))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these files start a shell and the table does not say whose text reaches it: \
         {unlisted:?}. Build argv instead, or add a row naming the text's source."
    );

    let gone: Vec<_> = SHELL_SITES
        .iter()
        .filter(|(s, _)| !spawning.iter().any(|f| f == s))
        .map(|(s, _)| s)
        .collect();
    assert!(
        gone.is_empty(),
        "these rows exempt files that no longer start a shell; delete them: {gone:?}"
    );
}

use super::*;

/// **The sandboxed arm spawns the real program, never the deployed shim.**
///
/// A shim is a copy of this binary named after the tool and sitting first on PATH. The standard
/// arm resolves the name through `real_program` to skip it; the sandboxed arm handed the bare
/// name to `Sandbox::run`, which resolved it back to the shim and re-entered Shall once per turn
/// for ever (#625). `real_program_on` is pinned by its own tests; this pins the caller.
#[test]
fn the_sandbox_branch_resolves_the_command_through_real_program() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app/run.rs"),
    )
    .expect("src/app/run.rs is readable");
    let start = source
        .find("let status = if sandbox_requested {")
        .expect("the sandboxed arm must stay findable — the answer is in what it launches");
    let branch = &source[start..];
    let end = branch
        .find("self.execute_standard(command, args)")
        .expect("the standard arm must stay findable after the sandboxed one");
    let branch = &branch[..end];
    let code = branch
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        code.contains("real_program(command)"),
        "the sandboxed arm does not resolve the command through `real_program`, so a deployed \
         shim on PATH is what the sandbox spawns:\n{branch}"
    );
    assert!(
        !code.contains("command.to_string()"),
        "the sandboxed arm still hands the unresolved name to the launcher:\n{branch}"
    );
}

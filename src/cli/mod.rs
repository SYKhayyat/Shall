pub mod args;

/// Re-export all primary CLI structures for binary consumption.
///
/// Resolves E0432: Ensuring 3.6.0 subcommands are visible to the crate root.
pub use args::{
    Cli,
    Commands,
    ConfigArgs,
    ConfigCommand,
    FleetArgs,
    GitArgs,
    GitCommand,
    HooksArgs,
    HooksCommand,
    LockScope,
    // New for v3.6.0
    ModuleArgs,
    ModuleCommand,
    ProfileArgs,
    ProfileCommand,
    RepoArgs,
    RepoCommand,
    ScheduleArgs,
    ScheduleCommand,
    ServiceArgs,
    ServiceCommand,
    Shell,
    SnapshotArgs,
    SnapshotCommand,
};

use clap::Command;

/// Generates shell completion scripts for the Shall CLI.
///
/// Supported Shells:
/// - Bash
/// - Zsh
/// - Fish
/// - PowerShell
/// - Elvish
/// - NuShell
///
/// Usage: `shall completions <shell>`
pub fn generate_completions(shell: args::Shell, cmd: &mut Command) {
    // **Generated into a buffer, then printed.** `clap_complete::generate` writes straight to the
    // handle it is given and `expect()`s every write, so `shall completions bash | head -1` — or
    // any reader that goes away, or a full disk — panicked with `failed to write completion
    // file`, which is not the standard library's "failed printing to stdout" and so is not the
    // panic `core::stdio` answers. The release profile is `panic = "abort"`: that panic was a
    // SIGABRT and a core dump, and every harness pipe that closed on the first line left one on
    // the operator's machine (#159). `print!` here reports a closed stdout the way the hook reads.
    let mut buf: Vec<u8> = Vec::new();
    match shell.builtin() {
        Some(builtin) => clap_complete::generate(builtin, cmd, "shall", &mut buf),
        // NuShell's generator lives in its own crate but plugs into the same API.
        None => clap_complete::generate(clap_complete_nushell::Nushell, cmd, "shall", &mut buf),
    }
    print!("{}", String::from_utf8_lossy(&buf));
}

/// Every word that names a subcommand, aliases included. Read from the parser, so it cannot fall
/// behind it.
pub fn subcommand_names() -> &'static std::collections::HashSet<String> {
    static NAMES: std::sync::LazyLock<std::collections::HashSet<String>> =
        std::sync::LazyLock::new(|| {
            <Cli as clap::CommandFactory>::command()
                .get_subcommands()
                .flat_map(|s| {
                    std::iter::once(s.get_name().to_string())
                        .chain(s.get_all_aliases().map(|a| a.to_string()))
                })
                .collect()
        });
    &NAMES
}

//! A closed stdout on a Deferred command is still a cut-off run.
//!
//! `main` told the closed-stdout hook whether the run changes the machine through
//! `Commands::writes`, which answers "does this hold the whole-run lock" — `Deferred` commands
//! write, but take the lock later, so `writes()` is false for `watch`, `shell`, `run`,
//! `history` and `self-upgrade`. A `shell` that provisioned packages and then lost its reader
//! exited 0 as a result.

use clap::Parser;
use shall::cli::{Cli, Commands};

fn command(args: &[&str]) -> Commands {
    Cli::try_parse_from(std::iter::once("shall").chain(args.iter().copied()))
        .unwrap_or_else(|e| panic!("`shall {}` did not parse: {e}", args.join(" ")))
        .command
}

#[test]
fn a_deferred_command_changes_the_machine() {
    for args in [
        vec!["watch", "--once"],
        vec!["shell"],
        vec!["run", "--", "true"],
        vec!["history"],
        vec!["self-upgrade"],
    ] {
        let cmd = command(&args);
        assert!(
            cmd.changes_the_machine(),
            "`shall {}` can change the machine, and a closed stdout on it would report success",
            args.join(" ")
        );
    }
}

#[test]
fn a_reader_does_not_change_the_machine() {
    for args in [vec!["check"], vec!["plan"], vec!["list"]] {
        let cmd = command(&args);
        assert!(
            !cmd.changes_the_machine(),
            "`shall {}` is a read-only run whose closed stdout keeps the quiet exit",
            args.join(" ")
        );
    }
}

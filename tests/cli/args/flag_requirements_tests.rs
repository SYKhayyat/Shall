//! Flags that only mean something beside another flag, and values with only one vocabulary.
//!
//! clap is the place these are refused: a flag accepted and silently ignored gives the user a
//! run that claimed to do something it never did.

use clap::Parser;
use shall::cli::Cli;

fn parses(args: &[&str]) -> bool {
    Cli::try_parse_from(std::iter::once("shall").chain(args.iter().copied())).is_ok()
}

/// `upgrade --test` is `--canary`'s health check. Without `--canary` it ran the ordinary
/// upgrade and never ran the check.
#[test]
fn upgrade_test_requires_canary() {
    assert!(
        !parses(&["upgrade", "--test", "true"]),
        "`upgrade --test` without `--canary` parsed"
    );
    assert!(
        !parses(&["upgrade", "--all", "--test", "true"]),
        "`upgrade --all --test` without `--canary` parsed"
    );
    assert!(parses(&["upgrade", "--canary", "--test", "true"]));
    assert!(parses(&["upgrade", "--canary"]));
}

/// `--sync` (drifted hosts only) and `--apply` (every reachable host) are different scopes;
/// accepting both silently ran `--apply`.
#[test]
fn fleet_sync_and_apply_conflict() {
    assert!(
        !parses(&["fleet", "--sync", "--apply", "a.example"]),
        "`fleet --sync --apply` parsed"
    );
    assert!(parses(&["fleet", "--sync", "a.example"]));
    assert!(parses(&["fleet", "--apply", "a.example"]));
}

/// `hooks shell-init` writes wrappers for three shells. Any other word used to fall through
/// to bash-shaped output labelled with its own name.
#[test]
fn hooks_shell_init_refuses_a_shell_it_cannot_write_wrappers_for() {
    for word in ["tcsh", "powershell", "nu"] {
        assert!(
            !parses(&["hooks", "shell-init", word]),
            "`hooks shell-init {word}` parsed"
        );
    }
    for shell in ["bash", "zsh", "fish"] {
        assert!(
            parses(&["hooks", "shell-init", shell]),
            "`hooks shell-init {shell}` was refused"
        );
    }
    assert!(parses(&["hooks", "shell-init"]));
}

/// The global `--yes` records itself before the subcommand; the handlers read `config.yes` so
/// the earlier position is not dropped. The trailing spelling belongs to the subcommand's own
/// flag and still parses.
#[test]
fn yes_parses_before_and_after_the_subcommand() {
    for args in [
        &["--yes", "bisect", "--test", "exit 0"][..],
        &["--yes", "execute", "plan.json"][..],
    ] {
        let cli = Cli::try_parse_from(std::iter::once("shall").chain(args.iter().copied()))
            .unwrap_or_else(|e| panic!("{args:?} failed to parse: {e}"));
        assert!(cli.yes, "the global `--yes` was not recorded for {args:?}");
    }
    for args in [
        &["bisect", "--test", "exit 0", "--yes"][..],
        &["execute", "plan.json", "--yes"][..],
    ] {
        assert!(parses(args), "{args:?} failed to parse");
    }
}

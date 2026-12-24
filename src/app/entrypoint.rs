use clap::{CommandFactory, Parser};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;

/// How much Shall says about itself, from argv alone.
///
/// Every reader here takes `OsString`, because `std::env::args()` panics on the first argument
/// that is not UTF-8 and this process is the one a shim re-enters with somebody else's argv.
/// A token that is not UTF-8 cannot be one of these spellings, so it is skipped rather than
/// converted — decoding it lossily first would let a mangled byte pretend to be `--quiet`.
pub fn log_level_from_argv(argv: &[OsString]) -> &'static str {
    let mut verbosity = 0u8;
    for arg in argv.iter().skip(1) {
        let Some(arg) = arg.to_str() else {
            continue;
        };
        match arg {
            "--quiet" => return "error",
            "--verbose" => verbosity += 1,
            "--" => break,
            _ if arg.starts_with('-') && !arg.starts_with("--") && arg.len() == 2 => {
                if arg.contains('q') {
                    return "error";
                }
                verbosity += arg.matches('v').count() as u8;
            }
            _ if arg.starts_with('-') && !arg.starts_with("--") => {
                if arg.starts_with("-c") {
                    continue;
                }
                if arg.contains('q') {
                    return "error";
                }
                verbosity += arg.matches('v').count() as u8;
            }
            _ => {}
        }
    }
    match verbosity {
        0 => "warn",
        1 => "info",
        _ => "debug",
    }
}

/// Global flags that take a separate-argument value, asked of clap rather than hand-listed.
pub fn global_value_flags() -> HashSet<String> {
    let mut out = HashSet::new();
    for a in <crate::cli::Cli as CommandFactory>::command().get_arguments() {
        if !matches!(
            a.get_action(),
            clap::ArgAction::Set | clap::ArgAction::Append
        ) {
            continue;
        }
        if let Some(l) = a.get_long() {
            out.insert(format!("--{}", l));
        }
        if let Some(c) = a.get_short() {
            out.insert(format!("-{}", c));
        }
    }
    out
}

/// Index of the subcommand token in argv, skipping leading global flags and their values.
pub fn find_subcommand_index(argv: &[OsString]) -> Option<usize> {
    let value_flags = global_value_flags();
    let mut i = 1;
    while i < argv.len() {
        // Not a flag spelling, so it cannot be a flag or a flag's value: it is the subcommand
        // slot, and whatever it is gets handed on untouched.
        let Some(a) = argv[i].to_str() else {
            return Some(i);
        };
        if a == "--" {
            return if i + 1 < argv.len() {
                Some(i + 1)
            } else {
                None
            };
        }
        if a.starts_with('-') {
            if value_flags.contains(a) {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            return Some(i);
        }
    }
    None
}

/// Rewrite argv by expanding a user command alias in the subcommand slot.
pub fn expand_command_aliases(
    argv: Vec<OsString>,
    aliases: &HashMap<String, String>,
    known: &HashSet<String>,
) -> Vec<OsString> {
    let Some(idx) = find_subcommand_index(&argv) else {
        return argv;
    };
    // An alias name is a UTF-8 key in a config file, so a token that is not UTF-8 cannot name
    // one — and comparing it through a lossy view would let a mangled byte match an alias.
    let Some(cmd) = argv[idx].to_str() else {
        return argv;
    };
    if known.contains(cmd) {
        return argv;
    }
    if let Some(expansion) = aliases.get(cmd) {
        let mut out = Vec::with_capacity(argv.len() + 2);
        out.extend(argv[..idx].iter().cloned());
        out.extend(expansion.split_whitespace().map(OsString::from));
        out.extend(argv[idx + 1..].iter().cloned());
        return out;
    }
    argv
}

/// Plan a user-defined verb into the per-step argv it runs.
pub fn plan_user_verb(
    argv: &[OsString],
    verbs: &HashMap<String, Vec<String>>,
    known: &HashSet<String>,
) -> Option<Result<Vec<Vec<OsString>>, String>> {
    let idx = find_subcommand_index(argv)?;
    let cmd = argv[idx].to_str()?;
    if known.contains(cmd) {
        return None;
    }
    let steps = verbs.get(cmd)?;
    if argv.len() > idx + 1 {
        let given: Vec<String> = argv[idx + 1..]
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        return Some(Err(format!(
            "the verb `{}` takes no arguments, but `{}` was given.\n  \
             A verb is a fixed sequence of built-in commands (U35). To vary a step, edit the \
             `[verbs]` entry.",
            cmd,
            given.join(" ")
        )));
    }

    let leading = &argv[1..idx];
    let leading_words: Vec<String> = leading
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let mut planned = Vec::with_capacity(steps.len());
    for step in steps {
        let tokens: Vec<String> = step.split_whitespace().map(|s| s.to_string()).collect();
        let Some(first) = tokens.first() else {
            return Some(Err(format!(
                "the verb `{}` has an empty step. Every step must be a built-in command.",
                cmd
            )));
        };
        if !known.contains(first) {
            return Some(Err(format!(
                "the verb `{}` step `{}` is not a built-in command.\n  \
                 A user verb may only compose built-in commands (U35). Running an arbitrary \
                 command from a verb is `exec:`'s job and is off by default (U33).",
                cmd, first
            )));
        }
        if let Some(flag) = first_global_flag(&tokens[1..], &global_posture_flags()) {
            return Some(Err(format!(
                "the verb `{}` step `{}` carries `{}`, which is a global flag.\n  \
                 A step's own flags configure that step (`upgrade --all`); the run's posture \
                 belongs before the verb name, where it applies to every step: \
                 `shall{} {}`. On a step it was silently dropped.",
                cmd,
                tokens.join(" "),
                flag,
                if leading.is_empty() {
                    String::new()
                } else {
                    format!(" {}", leading_words.join(" "))
                },
                cmd
            )));
        }
        let mut one = Vec::with_capacity(1 + leading.len() + tokens.len());
        one.push(argv[0].clone());
        one.extend(leading.iter().cloned());
        one.extend(tokens.iter().map(OsString::from));
        if let Err(e) = crate::cli::Cli::try_parse_from(&one) {
            return Some(Err(format!(
                "the verb `{}` step `{}` is not a valid command line: {e}",
                cmd,
                tokens.join(" ")
            )));
        }
        planned.push(one);
    }
    Some(Ok(planned))
}

/// The run-posture flag spellings, asked of clap rather than listed by hand.
pub fn global_posture_flags() -> HashSet<String> {
    let mut out = HashSet::new();
    for a in <crate::cli::Cli as CommandFactory>::command().get_arguments() {
        if !a.is_global_set() {
            continue;
        }
        if let Some(l) = a.get_long() {
            out.insert(format!("--{l}"));
        }
        if let Some(c) = a.get_short() {
            out.insert(format!("-{c}"));
        }
    }
    out
}

fn first_global_flag(tokens: &[String], globals: &HashSet<String>) -> Option<String> {
    for tok in tokens {
        let bare = if let Some(rest) = tok.strip_prefix("--") {
            Some(format!("--{}", rest.split('=').next().unwrap_or(rest)))
        } else if let Some(shorts) = tok.strip_prefix('-').filter(|s| !s.is_empty()) {
            shorts.chars().next().map(|c| format!("-{c}"))
        } else {
            None
        };
        if let Some(name) = bare {
            if globals.contains(&name) {
                return Some(tok.clone());
            }
        }
    }
    None
}

/// The per-run settings a command's own `Cli` promotes into process config beyond the shared
/// leading flags, and whether anything changed.
///
/// One function because there are two entry points that load a config: `load_and_merge_config`
/// reads it for the single command, and `run_user_verb` must read it again for every step — a
/// promotion wired into only one of them is a flag that does nothing in the other.
/// The config a user-verb step runs with, when that step carries a per-run setting the config
/// merged at startup does not. `None` means the step changes nothing.
pub fn step_config(
    base: &crate::config::Config,
    cli: &crate::cli::Cli,
) -> Option<crate::config::Config> {
    let mut probe = base.clone();
    if !apply_step_overrides(&mut probe, cli) {
        return None;
    }
    Some(probe)
}

pub fn apply_step_overrides(config: &mut crate::config::Config, cli: &crate::cli::Cli) -> bool {
    let before = (config.purge_this_run, config.dry_run);
    // `apply --purge` is a `[remove] purge` for this run only.
    if let crate::cli::Commands::Apply { purge: true, .. } = cli.command {
        config.purge_this_run = true;
    }
    // A script export is a preview that is kept, so the executor must start in preview. The
    // native NixOS module manifest shares the word `nix` and is a real output like the other
    // native formats whenever no source flag names a script source (`#167`).
    if let crate::cli::Commands::Export {
        format: Some(word),
        from_declaration,
        from_scan,
        ..
    } = &cli.command
    {
        if let Some(fmt) = crate::app::bootstrap::Format::parse(word) {
            let native_nix =
                fmt == crate::app::bootstrap::Format::Nix && !*from_declaration && !*from_scan;
            if !native_nix {
                config.dry_run = true;
            }
        }
    }
    before != (config.purge_this_run, config.dry_run)
}

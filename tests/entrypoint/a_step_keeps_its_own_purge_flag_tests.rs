//! A later step's own flag is promoted into process config for that step.
//!
//! `run_user_verb` merged config from the first step only, and `apply --purge` is a
//! subcommand-own flag promoted at merge time (`config.purge_this_run`). So a verb whose second
//! step was `apply --delete --purge apt:vim` ran with the flag silently dropped.
//! `apply_step_overrides` is the one function both entry points read for that promotion.

use clap::Parser;
use shall::app::entrypoint::{apply_step_overrides, plan_user_verb};
use shall::cli::Cli;
use shall::config::Config;
use std::collections::{HashMap, HashSet};

fn argv(parts: &[&str]) -> Vec<std::ffi::OsString> {
    parts.iter().map(std::ffi::OsString::from).collect()
}

fn builtins() -> HashSet<String> {
    ["sync", "apply"].into_iter().map(String::from).collect()
}

#[test]
fn a_verbs_second_step_keeps_its_own_purge_flag() {
    let v: HashMap<String, Vec<String>> = [(
        "purgevim".to_string(),
        vec![
            "sync".to_string(),
            "apply --delete --purge apt:vim".to_string(),
        ],
    )]
    .into_iter()
    .collect();
    let steps = plan_user_verb(&argv(&["shall", "purgevim"]), &v, &builtins())
        .expect("a verb")
        .expect("a valid plan");
    let parsed: Vec<Cli> = steps
        .iter()
        .map(|s| Cli::try_parse_from(s).expect("every step parses"))
        .collect();

    let mut config = Config::default();
    // The first step promotes nothing; the second promotes `purge` for its own run.
    assert!(!apply_step_overrides(&mut config, &parsed[0]));
    assert!(!config.purge_this_run, "`sync` asked for a purge");
    assert!(
        apply_step_overrides(&mut config, &parsed[1]),
        "the second step's `apply --purge` was not promoted"
    );
    assert!(
        config.purge_this_run,
        "the second step's `apply --purge` was dropped at dispatch"
    );
}

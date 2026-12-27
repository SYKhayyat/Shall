pub mod archive;
pub mod file;
pub mod progress;
pub mod regex_cache;
pub mod style;
pub mod text;

use std::path::PathBuf;

pub use archive::extract_archive;
pub use file::{
    bin_destination, deploy_executable, ensure_deployable, ensure_dir, read_lines_filtered,
    remove_deployed_path, strip_archive_suffixes,
};
pub use progress::{create_progress_reporter, ProgressHandle, ProgressReporter};

/// An environment variable whose value is present and has content. Present-but-empty is not
/// set, the rule `safe_data_dir` states and every override in the program shares.
pub fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Repository a `self-upgrade` installs from: explicit `--git`, else a non-empty `$SHALL_REPO`,
/// else the upstream default. The environment is an argument so the empty-value rule is
/// assertable without touching the process.
pub fn self_upgrade_repo_from(git: Option<&str>, env_repo: Option<&str>) -> String {
    git.map(|s| s.to_string())
        .or_else(|| {
            env_repo
                .filter(|v| !v.trim().is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "https://github.com/SYKhayyat/Shall".to_string())
}

pub fn safe_data_dir() -> PathBuf {
    // `SHALL_DATA_DIR` overrides the OS data dir outright (used as-is, no `shall` suffix). This
    // lets a test harness or CI run against a throwaway, isolated state registry so it never
    // touches — or accumulates in — the user's real global state, and so a system-global
    // `prune` only ever sees the packages that run installed.
    //
    // **Present-but-empty is not "set".** The setter side filters empty values; reading one
    // unfiltered relocated the data root to the current directory, where `shall.lock` and
    // friends materialized mid-repo. Same rule both sides.
    if let Some(dir) = std::env::var_os("SHALL_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("shall")
}

pub fn safe_config_dir() -> PathBuf {
    // `SHALL_CONFIG_DIR` overrides the OS config dir outright (see `safe_data_dir`), and
    // **present-but-empty is not "set"** — the rule `safe_data_dir` states and this function
    // did not apply. `SHALL_CONFIG_DIR=` resolved the repo to the empty path, so `shall path`
    // printed a blank line and every write landed relative to the working directory.
    if let Some(dir) = std::env::var_os("SHALL_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    config_base_dir().join("shall")
}

/// The platform's config root before `shall` is appended to it. The known-folder lookup is
/// `dirs::config_dir()`; when it answers nothing the fallback is `$HOME/.config` — never the
/// working directory, because a settings path relative to the cwd moves between invocations.
/// The working directory is the last resort only when no home exists either.
pub fn config_base_dir() -> PathBuf {
    if let Some(known) = dirs::config_dir() {
        return known;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    fallback_config_base(crate::core::account::home(), cwd).0
}

/// The fallback and the name of what decided it, with the environment injected so a test can
/// state the answer rather than inherit it from the machine running the suite.
pub fn fallback_config_base(home: Option<PathBuf>, cwd: PathBuf) -> (PathBuf, &'static str) {
    match home {
        Some(home) => (home.join(".config"), "$HOME/.config"),
        None => (cwd.join(".config"), "the current directory"),
    }
}

/// Which variable decided the platform config directory, for `shall path --explain`.
///
/// `dirs::config_dir()` is the authority on the *path*; this names the input behind it,
/// because "the built-in default" withholds the one fact a reader needs when the directory is
/// not where they expected — which variable to change. `$XDG_CONFIG_HOME` outranks
/// `$HOME/.config` on Linux, so `HOME=` alone moves nothing (`#219`), and the answer sat in a
/// test comment before it was anywhere a user would look.
///
/// A relative or empty `$XDG_CONFIG_HOME` is ignored, which is the XDG rule and what `dirs`
/// implements — so this function follows the same precedence rather than inventing a second.
/// `the_explanation_names_the_variable_that_decided_it` ties the two together against the real
/// binary, so a change in `dirs` cannot leave this reporting a variable that decided nothing.
pub fn config_dir_source() -> &'static str {
    config_dir_source_from(&|name| std::env::var_os(name))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn config_dir_source_from(get: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> &'static str {
    if get("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .is_some_and(|p| p.is_absolute())
    {
        return "$XDG_CONFIG_HOME";
    }
    if get("HOME").filter(|v| !v.is_empty()).is_some() {
        return "$HOME/.config";
    }
    "the platform config directory"
}

#[cfg(target_os = "macos")]
pub fn config_dir_source_from(_get: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> &'static str {
    "$HOME/Library/Application Support"
}

#[cfg(windows)]
pub fn config_dir_source_from(_get: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> &'static str {
    // `%APPDATA%` is the folder `dirs::config_dir()` asks for — **unless it could not be read at
    // all**, and then `safe_config_dir` falls back to `$HOME/.config` and that is what decided.
    // Measured on the `x86_64-pc-windows-msvc` runner, where the known-folder lookup came back
    // empty and `--explain` said `%APPDATA%` over a path under `$HOME`. An explanation that names
    // a variable which decided nothing is the defect `#219` is about, in a smaller place.
    if dirs::config_dir().is_some() {
        "%APPDATA%"
    } else if crate::core::account::home().is_some() {
        "$HOME/.config"
    } else {
        "the current directory"
    }
}

// `refresh_path` was here, with a doc comment asserting that "backends that install a toolchain
// (mise, cargo) must call this before running hooks that invoke it". **Nothing called it, and
// there is no `cargo.rs`, since-deleted** — so either the bug it describes is live and this
// never guarded it,
// or the requirement is fiction. Deleting it makes that an open question instead of a solved
// one: a helper nobody calls, documented as mandatory, reads as coverage from every angle
// except the only one that counts.
//
// The live PATH mechanism is `executor::forget_path_lookups`, which drops the memo after
// Shall installs a manager — a different problem, and one with callers.

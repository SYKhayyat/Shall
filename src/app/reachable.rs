//! A package that installed and cannot be run.
//!
//! `shall apply pub:sass` succeeds, `shall list` agrees, and typing `sass` answers "command
//! not found" — because `~/.pub-cache/bin` is not on `PATH` and nothing ever said so. Shall
//! reported success for a package the user cannot invoke, which is the same event as a failed
//! install everywhere it matters and is reported as the opposite.
//!
//! Every per-user ecosystem has this shape: the manager installs into a directory under `$HOME`
//! and leaves putting it on `PATH` to you. System managers do not — `apt` writes to `/usr/bin`,
//! which is on every `PATH` by definition — so this says nothing about them.
//!
//! One place and one check on the shared path, not a check per backend. Eleven copies of a
//! `~/.x/bin` string is eleven chances to disagree, and the eleventh is the one that stays
//! wrong.
//!
//! **A convention is only usable where there is one.** The first version of this file cleared
//! `npm`/`yarn`/`pnpm`/`bun` as "they shim into a directory their own installer wires up", and
//! CI falsified that for yarn on 2026-07-29 — an install that passed `list` and left the binary
//! unreachable. Those managers are asked instead, because the answer is decided by how the
//! manager itself was installed and no constant is right on two machines.

use crate::config::Config;
use crate::core::CommandExecutor;
use std::path::{Path, PathBuf};

/// Every directory that would answer "where did that executable go", most authoritative first.
///
/// Empty means "not this manager's problem": either it installs into a system directory, or it
/// installs no executables at all.
///
/// Three kinds of answer, and the difference matters:
///
/// - **Shall's own deploy directory** for the artifact backends. It is `[bin_dir]` and nothing
///   else, so the sentence this file prints cannot name a directory the deploy did not use.
/// - **The tool's own answer**, for the managers whose global directory is decided by how they
///   were installed, or by which switch is selected. `yarn global bin` reads `…\scoop\apps\yarn\current\global\bin` on the
///   developer's box and `%LOCALAPPDATA%\Yarn\bin` on a clean runner; a constant would be wrong
///   on one of them, and was.
/// - **The ecosystem's convention**, for the managers that have one, with the environment
///   variable first: a user who set `GOBIN` or `GEM_HOME` has already answered this question and
///   a hard-coded `~/go/bin` would contradict them.
///
/// More than one entry means the answer is genuinely ambiguous (npm's prefix), and any one of
/// them being on `PATH` is enough to stay quiet — a warning that fires on a machine that is
/// fine is how the real one gets ignored.
pub async fn user_bin_dirs(backend: &str, cfg: &Config, exec: &CommandExecutor) -> Vec<PathBuf> {
    if deploys_through_shall(backend) {
        return vec![cfg.bin_dir.clone()];
    }
    if let Some(dirs) = asks_the_tool(backend, exec).await {
        return dirs;
    }
    if backend == "go" {
        // One implementation of "where does `go install` put it", shared with the backend that
        // has to find the binary afterwards. Two readings of `GOPATH` is two answers.
        return crate::backends::go::install_bin_dir(exec)
            .await
            .into_iter()
            .collect();
    }
    conventional_bin_dir(backend).into_iter().collect()
}

/// The backends whose executables Shall itself deploys, into `[bin_dir]`.
fn deploys_through_shall(backend: &str) -> bool {
    matches!(backend, "github" | "web" | "appimage" | "shim")
}

/// The managers that know where their own global directory is, and are the only ones who do.
///
/// A tool that cannot answer — not installed, or a version without the subcommand (yarn berry
/// dropped `global`) — produces no candidates and therefore no warning. Claiming a directory
/// nobody confirmed is how a warning starts being wrong.
async fn asks_the_tool(backend: &str, exec: &CommandExecutor) -> Option<Vec<PathBuf>> {
    let (prog, args): (&str, &[&str]) = match backend {
        "yarn" => ("yarn", &["global", "bin"]),
        "pnpm" => ("pnpm", &["bin", "-g"]),
        "bun" => ("bun", &["pm", "bin", "-g"]),
        "npm" => ("npm", &["prefix", "-g"]),
        // opam's directory belongs to the current switch, so there is no constant to write:
        // `/root/.opam/default/bin` here, something else on a machine with another switch
        // selected, and nothing at all without one. Measured in the `tools` image 2026-07-29,
        // where `opam install -y ocamlfind` succeeded and `ocamlfind` was on nobody's PATH —
        // opam expects `eval $(opam env)`, which a declaration cannot do for you.
        "opam" => ("opam", &["var", "bin"]),
        // gem's directory carries the Ruby ABI/version segment (`~/.local/share/gem/ruby/3.3.0/bin`),
        // which cannot be spelled as a constant; the tool knows its own answer.
        "gem" => ("gem", &["env", "executables"]),
        _ => return None,
    };
    let out = exec.run_output(prog, args, false).await.ok()?;
    let dir = first_absolute_path(&out)?;
    Some(npm_prefix_candidates(backend, dir))
}

/// `npm prefix -g` prints the prefix, not the bin directory: executables land in `<prefix>`
/// on Windows and `<prefix>/bin` everywhere else. Both are candidates, so the platform rule
/// being wrong somewhere cannot produce a warning about a machine that is fine.
pub fn npm_prefix_candidates(backend: &str, dir: PathBuf) -> Vec<PathBuf> {
    if backend != "npm" {
        return vec![dir];
    }
    if cfg!(windows) {
        vec![dir.clone(), dir.join("bin")]
    } else {
        vec![dir.join("bin"), dir]
    }
}

/// The first line of a tool's output that is an absolute path.
///
/// Line-by-line rather than "trim the whole thing", because `yarn` prefixes its answer with
/// `warning …` lines often enough that reading the first line would report a warning as a
/// directory.
pub fn first_absolute_path(out: &str) -> Option<PathBuf> {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .find(|p| p.is_absolute())
}

/// Where a manager puts the executables it installs, for the managers whose answer is a
/// convention rather than a question you can ask.
pub fn conventional_bin_dir(backend: &str) -> Option<PathBuf> {
    conventional_bin_dir_with(
        backend,
        crate::core::account::home().as_deref(),
        &|k| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .map(PathBuf::from)
        },
        crate::core::account::host_platform(),
    )
}

/// [`conventional_bin_dir`] with the home, the environment and the platform injected, so the
/// per-platform defaults are assertable from any host.
///
/// The environment is read **before** requiring a home: `CARGO_HOME=/opt/cargo` answers the
/// question on its own, and an unmapped UID does not unset it. Only the arms whose answer is
/// `home/…` need the home.
pub fn conventional_bin_dir_with(
    backend: &str,
    home: Option<&Path>,
    env: &dyn Fn(&str) -> Option<PathBuf>,
    platform: crate::core::account::Platform,
) -> Option<PathBuf> {
    use crate::core::account::Platform;
    let home = || -> Option<&Path> { home };

    Some(match backend {
        "cargo" => env("CARGO_INSTALL_ROOT")
            .or_else(|| env("CARGO_HOME"))
            .map(|p| p.join("bin"))
            .or_else(|| home().map(|h| h.join(".cargo").join("bin")))?,
        "gem" => env("GEM_HOME").map(|p| p.join("bin")).or_else(|| {
            home().map(|h| {
                h.join(".local")
                    .join("share")
                    .join("gem")
                    .join("ruby")
                    .join("bin")
            })
        })?,
        "pub" => env("PUB_CACHE")
            .map(|p| p.join("bin"))
            .or_else(|| match platform {
                Platform::Windows => env("LOCALAPPDATA")
                    .map(|p| p.join("Pub").join("Cache").join("bin"))
                    .or_else(|| {
                        home().map(|h| {
                            h.join("AppData")
                                .join("Local")
                                .join("Pub")
                                .join("Cache")
                                .join("bin")
                        })
                    }),
                _ => home().map(|h| h.join(".pub-cache").join("bin")),
            })?,
        "nimble" => home()?.join(".nimble").join("bin"),
        "luarocks" => home()?.join(".luarocks").join("bin"),
        "mix" => home()?.join(".mix").join("escripts"),
        "stack" => home()?.join(".local").join("bin"),
        "krew" => home()?.join(".krew").join("bin"),
        "pipx" => env("PIPX_BIN_DIR").or_else(|| home().map(|h| h.join(".local").join("bin")))?,
        "composer" => env("COMPOSER_HOME")
            .map(|p| p.join("vendor").join("bin"))
            .or_else(|| match platform {
                Platform::Windows => env("APPDATA")
                    .map(|p| p.join("Composer").join("vendor").join("bin"))
                    .or_else(|| {
                        home().map(|h| {
                            h.join("AppData")
                                .join("Roaming")
                                .join("Composer")
                                .join("vendor")
                                .join("bin")
                        })
                    }),
                Platform::MacOs => home().map(|h| h.join(".composer").join("vendor").join("bin")),
                Platform::Unix => env("XDG_CONFIG_HOME")
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join("composer").join("vendor").join("bin"))
                    .or_else(|| {
                        home().map(|h| {
                            h.join(".config")
                                .join("composer")
                                .join("vendor")
                                .join("bin")
                        })
                    }),
            })?,
        _ => return None,
    })
}

/// Is `dir` one of the entries in `PATH`?
///
/// Reads the process's `PATH` once and asks the same question every other caller may ask,
/// so a test does not have to rewrite the process to exercise this predicate.
pub fn is_on_path(dir: &Path) -> bool {
    std::env::var_os("PATH").is_some_and(|path| is_on_path_at(&path, dir))
}

/// Is `dir` one of the entries in `path`?
///
/// Compared after `canonicalize`, so `~/go/bin` and `/home/u/go/bin/` and a `PATH` entry
/// reached through a symlink are one directory rather than three. A path that cannot be
/// canonicalised has not been created yet, and a directory that does not exist is not on
/// anyone's `PATH` — but the raw comparison still runs first, because a user may well have
/// added the entry before the manager created the directory.
pub fn is_on_path_at(path: &std::ffi::OsStr, dir: &Path) -> bool {
    let canonical = dir.canonicalize().ok();
    std::env::split_paths(path)
        .any(|p| p == dir || (canonical.is_some() && p.canonicalize().ok() == canonical))
}

/// The command that puts `dir` on `PATH`, in the form this platform actually takes.
///
/// `export PATH=…` on Windows is not a smaller fix, it is a wrong one: it names a shell the
/// user is not in and a syntax cmd and PowerShell both reject. A line someone has to translate
/// before they can run it is the "add it to your PATH" advice this warning exists to replace.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn how_to_add(dir: &Path) -> String {
    if cfg!(windows) {
        // `setx` expands and rewrites PATH through a legacy 1024-character buffer. Use a
        // PowerShell user-scope update instead; it reads the current value and writes the full
        // string without truncating long developer or CI PATHs.
        // The path sits inside PowerShell single quotes: there a quote is escaped by doubling,
        // and a backtick or double quote is literal.
        let path = dir.display().to_string().replace('\'', "''");
        format!(
            "powershell -NoProfile -Command \"[Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User') + ';{}', 'User')\"",
            path
        )
    } else {
        // The path is one literal word: inside double quotes a `$`, a backtick, a `"` or a
        // `\` is shell syntax, so a directory with one in its name would print a command that
        // adds a different directory. `$PATH` stays in double quotes so it still expands.
        format!(
            "export PATH={}:\"$PATH\"",
            crate::utils::text::shell_quote(&dir.display().to_string())
        )
    }
}

/// What a manager's own uninstall left behind, in the directories it installs executables into.
///
/// A file named exactly `name` or `name.<extension>` — exact or a dotted extension, never a
/// prefix, so removing `pv` does not accuse `pvx.cmd`. Directories that cannot be read are
/// skipped: a manager with no bin directory has left nothing there, and a permission problem is
/// not evidence of a launcher.
pub fn leftover_entries(dirs: &[PathBuf], name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.file_name();
            let Some(file) = file.to_str() else {
                continue;
            };
            let same = file == name
                || file
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('.'));
            if same {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// The sentence for a removal that left a launcher behind, or `None` when it left nothing.
///
/// **A removal that leaves a name resolving is not a removal, and Shall does not delete the
/// file.** The manager wrote it, and deleting what a manager wrote is the rule the removal guard
/// exists to stop — so the honest ending is to name the file, its directory, and the fact that
/// the name still answers. Measured on the Windows sweep: `nimble uninstall -y nimjson` returns
/// 0, drops the package from its own listing, and leaves `nimjson.cmd` in `~\.nimble\bin`, which
/// is on PATH.
pub async fn leftover_warning(
    backend: &str,
    name: &str,
    cfg: &Config,
    exec: &CommandExecutor,
) -> Option<String> {
    let dirs = user_bin_dirs(backend, cfg, exec).await;
    let left = leftover_entries(&dirs, name);
    if left.is_empty() {
        return None;
    }
    let resolves = dirs.iter().any(|d| is_on_path(d));
    let paths: Vec<String> = left.iter().map(|p| p.display().to_string()).collect();
    Some(format!(
        "`{backend}` removed `{name}`, but left {} behind{}.\n  The file is the manager's, not \
         Shall's, so Shall will not delete {}: remove it by hand if the name has to stop answering.",
        paths.join(", "),
        if resolves {
            " — that name still resolves on your PATH"
        } else {
            ""
        },
        if left.len() == 1 { "it" } else { "them" }
    ))
}

/// The sentence a user can act on, or `None` when there is nothing to say.
///
/// Names the directory and the exact command, because "add it to your PATH" is advice and a
/// line you can paste is a fix. A warning, never a refusal: the package really did install,
/// and the machine really is closer to the files than it was.
pub async fn unreachable_warning(
    backend: &str,
    cfg: &Config,
    exec: &CommandExecutor,
) -> Option<String> {
    let dirs = user_bin_dirs(backend, cfg, exec).await;
    if dirs.iter().any(|d| is_on_path(d)) {
        return None;
    }
    let dir = dirs.into_iter().next()?;
    Some(unreachable_sentence(backend, &dir))
}

/// The same warning for a directory the caller already knows — a shim placed for a named
/// account lands in that account's `bin_dir`, and the invoker's `cfg.bin_dir` is a different
/// directory that says nothing about where the file went.
pub fn unreachable_warning_at(backend: &str, dir: &Path) -> Option<String> {
    if is_on_path(dir) {
        return None;
    }
    Some(unreachable_sentence(backend, dir))
}

fn unreachable_sentence(backend: &str, dir: &Path) -> String {
    format!(
        "`{backend}` installs its executables into {}, which is not on your PATH — so what it \
         just installed will answer \"command not found\".\n  Put it on your PATH with:\n    {}",
        dir.display(),
        how_to_add(dir)
    )
}

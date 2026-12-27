// Package-manager INTERCEPTION — so `apt install`, `pacman -S`, `dnf install`, run by hand
// or by a script, are automatically recorded into Shall. "You don't have to use Shall to use
// Shall": keep your muscle memory, and your declarative state still tracks reality.
//
// This is distinct from `app::hooks` (Lua/Rhai lifecycle scripts). Two interception routes,
// used together (the user picked "both"):
//
//   1. NATIVE hooks — a file dropped into the manager's own hook directory that runs
//      `shall hook-record ...` after every transaction. Fires no matter how the manager
//      was invoked. One generator per manager; we support as many as have a stable
//      hook mechanism (pacman, apt/dpkg, dnf/dnf5, zypper, apk, xbps, portage, eopkg).
//
//   2. SHELL wrappers — shell functions that shadow the manager commands, forward to the
//      real binary, then record. A fallback for managers without a native hook, and the
//      vehicle for AUTO-LEARN: for an *unknown* manager the wrapper diffs the installed set
//      before/after and records whatever changed, detecting the operation from keywords.
//
// Everything user-facing here is thin file I/O; the decision logic (which file, what content,
// is-this-a-local-file, what-operation, what-changed) is pure and unit-tested below.

use std::path::{Path, PathBuf};

/// The operation a hook/observation represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOp {
    Install,
    Remove,
}

impl HookOp {
    pub fn as_str(self) -> &'static str {
        match self {
            HookOp::Install => "install",
            HookOp::Remove => "remove",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "install" => Some(HookOp::Install),
            "remove" => Some(HookOp::Remove),
            _ => None,
        }
    }
}

/// How an install target reached the system, which decides whether Shall tracks it as
/// declarative (repo installs go into the manifest) or protects it as imperative (a local
/// `.deb`/`.rpm`/etc. file is not reproducible from a manifest, so it's pinned, never pruned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// From a configured repository — reproducible, tracked declaratively.
    Repo,
    /// From a local package file (`./foo.deb`, `/tmp/bar.rpm`, an AppImage, …) — imperative.
    LocalFile,
}

/// A native hook file to be written into a manager's hook directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookSpec {
    /// Manager name (e.g. "pacman").
    pub manager: &'static str,
    /// Absolute path the hook file should be written to.
    pub path: PathBuf,
    /// The file contents.
    pub content: String,
    /// Whether writing this path typically needs root.
    pub needs_root: bool,
}

/// Every hook file Shall writes carries this marker as its comment on the first two lines
/// (`#!/bin/sh` is line one for script hooks). It is the ownership record for a path in a
/// system directory Shall shares with the distribution and the administrator: a file without
/// it is not Shall's to overwrite or delete.
pub const HOOK_OWNER_MARKER: &str = "Managed by Shall";

/// Whether `content` says Shall wrote it — the marker is looked for only on the first two
/// lines, where every spec puts it, so an unrelated mention inside a script body is not a
/// claim of ownership.
pub fn is_shall_hook(content: &str) -> bool {
    content
        .lines()
        .take(2)
        .any(|line| line.contains(HOOK_OWNER_MARKER))
}

/// What is at a hook path, and whether it is Shall's: `None` absent, `Some(true)` ours,
/// `Some(false)` someone else's. `Err` means the path could not be read, which must fail the
/// command rather than be treated as absent or foreign.
pub fn existing_hook_owner(path: &Path) -> std::io::Result<Option<bool>> {
    match std::fs::read_to_string(path) {
        Ok(body) => Ok(Some(is_shall_hook(&body))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Install the given hook files, refusing to touch a file at any path that exists without the
/// ownership marker. Every ownership question is asked before the first write, so a foreign
/// file halfway through the list does not leave the earlier ones installed. A write that fails
/// is returned as an error, never hidden behind `No hooks installed.` and exit 0.
///
/// `force` is the explicit acknowledgement that a foreign file at a hook path is expected to
/// be taken over; the file itself is kept as `<path>.shall-backup` before anything replaces it.
pub async fn install_hooks(
    specs: &[HookSpec],
    previewing: bool,
    force: bool,
) -> crate::core::Result<usize> {
    for spec in specs {
        match existing_hook_owner(&spec.path) {
            Ok(None) | Ok(Some(true)) => {}
            Ok(Some(false)) if !force => {
                return Err(crate::core::Error::Refused(format!(
                    "refusing to overwrite {}: it exists and Shall did not write it (no `{}` \
                     marker). Move it aside or delete it first, or pass `--force` to take the \
                     path over (the existing file is kept as a .shall-backup).",
                    spec.path.display(),
                    HOOK_OWNER_MARKER
                )));
            }
            Ok(Some(false)) => {}
            Err(e) => {
                return Err(crate::core::Error::Io(format!(
                    "cannot read {} to check whether Shall wrote it: {}",
                    spec.path.display(),
                    e
                )));
            }
        }
    }
    if previewing {
        for spec in specs {
            crate::would_print!("would install  {:<8} {}", spec.manager, spec.path.display());
        }
        return Ok(specs.len());
    }
    let mut wrote = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for spec in specs {
        if force && matches!(existing_hook_owner(&spec.path), Ok(Some(false))) {
            if let Err(e) = crate::utils::file::back_up_existing(&spec.path).await {
                failures.push(format!(
                    "cannot back up {} before replacing it ({}) — left alone",
                    spec.path.display(),
                    e
                ));
                continue;
            }
        }
        if let Some(parent) = spec.path.parent() {
            if let Err(e) = tokio::fs::create_dir_all(parent).await {
                failures.push(format!(
                    "cannot create {} ({}). Try with sudo.",
                    parent.display(),
                    e
                ));
                continue;
            }
        }
        // Staged in a sibling and renamed over the target only when complete, so a failed or
        // interrupted write leaves the existing hook (and its ownership marker) intact.
        match crate::utils::file::durable_write_off_the_runtime(
            &spec.path,
            &spec.content,
            crate::utils::file::Mode::Ordinary,
        )
        .await
        {
            Ok(()) => {
                #[cfg(unix)]
                if spec.content.starts_with("#!") {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = tokio::fs::set_permissions(
                        &spec.path,
                        std::fs::Permissions::from_mode(0o755),
                    )
                    .await;
                }
                println!("  installed  {:<8} {}", spec.manager, spec.path.display());
                wrote += 1;
            }
            Err(e) => failures.push(format!(
                "failed to write {} ({}). This usually needs root.",
                spec.path.display(),
                e
            )),
        }
    }
    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("warning: hooks: {failure}");
        }
        return Err(crate::core::Error::Io(format!(
            "could not install {} hook file(s):\n  {}",
            failures.len(),
            failures.join("\n  ")
        )));
    }
    Ok(wrote)
}

/// Remove the given hook files, refusing to delete a file that exists without the ownership
/// marker. Returns how many files were removed; a failed removal is an error, not exit 0.
///
/// `force` says the foreign file at a hook path is meant to go too; without it a file Shall
/// did not write is the owner's to delete.
pub async fn uninstall_hooks(
    specs: &[HookSpec],
    previewing: bool,
    force: bool,
) -> crate::core::Result<usize> {
    let mut present: Vec<&HookSpec> = Vec::new();
    for spec in specs {
        match existing_hook_owner(&spec.path) {
            Ok(None) => {}
            Ok(Some(true)) => present.push(spec),
            Ok(Some(false)) if force => present.push(spec),
            Ok(Some(false)) => {
                return Err(crate::core::Error::Refused(format!(
                    "refusing to remove {}: it exists and Shall did not write it (no `{}` \
                     marker). Leave it alone, delete it yourself if it is yours, or pass \
                     `--force` to remove it.",
                    spec.path.display(),
                    HOOK_OWNER_MARKER
                )));
            }
            Err(e) => {
                return Err(crate::core::Error::Io(format!(
                    "cannot read {} to check whether Shall wrote it: {}",
                    spec.path.display(),
                    e
                )));
            }
        }
    }
    if previewing {
        for spec in &present {
            crate::would_print!("would remove   {:<8} {}", spec.manager, spec.path.display());
        }
        return Ok(present.len());
    }
    let mut removed = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for spec in present {
        match tokio::fs::remove_file(&spec.path).await {
            Ok(()) => {
                println!("  removed    {:<8} {}", spec.manager, spec.path.display());
                removed += 1;
            }
            Err(e) => failures.push(format!("failed to remove {} ({})", spec.path.display(), e)),
        }
    }
    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("warning: hooks: {failure}");
        }
        return Err(crate::core::Error::Io(format!(
            "could not remove {} hook file(s):\n  {}",
            failures.len(),
            failures.join("\n  ")
        )));
    }
    Ok(removed)
}

/// The full set of native hook files Shall knows how to install, parameterized by the path to
/// the `shall` binary (so the hook can call back into it). Only managers with a stable,
/// documented hook mechanism are represented.
pub fn hook_specs(shall_bin: &str) -> Vec<HookSpec> {
    let mut specs = Vec::new();
    // The binary path is a value written into another language, quoted for that language at
    // every site; a spaced or apostrophe path otherwise splits or ends the command silently.
    let bin = crate::utils::text::shell_quote(shall_bin);

    // pacman targets arrive on STDIN (hence NeedsTargets + xargs), not as arguments.
    for (op, pac_ops) in [
        (HookOp::Install, &["Install", "Upgrade"][..]),
        (HookOp::Remove, &["Remove"][..]),
    ] {
        let triggers = pac_ops
            .iter()
            .map(|o| format!("Operation = {o}"))
            .collect::<Vec<_>>()
            .join("\n");
        let inner = format!(
            "xargs -r {bin} hook-record --manager pacman --op {}",
            op.as_str()
        );
        specs.push(HookSpec {
            manager: "pacman",
            path: PathBuf::from(format!("/etc/pacman.d/hooks/shall-{}.hook", op.as_str())),
            content: format!(
                "# Managed by Shall — records manual pacman operations.\n\
                 [Trigger]\n{triggers}\nType = Package\nTarget = *\n\n\
                 [Action]\n\
                 Description = Shall: recording {} into declarative state\n\
                 When = PostTransaction\n\
                 Exec = /bin/sh -c {}\n\
                 NeedsTargets\n",
                op.as_str(),
                crate::utils::text::shell_quote(&inner),
            ),
            needs_root: true,
        });
    }

    // dpkg does not hand per-package targets to Post-Invoke, so apt can only reconcile by
    // diffing the installed set — it cannot record specific packages like pacman does.
    // apt.conf's string is decoded before `/bin/sh -c` sees it, so backslashes and quotes are
    // escaped for apt's string first; the shell sees the single-quoted binary path.
    let apt_cmd = format!("{bin} hook-reconcile --manager apt || true")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    specs.push(HookSpec {
        manager: "apt",
        path: PathBuf::from("/etc/apt/apt.conf.d/99shall"),
        content: format!(
            "// Managed by Shall — reconciles declarative state after apt/dpkg transactions.\n\
             DPkg::Post-Invoke {{ \"{apt_cmd}\"; }};\n"
        ),
        needs_root: true,
    });

    // The dnf action file is whitespace-separated with no quoting, so a binary path it cannot
    // carry bare is left out rather than written as a command that runs something else.
    let dnf_can_carry = !shall_bin.is_empty()
        && !shall_bin
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ':'));
    if dnf_can_carry {
        specs.push(HookSpec {
            manager: "dnf",
            path: PathBuf::from("/etc/dnf/plugins/post-transaction-actions.d/shall.action"),
            content: format!(
                "# Managed by Shall — reconcile declarative state after any dnf transaction.\n\
                 *:any:{shall_bin} hook-reconcile --manager dnf\n"
            ),
            needs_root: true,
        });
    } else {
        tracing::warn!(
            "not writing the dnf hook: its action file cannot carry the binary path {:?} \
             (whitespace, quotes, backslash or colon)",
            shall_bin
        );
    }

    specs.push(HookSpec {
        manager: "zypper",
        path: PathBuf::from("/usr/lib/zypp/plugins/commit/shall"),
        content: format!(
            "#!/bin/sh\n# Managed by Shall — zypper commit plugin.\n\
             {bin} hook-reconcile --manager zypper >/dev/null 2>&1 || true\n"
        ),
        needs_root: true,
    });

    // apk passes no targets to commit hooks, so this can only reconcile.
    specs.push(HookSpec {
        manager: "apk",
        path: PathBuf::from("/etc/apk/commit_hooks.d/shall.sh"),
        content: format!(
            "#!/bin/sh\n# Managed by Shall — apk commit hook.\n\
             {bin} hook-reconcile --manager apk >/dev/null 2>&1 || true\n"
        ),
        needs_root: true,
    });

    specs.push(HookSpec {
        manager: "xbps",
        path: PathBuf::from("/etc/xbps.d/shall-hook.sh"),
        content: format!(
            "#!/bin/sh\n# Managed by Shall — xbps reconcile helper.\n\
             {bin} hook-reconcile --manager xbps >/dev/null 2>&1 || true\n"
        ),
        needs_root: true,
    });

    specs.push(HookSpec {
        manager: "portage",
        path: PathBuf::from("/etc/portage/env/shall-record.sh"),
        content: format!(
            "#!/bin/sh\n# Managed by Shall — portage post_pkg_postinst reconcile.\n\
             post_pkg_postinst() {{ {bin} hook-reconcile --manager portage >/dev/null 2>&1 || true; }}\n"
        ),
        needs_root: true,
    });

    specs.push(HookSpec {
        manager: "eopkg",
        path: PathBuf::from("/usr/libexec/shall-eopkg-hook.sh"),
        content: format!(
            "#!/bin/sh\n# Managed by Shall — eopkg reconcile helper.\n\
             {bin} hook-reconcile --manager eopkg >/dev/null 2>&1 || true\n"
        ),
        needs_root: true,
    });

    specs
}

/// The managers with a native hook available (names only), for help text and `hooks status`.
pub fn hookable_manager_names() -> Vec<&'static str> {
    // Derive from the spec list so the two never drift.
    let mut names: Vec<&'static str> = hook_specs("shall").iter().map(|s| s.manager).collect();
    names.dedup();
    names
}

/// Classify an install target as a repository package or a local package file. Local files
/// are recognized by a path-like shape (contains a path separator) or a package-file
/// extension. This is what implements "treat `.deb`/`.rpm` installs as imperative".
pub fn classify_install_target(target: &str) -> InstallKind {
    let t = target.trim();
    // A path separator strongly implies a local file (`./x.deb`, `/tmp/x.rpm`, `C:\x.msi`).
    if t.contains('/') || t.contains('\\') {
        return InstallKind::LocalFile;
    }
    // Otherwise, a known package-file extension.
    let lower = t.to_lowercase();
    const LOCAL_EXTS: [&str; 11] = [
        ".deb",
        ".rpm",
        ".apk",
        ".snap",
        ".flatpak",
        ".flatpakref",
        ".appimage",
        ".pkg.tar.zst",
        ".pkg.tar.xz",
        ".msi",
        ".xbps",
    ];
    if LOCAL_EXTS.iter().any(|ext| lower.ends_with(ext)) {
        InstallKind::LocalFile
    } else {
        InstallKind::Repo
    }
}

/// The package name to record for a local file, stripped of directory and archive extension
/// (`/tmp/htop_3.0_amd64.deb` -> `htop_3.0_amd64`). Best-effort — restore never depends on it.
pub fn local_file_stem(target: &str) -> String {
    let base = target
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(target)
        .to_string();
    // Strip a trailing known extension (longest match first for `.pkg.tar.zst`).
    let lower = base.to_lowercase();
    for ext in [".pkg.tar.zst", ".pkg.tar.xz"] {
        if lower.ends_with(ext) {
            return base[..base.len() - ext.len()].to_string();
        }
    }
    if let Some(dot) = base.rfind('.') {
        return base[..dot].to_string();
    }
    base
}

/// Detect which operation a raw manager command line represents, by scanning its arguments
/// for install/remove keywords across the common managers. Returns `None` for read-only or
/// unrecognized commands (so autolearn stays quiet on `apt list`, `pacman -Q`, etc.).
///
/// This is the keyword heuristic behind auto-learn: "check for words like install in the
/// input … same for words like uninstall."
pub fn detect_operation(argv: &[String]) -> Option<HookOp> {
    // Long-form keywords (subcommands) for install/remove across managers.
    const INSTALL_WORDS: [&str; 6] = ["install", "add", "in", "get", "reinstall", "emerge"];
    const REMOVE_WORDS: [&str; 8] = [
        "remove",
        "uninstall",
        "erase",
        "del",
        "delete",
        "purge",
        "rm",
        "autoremove",
    ];

    let mut op: Option<HookOp> = None;
    for arg in argv.iter().skip(1) {
        let a = arg.to_lowercase();
        if a.starts_with('-') {
            // Short flags: pacman `-S`/`-R`, apk `add`/`del`, xbps uses separate binaries.
            // pacman: -S install, -R remove (also -Rns etc.).
            if a.starts_with("-s") || a.starts_with("-u") {
                op = Some(HookOp::Install);
            } else if a.starts_with("-r") || a.starts_with("-e") {
                op = Some(HookOp::Remove);
            }
            continue;
        }
        if INSTALL_WORDS.contains(&a.as_str()) {
            return Some(HookOp::Install);
        }
        if REMOVE_WORDS.contains(&a.as_str()) {
            return Some(HookOp::Remove);
        }
    }
    op
}

/// Extract the package-name operands from a raw manager command line: drop the binary, any
/// flags (`-x`/`--long`), and the install/remove subcommand keyword itself. What remains are
/// the targets the user asked to install or remove. Used by `hook-observe` to record a
/// command after the shell wrapper ran it.
pub fn extract_targets(argv: &[String]) -> Vec<String> {
    const KEYWORDS: [&str; 14] = [
        "install",
        "add",
        "in",
        "get",
        "reinstall",
        "emerge",
        "remove",
        "uninstall",
        "erase",
        "del",
        "delete",
        "purge",
        "rm",
        "autoremove",
    ];
    // Flags that take a value: the value is not a package. `apt-get install -t
    // unstable curl` previously adopted `unstable` as a package before this.
    const VALUE_FLAGS: &[&str] = &[
        "-t",
        "--target-release",
        "-o",
        "--option",
        "-c",
        "--config",
        "--config-dir",
    ];
    let mut out = Vec::new();
    let mut skip_next = false;
    for arg in argv.iter().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if VALUE_FLAGS.contains(&arg.as_str()) {
            skip_next = true;
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        if KEYWORDS.contains(&arg.to_lowercase().as_str()) {
            continue;
        }
        out.push(arg.clone());
    }
    out
}

/// Diff two installed-package name lists (before vs after a transaction) into (added, removed).
/// This is the autolearn core: whatever appeared is an install; whatever vanished is a remove.
pub fn diff_installed(before: &[String], after: &[String]) -> (Vec<String>, Vec<String>) {
    use std::collections::HashSet;
    let before_set: HashSet<&String> = before.iter().collect();
    let after_set: HashSet<&String> = after.iter().collect();
    let added: Vec<String> = after
        .iter()
        .filter(|p| !before_set.contains(*p))
        .cloned()
        .collect();
    let removed: Vec<String> = before
        .iter()
        .filter(|p| !after_set.contains(*p))
        .cloned()
        .collect();
    (added, removed)
}

/// Generate shell functions that shadow the given managers so manual use is recorded, with an
/// auto-learn fallback wrapper for any command. Supports bash/zsh (POSIX-ish) and fish
/// (fish syntax).
///
/// `on_miss` adds the shell's command-not-found handler. It is left out unless asked for,
/// because defining one replaces whatever the distribution installed there.
pub fn shell_wrappers(shall_bin: &str, shell: &str, on_miss: bool) -> String {
    // Known managers we wrap directly (name -> real binary is the same name via `command`).
    let managers = [
        "apt",
        "apt-get",
        "dnf",
        "yum",
        "pacman",
        "zypper",
        "apk",
        "xbps-install",
    ];
    if shell == "fish" {
        return fish_wrappers(shall_bin, &managers, on_miss);
    }
    let bin = crate::utils::text::shell_quote(shall_bin);
    let mut out = String::new();
    out.push_str(&format!(
        "# Shall shell integration ({shell}). Source this from your rc file:\n\
         #   eval \"$({bin} hooks shell-init {shell})\"\n\n"
    ));
    for m in managers {
        // Each wrapper: run the real command; on success, let Shall reconcile that manager.
        out.push_str(&format!(
            "{m}() {{\n  command {m} \"$@\"; local rc=$?\n  \
             if [ $rc -eq 0 ]; then {bin} hook-observe --manager {m} -- {m} \"$@\" >/dev/null 2>&1 || true; fi\n  \
             return $rc\n}}\n"
        ));
    }
    // A generic auto-learn helper the user can prefix onto ANY unknown manager:
    //   shalllearn some-new-pm install foo
    out.push_str(&format!(
        "\n# Auto-learn any other manager: prefix its command with `shalllearn`.\n\
         shalllearn() {{ {bin} hook-observe --learn -- \"$@\"; }}\n"
    ));
    if on_miss {
        let handler = if shell == "zsh" {
            "command_not_found_handler"
        } else {
            "command_not_found_handle"
        };
        // The shell runs the command, not Shall: `on-miss` holds the writer lock, and a program
        // started under it would keep every other Shall command waiting until it exits. The
        // `command -v` is what stops the handler calling itself when the name is still missing.
        out.push_str(&format!(
            "\n# A command that is not installed is declared and installed, then run \
             (`[declare] on_miss`).\n\
             {handler}() {{\n  \
             if {bin} on-miss -- \"$1\" && command -v \"$1\" >/dev/null 2>&1; then\n    \
             \"$@\"\n  \
             else\n    \
             return 127\n  \
             fi\n}}\n"
        ));
    }
    out
}

/// fish's half of [`shell_wrappers`]. fish is not POSIX syntax: its functions end with `end`,
/// arguments are `$argv`, status is `$status`, and the command-not-found hook is
/// `fish_command_not_found` instead of a bash/zsh function name.
fn fish_wrappers(shall_bin: &str, managers: &[&str], on_miss: bool) -> String {
    let bin = crate::utils::text::fish_quote(shall_bin);
    let mut out = format!(
        "# Shall shell integration (fish). Source this from your rc file:\n\
         #   {bin} hooks shell-init fish | source\n\n"
    );
    for m in managers {
        out.push_str(&format!(
            "function {m}\n    \
             command {m} $argv\n    \
             set -l rc $status\n    \
             if test $rc -eq 0\n        \
             {bin} hook-observe --manager {m} -- {m} $argv >/dev/null 2>/dev/null\n    \
             end\n    \
             return $rc\n\
             end\n"
        ));
    }
    out.push_str(&format!(
        "\n# Auto-learn any other manager: prefix its command with `shalllearn`.\n\
         function shalllearn\n    \
         {bin} hook-observe --learn -- $argv\n\
         end\n"
    ));
    if on_miss {
        out.push_str(&format!(
            "\n# A command that is not installed is declared and installed, then run \
             (`[declare] on_miss`).\n\
             function fish_command_not_found\n    \
             set -l cmd $argv[1]\n    \
             if {bin} on-miss -- $cmd; and type -q $cmd\n        \
             $argv\n    \
             else\n        \
             return 127\n    \
             end\n\
             end\n"
        ));
    }
    out
}

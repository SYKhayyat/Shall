// src/app/bundle.rs
//
// Offline / air-gapped bundling. `shall bundle` packs a portable copy of the declarative
// configuration (manifests, modules, lockfile, keep-list, config) plus a resolved package
// list, so an environment can be reproduced on a disconnected machine. With `--artifacts`
// it additionally tries to pre-download package files for the backends that support an
// offline fetch — honestly reporting which backends it cannot bundle.

use crate::config::Config;
use crate::core::{Error, Result};
use crate::model::Writes;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct BundleReport {
    pub out: PathBuf,
    pub files_copied: usize,
    pub package_count: usize,
    pub artifacts_fetched: Vec<String>,
    pub artifacts_skipped: Vec<String>,
    /// True if a `git bundle` of the manifest history was included (repo with commits).
    pub git_history_included: bool,
    /// True if the ownership registry (`registry.json`) was copied.
    pub registry_included: bool,
    /// Set when `--archive` was requested: the single `.tar.gz` produced, and its size.
    pub archive: Option<(PathBuf, u64)>,
    /// True when nothing was written (Q15). Carried on the report rather than read from the
    /// flag a second time, so the sentence a user sees is decided by what the writer did.
    pub previewed: bool,
}

/// Pure: the command to *download* (not install) a package into `dest`, for backends that
/// support an offline fetch. `None` means the backend has no offline-download mode, so it is
/// bundled by declaration only. Unit tested.
pub fn offline_fetch_command(
    backend: &str,
    name: &str,
    dest: &str,
) -> Option<(String, Vec<String>)> {
    // The flags of the fetch command belong to the manager; the package name is a bare word
    // that must not be read as one of them. So each invocation ends its options with `--`
    // before the name — which also means a flag can never trail the name (pip's `-d <dest>`
    // moves ahead of it here).
    let v = |binary: &str, flags: &[&str], name: &str| {
        let mut args: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
        crate::core::argv::push_names(&mut args, binary, [name]);
        Some((binary.to_string(), args))
    };
    match backend {
        "apt" => v("apt-get", &["download"], name), // downloads into the working dir
        "dnf" => v("dnf", &["download", "--destdir", dest], name),
        "pip" | "pipx" => v("pip", &["download", "-d", dest], name),
        "npm" | "pnpm" | "yarn" | "bun" => v("npm", &["pack"], name), // into working dir
        // brew has no destination flag: `HOMEBREW_CACHE` (`offline_fetch_env`) steers it.
        "brew" => v("brew", &["fetch"], name),
        "pacman" => v("pacman", &["-Sw", "--noconfirm", "--cachedir", dest], name),
        "apk" => v("apk", &["fetch"], name),
        _ => None,
    }
}

/// Environment a manager needs so its download lands in `dest` rather than its own cache.
/// `brew fetch` ignores the working directory and stores bottles under `$(brew --cache)`.
pub fn offline_fetch_env(backend: &str, dest: &str) -> Vec<(String, String)> {
    match backend {
        "brew" => vec![("HOMEBREW_CACHE".to_string(), dest.to_string())],
        _ => Vec::new(),
    }
}

/// Whether a fetch result counts as a fetched artifact: the command succeeded **and** the
/// destination actually gained a file. A package must not be counted in `artifacts_fetched`
/// for an empty folder — an exit 0 that downloaded into the manager's own cache leaves the
/// bundle with nothing to carry to the air-gapped target.
pub fn artifact_was_fetched(command_ok: bool, dest_has_file: bool) -> bool {
    command_ok && dest_has_file
}

/// A file's identity across a fetch: its size and modification time.
pub type FileStamp = (u64, Option<std::time::SystemTime>);

/// Every file under a directory, with the stamp that tells a rewrite from silence.
pub type DirSnapshot = std::collections::BTreeMap<PathBuf, FileStamp>;

/// The files under `dir`, at any depth. A backend folder is shared by every package of that
/// backend, so whether it *has* a file says nothing about whether this fetch wrote one — it
/// was already true from the second package onward (`#616`). The caller takes a snapshot
/// before the fetch and asks [`dir_gained_file`] afterwards.
pub fn dir_snapshot(dir: &Path) -> DirSnapshot {
    let mut out = DirSnapshot::new();
    collect_snapshot(dir, &mut out);
    out
}

fn collect_snapshot(dir: &Path, out: &mut DirSnapshot) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_file() => {
                let meta = entry.metadata().ok();
                let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let mtime = meta.and_then(|m| m.modified().ok());
                out.insert(path, (len, mtime));
            }
            Ok(t) if t.is_dir() => collect_snapshot(&path, out),
            _ => {}
        }
    }
}

/// Whether `dir` gained a file, or a file it already had changed, since `before` was taken.
pub fn dir_gained_file(before: &DirSnapshot, dir: &Path) -> bool {
    dir_snapshot(dir)
        .iter()
        .any(|(path, stamp)| before.get(path) != Some(stamp))
}

/// Names a bundle never carries out of the config root: the age identity and the secret
/// store. A bundle is handed to someone else, so nothing that decrypts the machine's secrets
/// may travel in it.
const NEVER_BUNDLED: &[&str] = &["age.key", "secrets"];

/// Recursively copy a directory tree, returning the number of files copied. Missing sources
/// are a no-op (return 0), not an error.
pub async fn copy_dir_recursive(
    src: &Path,
    dst: &Path,
    skip: Option<&Path>,
    writes: Writes,
) -> Result<usize> {
    if !src.exists() {
        return Ok(0);
    }
    // Canonicalize the skip target once so we can recognize it no matter how it's spelled. This
    // is what stops `bundle --out <dir-inside-config>` from copying the bundle into itself (a
    // runaway recursion): the output dir lives under `src`, so we must not descend into it.
    let skip_canon = skip.and_then(|p| std::fs::canonicalize(p).ok());
    let mut count = 0;
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((s, d)) = stack.pop() {
        writes.mkdir(&d).await?;
        let mut rd = tokio::fs::read_dir(&s).await.map_err(Error::from)?;
        while let Some(entry) = rd.next_entry().await.map_err(Error::from)? {
            let ft = entry.file_type().await.map_err(Error::from)?;
            let from = entry.path();
            if s.as_path() == src
                && from
                    .file_name()
                    .is_some_and(|n| NEVER_BUNDLED.contains(&n.to_string_lossy().as_ref()))
            {
                continue;
            }
            // Skip the bundle output dir if it happens to sit inside the source tree.
            if ft.is_dir()
                && skip_canon.is_some()
                && std::fs::canonicalize(&from).ok() == skip_canon
            {
                continue;
            }
            let to = d.join(entry.file_name());
            if ft.is_dir() {
                stack.push((from, to));
            } else {
                writes.copy(&from, &to).await?;
                count += 1;
            }
        }
    }
    Ok(count)
}

/// Run a download command inside `dir` (for tools that write to the working directory).
async fn run_in_dir(prog: &str, args: &[&str], dir: &Path, env: &[(String, String)]) -> bool {
    use tokio::process::Command;
    let mut cmd = Command::new(prog);
    // curl and wget both ask for credentials on a 401. `supervised_output` closes stdin, so the
    // question is captured rather than asked, and the bound is what ends it.
    cmd.args(args).current_dir(dir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    crate::core::supervise::supervised_output(cmd, prog, false)
        .await
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Build the offline bundle at `out`. `plan_json`, if given, is written as `plan.json` inside
/// the bundle (a frozen plan the target can review/apply offline). With `archive`, the finished
/// directory is also packed into a single portable `<out>.tar.gz` (kept alongside the dir).
pub async fn create_bundle(
    config: &Config,
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    vcs: &crate::app::Vcs<'_>,
    out: &Path,
    include_artifacts: bool,
    archive: bool,
    plan_json: Option<&str>,
) -> Result<BundleReport> {
    let writes = Writes::for_run(config.dry_run);
    let root = config.config_root();
    writes.mkdir(out).await?;
    // The bundle's own metadata lives under `.shall-bundle/`, out of the config namespace: a
    // config file named `plan.json` or `artifacts/` at the root copies beside it untouched.
    let meta = out.join(BUNDLE_META_DIR);
    writes.mkdir(&meta).await?;
    let mut report = BundleReport {
        out: out.to_path_buf(),
        previewed: writes.previewing(),
        ..Default::default()
    };

    // Your repo, whole. Under II.1 the repo IS the config root — modules, profiles,
    // `active`, `priority`, `locks/`, `preferences.toml` — so copying two named folders
    // out of it silently left the rest behind, and a bundle that restores half your
    // declarations is worse than one that fails.
    report.files_copied += copy_dir_recursive(&root, out, Some(out), writes).await?;

    // The manifest HISTORY, not just the current files: a `git bundle` carries every commit,
    // so the far side can `rollback` to any past state, not only restore what's current. It is
    // honest about the miss — if the config is not a git repo (or has no commits) the bundle
    // simply reports history was not included, rather than pretending.
    // A `git bundle` is a write like any other, so a preview asks whether there is history to
    // carry without producing the file. `has_commits` is the same question `bundle` answers
    // with its `Ok(true)`, asked without the side effect.
    let history = if writes.previewing() {
        vcs.manager().has_commits()
    } else {
        matches!(vcs.manager().bundle(&meta.join("config.bundle")), Ok(true))
    };
    if history {
        report.git_history_included = true;
        report.files_copied += 1;
    }

    // The ownership registry (`registry.json`), which lives in the data root (II.1), NOT the
    // config repo — so the config-root copy above never included it. Without it the far side
    // knows what to install but not what Shall considers *its own* to manage.
    {
        let registry_path = {
            let state = state.lock().await;
            state.path.clone()
        };
        if tokio::fs::try_exists(&registry_path).await.unwrap_or(false)
            && writes
                .copy(&registry_path, &meta.join("registry.json"))
                .await
                .is_ok()
        {
            report.registry_included = true;
            report.files_copied += 1;
        }
    }

    let managed: Vec<(String, String, Option<String>)> = {
        let state = state.lock().await;
        state
            .managed()
            .map(|p| (p.backend.clone(), p.name.clone(), p.version.clone()))
            .collect()
    };
    report.package_count = managed.len();
    let pkgs: Vec<_> = managed
        .iter()
        .map(|(b, n, v)| json!({ "backend": b, "name": n, "version": v }))
        .collect();
    writes
        .write(
            &meta.join("packages.json"),
            &serde_json::to_string_pretty(&json!({ "packages": pkgs }))?,
        )
        .await?;

    // Artifact pre-fetch downloads real files from the network. A preview reports what it
    // would fetch and fetches nothing — this is the one part of a bundle whose side effects
    // reach outside the output directory.
    if include_artifacts && writes.previewing() {
        for (backend, name, _) in &managed {
            match offline_fetch_command(backend, name, "") {
                Some(_) => report
                    .artifacts_fetched
                    .push(format!("{}:{}", backend, name)),
                None => report.artifacts_skipped.push(format!(
                    "{}:{} (no offline fetch for backend '{}')",
                    backend, name, backend
                )),
            }
        }
    } else if include_artifacts {
        let dest_root = meta.join("artifacts");
        crate::utils::file::ensure_dir_async(&dest_root).await?;
        for (backend, name, _) in &managed {
            let dest = dest_root.join(backend);
            match offline_fetch_command(backend, name, &dest.to_string_lossy()) {
                Some((prog, args)) => {
                    tokio::fs::create_dir_all(&dest).await.ok();
                    let before = dir_snapshot(&dest);
                    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                    let env = offline_fetch_env(backend, &dest.to_string_lossy());
                    let ok = run_in_dir(&prog, &arg_refs, &dest, &env).await;
                    let wrote = dir_gained_file(&before, &dest);
                    if artifact_was_fetched(ok, wrote) {
                        report
                            .artifacts_fetched
                            .push(format!("{}:{}", backend, name));
                    } else if ok {
                        report.artifacts_skipped.push(format!(
                            "{}:{} (fetch failed: nothing written to {})",
                            backend,
                            name,
                            dest.display()
                        ));
                    } else {
                        report
                            .artifacts_skipped
                            .push(format!("{}:{} (fetch failed)", backend, name));
                    }
                }
                None => report.artifacts_skipped.push(format!(
                    "{}:{} (no offline fetch for backend '{}')",
                    backend, name, backend
                )),
            }
        }
    }

    let restore = format!(
        "# Shall offline bundle\n\n\
         Packages: {}\nConfig files: {}\nArtifacts pre-fetched: {}\n\n\
         ## Restore on the target machine\n\n\
         1. Copy this directory to the machine.\n\
         2. `shall restore <dir>` — puts the declarations, `locks/` and registry back.\n\
            It refuses a config directory that already has something in it; `--force`\n\
            overwrites.\n\
         3. Reproduce the exact versions:  `shall sync --locked`\n\
            (`locks/versions.json` pins every version).\n\n\
         If you bundled with `--artifacts`, the `.shall-bundle/artifacts/<backend>/` folders hold the\n\
         downloaded package files for a fully air-gapped install; point your package manager\n\
         at them as a local source.\n",
        report.package_count,
        report.files_copied,
        if include_artifacts {
            report.artifacts_fetched.len()
        } else {
            0
        },
    );
    writes.write(&meta.join("RESTORE.md"), &restore).await?;

    // 4b. Frozen plan, so the target can review/apply it offline (before archiving, so it is
    // captured inside the tarball).
    if let Some(pj) = plan_json {
        writes.write(&meta.join("plan.json"), pj).await?;
    }

    // The tar stores everything under one top folder named after the bundle dir; without
    // that prefix it would unpack loose files into the extractor's cwd.
    if archive && writes.previewing() {
        report.archive = Some((PathBuf::from(format!("{}.tar.gz", out.display())), 0));
    } else if archive {
        let root_name = out
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "shall-bundle".to_string());
        let tar_path = PathBuf::from(format!("{}.tar.gz", out.display()));
        let src = out.to_path_buf();
        let dest = tar_path.clone();
        // create_tar_gz is blocking (std::fs); keep it off the async reactor.
        let size = tokio::task::spawn_blocking(move || {
            crate::utils::archive::create_tar_gz(&src, &dest, &root_name)
        })
        .await
        .map_err(|e| Error::Other(format!("archive task join error: {e}")))??;
        report.archive = Some((tar_path, size));
    }

    Ok(report)
}

/// What a restore did, for honest reporting.
#[derive(Debug, Default)]
pub struct RestoreReport {
    pub config_files: usize,
    pub registry_restored: bool,
    pub git_history_present: bool,
}

/// Directory inside a bundle holding the files that describe the bundle rather than the
/// config. `restore` copies everything else into the config root, so a config file whose name
/// happens to be `plan.json`, `packages.json`, `RESTORE.md` or `artifacts/` round-trips intact.
const BUNDLE_META_DIR: &str = ".shall-bundle";

/// Entries an old-layout bundle kept at its root. A bundle carrying any of these with no
/// `.shall-bundle/` directory predates the metadata move, and restoring it would copy its
/// metadata into the user's config root.
const LEGACY_BUNDLE_META: &[&str] = &[
    "config.bundle",
    "registry.json",
    "packages.json",
    "plan.json",
    "RESTORE.md",
    "artifacts",
];

/// Put a bundle back (V.59): the other half of `bundle`, a command rather than a README.
///
/// `bundle` packs the config root, `locks/`, the registry and the git history; this reverses
/// it. The config directory it writes into must be empty unless `force` is set, because the
/// machine you reach for a backup on usually still has something on it, and a restore that
/// silently merged over a live config would be the worst kind of surprise.
///
/// It restores files; it does not sync. `sync --locked` afterward reproduces the exact
/// versions from the restored `locks/`.
pub async fn restore_bundle(
    bundle_dir: &Path,
    config_root: &Path,
    registry_path: &Path,
    force: bool,
    dry_run: bool,
) -> Result<RestoreReport> {
    let meta = bundle_dir.join(BUNDLE_META_DIR);
    if !meta.exists() {
        let old: Vec<String> = LEGACY_BUNDLE_META
            .iter()
            .map(|name| bundle_dir.join(name))
            .filter(|path| path.exists())
            .map(|path| path.display().to_string())
            .collect();
        if !old.is_empty() {
            return Err(Error::Refused(format!(
                "{} uses the old bundle layout: its metadata is at {}, not under {}. Move \
                 those entries into {} and run restore again.",
                bundle_dir.display(),
                old.join(", "),
                meta.display(),
                meta.display()
            )));
        }
    }
    if !meta.join("packages.json").exists() && !bundle_dir.join("modules").exists() {
        return Err(Error::Other(format!(
            "{} does not look like a Shall bundle — no `packages.json` and no `modules/`.",
            bundle_dir.display()
        )));
    }

    if !force && dir_has_entries(config_root).await {
        // `Error::Refused`, not `Other`: Shall worked correctly and declined on purpose, which
        // README.md's table calls exit 3. It said "refuses" where the rest of the family says
        // "refusing to", which is how it survived the round-2 sweep of exactly this class.
        return Err(Error::Refused(format!(
            "{} is not empty. A restore writes your declarations over what is there, so it \
             refuses unless you pass --force.",
            config_root.display()
        )));
    }

    let mut report = RestoreReport {
        git_history_present: meta.join("config.bundle").exists(),
        ..Default::default()
    };
    let writes = Writes::for_run(dry_run);

    // Copy the config, entry by entry, skipping only the bundle's own metadata directory so
    // the restored root is a config root and not a bundle. Everything is staged beside the
    // config root and moved in only once every copy has succeeded, so an interrupted restore
    // leaves the root empty and a retry is not refused by its own partial output.
    writes.mkdir(config_root).await?;
    let bundled_registry = meta.join("registry.json");
    let staging_parent = config_root
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(config_root);
    if writes.previewing() {
        let mut rd = tokio::fs::read_dir(bundle_dir).await.map_err(Error::from)?;
        while let Some(entry) = rd.next_entry().await.map_err(Error::from)? {
            let name = entry.file_name();
            if name.to_string_lossy() == BUNDLE_META_DIR {
                continue;
            }
            let from = entry.path();
            let to = config_root.join(&name);
            if entry.file_type().await.map_err(Error::from)?.is_dir() {
                report.config_files += copy_dir_recursive(&from, &to, None, writes).await?;
            } else {
                if let Some(p) = to.parent() {
                    writes.mkdir(p).await?;
                }
                writes.copy(&from, &to).await?;
                report.config_files += 1;
            }
        }
        if bundled_registry.exists() {
            if let Some(p) = registry_path.parent() {
                writes.mkdir(p).await?;
            }
            writes.copy(&bundled_registry, registry_path).await?;
            report.registry_restored = true;
        }
        return Ok(report);
    }

    let staging = tempfile::Builder::new()
        .prefix(".shall-restore-")
        .tempdir_in(staging_parent)
        .map_err(Error::from)?;
    let mut entries_staged: Vec<std::ffi::OsString> = Vec::new();
    let mut rd = tokio::fs::read_dir(bundle_dir).await.map_err(Error::from)?;
    while let Some(entry) = rd.next_entry().await.map_err(Error::from)? {
        let name = entry.file_name();
        if name.to_string_lossy() == BUNDLE_META_DIR {
            continue;
        }
        let from = entry.path();
        let staged_to = staging.path().join(&name);
        if entry.file_type().await.map_err(Error::from)?.is_dir() {
            report.config_files += copy_dir_recursive(&from, &staged_to, None, writes).await?;
        } else {
            writes.copy(&from, &staged_to).await?;
            report.config_files += 1;
        }
        entries_staged.push(name);
    }
    // The registry lives in the data root, not the config repo, so it is restored separately;
    // it is staged with the rest so a failure there cannot leave the config half-restored.
    let staged_registry = staging.path().join(".shall-registry-staging");
    if bundled_registry.exists() {
        writes.copy(&bundled_registry, &staged_registry).await?;
    }

    let mut committed = crate::utils::file::CommitJournal::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let aside = staging.path().join(".displaced");
    let mut commit = || -> Result<()> {
        for name in &entries_staged {
            move_staged_tree(
                &staging.path().join(name),
                &config_root.join(name),
                &mut committed,
                &aside,
                &mut created_dirs,
            )?;
        }
        if bundled_registry.exists() {
            if let Some(p) = registry_path.parent() {
                ensure_dir_tracked(p, &mut created_dirs)?;
            }
            committed.place(&staged_registry, registry_path, &aside)?;
        }
        Ok(())
    };
    if let Err(e) = commit() {
        committed.rollback();
        for dir in created_dirs.iter().rev() {
            let _ = std::fs::remove_dir(dir);
        }
        return Err(e);
    }
    report.registry_restored = bundled_registry.exists();

    Ok(report)
}

/// Record which of `dir`'s ancestors do not exist yet, so a failed commit can remove them.
fn ensure_dir_tracked(dir: &Path, created: &mut Vec<PathBuf>) -> Result<()> {
    let mut missing = Vec::new();
    let mut cur = dir.to_path_buf();
    while !cur.exists() {
        missing.push(cur.clone());
        match cur.parent() {
            Some(p) if p != cur => cur = p.to_path_buf(),
            _ => break,
        }
    }
    crate::utils::file::ensure_dir(dir)?;
    for m in missing {
        created.push(m);
    }
    Ok(())
}

/// Move one staged entry into the restored root, descending into directories so an existing
/// directory from a `--force` restore is merged into rather than replaced.
fn move_staged_tree(
    staged: &Path,
    dest: &Path,
    committed: &mut crate::utils::file::CommitJournal,
    aside: &Path,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<()> {
    let meta = std::fs::symlink_metadata(staged).map_err(Error::from)?;
    if meta.is_dir() {
        for entry in std::fs::read_dir(staged).map_err(Error::from)? {
            let entry = entry.map_err(Error::from)?;
            move_staged_tree(
                &entry.path(),
                &dest.join(entry.file_name()),
                committed,
                aside,
                created_dirs,
            )?;
        }
        return Ok(());
    }
    if let Some(p) = dest.parent() {
        ensure_dir_tracked(p, created_dirs)?;
    }
    committed.place(staged, dest, aside)?;
    Ok(())
}

/// Whether a directory exists and holds at least one entry. A missing directory is empty.
async fn dir_has_entries(dir: &Path) -> bool {
    match tokio::fs::read_dir(dir).await {
        Ok(mut rd) => rd.next_entry().await.ok().flatten().is_some(),
        Err(_) => false,
    }
}

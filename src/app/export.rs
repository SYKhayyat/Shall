// src/app/export.rs
//
// Reverse of `adopt`/import: emit the managed package set as NATIVE manifests
// (Brewfile, requirements.txt, package.json, Aptfile). This is the "no lock-in" escape
// hatch — you can always leave Shall, or hand a native file to a tool that speaks it.
//
// The per-format renderers are pure (state in, text out) so they are unit-tested without
// touching the filesystem or any backend.

use crate::core::Result;
use std::path::{Path, PathBuf};

/// A managed package reduced to what the exporters need.
pub type Pkg = (String, String, Option<String>);

/// Snapshot the managed set as `(backend, name, version)`, preferring the live installed
/// version and falling back to the recorded one.
/// Every managed package with the version the manager reports for it, asked concurrently.
///
/// **The one implementation, and it fans out.** This existed twice — here and as
/// `insight::resolve_managed` — and both were a serial `for` loop `await`ing `info()` once per
/// *package*, each of which spawns a child process. `shall --timings` measured the result at
/// **1.0× overlap with one wave per child**: a serial loop wearing a fan-out's clothes, ~9s for
/// `sbom` and ~11s for `export` against 3.6s for `list` doing more work over the same managers.
///
/// Bounded by `spawn_parallel` for the same reason every other fan-out here is bounded by a
/// setting rather than a number: a machine with hundreds of managed packages would otherwise
/// start hundreds of processes at once. **Not `max_parallel`**, though — the core count was the
/// wrong number for this fan-out in both directions (#111): a child here is a manager being
/// asked a question, so the run is waiting rather than computing, and a two-core runner asked its
/// managers two at a time however many it had. One future per **manager**, too: `pacman` and
/// `yay` are two programs over one database, so the packages of a shared manager are asked in
/// sequence and the budget is spent on managers that can actually answer in parallel.
pub async fn managed_pkgs(
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    registry: &crate::backends::BackendRegistry,
    config: &crate::config::Config,
) -> Vec<Pkg> {
    use futures::stream::StreamExt;

    let recorded: Vec<Pkg> = {
        let state = state.lock().await;
        state
            .managed()
            .map(|p| (p.backend.clone(), p.name.clone(), p.version.clone()))
            .collect()
    };

    // **One future per manager, not per package.** Two things follow, and both are the reason:
    // the budget is spent on managers that can answer at once rather than on sibling futures
    // waiting for the same manager's listing, and `pacman` + `yay` — two programs over one
    // database, which `app::stale_lock::lock_key` is the one place that knows — are asked in
    // sequence rather than together (#111).
    let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (at, (backend, _, _)) in recorded.iter().enumerate() {
        let key = crate::app::stale_lock::lock_key(backend);
        match seen.get(key) {
            Some(&group) => groups[group].1.push(at),
            None => {
                seen.insert(key, groups.len());
                groups.push((key, vec![at]));
            }
        }
    }

    // `buffered`, not `buffer_unordered`: the SBOM and every export format are documents whose
    // row order should not depend on which manager answered first.
    let answered: Vec<Vec<(usize, Option<String>)>> = futures::stream::iter(groups)
        .map(|(_key, members)| {
            let recorded = &recorded;
            async move {
                let mut rows = Vec::with_capacity(members.len());
                for at in members {
                    let (backend, name, rec) = &recorded[at];
                    let queryable = registry
                        .get(backend)
                        .and_then(|b| b.as_queryable().cloned());
                    let version = match queryable {
                        Some(q) => match q.info(name).await {
                            Ok(Some(p)) => p.version.or_else(|| rec.clone()),
                            _ => rec.clone(),
                        },
                        None => rec.clone(),
                    };
                    rows.push((at, version));
                }
                rows
            }
        })
        .buffered(config.spawn_parallel.max(1))
        .collect()
        .await;

    let mut versions: Vec<Option<String>> = recorded.iter().map(|(_, _, v)| v.clone()).collect();
    for group in answered {
        for (at, version) in group {
            versions[at] = version;
        }
    }
    recorded
        .into_iter()
        .zip(versions)
        .map(|((backend, name, _), version)| (backend, name, version))
        .collect()
}

/// The formats `export` can emit, plus which output filename each conventionally uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Brew,
    Pip,
    Npm,
    Apt,
    /// A NixOS module (`J5`). The odd one out: the other four are the native manifest of ONE
    /// manager, and this one is the system configuration of a whole operating system — so it
    /// takes the `nix:` and `nixos:` sets together, which is what a reader would expect
    /// `shall export --format nix` on a NixOS box to hand them.
    Nix,
}

impl Format {
    /// **Every format and the words it answers to, canonical first — the one list.**
    ///
    /// `parse`, [`Format::all`], [`Format::WORDS`] and the `--help` text all read this, so a word
    /// cannot be accepted without being advertised or advertised without being accepted. Before
    /// this the vocabulary existed three times: a `match` in `parse`, a hand-written `One of:`
    /// line in the clap doc comment, and `brew|pip|npm|apt` in `src/main.rs`'s refusal hint — and
    /// the three disagreed: `nix`, the NixOS module `J5` added, was accepted and unnamed (#191).
    ///
    /// The aliases are not decoration. `brewfile`, `requirements.txt` and `package.json` are the
    /// names of the files these formats *are*, and somebody typing the filename is asking for the
    /// format, not making a mistake.
    pub const NAMES: [(Format, &'static [&'static str]); 5] = [
        (Format::Brew, &["brew", "brewfile"]),
        (Format::Pip, &["pip", "requirements", "pipx"]),
        (Format::Npm, &["npm", "node", "package.json"]),
        (Format::Apt, &["apt", "aptfile", "deb"]),
        (Format::Nix, &["nix", "nixos"]),
    ];

    /// The canonical words, in the order the help lists them.
    pub const WORDS: &'static [&'static str] = &["brew", "pip", "npm", "apt", "nix"];

    /// The `--help` line, and the only place a reader learns what `--format` takes.
    ///
    /// Written by hand because clap's derive wants a `&'static str` at compile time, and checked
    /// against [`Format::NAMES`] by
    /// `tests/app/export/the_help_names_every_format_and_every_alias.rs`. That is the difference
    /// between a help text and a help text somebody verifies: the first drifts, the second fails a
    /// test when it does.
    pub const HELP: &'static str = "brew | pip | npm | apt (a manager's own manifest), nix (a \
NixOS module), or bash | ansible | nix (a script calling the managers; nix as a script needs \
--from-declaration or --from-scan). Also accepts brewfile, requirements, pipx, node, \
package.json, aptfile, deb, nixos";

    pub fn parse(s: &str) -> Option<Self> {
        let word = s.to_ascii_lowercase();
        Self::NAMES
            .iter()
            .find(|(_, words)| words.contains(&word.as_str()))
            .map(|(format, _)| *format)
    }

    /// The word this format answers to, canonical and not an alias.
    pub fn as_str(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(format, _)| *format == self)
            .and_then(|(_, words)| words.first())
            .copied()
            .unwrap_or("brew")
    }

    pub fn filename(self) -> &'static str {
        match self {
            Format::Brew => "Brewfile",
            Format::Pip => "requirements.txt",
            Format::Npm => "package.json",
            Format::Apt => "Aptfile",
            // The name the `nixos:` backend generates, so an export can be dropped straight into
            // `/etc/nixos` and imported. Two files with one job would be two files to keep in
            // step.
            Format::Nix => crate::backends::nixos::GENERATED,
        }
    }

    pub fn all() -> [Format; 5] {
        let [a, b, c, d, e] = Self::NAMES;
        [a.0, b.0, c.0, d.0, e.0]
    }

    /// True if a backend's packages belong in this format's output.
    fn accepts(self, backend: &str) -> bool {
        match self {
            Format::Brew => backend == "brew",
            Format::Pip => backend == "pip" || backend == "pipx",
            Format::Npm => matches!(backend, "npm" | "pnpm" | "yarn" | "bun"),
            Format::Apt => backend == "apt",
            // Both, deliberately. A package installed through the profile and one written into
            // the system configuration are the same package to somebody asking for "my nix
            // packages as a module", and an export that silently dropped half of them would be
            // the wrong answer quietly.
            Format::Nix => backend == "nix" || backend == "nixos",
        }
    }

    /// Render this format from the managed set. Returns `Ok(None)` when no package applies (so
    /// the caller can skip writing an empty file and say so honestly); the error half is a
    /// renderer refusing its input — a Nix name it cannot render safely — reported rather than
    /// written around.
    pub fn render(self, pkgs: &[Pkg]) -> Result<Option<String>> {
        let mut rows: Vec<&Pkg> = pkgs.iter().filter(|(b, _, _)| self.accepts(b)).collect();
        if rows.is_empty() {
            return Ok(None);
        }
        rows.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(Some(match self {
            Format::Brew => {
                let mut s = String::from("# Generated by `shall export` — Homebrew Bundle\n");
                for (_, name, _) in &rows {
                    s.push_str(&format!("brew \"{}\"\n", name));
                }
                s
            }
            Format::Pip => {
                let mut s = String::from("# Generated by `shall export`\n");
                for (_, name, ver) in &rows {
                    match ver {
                        Some(v) if !v.is_empty() && v != "unknown" => {
                            s.push_str(&format!("{}=={}\n", name, v))
                        }
                        _ => s.push_str(&format!("{}\n", name)),
                    }
                }
                s
            }
            Format::Npm => {
                // A minimal but valid package.json with a dependencies map.
                let deps: serde_json::Map<String, serde_json::Value> = rows
                    .iter()
                    .map(|(_, name, ver)| {
                        let spec = match ver {
                            Some(v) if !v.is_empty() && v != "unknown" => format!("^{}", v),
                            _ => "*".to_string(),
                        };
                        (name.clone(), serde_json::Value::String(spec))
                    })
                    .collect();
                let doc = serde_json::json!({
                    "name": "shall-export",
                    "private": true,
                    "dependencies": deps,
                });
                serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n"
            }
            Format::Apt => {
                let mut s = String::from("# Generated by `shall export`\n");
                for (_, name, _) in &rows {
                    s.push_str(&format!("{}\n", name));
                }
                s
            }
            // **Rendered by the backend, not here.** `backends::nixos::render` is what the
            // `nixos:` prefix writes into `/etc/nixos`, and it is the text
            // `scripts/nix-validate.sh` points a real Nix parser at. A second renderer for the
            // same file format would be a second thing to keep valid, and only one of the two
            // would be under that gate.
            //
            // Versions are dropped on purpose: a NixOS module pins packages by pinning nixpkgs,
            // not per package, which is the same reason `nixos:` refuses an `@version=`.
            //
            // Packages only, and that is not an omission: `export` renders what the *managed
            // set* holds, and a `service:` or `firewall:` line is not a package in it. The
            // services and the perimeter reach the same file through `sync` on a NixOS host.
            Format::Nix => crate::backends::nixos::render(&crate::backends::nixos::Module {
                packages: rows.iter().map(|(_, name, _)| name.clone()).collect(),
                ..Default::default()
            })?,
        }))
    }
}

/// What `export` did, or would do, with one format's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// No package maps to this format, so no file.
    NoPackages,
    Wrote(PathBuf),
    /// The natural filename was taken by a file Shall did not write, so the export landed
    /// beside it under `renamed`.
    WroteBeside {
        taken: PathBuf,
        renamed: PathBuf,
    },
    /// `--dry-run`: this is where the bytes would have gone.
    WouldWrite(PathBuf),
}

/// The export's filename with `.shall` inserted before the extension, used when the real
/// filename is already taken: `package.json` -> `package.shall.json`, `Brewfile` ->
/// `Brewfile.shall`.
pub fn beside(name: &str) -> String {
    match name.split_once('.') {
        Some((stem, ext)) => format!("{}.shall.{}", stem, ext),
        None => format!("{}.shall", name),
    }
}

/// The first free name in the `beside` family, so a second export never clobbers the first
/// export's fallback either.
pub async fn free_path(out_dir: &Path, name: &str) -> PathBuf {
    let base = beside(name);
    let first = out_dir.join(&base);
    if !tokio::fs::try_exists(&first).await.unwrap_or(false) {
        return first;
    }

    // One directory read rather than up to 998 `stat` calls and 998 `format!` allocations to
    // answer a question the directory listing answers once.
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Ok(mut entries) = tokio::fs::read_dir(out_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            taken.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    for n in 2..1000 {
        let candidate = format!("{}.{}", base, n);
        if !taken.contains(&candidate) {
            return out_dir.join(candidate);
        }
    }
    first
}

/// Emit one or all formats. When `to_stdout`, a single format is printed; otherwise files are
/// written into `out_dir`.
///
/// `export` runs in directories full of real files it did not create — the default `out_dir`
/// is `.`, and `package.json`/`Brewfile` are exactly the names a real project already uses.
/// So an existing file is never replaced unless `force` says to: the export goes to a
/// non-colliding name instead, and the caller reports where.
pub async fn export(
    state: &tokio::sync::Mutex<crate::core::StateRegistry>,
    registry: &crate::backends::BackendRegistry,
    config: &crate::config::Config,
    format: Option<Format>,
    out_dir: &Path,
    to_stdout: bool,
    force: bool,
) -> Result<Vec<(String, Outcome)>> {
    // `dry_run` and the fan-out's budget arrived as two separate arguments and took this past the
    // seven clippy allows. They are both readings of one thing the caller already holds, so the
    // fix is the configuration itself rather than a wider signature.
    let dry_run = config.dry_run;
    let pkgs = managed_pkgs(state, registry, config).await;
    let formats: Vec<Format> = match format {
        Some(f) => vec![f],
        None => Format::all().to_vec(),
    };

    let mut results = Vec::new();
    if to_stdout {
        // Only meaningful for a single format; print it (or a note if empty).
        let f = formats[0];
        match f.render(&pkgs)? {
            Some(text) => print!("{}", text),
            None => eprintln!("# no packages map to {}", f.filename()),
        }
        return Ok(results);
    }

    if !dry_run {
        crate::utils::file::ensure_dir_async(out_dir).await?;
    }
    for f in formats {
        let name = f.filename().to_string();
        let text = match f.render(&pkgs)? {
            Some(t) => t,
            None => {
                results.push((name, Outcome::NoPackages));
                continue;
            }
        };
        let natural = out_dir.join(&name);
        let taken = tokio::fs::try_exists(&natural).await.unwrap_or(false);

        let (target, outcome) = if taken && !force {
            let alt = free_path(out_dir, &name).await;
            let o = if dry_run {
                Outcome::WouldWrite(alt.clone())
            } else {
                Outcome::WroteBeside {
                    taken: natural.clone(),
                    renamed: alt.clone(),
                }
            };
            (alt, o)
        } else if dry_run {
            (natural.clone(), Outcome::WouldWrite(natural.clone()))
        } else {
            (natural.clone(), Outcome::Wrote(natural.clone()))
        };

        if !dry_run {
            crate::utils::file::atomic_write_off_the_runtime(&target, &text).await?;
        }
        results.push((name, outcome));
    }
    Ok(results)
}

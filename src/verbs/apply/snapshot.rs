//! The manifest as it stood before an imperative edit, so a converge that refuses or is
//! declined puts every file back exactly as the user wrote it.

use crate::config::grammar::Origin;
use crate::verbs::prelude::*;

/// Every manifest file an imperative edit can write, and what each held before it.
///
/// `apply` writes the declaration before it converges (S15), and the converge's unattended
/// refusal — or a review the person declined (`#582`) — arrives after that write. Capturing the
/// files around the edit lets the refusal put the manifest back exactly as the user wrote it —
/// removing the line by name would lose a line the edit had replaced, and leave a module and its
/// `use` line behind.
pub(super) struct ManifestSnapshot {
    files: Vec<(std::path::PathBuf, Option<String>)>,
}

/// The manifest files an imperative edit lands in for this `into` (or the landing default).
///
/// The snapshot needs these by name, not from a directory listing: a module or profile the
/// edit creates does not exist when the listing runs, and a file the edit created would
/// otherwise survive the refusal's restore.
pub(super) fn declaration_targets(
    app: &App,
    into: Option<&str>,
    landing: crate::model::Landing,
) -> Vec<std::path::PathBuf> {
    let layout = app.config.layout();
    let mut paths = vec![landing.target().file(&layout)];
    if let Some(name) = into {
        if let Ok(target) = crate::model::Target::parse(name, &Origin::argument()) {
            paths.push(target.file(&layout));
        }
    }
    paths
}

impl ManifestSnapshot {
    /// `written` names the files the coming edit can create; a path already on disk comes
    /// from the listing, and an absent one has to be here or `restore` has nothing to remove.
    pub(super) fn capture(app: &App, written: &[std::path::PathBuf]) -> Self {
        let layout = app.config.layout();
        let mut paths = vec![layout.active_file()];
        for dir in [layout.modules_dir(), layout.profiles_dir()] {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut found: Vec<_> = entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                    .collect();
                found.sort();
                paths.extend(found);
            }
        }
        paths.extend(written.iter().cloned());
        paths.sort();
        paths.dedup();
        let files = paths
            .into_iter()
            .filter_map(|path| match std::fs::read_to_string(&path) {
                Ok(body) => Some((path, Some(body))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some((path, None)),
                // An unreadable manifest is one the edit itself would have refused, so there
                // is nothing this snapshot has to put back.
                Err(_) => None,
            })
            .collect();
        Self { files }
    }

    pub(super) fn restore(self) {
        for (path, before) in self.files {
            let now = std::fs::read_to_string(&path).ok();
            if now == before {
                continue;
            }
            match before {
                Some(body) => {
                    if let Err(e) = crate::utils::file::persist(&path, &body) {
                        warn!(
                            "`{}` could not be put back after the refusal: {}",
                            path.display(),
                            e
                        );
                    }
                }
                None => {
                    let _ = crate::utils::file::force_remove(&path);
                }
            }
        }
    }
}

/// The confirmation `apply`'s package half passes through (R5), for a resource line.
///
/// Nobody at the terminal is a refusal in the package half's own words, so the run exits 3 the
/// same way; a person there is asked, and a no leaves the files and the machine alone.
pub(super) fn confirm_resource_change(
    app: &App,
    out: Output,
    confirmed: bool,
    what: &str,
) -> Result<()> {
    // A preview changes nothing, and a JSON run is on the script path the package half already
    // asks no question of. A composing verb (`repo add`, `service enable`) is its own consent.
    if app.config.yes || app.config.dry_run || !out.is_human() || confirmed {
        return Ok(());
    }
    let proceed = crate::core::prompt::confirm(
        app.config.yes,
        what,
        crate::core::prompt::Unattended::Refuse(
            "Refusing to apply changes without confirmation in a non-interactive shell. \
             Re-run with --yes to proceed, or --dry-run to preview.",
        ),
    )?;
    if !proceed {
        return Err(crate::core::Error::Cancelled.into());
    }
    Ok(())
}

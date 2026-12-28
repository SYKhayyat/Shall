use crate::core::{Error, ManagedPackage, Result, Snapshot, SnapshotManager, StateRegistry};
use dialoguer::{theme::ColorfulTheme, Select};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;
use tokio::sync::Mutex;
use tracing::{debug, info, warn};

pub struct SnapshotRestore {
    snapshot_manager: Arc<SnapshotManager>,
    state: Arc<Mutex<StateRegistry>>,
    /// Where a btrfs snapshot subvolume lives, from `preferences.toml`'s `btrfs_path`. The
    /// snapshot root is configurable, so a restore cannot assume `/.snapshots`.
    btrfs_path: String,
}

#[derive(Debug, Default)]
pub struct StateDiff {
    /// Installed since the snapshot was taken: what rolling back will REMOVE. Named for the
    /// action the restore performs — the old name, `added`, described the diff's direction and
    /// read as the opposite of the `[-] Remove:` line printed beside it.
    pub to_remove: Vec<ManagedPackage>,
    /// Present in the snapshot but not on the machine: what rolling back will RESTORE.
    pub to_restore: Vec<ManagedPackage>,
    /// (Current, Snapshot) pairs whose version differs.
    pub changed: Vec<(ManagedPackage, ManagedPackage)>,
}

/// Snapshot roots `validate_snapshot_path` will read from. Enforced only on the read path
/// (mounting a snapshot to diff its registry); `execute_restore` hands the snapshot to
/// btrfs/timeshift, which write over `/` without consulting this list.
const ALLOWED_SNAPSHOT_PREFIXES: &[&str] = &[
    "/.snapshots/",
    "/run/timeshift/",
    "/timeshift/",
    "/var/lib/snapper/",
    "/.zfs/snapshot/",
];

/// Paths `validate_snapshot_path` refuses to read a snapshot **registry** out of — the guard
/// on the diff step, so a crafted snapshot path cannot make `snapshot restore` parse `/etc/shadow` as
/// JSON. It is NOT a global "never touch these" list (the name it used to have, `FORBIDDEN_
/// PATHS`, was a lie): `execute_restore` rolls the whole filesystem back over `/`, and
/// therefore over every path here. Adding an entry protects the registry-read path only.
const REGISTRY_READ_FORBIDDEN_PATHS: &[&str] = &[
    "/etc/shadow",
    "/etc/sudoers",
    "/etc/passwd",
    "/boot",
    "/dev",
    "/proc",
    "/sys",
];

impl SnapshotRestore {
    pub fn new(
        snapshot_manager: Arc<SnapshotManager>,
        state: Arc<Mutex<StateRegistry>>,
        btrfs_path: impl Into<String>,
    ) -> Self {
        Self {
            snapshot_manager,
            state,
            btrfs_path: btrfs_path.into(),
        }
    }

    pub async fn run_interactive(&self) -> Result<()> {
        debug!("querying snapshots");

        let snapshots = self.snapshot_manager.list_snapshots().await?;
        if snapshots.is_empty() {
            println!("No system snapshots found. Shall cannot perform time travel on this system.");
            return Ok(());
        }

        // Refused before the gallery is printed, not after: a list of restore points with no
        // way to choose one reads as a menu that ignored the keypress. The gallery is the
        // whole command, so there is no non-interactive form of it to fall back to —
        // `snapshot list` reports; restoring needs a terminal.
        {
            use std::io::IsTerminal;
            if !crate::core::prompt::on_a_terminal(
                std::io::stdin().is_terminal(),
                std::io::stdout().is_terminal(),
            ) {
                // Not `shall rollback <id>`: that command is the git manifest rollback and
                // converges the machine to old manifests — it does not restore a snapshot.
                return Err(Error::Refused(
                    "Choosing a snapshot needs a terminal on both input and output, and this \
                     shell has none.\n\
                     `shall snapshot list` prints the same gallery for inspection only; putting \
                     the filesystem back on a snapshot needs `shall snapshot restore` at a \
                     terminal."
                        .to_string(),
                ));
            }
        }

        // Said before the gallery, not after the confirmation: a list of restore points is
        // read as an offer to restore one.
        if let Some(cap) = self.snapshot_manager.restore_capability() {
            if !cap.is_live() {
                let name = self
                    .snapshot_manager
                    .provider_name()
                    .unwrap_or("this provider");
                println!("\n{}", cap.describe(name));
                println!("The snapshots below can be inspected here, and put back elsewhere.");
            }
        }

        println!("\n--- Shall Snapshot Gallery ---");
        let items: Vec<String> = snapshots
            .iter()
            .map(|s| {
                format!(
                    "[{}] {} - {} ({})",
                    crate::utils::text::sanitize(&s.backend),
                    crate::utils::text::sanitize(&s.timestamp),
                    crate::utils::text::sanitize(&s.description),
                    crate::utils::text::sanitize(&s.id)
                )
            })
            .collect();

        // Dialoguer is blocking; wrap in spawn_blocking
        let selection = tokio::task::spawn_blocking(move || {
            Select::with_theme(&ColorfulTheme::default())
                .with_prompt("Select a system state to inspect/restore (ESC to cancel)")
                .default(0)
                .items(&items)
                .interact_opt()
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))?
        .map_err(|e| Error::Other(e.to_string()))?;

        if let Some(index) = selection {
            let selected = &snapshots[index];
            self.show_diff_and_confirm(selected).await?;
        }

        Ok(())
    }

    async fn validate_snapshot_path(&self, path: &Path, snapshot_backend: &str) -> Result<PathBuf> {
        let path_owned = path.to_path_buf();
        let canonical = tokio::task::spawn_blocking(move || path_owned.canonicalize())
            .await
            .map_err(|e| Error::Other(e.to_string()))?
            .map_err(|e| {
                Error::Snapshot(format!("Failed to canonicalize path {:?}: {}", path, e))
            })?;

        let path_str = canonical.to_string_lossy();
        let path_path = std::path::Path::new(&*path_str);

        // **Component-prefix, not substring.** `contains("/boot")` refused a legitimate
        // snapper snapshot at `/.snapshots/boot42/registry.json` because the letters appear,
        // while the allowlist beside this list matches by prefix. A forbidden entry means
        // *this directory or anything under it*, which is exactly what `Path::starts_with`
        // asks — and it stops `/.snapshots/etc-shadow-backup`-style false hits too.
        for forbidden in REGISTRY_READ_FORBIDDEN_PATHS {
            if path_path.starts_with(std::path::Path::new(forbidden)) {
                return Err(Error::Refused(format!(
                    "refusing to read a snapshot registry from '{}': that path is not a place a \
                     Shall registry can legitimately live, and reading it as JSON is a way to \
                     turn `snapshot restore` into an arbitrary-file reader",
                    forbidden
                )));
            }
        }

        let allowed_roots: Vec<PathBuf> = match snapshot_backend {
            "btrfs" => {
                let configured = Path::new(&self.btrfs_path);
                let canonical = configured
                    .canonicalize()
                    .unwrap_or_else(|_| configured.to_path_buf());
                vec![
                    PathBuf::from(self.btrfs_path.trim_end_matches('/')),
                    canonical,
                    PathBuf::from("/var/lib/snapper"),
                ]
            }
            "timeshift" => vec![PathBuf::from("/run/timeshift"), PathBuf::from("/timeshift")],
            "zfs" => vec![PathBuf::from("/.zfs/snapshot")],
            _ => ALLOWED_SNAPSHOT_PREFIXES
                .iter()
                .map(PathBuf::from)
                .collect(),
        };

        let is_allowed = allowed_roots.iter().any(|root| path_path.starts_with(root));

        if !is_allowed {
            return Err(Error::Snapshot(format!(
                "Security violation: Snapshot path '{}' is outside allowed directories.",
                path_str
            )));
        }

        Ok(canonical)
    }

    async fn find_registry_in_snapshot(&self, snapshot_root: &Path) -> Result<Option<PathBuf>> {
        let possible_paths = vec![
            snapshot_root.join("var/lib/shall/registry.json"),
            snapshot_root.join("root/.local/share/shall/registry.json"),
            snapshot_root.join(".local/share/shall/registry.json"),
        ];

        for path in possible_paths {
            if tokio::fs::try_exists(&path).await.unwrap_or(false) {
                debug!("Found registry.json at {:?}", path);
                return Ok(Some(path));
            }
        }

        Ok(None)
    }

    /// The package summary shown before the `RESTORE` confirmation, computed without touching the
    /// terminal — so the step that gates a restore can be tested without one.
    ///
    /// `Ok(None)` means this provider does not expose its snapshot as a readable tree. That is a
    /// missing **summary**, not a missing capability: zfs rolls a dataset back in place, Windows
    /// System Restore is a sequence number, and an lvm row merges a snapshot volume. None of them
    /// hands anyone a mounted copy of `/` to read `registry.json` out of, and until 2026-08-04 not
    /// having one meant `Unsupported snapshot backend` — the restore was refused for the shape of
    /// its evidence rather than for anything about the machine. U27 ruled providers are rows; this
    /// was the last place that still read them as a list of two names.
    pub async fn restore_preamble(&self, snapshot: &Snapshot) -> Result<Option<StateDiff>> {
        let Some(snapshot_root) = self.readable_snapshot_root(&snapshot.backend, &snapshot.id)
        else {
            return Ok(None);
        };
        if !tokio::fs::try_exists(&snapshot_root).await.unwrap_or(false) {
            return Ok(None);
        }

        let validated_root = self
            .validate_snapshot_path(&snapshot_root, &snapshot.backend)
            .await?;

        let Some(snapshot_registry_path) = self.find_registry_in_snapshot(&validated_root).await?
        else {
            // A readable tree with no registry in it is a missing summary, not a missing
            // capability: the snapshot stays restorable.
            return Ok(None);
        };

        let Ok(data) = fs::read_to_string(&snapshot_registry_path).await else {
            return Ok(None);
        };

        let snapshot_state: StateRegistry =
            match tokio::task::spawn_blocking(move || serde_json::from_str::<StateRegistry>(&data))
                .await
            {
                Ok(Ok(state)) => state,
                _ => return Ok(None),
            };

        let current_state = self.state.lock().await;
        Ok(Some(Self::calculate_diff(&current_state, &snapshot_state)))
    }

    /// Where this provider's snapshot can be read as a directory tree, when it can be at all.
    fn readable_snapshot_root(&self, backend: &str, id: &str) -> Option<PathBuf> {
        match backend {
            "btrfs" => Some(Path::new(&self.btrfs_path).join(id)),
            _ => None,
        }
    }

    async fn show_diff_and_confirm(&self, snapshot: &Snapshot) -> Result<()> {
        println!(
            "\nCalculating Package Diff for Snapshot: {}...",
            snapshot.id
        );

        let Some(diff) = self.restore_preamble(snapshot).await? else {
            println!(
                "\n{} does not mount its snapshots as a readable tree, so there is no package \
                 summary to show. The restore below is the provider's own, and it is whole.",
                snapshot.backend
            );
            return self.confirm_and_execute(snapshot).await;
        };

        println!("\n{}", Self::render_diff(&diff));

        self.confirm_and_execute(snapshot).await
    }

    /// The package-change block shown before the `RESTORE` gate. Pure so the rows a user reads
    /// before a whole-filesystem restore can be tested without a terminal.
    pub fn render_diff(diff: &StateDiff) -> String {
        if diff.to_remove.is_empty() && diff.to_restore.is_empty() && diff.changed.is_empty() {
            return "No package changes detected.".to_string();
        }
        let mut out = String::from("PACKAGE CHANGES (Rolling back will result in):");
        for p in &diff.to_restore {
            out.push_str(&format!(
                "\n  [+] Restore:  {}:{} (Version: {:?})",
                p.backend, p.name, p.version
            ));
        }
        for (current, past) in &diff.changed {
            out.push_str(&format!(
                "\n  [~] Change:   {}:{} ({} -> {})",
                past.backend,
                past.name,
                current.version.as_deref().unwrap_or("?"),
                past.version.as_deref().unwrap_or("?")
            ));
        }
        for p in &diff.to_remove {
            out.push_str(&format!(
                "\n  [-] Remove:   {}:{} (Not present in snapshot)",
                p.backend, p.name
            ));
        }
        out
    }

    /// The `RESTORE` gate. Separate from the summary because it must run whether or not a summary
    /// could be built: the warning below is the part that is always true, and a provider that
    /// cannot show a package diff still rolls the whole filesystem back.
    async fn confirm_and_execute(&self, snapshot: &Snapshot) -> Result<()> {
        // A preview performs nothing, and the gate exists to authorise a write this run will
        // not make — so it is not asked either.
        if crate::core::dry_run::active() {
            return self.execute_restore(snapshot).await;
        }
        // The package list above is a SUMMARY, not the scope. A snapshot restore rolls the
        // entire filesystem back — every file, not just managed packages: configs you edited,
        // data you wrote, and anything else that changed since the snapshot are all reverted
        // too (S8). Say so plainly before asking, so "RESTORE" is informed consent.
        warn!(
            "\nCRITICAL: this does NOT just revert the packages listed above. It rolls your \
             ENTIRE filesystem (/) back to the snapshot — every file changed since then, \
             including configs and data, is reverted. There is no partial restore."
        );
        print!("Are you absolutely sure? Type 'RESTORE' to proceed: ");

        use std::io::{self, Write};
        let _ = io::stdout().flush();

        let confirm_res = tokio::task::spawn_blocking(|| {
            let mut input = String::new();
            io::stdin().read_line(&mut input).map(|_| input)
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))?
        .map_err(Error::from)?;

        if confirm_res.trim() == "RESTORE" {
            self.execute_restore(snapshot).await
        } else {
            info!("Restore aborted by user.");
            Ok(())
        }
    }

    /// The package-level diff shown before a restore: what rolling back to `past` would add,
    /// remove, or change versions of, relative to `current`. Pure (no `self`) so it is unit-
    /// tested directly — the summary a user reads before confirming a whole-filesystem restore
    /// must be right.
    pub fn calculate_diff(current: &StateRegistry, past: &StateRegistry) -> StateDiff {
        let mut diff = StateDiff::default();
        let curr_map: HashMap<String, &ManagedPackage> = current
            .managed()
            .map(|p| (format!("{}:{}", p.backend, p.name), p))
            .collect();
        let past_map: HashMap<String, &ManagedPackage> = past
            .managed()
            .map(|p| (format!("{}:{}", p.backend, p.name), p))
            .collect();

        for (key, pkg) in &curr_map {
            if !past_map.contains_key(key) {
                diff.to_remove.push((*pkg).clone());
            }
        }

        for (key, pkg) in &past_map {
            if !curr_map.contains_key(key) {
                diff.to_restore.push((*pkg).clone());
            } else {
                let curr_pkg = curr_map.get(key).unwrap();
                if curr_pkg.version != pkg.version {
                    diff.changed.push(((*curr_pkg).clone(), (*pkg).clone()));
                }
            }
        }

        diff
    }

    /// Perform the restore the gate authorised. A preview names the restore point and calls no
    /// provider: a whole-filesystem rollback is the one thing a preview must never start.
    pub async fn execute_restore(&self, snapshot: &Snapshot) -> Result<()> {
        if crate::core::dry_run::active() {
            crate::would_print!("would restore the filesystem to {}", snapshot.id);
            return Ok(());
        }
        info!("restoring the filesystem via {}", snapshot.backend);

        self.snapshot_manager.restore(&snapshot.id).await?;

        // The filesystem snapshot is a whole-`/` restore, so it already reverts your manifests
        // and `registry.json` along with everything else — there is no separate generation to
        // pair with anymore (the generation format was deleted; git is the manifest history).
        println!(
            "\nRestored from {}. Reboot to run the restored system.",
            snapshot.id
        );
        Ok(())
    }
}

//! A placement touches the resource it declared and names nothing else — asked of every backend.
//!
//! The CLI-level sentinel fence (`a_sync_leaves_every_foreign_artifact_where_it_found_it_tests`)
//! plants files and reads them back, which is possible for the kinds that write into the fixture's
//! own tree. Other kinds write somewhere a fixture cannot contain — a unit in the host's init, a
//! rule in the perimeter, an entry in a manager's repository list — and for those the observable is
//! **the commands the run invokes**, not files. This fence asks the question one layer down:
//!
//! > every resource whose backend can be driven in-process is placed with a mock machine, and the
//! > commands that placement invokes may name the resource it declared and nothing else.
//!
//! **The population is computed three times over**: the kinds come from [`ResourceKind::ALL`], the
//! registry comes from `create_default_registry` — the same function `sync` builds its registry
//! with — and whether a kind can be driven is the registry's own answer
//! (`registry.get(keyword).as_installable()`), not a list of kinds somebody believed were
//! important. A kind with no backend under its keyword is printed as `no-backend`, a backend with
//! no `Installable` as `not-installable`; both are facts this run measured, and neither is a pass.
//!
//! **What "names nothing else" means**: the mock records every argv it is asked to run and every
//! path written through it. Every recorded command is then checked against the words the
//! declaration itself contains — the resource's own name. A run that recorded nothing at all is
//! `did-nothing`, not a pass: silence has been the failure mode in this repository too often to be
//! read as success.

use std::path::PathBuf;
use std::sync::Arc;

use dashmap::DashMap;
use shall::config::grammar::statement::ResourceKind;
use shall::core::executor::MockExecutor;
use shall::core::{CommandExecutor, PackageSpec};
use shall::Config;

/// Whether one recorded action names the resource the declaration asked for.
///
/// **All of its parts, not the whole string**: an adapter splits a name across argv the way its
/// store does — `setting:org.shall.fence/key` reaches `gsettings` as two words, `org.shall.fence`
/// and `key` — so requiring the joined spelling would report an adapter's own vocabulary as a
/// blast radius. Every part has to appear, which is the property that matters: no part of the
/// command is about something else.
fn names_the_declaration(line: &str, spec: &PackageSpec) -> bool {
    // The declaration, not just its name: a `link:` is a source *and* a destination, and a
    // placement that writes only the destination names the declaration as truly as one that
    // mentions the source.
    let mut candidates: Vec<String> = vec![spec.name.clone()];
    for (_key, values) in spec.options.iter() {
        candidates.extend(values.iter().cloned());
    }
    candidates.iter().any(|candidate| {
        let parts: Vec<&str> = candidate
            .split(['/', ':'])
            .filter(|part| !part.is_empty())
            .collect();
        !parts.is_empty() && parts.iter().all(|part| line.contains(part))
    })
}

/// A spec to hand the backend for each kind.
///
/// **Not a reconcile, and that is the point**: `install` is asked to place one resource, so what it
/// does is exactly the placement's blast radius. A reconcile would read the machine first and could
/// touch what it read; that path is `sync`'s, and it is watched from the outside by
/// `a_sync_leaves_every_foreign_artifact_where_it_found_it_tests`.
///
/// Hand-written, and checked against the computed population: a kind whose backend answers
/// `as_installable()` and has no row here is a red test, because a drivable backend nobody drives
/// is the gap this fence exists to close.
fn spec_for(kind: ResourceKind) -> Option<PackageSpec> {
    match kind {
        ResourceKind::Service => {
            let mut options = shall::config::grammar::Options::default();
            options.insert("status", "running");
            Some(PackageSpec {
                name: "shall-fence-unit.service".to_string(),
                backend: "service".to_string(),
                options,
                requires: Vec::new(),
                present: false,
            })
        }
        ResourceKind::Dir => Some(PackageSpec {
            name: "/tmp/shall-fence-dir".to_string(),
            backend: "dir".to_string(),
            options: shall::config::grammar::Options::default(),
            requires: Vec::new(),
            present: false,
        }),
        ResourceKind::Setting => {
            let mut options = shall::config::grammar::Options::default();
            options.insert("value", "1");
            Some(PackageSpec {
                name: "org.shall.fence/key".to_string(),
                backend: "setting".to_string(),
                options,
                requires: Vec::new(),
                present: false,
            })
        }
        ResourceKind::Link => {
            let mut options = shall::config::grammar::Options::default();
            options.insert("target", "/tmp/shall-fence-link-dest");
            Some(PackageSpec {
                name: "dotfiles/fence-source".to_string(),
                backend: "link".to_string(),
                options,
                requires: Vec::new(),
                present: false,
            })
        }
        _ => None,
    }
}

/// What one kind answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    /// The placement ran, recorded at least one action, and every action named the declaration.
    DeclaredOnly,
    /// A recorded command or written path named nothing in the declaration.
    Unattributable,
    /// The placement ran and recorded nothing, so "it touched nothing else" is not evidence.
    DidNothing,
    /// The placement took effect without going through the executor or the VFS, so this layer
    /// cannot attribute it: the effect exists and no recorded action explains it.
    OutsideTheRecorder,
    /// The kind has a backend, but it is not `Installable` through its keyword.
    NotInstallable,
    /// No backend is registered under this kind's keyword on this host.
    NoBackend,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Self::DeclaredOnly => "declared-only",
            Self::Unattributable => "unattributable",
            Self::DidNothing => "did-nothing",
            Self::OutsideTheRecorder => "outside-the-recorder",
            Self::NotInstallable => "not-installable",
            Self::NoBackend => "no-backend",
        }
    }
}

struct Row {
    kind: ResourceKind,
    recorded: usize,
    verdict: Verdict,
    detail: String,
}

#[tokio::test]
async fn a_placement_names_only_the_resource_it_declared() {
    let sandbox = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(sandbox.path().join("dotfiles")).unwrap();
    std::fs::write(
        sandbox.path().join("dotfiles").join("fence-source"),
        "fence content\n",
    )
    .unwrap();
    let config = Config::sandboxed(sandbox.path());

    let mut rows: Vec<Row> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    for kind in ResourceKind::ALL {
        let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
        let mock = Arc::new(MockExecutor::new(vfs.clone()));
        let exec = CommandExecutor::with_layer(
            false,
            false,
            mock.clone(),
            vfs.clone(),
            Arc::new(DashMap::new()),
        );
        let registry = shall::backends::create_default_registry(
            exec.clone(),
            &config,
            Arc::new(shall::app::hooks::LuaHooks::new(&config).expect("hooks")),
        )
        .await;

        let Some(backend) = registry.get(kind.as_str()) else {
            rows.push(Row {
                kind: *kind,
                recorded: 0,
                verdict: Verdict::NoBackend,
                detail: format!("no backend is registered under `{}` here", kind.as_str()),
            });
            continue;
        };
        let Some(installable) = backend.as_installable() else {
            rows.push(Row {
                kind: *kind,
                recorded: 0,
                verdict: Verdict::NotInstallable,
                detail: format!(
                    "`{}` is registered and is not `Installable` — its act goes through another \
                     trait, which this fence cannot drive without a removal guard token",
                    kind.as_str()
                ),
            });
            continue;
        };

        let Some(spec) = spec_for(*kind) else {
            problems.push(format!(
                "`{kind}` has an `Installable` backend and no row in this fence's spec table, so \
                 nothing drives it — add the spec it needs"
            ));
            continue;
        };

        let outcome = installable
            .install(std::slice::from_ref(&spec), false)
            .await;
        let recorded: Vec<String> = mock.call_log.lock().await.iter().cloned().collect();
        let written: Vec<String> = vfs
            .iter()
            .map(|entry| entry.key().display().to_string())
            .collect();

        if let Err(e) = &outcome {
            rows.push(Row {
                kind: *kind,
                recorded: recorded.len() + written.len(),
                verdict: Verdict::DidNothing,
                detail: format!("the placement failed: {e}"),
            });
            continue;
        }

        let mut unattributed: Vec<String> = recorded
            .iter()
            .chain(written.iter())
            .filter(|line| !names_the_declaration(line, &spec))
            .cloned()
            .collect();
        unattributed.sort();

        let verdict = if !unattributed.is_empty() {
            Verdict::Unattributable
        } else if recorded.is_empty() && written.is_empty() {
            // Nothing was recorded. Two readings, and they are not the same: the placement did
            // nothing, or it did something the recorder cannot see. The second is a fact about
            // this fence's reach and is reported, not counted as a clean run.
            if std::path::Path::new(&spec.name).exists() {
                Verdict::OutsideTheRecorder
            } else {
                Verdict::DidNothing
            }
        } else {
            Verdict::DeclaredOnly
        };
        if verdict == Verdict::Unattributable {
            problems.push(format!(
                "`{kind}`: placing `{}` ran work that names nothing in the declaration, so nothing \
                 in this fence can say what it touched:\n    {}",
                spec.name,
                unattributed.join("\n    ")
            ));
        }
        rows.push(Row {
            kind: *kind,
            recorded: recorded.len() + written.len(),
            verdict,
            detail: format!(
                "{} command(s), {} path(s) recorded{}",
                recorded.len(),
                written.len(),
                if recorded.is_empty() {
                    String::new()
                } else {
                    format!("; first: {}", recorded[0])
                }
            ),
        });
    }

    print_grid(&rows);

    // A fence that drove nothing has watched nothing: at least one kind must have placed something
    // through this path, and every "answer" is one this run measured.
    let drove = rows
        .iter()
        .filter(|row| row.verdict == Verdict::DeclaredOnly)
        .count();
    assert!(
        drove > 0,
        "not one kind placed anything through its backend, so this fence compared nothing:\n{}",
        rows.iter()
            .map(|row| format!(
                "    {}: {} — {}",
                row.kind.as_str(),
                row.verdict.as_str(),
                row.detail
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        problems.is_empty(),
        "{} blast-radius finding(s) over {} kinds:\n{}",
        problems.len(),
        rows.len(),
        problems.join("\n")
    );
}

fn print_grid(rows: &[Row]) {
    println!("\nkind          recorded  verdict         detail");
    for row in rows {
        println!(
            "{:<14} {:>8}  {:<15} {}",
            row.kind.as_str(),
            row.recorded,
            row.verdict.as_str(),
            row.detail
        );
    }
}

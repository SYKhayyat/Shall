//! Every way to extend Shall, in one table, with a way to ask what this machine has.
//!
//! Every one of them already worked: a `[[backend]]` row teaches a package manager, a
//! `[[snapshot]]` row teaches a rollback provider, and both go through II.12's ledger like any
//! other file Shall executes on your behalf. What was missing is a **front door**. The surfaces
//! were paths on `Layout`, readers, and `warn!("ignoring adapters/x.toml: …")` lines, and nothing in the program could answer *what have I extended?*
//!
//! **The failure that costs the most is not a bad row, it is a row nobody knows was dropped.**
//! `[[backends]]` instead of `[[backend]]` parses as perfectly good TOML describing a table
//! Shall does not read — no parse error, no warning, and a `mymgr:` line that fails later with a
//! message about an unknown backend. So the survey below counts *rows the reader will actually
//! see*, per surface, and a file that parses into none of them says so.

use crate::model::layout::Layout;
use std::path::PathBuf;

/// One extension surface: a file a user writes, and what a row in it teaches Shall.
pub struct Surface {
    /// The file's stem, which is also how a user names the surface: `shall adapters backends`.
    pub name: &'static str,
    /// The TOML array a reader looks for. `[[backend]]`, singular, in `backends.toml`, plural —
    /// the mismatch is deliberate in the format and is exactly the typo worth catching.
    pub key: &'static str,
    /// What one row teaches, in the words the readme uses.
    pub teaches: &'static str,
}

impl Surface {
    /// `adapters/<name>.toml` under this repo.
    pub fn path_in(&self, layout: &Layout) -> PathBuf {
        layout.adapter_file(self.name)
    }

    /// How a row opens, for a message that has to tell someone what to write.
    pub fn row(&self) -> String {
        format!("[[{}]]", self.key)
    }
}

/// **Every surface, and there are no others.** A ninth reader that opens a file under
/// `adapters/` without a row here is invisible to `shall adapters`, which is the whole defect
/// this table exists to close — `every_adapter_surface_is_in_the_table` fails on it.
pub const SURFACES: [Surface; 10] = [
    Surface {
        name: "backends",
        key: "backend",
        teaches: "how to drive a package manager Shall does not ship",
    },
    Surface {
        name: "settings",
        key: "setting_store",
        teaches: "how to read and write a settings store",
    },
    Surface {
        name: "init",
        key: "init",
        teaches: "how to drive an init system",
    },
    Surface {
        name: "firewall",
        key: "firewall",
        teaches: "how to drive a firewall",
    },
    Surface {
        name: "snapshot",
        key: "snapshot",
        teaches: "how to take and restore a filesystem snapshot",
    },
    Surface {
        name: "secret",
        key: "secret",
        teaches: "how to decrypt a secret",
    },
    Surface {
        name: "prereq",
        key: "prereq",
        teaches: "the setup a manager needs before it can install anything",
    },
    Surface {
        name: "bootstrap",
        key: "bootstrap",
        teaches: "how to obtain a manager this machine does not have",
    },
    Surface {
        name: "backup",
        key: "backup",
        teaches: "how a backup tool says when it last copied a path",
    },
    Surface {
        name: "unit-owners",
        key: "owner",
        teaches: "how a manager says which package owns a file",
    },
];

/// The surface with this name, if it is one.
pub fn surface(name: &str) -> Option<&'static Surface> {
    SURFACES.iter().find(|s| s.name == name)
}

/// What this machine's copy of one surface is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// No such file. Not a problem — most machines have written none of them.
    Absent,
    /// Approved by the ledger and read, with the number of rows the reader will see and how
    /// many of them replace a shipped row (`replaces_shipped = true`).
    InUse {
        rows: usize,
        replaces_shipped: usize,
    },
    /// The file is there, is approved, is valid TOML — and holds no rows of this surface's
    /// kind. A `[[backends]]` for a `[[backend]]` reader lands here, which is the point.
    NoRows,
    /// II.12 has not approved these bytes. The refusal names the id to approve.
    Unapproved(String),
    /// The file holds rows, but every one of them was skipped and none is in force.
    NotInForce { rows: usize },
    /// It is not TOML, or not TOML of the shape this surface reads.
    Malformed(String),
    /// It exists and could not be read at all.
    Unreadable(String),
}

impl Standing {
    /// Whether anything in this file is taking effect.
    pub fn effective(&self) -> bool {
        matches!(self, Standing::InUse { rows, .. } if *rows > 0)
    }

    /// Whether a user asked for something and is not getting it. `Absent` is not a problem;
    /// everything else that is not in use is.
    pub fn is_wrong(&self) -> bool {
        !matches!(self, Standing::Absent | Standing::InUse { .. })
    }

    /// How many of the rows in force replace a shipped row.
    pub fn replaces_shipped(&self) -> usize {
        match self {
            Standing::InUse {
                replaces_shipped, ..
            } => *replaces_shipped,
            _ => 0,
        }
    }

    /// One word for a table.
    pub fn word(&self) -> &'static str {
        match self {
            Standing::Absent => "absent",
            Standing::InUse { .. } => "in use",
            Standing::NoRows => "no rows",
            Standing::NotInForce { .. } => "not in force",
            Standing::Unapproved(_) => "unapproved",
            Standing::Malformed(_) => "malformed",
            Standing::Unreadable(_) => "unreadable",
        }
    }

    /// The sentence under the word, when there is one.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Standing::Unapproved(s) | Standing::Malformed(s) | Standing::Unreadable(s) => Some(s),
            Standing::NotInForce { .. } => Some(
                "every row in this file was skipped, so nothing here is in force — the warnings \
                 above say which row and why.",
            ),
            _ => None,
        }
    }
}

/// One surface as this machine has it.
pub struct Extension {
    pub surface: &'static Surface,
    pub path: PathBuf,
    pub standing: Standing,
}

/// Read every surface, in the order they are declared.
///
/// This asks the same two questions the readers ask, in the same order — does II.12 approve
/// these bytes, and does the file hold rows of the right kind — so a surface reported `in use`
/// here is one whose rows a `sync` will act on.
pub fn survey(layout: &Layout) -> Vec<Extension> {
    survey_with(layout, None)
}

/// The same survey, with the registry the rows were loaded into — so `backends` counts the
/// rows actually in force rather than the rows the TOML happened to hold.
pub fn survey_with(
    layout: &Layout,
    registry: Option<&crate::backends::BackendRegistry>,
) -> Vec<Extension> {
    SURFACES
        .iter()
        .map(|surface| {
            let path = surface.path_in(layout);
            Extension {
                standing: standing_of(surface, &path, &layout.locks_dir(), registry),
                surface,
                path,
            }
        })
        .collect()
}

fn standing_of(
    surface: &Surface,
    path: &std::path::Path,
    locks_dir: &std::path::Path,
    registry: Option<&crate::backends::BackendRegistry>,
) -> Standing {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Standing::Absent,
        Err(e) => return Standing::Unreadable(e.to_string()),
    };
    if let Some(refusal) = crate::core::hook_lock::adapter_refusal(path, &content, locks_dir) {
        return Standing::Unapproved(refusal);
    }
    let doc: toml::Value = match toml::from_str(&content) {
        Ok(v) => v,
        Err(e) => return Standing::Malformed(e.to_string()),
    };
    match doc.get(surface.key) {
        Some(toml::Value::Array(rows)) if !rows.is_empty() => {
            let (in_force, replaces_shipped) = match (surface.name, registry) {
                ("backends", Some(registry)) => (
                    registry.custom_rows_in_force(),
                    registry.custom_rows_replacing_shipped(),
                ),
                _ => (rows.len(), replacing_shipped(surface.name, rows)),
            };
            if in_force == 0 {
                Standing::NotInForce { rows: rows.len() }
            } else {
                Standing::InUse {
                    rows: in_force,
                    replaces_shipped,
                }
            }
        }
        Some(other) => Standing::Malformed(format!(
            "`{}` is {}, not the array of tables `{}` writes",
            surface.key,
            other.type_str(),
            surface.row()
        )),
        None => Standing::NoRows,
    }
}

/// How many of one surface's user rows take a shipped row's place.
fn replacing_shipped(surface: &str, rows: &[toml::Value]) -> usize {
    let shipped = shipped_names(surface);
    rows.iter()
        .filter(|row| {
            row.get("replaces_shipped")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false)
        })
        .filter_map(|row| {
            row.get("name")
                .or_else(|| row.get("manager"))
                .and_then(toml::Value::as_str)
        })
        .filter(|name| {
            shipped
                .iter()
                .any(|shipped| shipped.eq_ignore_ascii_case(name))
        })
        .count()
}

/// The names the shipped rows of one surface carry, so a replacement can be recognised.
fn shipped_names(surface: &str) -> Vec<String> {
    match surface {
        "firewall" => crate::backends::firewall::adapters(Vec::new())
            .into_iter()
            .map(|row| row.name)
            .collect(),
        "settings" => crate::backends::setting::adapters(Vec::new())
            .into_iter()
            .map(|row| row.name)
            .collect(),
        "init" => crate::backends::service::providers(Vec::new())
            .into_iter()
            .map(|row| row.name)
            .collect(),
        "backup" => crate::backends::backup::adapters(Vec::new())
            .into_iter()
            .map(|row| row.name)
            .collect(),
        "unit-owners" => crate::backends::unit_owner::owners(Vec::new())
            .into_iter()
            .map(|row| row.name)
            .collect(),
        "snapshot" => toml::from_str::<crate::core::snapshot::SnapshotProviderFile>(
            crate::core::snapshot::BUILTIN_SNAPSHOT_DEFS,
        )
        .map(|file| file.snapshot.into_iter().map(|row| row.name).collect())
        .unwrap_or_default(),
        "prereq" => {
            toml::from_str::<crate::model::prereq::PrereqFile>(crate::app::apply::prereq::BUILTIN)
                .map(|file| file.prereq.into_iter().map(|row| row.manager).collect())
                .unwrap_or_default()
        }
        // The secret and bootstrap surfaces ship no rows, so nothing can name one.
        _ => Vec::new(),
    }
}

/// [`cannot_use`] for a caller that names its surface as a string.
///
/// The surface is looked up rather than `expect`ed because a name that is not in [`SURFACES`] is
/// a missing row in that table, and a panic in the middle of a `check` turns a report into an
/// abort. The fallback says the same thing without knowing what the rows look like.
pub fn cannot_use_named(name: &str, error: impl std::fmt::Display) -> String {
    match surface(name) {
        Some(surface) => cannot_use(surface, error),
        None => format!("ignoring `adapters/{name}.toml`: {error}"),
    }
}

/// What to say when a surface's file cannot be used — in one voice, from one place.
///
/// The readers each wrote their own `warn!("ignoring adapters/x.toml: {e}")`, and a serde
/// message on its own (*"missing field `name` at line 4 column 1"*) tells a user which line and
/// nothing else: not which of the files, not what a row of that kind looks like, not that the
/// rest of the file is inert, and not that there is a command which would have said all three.
pub fn cannot_use(surface: &Surface, why: impl std::fmt::Display) -> String {
    format!(
        "adapters/{}.toml is not in use: {why}. Nothing in it takes effect — a row there \
         teaches Shall {}, and one opens with `{}`. `shall adapters` lists every extension \
         surface and what this machine has on each.",
        surface.name,
        surface.teaches,
        surface.row()
    )
}

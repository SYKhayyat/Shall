//! The repositories this machine's managers list, as one file.
//!
//! **Split out of `adopt` on 2026-12-07.** The crawl is about what a person installed; this is
//! one source's own reading, and a `repo:` line comes from a manager's list rather than from a
//! package listing. What the reading decides is its own: a repository is offered only when its
//! name and its source are one string, because that is all a `repo:` line carries.

use super::{
    AdoptScope, Adopter, ChannelKind, DeclaredOutside, Discovery, RepoFound, Skipped, Unanswered,
};
use crate::core::Package;

/// The repositories the distribution on this machine ships with.
///
/// **A refusal is an answer, and an empty list is not.** `Err` carries the sentence
/// `--user-added` prints, and it is returned when the family cannot be read at all (no
/// `/etc/os-release`: a container, a BSD, a Mac) or when that family has no rows yet. Both mean
/// the same thing — the subtraction cannot be computed here — and both must not report "none of
/// them".
fn base_repositories() -> std::result::Result<Vec<String>, String> {
    base_repositories_for(crate::config::parser::distro_family().as_deref())
}

/// The same question asked of a named family, so the rules can be tested without a distribution.
pub fn base_repositories_for(family: Option<&str>) -> std::result::Result<Vec<String>, String> {
    let family = family.map(str::to_string).ok_or_else(|| {
        "`--user-added` compares against the base repositories a distribution ships, and this \
         machine does not say which distribution it is (`/etc/os-release` names none) — so it \
         refuses rather than answering \"none of them\". Every repository the managers list is \
         offered without the flag"
            .to_string()
    })?;
    let rows: FamilyTable = toml::from_str(SHIPPED).expect("the shipped repo_base.toml must parse");
    let named = rows
        .family
        .iter()
        .find(|f| f.name == family)
        .ok_or_else(|| {
            format!(
                "`--user-added` compares against the base repositories a distribution ships, \
                 and `repo_base.toml` has no rows for `{family}` — so it refuses rather than \
                 answering \"none of them\". Every repository the managers list is offered \
                 without the flag"
            )
        })?;
    if named.repositories.is_empty() {
        return Err(format!(
            "`--user-added` compares against the base repositories a distribution ships, and \
             none are recorded for `{family}` — the row is deliberately empty because the \
             repository names that distribution uses change with every release, and a wrong \
             row would hide one you added. Every repository the managers list is offered \
             without the flag"
        ));
    }
    Ok(named.repositories.clone())
}

/// Whether a listed repository is one the distribution ships, rather than one somebody added.
///
/// A prefix, because the same repository is spelled with a different mirror and a different
/// release on every machine: `http://archive.ubuntu.com/ubuntu` against
/// `https://mirror.example/ubuntu`. Comparing whole strings would call the distribution's own
/// repositories user-added on any machine that mirrors them.
pub fn is_shipped(base: &[String], name: &str) -> bool {
    base.iter().any(|b| name.starts_with(b.as_str()))
}

const SHIPPED: &str = include_str!("../repo_base.toml");

#[derive(serde::Deserialize)]
struct FamilyTable {
    family: Vec<FamilyRow>,
}

#[derive(serde::Deserialize)]
struct FamilyRow {
    name: String,
    #[serde(default)]
    repositories: Vec<String>,
}

/// The repositories this machine's managers list, offered as `repo:` lines (C40).
///
/// **A repository is offered only when its name and its source are the same string**, because
/// that is what a `repo:` line carries: the applying half hands its spec to the manager as
/// both the name and the source (`repositories.rs`), so a line for a repository whose two
/// differ would register one with the other's address. That half is a real gap — the `repo:`
/// grammar has no `@url=` — and it is reported here by name rather than papered over with a
/// line that says something the person did not.
///
/// **`--user-added` subtracts the repositories this distribution ships**, and refuses by name
/// when it cannot: the base set is `src/app/repo_base.toml`, keyed by the family
/// `distro_family()` reads from `/etc/os-release`, and a family with no rows there is a family
/// that says so rather than answering "none of them". A filter that cannot be computed must not
/// answer — the manifest it produced would look like a census of what you added.
pub(super) async fn discover(
    adopter: &Adopter,
    found: &mut Discovery,
    declared: &DeclaredOutside,
    scope: &AdoptScope,
) {
    let Ok(backends) = adopter.backends.usable() else {
        return;
    };
    let sweeping = |name: &str| scope.backends.is_empty() || scope.asked_for(name);

    // **The base set, or a named refusal.** `--user-added` is a subtraction, so both halves
    // have to exist: the family this machine is (from `/etc/os-release`) and the rows it ships
    // with (`repo_base.toml`). A family with no rows refuses here rather than subtracting
    // nothing, because subtracting nothing answers "everything you have, you added" to a person
    // on a distribution nobody has written the rows for yet.
    let base: Vec<String> = if scope.user_added {
        match base_repositories() {
            Ok(base) => base,
            Err(why) => {
                found.skipped_backends.push(("repo".to_string(), why));
                return;
            }
        }
    } else {
        Vec::new()
    };
    let shipped = |name: &str| is_shipped(&base, name);

    for backend in backends.iter() {
        if !sweeping(backend.name()) {
            continue;
        }
        let Some(repos) = backend.as_repo_manager() else {
            continue;
        };
        match repos.list_repos().await {
            Ok(rows) => {
                found.repositories_source.push(backend.name().to_string());
                for (name, source) in rows {
                    let spec = name.clone();
                    let key = format!("{}:{}", backend.name(), spec);
                    if let Some((_, file)) = declared.repositories.iter().find(|(d, _)| *d == key) {
                        found.skipped.push(Skipped {
                            reason: format!("you already declare it, in {}", file),
                            // `manager:spec`, the spelling a `repo:` line and the scan's own
                            // omission both carry, so the manager is not lost with the name.
                            package: Package::new(key.clone(), "repo"),
                            declared_package: false,
                        });
                        continue;
                    }
                    // **A name and an address that differ are two facts, and the line says
                    // both** (`#214`). A tap is nearly always this case: `brew` prints
                    // `homebrew/cask` and `https://github.com/Homebrew/homebrew-cask`, and a
                    // line carrying one string for both would re-add the repository at an
                    // address that does not exist. Offered as `@url=` where the manager's own
                    // add command reads an address; refused by name where it does not, because
                    // an option nothing reads is a line that does nothing.
                    let carries_a_source = name != source;
                    if carries_a_source && !repos.reads_a_source() {
                        found.skipped.push(Skipped {
                            reason: format!(
                                "`repo:{}:{}`'s address is `{}` — a different string from its \
                                 name, and `{}`'s own add command takes no address, so neither \
                                 half can be written without changing what this repository is",
                                backend.name(),
                                name,
                                source,
                                backend.name()
                            ),
                            package: Package::new(spec, "repo"),
                            declared_package: false,
                        });
                        continue;
                    }
                    // The line is round-tripped through the parser: a spec carrying a `:`
                    // or a space that does not come back out is not a line, and offering it
                    // would produce a manifest that fails to parse.
                    let line = if carries_a_source {
                        format!("repo:{}:{} @url={}", backend.name(), spec, source)
                    } else {
                        format!("repo:{}:{}", backend.name(), spec)
                    };
                    // The address round-trips too, not just the name: a line whose `@url=`
                    // came back as something else would re-add the repository somewhere else.
                    let wanted_url = carries_a_source.then(|| source.clone());
                    let parses_back = matches!(
                        crate::config::grammar::statement::parse(
                            &crate::config::grammar::Origin::argument(),
                            &line,
                            &|n: &str| n == backend.name()
                        ),
                        Ok(crate::config::grammar::Statement::Repo {
                            ref backend,
                            ref spec,
                            ref options,
                        }) if spec == &name
                            && options.one("url").map(str::to_string) == wanted_url
                    );
                    if !parses_back {
                        found.skipped.push(Skipped {
                            reason: "no `repo:` line can spell it".to_string(),
                            package: Package::new(spec, "repo"),
                            declared_package: false,
                        });
                        continue;
                    }
                    // **A line `sync` would refuse is not offered.** `add_repo_argv` is the
                    // template the applying half runs, so asking it here is asking the one rule
                    // rather than a copy of it. A listing that misread its tool's output once
                    // offered `repo:gem:*** @url=CURRENT` — it parsed, and every later `sync`
                    // on that machine died on it.
                    if let Err(e) = repos.add_repo_argv(&name, &source) {
                        found.skipped.push(Skipped {
                            reason: format!("`sync` could not add it back: {}", e),
                            package: Package::new(spec, "repo"),
                            declared_package: false,
                        });
                        continue;
                    }
                    // `--user-added` asked a smaller question, so the distribution's own
                    // repositories are not part of the answer. They are not "left alone"
                    // either — the flag is about what you added, and a list of four rows
                    // somebody did not add is not an answer to it.
                    if scope.user_added && shipped(&name) {
                        continue;
                    }
                    let repo = RepoFound {
                        backend: backend.name().to_string(),
                        spec,
                        source,
                    };
                    if declared.manifest_says(&line) {
                        found.rewritten.repositories.push(repo);
                    } else {
                        found.repositories.push(repo);
                    }
                }
            }
            // A manager that cannot list its repositories has not told us it has none. Its
            // previous `repo:` lines are kept verbatim rather than read as vanished (`#505`).
            Err(e) => {
                let reason = format!(
                    "cannot list its repositories ({}), so none is offered — a manager that \
                     could not answer is not one with no repositories",
                    e
                );
                found
                    .skipped_backends
                    .push((backend.name().to_string(), reason.clone()));
                found.unanswered.push(Unanswered {
                    channel: backend.name().to_string(),
                    kind: ChannelKind::Repo,
                    reason,
                });
            }
        }
    }

    found
        .repositories
        .sort_by(|a, b| (&a.backend, &a.spec).cmp(&(&b.backend, &b.spec)));
}

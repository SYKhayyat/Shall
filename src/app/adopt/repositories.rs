//! The repositories this machine's managers list, as one file.
//!
//! **Split out of `adopt` on 2026-12-07.** The crawl is about what a person installed; this is
//! one source's own reading, and a `repo:` line comes from a manager's list rather than from a
//! package listing. What the reading decides is its own: a repository is offered only when its
//! name and its source are one string, because that is all a `repo:` line carries.

use super::{AdoptScope, Adopter, DeclaredOutside, Discovery, RepoFound, Skipped};
use crate::core::Package;

/// The repositories this machine's managers list, offered as `repo:` lines (C40).
///
/// **A repository is offered only when its name and its source are the same string**, because
/// that is what a `repo:` line carries: the applying half hands its spec to the manager as
/// both the name and the source (`repositories.rs`), so a line for a repository whose two
/// differ would register one with the other's address. That half is a real gap — the `repo:`
/// grammar has no `@url=` — and it is reported here by name rather than papered over with a
/// line that says something the person did not.
///
/// **`--user-added` cannot be computed yet, and says so.** It needs the base sources this
/// distribution ships, which no table carries; a distribution without one refuses by name
/// rather than answering "none of them", because a filter that cannot be computed must not
/// answer.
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

    if scope.user_added {
        found.skipped_backends.push((
            "repo".to_string(),
            format!(
                "`--user-added` compares against the base repositories this distribution \
                 ships, and no table for `{}` is kept yet — so it refuses rather than \
                 answering \"none of them\". Every repository the managers list is offered \
                 without the flag",
                std::env::consts::OS
            ),
        ));
        return;
    }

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
                            package: Package::new(spec, "repo"),
                        });
                        continue;
                    }
                    if name != source {
                        found.skipped.push(Skipped {
                            reason: format!(
                                "`repo:{}:{}` would also write `{}` as its source — a \
                                 `repo:` line carries one string for both, so it is \
                                 reported rather than written with the wrong address",
                                backend.name(),
                                name,
                                name
                            ),
                            package: Package::new(spec, "repo"),
                        });
                        continue;
                    }
                    // The line is round-tripped through the parser: a spec carrying a `:`
                    // or a space that does not come back out is not a line, and offering it
                    // would produce a manifest that fails to parse.
                    let line = format!("repo:{}:{}", backend.name(), spec);
                    let parses_back = matches!(
                        crate::config::grammar::statement::parse(
                            &crate::config::grammar::Origin::argument(),
                            &line,
                            &|n: &str| n == backend.name()
                        ),
                        Ok(crate::config::grammar::Statement::Repo { ref backend, ref spec })
                            if spec == &name
                    );
                    if !parses_back {
                        found.skipped.push(Skipped {
                            reason: "no `repo:` line can spell it".to_string(),
                            package: Package::new(spec, "repo"),
                        });
                        continue;
                    }
                    found.repositories.push(RepoFound {
                        backend: backend.name().to_string(),
                        spec,
                        source,
                    });
                }
            }
            // A manager that cannot list its repositories has not told us it has none.
            Err(e) => found.skipped_backends.push((
                backend.name().to_string(),
                format!(
                    "cannot list its repositories ({}), so none is offered — a manager that \
                     could not answer is not one with no repositories",
                    e
                ),
            )),
        }
    }

    found
        .repositories
        .sort_by(|a, b| (&a.backend, &a.spec).cmp(&(&b.backend, &b.spec)));
}

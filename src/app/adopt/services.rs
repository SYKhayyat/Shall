//! The services this machine already runs, as one file.
//!
//! **Split out of `adopt` on 2026-12-07.** Two things lived in the crawl that are not the crawl:
//! which packages a person installed, and which of them are services the OS starts for itself.
//! The crawl kept the first question. This file owns the second — the listing that marks a
//! package a service (`manual_listings`), the two narrowings that keep an adoption from
//! declaring the machine's own plumbing, and the reason a given package is left out.
//!
//! The applying half is `backends/service.rs` and its data is `init_providers.toml`; what is
//! here is only the reading, so "where does a `service:` line come from" is answerable in one
//! file plus that table.

use super::{AdoptScope, Adopter, ChannelKind, Package, Unanswered};
use std::sync::Arc;
use tracing::{debug, info, warn};

/// The services a bare run leaves alone, read once for the whole crawl.
///
/// **Read once, before the loop**, because it is data: asking the filesystem per package would
/// make the manifests of two runs disagree only when the repo's adapter file changed mid-run.
pub(super) struct LeftOut {
    /// `init_providers.toml`'s `plumbing` — the services the OS runs for itself.
    plumbing: Vec<String>,
    /// Whether a service its init starts on demand is left out too (`#267`).
    on_demand: bool,
}

impl LeftOut {
    pub(super) fn of(adopter: &Adopter, scope: &AdoptScope) -> Self {
        if scope.all_services {
            // `--all-services` takes both: the plumbing list and the on-demand ones.
            return Self {
                plumbing: Vec::new(),
                on_demand: false,
            };
        }
        Self {
            plumbing: crate::backends::service::plumbing(&adopter.config),
            on_demand: crate::backends::service::leaves_out_on_demand(&adopter.config),
        }
    }

    /// Why this package is not offered, or `None` when it is.
    pub(super) fn reason(&self, package: &Package) -> Option<String> {
        crate::backends::service::left_out_of_adoption(package, &self.plumbing, self.on_demand)
    }
}

/// Each backend's user-chosen packages, as `(backend, how it decided, packages)`, and the
/// managers whose listing failed this run.
///
/// Ordered, so what `adopt` offers does not depend on which manager answered first. A failed
/// listing is returned as an [`Unanswered`] rather than dropped, because a manager that could
/// not be listed has said nothing, not "it has none" (`#505`).
pub(super) async fn manual_listings(
    adopter: &Adopter,
    backends: &[Arc<crate::core::BackendCapabilities>],
    scope: &AdoptScope,
) -> (Vec<(String, String, Vec<Package>)>, Vec<Unanswered>) {
    use futures::stream::StreamExt;
    type Listing = (String, String, Vec<Package>);
    let answers: Vec<std::result::Result<Listing, Unanswered>> =
        futures::stream::iter(backends.iter().cloned())
            .map(|backend| async move {
                let queryable = backend.as_queryable()?;
                let kind = if backend.name() == "service" {
                    ChannelKind::Service
                } else {
                    ChannelKind::Package
                };
                // Named on the command line beats the default, in both directions: `shall adopt
                // service` takes a backend a bare run leaves alone, and naming any backend at
                // all means the others are not this run's business.
                if !scope.backends.is_empty() {
                    if !scope.asked_for(backend.name()) {
                        return None;
                    }
                } else if !queryable.adopted_unasked() {
                    info!(
                        "not adopting `{}` unless asked: {} — run `shall adopt {}` to take them.",
                        backend.name(),
                        queryable.manual_source(),
                        backend.name(),
                    );
                    return None;
                }
                if scope.enabled_only {
                    return match queryable.list_manual_enabled().await {
                        Ok(Some(pkgs)) => Some(Ok((
                            backend.name().to_string(),
                            format!("{} (--enabled-only)", queryable.manual_source()),
                            pkgs,
                        ))),
                        // Refused by name rather than quietly widened back to everything: a
                        // filter that silently does nothing is how you adopt 150 services while
                        // believing you asked for the 40 that start at boot.
                        Ok(None) => {
                            warn!(
                                "`{}` cannot say which of its entries this machine starts on \
                                 its own, so `--enabled-only` has nothing to filter on here — \
                                 skipping it rather than taking all of them.",
                                backend.name()
                            );
                            None
                        }
                        Err(e) => {
                            warn!(
                                "`{}` could not be asked what starts at boot: {e}",
                                backend.name()
                            );
                            Some(Err(Unanswered {
                                channel: backend.name().to_string(),
                                kind,
                                reason: format!(
                                    "`{}` could not be asked what starts at boot: {e}",
                                    backend.name()
                                ),
                            }))
                        }
                    };
                }
                // Adoption is only safe for backends that can name the packages a person
                // actually chose. Where a manager installs dependencies but exposes no way to
                // tell them apart, the honest answer is to adopt nothing. Adopting nothing
                // costs the user a manual manifest entry; adopting a dependency graph costs
                // them their system.
                if !queryable.tracks_manual() {
                    info!(
                        "backend '{}' cannot distinguish user-chosen packages from \
                         dependencies — skipping adoption. Add its packages to a manifest by \
                         hand if you want them managed.",
                        backend.name()
                    );
                    return None;
                }
                debug!("probing backend '{}'...", backend.name());
                match queryable.list_manual().await {
                    Ok(pkgs) => Some(Ok((
                        backend.name().to_string(),
                        queryable.manual_source(),
                        pkgs,
                    ))),
                    Err(e) => {
                        warn!(
                            "backend '{}' discovery failed: {}. Continuing crawl.",
                            backend.name(),
                            e
                        );
                        Some(Err(Unanswered {
                            channel: backend.name().to_string(),
                            kind,
                            reason: format!("could not be listed: {e}"),
                        }))
                    }
                }
            })
            .buffered(adopter.config.spawn_parallel.max(1))
            .filter_map(|r| async move { r })
            .collect()
            .await;
    let mut listings = Vec::new();
    let mut unanswered = Vec::new();
    for answer in answers {
        match answer {
            Ok(listing) => listings.push(listing),
            Err(u) => unanswered.push(u),
        }
    }
    (listings, unanswered)
}

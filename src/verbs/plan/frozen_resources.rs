//! The resource half of `shall execute` when the manifests have drifted from the saved plan.
//!
//! Split out of `verbs/plan.rs` so that file stays under the readable-size line: the frozen
//! applier is its own subject — what a plan carries is the whole set acted on.

use crate::verbs::prelude::*;

/// Which frozen placements one pass handles. A repository is the only resource a package can
/// depend on existing beforehand, so it is placed before the package transaction (#627); every
/// other placement and the teardowns run after it (#619).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placements {
    Repositories,
    EverythingElse,
}

impl Placements {
    fn claims(self, stmt: &crate::config::grammar::Statement) -> bool {
        (stmt.phase() == crate::config::grammar::Phase::Repositories)
            == (self == Self::Repositories)
    }

    /// Whether a wire belongs to this pass. `repo:` is the only resource declaration whose
    /// phase is `Repositories`, so its key kind names the pass when no declaration is in hand.
    fn claims_kind(self, kind: crate::config::grammar::ResourceKind) -> bool {
        (kind == crate::config::grammar::ResourceKind::Repo) == (self == Self::Repositories)
    }
}

/// Place the frozen `repo:` declarations of a saved plan, before the package transaction.
///
/// A package from a PPA cannot install until the PPA is added and its index refreshed, so this
/// runs before `engine.sync` on the drifted path the way `repositories().apply` runs before it
/// on the non-drifted one (#619, #627).
pub(crate) async fn place_frozen_repositories(
    app: &App,
    resources: &crate::app::sync::saved_plan::PlanResources,
    state: &crate::model::DesiredState,
) -> Result<usize> {
    apply_frozen_placements(app, resources, state, Placements::Repositories).await
}

/// Apply the resource half of a frozen plan when the manifests have drifted from it.
///
/// Each declaration is placed through the same one-line applier `apply` uses, and each undo is
/// the ledger's own teardown, so the frozen plan's resource list is the whole set acted on.
///
pub(crate) async fn apply_frozen_resources(
    app: &App,
    resources: &crate::app::sync::saved_plan::PlanResources,
    state: &crate::model::DesiredState,
) -> Result<usize> {
    use crate::app::sync::guard::GuardScope;
    let scope = GuardScope::Apply;
    let mut applied =
        apply_frozen_placements(app, resources, state, Placements::EverythingElse).await?;

    let declared_ports = declared_ports(state);
    // The frozen `exec:` work runs where `Phase::Execs` sits in the phase list — before the
    // extras teardown — and only what the plan named (#621).
    applied += app
        .execs()
        .apply_frozen(&resources.execs, state, crate::model::exec::Verb::Sync)
        .await?;
    for wire in &resources.undo {
        // A row the teardown refuses as unplaceable is kept and reported, the way `reconcile`
        // warns and keeps it; one kept firewall row must not leave every later frozen row
        // unapplied (#643).
        match app.extras().undo_wire(wire, scope, &declared_ports).await {
            Ok(()) => applied += 1,
            Err(crate::core::Error::Unplaceable(reason)) => {
                warn!("`{}` was not undone: {}.", wire, reason);
            }
            Err(e) => return Err(e.into()),
        }
    }

    Ok(applied)
}

/// Report the frozen undos the teardown would refuse, without touching the machine, and
/// return how many the preview may promise to undo (#643).
pub(crate) async fn preview_frozen_undos(
    app: &App,
    resources: &crate::app::sync::saved_plan::PlanResources,
    state: &crate::model::DesiredState,
) -> Result<usize> {
    let declared_ports = declared_ports(state);
    let mut undoable = resources.undo.len();
    for wire in &resources.undo {
        match app
            .extras()
            .undo_refusal(
                wire,
                crate::app::sync::guard::GuardScope::Apply,
                &declared_ports,
            )
            .await
        {
            Ok(()) => {}
            Err(crate::core::Error::Unplaceable(reason)) => {
                crate::would_warn!("`{}` will not be undone: {}.", wire, reason);
                undoable = undoable.saturating_sub(1);
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(undoable)
}

/// The ports the model still declares open, as the firewall teardown's lockout check takes
/// them.
pub(crate) fn declared_ports(
    state: &crate::model::DesiredState,
) -> Vec<crate::model::firewall::Rule> {
    state
        .firewall_rules()
        .filter_map(|(name, _, _)| crate::model::firewall::Rule::parse(name).ok())
        .filter(|rule| rule.port().is_some())
        .collect()
}

async fn apply_frozen_placements(
    app: &App,
    resources: &crate::app::sync::saved_plan::PlanResources,
    state: &crate::model::DesiredState,
    which: Placements,
) -> Result<usize> {
    use crate::app::sync::guard::GuardScope;
    let scope = GuardScope::Apply;
    let mut applied = 0usize;
    let mut covered: std::collections::HashSet<String> = std::collections::HashSet::new();

    for declaration in &resources.place_declarations {
        let Some(frozen) = declaration.to_statement() else {
            warn!(
                "the plan carries a resource declaration this build cannot read: {}:{}",
                declaration.kind, declaration.name
            );
            continue;
        };
        if !which.claims(&frozen) {
            continue;
        }
        // Claimed before the payload check: a declaration the plan carries is the plan's
        // authority for its resource, and a refused payload must not be rebuilt from the
        // current declaration by the legacy fallback loop below.
        let frozen_key = crate::core::extras_lock::extra_key(&frozen)?.map(|k| k.to_string());
        if let Some(ref key) = frozen_key {
            covered.insert(key.clone());
        }
        // A payload option is frozen as its digest, not its text: take the text from the
        // declaration the current model holds, and only when the digest says it is the payload
        // this plan was made for.
        let stmt = if declaration.redacted_payloads().is_empty() {
            frozen
        } else {
            let current = state.extras.iter().find_map(|(candidate, _)| {
                let candidate_key = crate::core::extras_lock::extra_key(candidate)
                    .ok()
                    .flatten()
                    .map(|k| k.to_string());
                (candidate_key == frozen_key).then_some(candidate)
            });
            match current {
                Some(candidate) if payload_matches(declaration, candidate) => candidate.clone(),
                _ => {
                    warn!(
                        "the plan froze a payload for `{}` that the declaration no longer holds; \
                         make the plan again",
                        declaration.name
                    );
                    continue;
                }
            }
        };
        crate::verbs::apply::apply_one(app, &stmt, scope).await?;
        applied += 1;
    }

    // Plans written before the declarations were frozen still name their resources; match those
    // keys to the current model rather than applying anything the plan did not name.
    for wire in &resources.place {
        if covered.contains(wire) {
            continue;
        }
        // Each pass owns a disjoint half of the frozen wires: a repo wire is the repository
        // pass's to place or report, and the other pass has no fresh memory of it (#633).
        let mine = wire
            .parse::<crate::core::extras_lock::ExtraKey>()
            .is_ok_and(|key| which.claims_kind(key.kind));
        if !mine {
            continue;
        }
        let found = state.extras.iter().find_map(|(stmt, _)| {
            crate::core::extras_lock::extra_key(stmt)
                .ok()
                .flatten()
                .filter(|key| key.to_string() == wire.as_str())
                .map(|_| stmt)
        });
        match found {
            Some(stmt) if which.claims(stmt) => {
                crate::verbs::apply::apply_one(app, stmt, scope).await?;
                applied += 1;
            }
            Some(_) => {}
            None => warn!(
                "the plan names `{}` to place, and no current declaration can rebuild it",
                wire
            ),
        }
    }

    Ok(applied)
}

/// Whether `current` carries the payload a plan froze as digests in `declaration`.
fn payload_matches(
    declaration: &crate::app::apply::ResourceDeclaration,
    current: &crate::config::grammar::Statement,
) -> bool {
    use crate::app::apply::ResourceDeclaration;
    let options = match current {
        crate::config::grammar::Statement::Link(_, o)
        | crate::config::grammar::Statement::Setting(_, o)
        | crate::config::grammar::Statement::Service(_, o)
        | crate::config::grammar::Statement::Shim(_, o)
        | crate::config::grammar::Statement::Schedule(_, o)
        | crate::config::grammar::Statement::Firewall(_, o)
        | crate::config::grammar::Statement::Dir(_, o)
        | crate::config::grammar::Statement::Clone(_, o) => o,
        crate::config::grammar::Statement::Repo { options, .. } => options,
        _ => return false,
    };
    declaration
        .redacted_payloads()
        .into_iter()
        .all(|(name, frozen)| ResourceDeclaration::payload_digest(options.all(name)) == frozen)
}

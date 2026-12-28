//! The resource half of `shall execute` when the manifests have drifted from the saved plan.
//!
//! Split out of `verbs/plan.rs` so that file stays under the readable-size line: the frozen
//! applier is its own subject — what a plan carries is the whole set acted on.

use crate::verbs::prelude::*;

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
        let found = state.extras.iter().find_map(|(stmt, _)| {
            crate::core::extras_lock::extra_key(stmt)
                .ok()
                .flatten()
                .filter(|key| key.to_string() == wire.as_str())
                .map(|_| stmt)
        });
        match found {
            Some(stmt) => {
                crate::verbs::apply::apply_one(app, stmt, scope).await?;
                applied += 1;
            }
            None => warn!(
                "the plan names `{}` to place, and no current declaration can rebuild it",
                wire
            ),
        }
    }

    let declared_ports: Vec<crate::model::firewall::Rule> = state
        .firewall_rules()
        .filter_map(|(name, _, _)| crate::model::firewall::Rule::parse(name).ok())
        .filter(|rule| rule.port().is_some())
        .collect();
    // The frozen `exec:` work runs where `Phase::Execs` sits in the phase list — before the
    // extras teardown — and only what the plan named (#621).
    applied += app
        .execs()
        .apply_frozen(&resources.execs, state, crate::model::exec::Verb::Sync)
        .await?;
    for wire in &resources.undo {
        app.extras().undo_wire(wire, scope, &declared_ports).await?;
        applied += 1;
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

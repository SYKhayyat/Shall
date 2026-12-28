// src/app/sync/saved_plan.rs
//
// A saved, reviewable plan artifact — Terraform's `plan -out` / `apply plan` for packages.
// `shall plan --out p.json` freezes exactly what a sync would do; `shall apply p.json`
// executes that captured set. A content hash lets `apply` detect that the world changed
// since the plan was captured.

use crate::app::sync::planner::SyncChanges;
use crate::core::{GraphAction, PackageSpec};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Bump when the on-disk plan format changes incompatibly.
pub const PLAN_SCHEMA: u32 = 5;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PlanRemoval {
    pub backend: String,
    pub name: String,
}

/// The resource half of a frozen plan (N-2): `link:`, `service:`, `setting:`, `shim:`,
/// `schedule:` and `repo:` lines.
///
/// Keys in the extras ledger's own vocabulary (`link:<resolved destination>`,
/// `service:<name>`), because those are what the teardown acts on and what the guard counts —
/// a plan naming resources some other way would be a third vocabulary for one set of things.
///
/// `plan --help` promises that "the exact plan you inspect is the one you later `apply`". It
/// froze `{"installs": [], "removals": []}` over three unapplied `link:` lines and printed
/// `system already matches desired state`, while `--dry-run sync` on the same tree named all
/// three — and the guard's refusal text sends a user here to see what would be undone.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanResources {
    /// Declared and not in effect.
    #[serde(default)]
    pub place: Vec<String>,
    /// Applied before and declared nowhere now.
    #[serde(default)]
    pub undo: Vec<String>,
    #[serde(default)]
    pub place_intents: Vec<crate::app::apply::ResourceIntent>,
    /// The declarations themselves, so applying a frozen plan does not need the manifest that
    /// produced it to still declare the same target.
    #[serde(default)]
    pub place_declarations: Vec<crate::app::apply::ResourceDeclaration>,
    /// `exec:` work the plan freezes: declared scripts whose decision is to run, and the
    /// recorded `@undo=` of lines no longer declared. `exec:` is deliberately not an extra, so
    /// this is the other half of the non-package work `execute` runs after the packages (#621).
    #[serde(default)]
    pub execs: crate::app::apply::execs::ExecWork,
}

impl PlanResources {
    pub fn is_empty(&self) -> bool {
        self.place.is_empty() && self.undo.is_empty() && self.execs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.place.len() + self.undo.len() + self.execs.len()
    }

    pub fn intent_attributes(&self, key: &str) -> &[String] {
        self.place_intents
            .iter()
            .find(|intent| intent.key == key)
            .map(|intent| intent.attributes.as_slice())
            .unwrap_or(&[])
    }
}

/// A frozen, serializable sync plan.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SavedPlan {
    pub schema: u32,
    /// Unix seconds the plan was captured (passed in — no clock in the pure builder).
    pub created_at: Option<i64>,
    /// Stable content hash of the operations, for drift detection at apply time.
    pub desired_hash: String,
    pub installs: Vec<PackageSpec>,
    pub removals: Vec<PlanRemoval>,
    /// The resources this plan would place and undo. `serde(default)` so a plan written before
    /// the field existed still reads as one with no resource work.
    #[serde(default)]
    pub resources: PlanResources,
    /// The variables this plan resolved against (Part IX, IX.6). `apply` resolves the model
    /// against these rather than running the provider again: a provider may read the clock or
    /// shell out, so a fresh resolution at apply time could disagree with the preview and make
    /// every plan with a moving variable spuriously fail its drift check. Auxiliary to the hash
    /// — the executed operations are `installs`/`removals`, which the hash protects.
    #[serde(default)]
    pub vars: std::collections::BTreeMap<String, crate::model::vars::Value>,
}

impl SavedPlan {
    /// Freeze computed sync changes into a saved plan.
    pub fn from_changes(
        changes: &SyncChanges,
        resources: &crate::app::apply::ResourceChanges,
        execs: &crate::app::apply::execs::ExecWork,
        created_at: Option<i64>,
    ) -> Self {
        let mut installs = Vec::new();
        let mut removals = Vec::new();
        for w in changes.graph.node_weights() {
            match w {
                GraphAction::Install(spec) => installs.push(spec.clone()),
                GraphAction::Remove { name, backend } => removals.push(PlanRemoval {
                    backend: backend.clone(),
                    name: name.clone(),
                }),
            }
        }
        let resources = PlanResources {
            place: resources.place.clone(),
            undo: resources.undo.clone(),
            place_intents: resources.place_intents.clone(),
            place_declarations: resources.place_declarations.clone(),
            execs: execs.clone(),
        };
        let desired_hash = hash_plan(&installs, &removals, &resources);
        Self {
            schema: PLAN_SCHEMA,
            created_at,
            desired_hash,
            installs,
            removals,
            resources,
            vars: std::collections::BTreeMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.installs.is_empty() && self.removals.is_empty() && self.resources.is_empty()
    }

    /// Why this plan cannot be applied by this build, if it cannot: another schema is a plan
    /// this build may not read the same way twice, so it is refused and named as stale.
    pub fn schema_refusal(&self, plan_path: &str) -> Option<String> {
        (self.schema != PLAN_SCHEMA).then(|| {
            format!(
                "this plan was written in schema {} and this shall speaks schema {}. It is not \
                 read, because a plan that cannot say what it would write is not a plan this \
                 command may apply. Make the plan again: `shall plan --out {}`, then \
                 `shall execute {}`.",
                self.schema, PLAN_SCHEMA, plan_path, plan_path
            )
        })
    }

    /// Recompute the hash from the plan's own contents (to detect a hand-edited file).
    pub fn recomputed_hash(&self) -> String {
        hash_plan(&self.installs, &self.removals, &self.resources)
    }
}

/// Stable content hash over the plan's operations. Order-independent; ignores internal
/// `__`-prefixed provenance options so they don't perturb equality. Pure — unit tested.
pub fn hash_plan(
    installs: &[PackageSpec],
    removals: &[PlanRemoval],
    resources: &PlanResources,
) -> String {
    let mut keys: Vec<String> = Vec::new();
    for s in installs {
        let mut opts: Vec<String> = s
            .options
            .iter()
            .filter(|(k, _)| !k.starts_with("__"))
            .map(|(k, v)| format!("{}={}", k, v.join(",")))
            .collect();
        opts.sort();
        // `requires` decides execution order in the graph `saved_plan_to_changes` builds, so
        // an edit of a dependency edge must move the hash exactly as an edit of an option does.
        let mut requires: Vec<&str> = s.requires.iter().map(String::as_str).collect();
        requires.sort_unstable();
        keys.push(format!(
            "I:{}:{}|{}|req={}",
            s.backend,
            s.name,
            opts.join(","),
            requires.join(",")
        ));
    }
    for r in removals {
        keys.push(format!("R:{}:{}", r.backend, r.name));
    }
    // In the hash, so a hand-edited resource list is caught by the same integrity check the
    // package lists get. Left out, `apply` would happily place resources nobody reviewed.
    for key in &resources.place {
        keys.push(format!("P:{}", key));
    }
    for key in &resources.undo {
        keys.push(format!("U:{}", key));
    }
    for intent in &resources.place_intents {
        keys.push(format!("D:{}:{}", intent.key, intent.attributes.join(",")));
    }
    for declaration in &resources.place_declarations {
        let mut opts: Vec<String> = declaration
            .options
            .iter()
            .map(|(k, v)| format!("{}={}", k, v.join(",")))
            .collect();
        opts.sort();
        keys.push(format!(
            "N:{}:{}|{}",
            declaration.kind,
            declaration.name,
            opts.join(",")
        ));
    }
    for script in &resources.execs.run {
        keys.push(format!("X:run:{}", script));
    }
    for undo in &resources.execs.undo {
        keys.push(format!("X:undo:{}:{}", undo.hash, undo.command));
    }
    // A refused line is what `execute` refuses to act on, so removing the refusal from the
    // plan is an edit in the hash exactly as removing a script from `run` is (#639).
    for refused in &resources.execs.refused {
        keys.push(format!("X:refused:{}", refused));
    }
    keys.sort();

    let mut h = Sha256::new();
    for k in &keys {
        h.update(k.as_bytes());
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

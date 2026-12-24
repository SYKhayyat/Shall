//! **A firewall subject has one spelling in the ledger and in the declaration.**
//!
//! `record_applied` keyed on the normalized `Rule::to_string()` (`22/tcp`) while reconcile keyed
//! on the declaration's subject (`22/TCP`), so `firewall:22/TCP` read as never declared and was
//! undone on its first sync. The row already on the ledger may carry the other spelling too.
use shall::config::grammar::statement::parse;
use shall::config::grammar::{Origin, ResourceKind};
use shall::core::extras_lock::{extra_key, ExtraKey, ExtraRecord, ExtrasLedger};

#[test]
fn a_declaration_keys_the_same_rule_the_run_recorded() {
    let origin = Origin::argument();
    let stmt = parse(&origin, "firewall:22/TCP", &|_: &str| false).expect("the line parses");
    let declared = extra_key(&stmt)
        .expect("the key reads")
        .expect("a firewall line is an extra");
    let recorded = ExtraKey::new(ResourceKind::Firewall, "22/tcp");
    assert_eq!(
        declared.to_string(),
        recorded.to_string(),
        "a declaration spelled `22/TCP` must key the row the run records as `22/tcp`"
    );
}

#[test]
fn a_row_written_in_the_other_spelling_is_the_same_resource() {
    let mut ledger = ExtrasLedger::default();
    ledger.record(vec![ExtraRecord::new(&ExtraKey::new(
        ResourceKind::Firewall,
        "22/TCP",
    ))]);
    let declared: std::collections::BTreeSet<ExtraKey> =
        [ExtraKey::new(ResourceKind::Firewall, "22/tcp")]
            .into_iter()
            .collect();
    assert!(
        ledger.is_applied(&ExtraKey::new(ResourceKind::Firewall, "22/tcp")),
        "the row is the resource the declaration names: {:?}",
        ledger.records()
    );
    assert!(
        ledger.drift(&declared).is_empty(),
        "the other spelling must not read as drift: {:?}",
        ledger.drift(&declared)
    );
}

#[test]
fn a_default_policy_spelling_is_canonical_too() {
    let origin = Origin::argument();
    let stmt = parse(
        &origin,
        "firewall:default/INCOMING @value=deny",
        &|_: &str| false,
    )
    .expect("the line parses");
    let declared = extra_key(&stmt)
        .expect("the key reads")
        .expect("a firewall line is an extra");
    assert_eq!(declared.to_string(), "firewall:default/incoming");
}

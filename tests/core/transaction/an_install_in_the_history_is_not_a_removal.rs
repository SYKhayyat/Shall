use super::*;

/// Installs are not this method's business — its callers summarise removals.
#[tokio::test]
async fn an_install_in_the_history_is_not_a_removal() {
    let mut graph = StableDiGraph::new();
    let idx = graph.add_node(GraphAction::Install(shall::core::PackageSpec {
        name: "htop".into(),
        backend: "apt".into(),
        options: Default::default(),
        requires: vec![],
        present: true,
    }));
    let tx = tx_with(graph, vec![(idx, Prior::Absent)], Some(&[])).await;
    assert!(tx.executed_removals().is_empty());
}

/// An install still declared survives rollback (`U41`), so the failed run's registry update
/// must still record it.
#[tokio::test]
async fn an_install_the_plan_still_declares_is_reported_as_still_installed() {
    let mut graph = StableDiGraph::new();
    let idx = graph.add_node(GraphAction::Install(shall::core::PackageSpec {
        name: "htop".into(),
        backend: "apt".into(),
        options: Default::default(),
        requires: vec![],
        present: true,
    }));
    let declared = tx_with(graph, vec![(idx, Prior::Absent)], Some(&["apt:htop"])).await;
    assert_eq!(declared.executed_installs().len(), 1);

    let mut graph = StableDiGraph::new();
    let idx = graph.add_node(GraphAction::Install(shall::core::PackageSpec {
        name: "htop".into(),
        backend: "apt".into(),
        options: Default::default(),
        requires: vec![],
        present: true,
    }));
    let undeclared = tx_with(graph, vec![(idx, Prior::Absent)], Some(&[])).await;
    assert!(undeclared.executed_installs().is_empty());
}

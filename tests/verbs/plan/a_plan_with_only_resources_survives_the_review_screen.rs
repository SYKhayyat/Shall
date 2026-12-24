use super::*;

use shall::app::sync::planner::SyncChanges;
use shall::app::sync::saved_plan::PlanResources;
use shall::verbs::plan::selection_has_work;

/// The review screen only draws the package graph, so a resources-only plan reaches it empty; an
/// empty selection there used to return "nothing to apply" instead of applying the resources the
/// screen cannot deselect.
#[test]
fn a_selection_that_keeps_no_packages_still_keeps_the_plans_resources() {
    let no_packages = SyncChanges::default();
    let no_resources = PlanResources::default();
    assert!(!selection_has_work(&no_packages, &no_resources));

    let resources = PlanResources {
        place: vec!["dir:~/scratch".into()],
        ..PlanResources::default()
    };
    assert!(selection_has_work(&no_packages, &resources));

    let mut packages = SyncChanges::default();
    packages.add_removal("cargo", "hexyl");
    assert!(selection_has_work(&packages, &no_resources));
    assert!(selection_has_work(&packages, &resources));
}

use super::*;

/// A bootstrap installer writes a shell rc or the registry; it cannot change this process's
/// PATH. So a successful run does not mean the manager is resolvable now, and the sentence must
/// not claim the sync will use it when it is not.
#[test]
fn after_a_bootstrap_the_manager_is_rechecked_before_claiming_the_sync_will_use_it() {
    use shall::app::apply::bootstrap::after_bootstrap_outcome;

    let (usable, msg) = after_bootstrap_outcome("mgr", false);
    assert!(!usable, "not resolvable means not usable by this run");
    assert!(
        msg.contains("mgr"),
        "the message names the manager: {msg}"
    );
    assert!(
        !msg.contains("will use it"),
        "an unresolvable manager must not be promised to the sync: {msg}"
    );
    assert!(
        msg.to_lowercase().contains("path") || msg.to_lowercase().contains("new shell"),
        "the message says what is needed before the sync can use it: {msg}"
    );

    let (usable, msg) = after_bootstrap_outcome("mgr", true);
    assert!(usable);
    assert!(
        msg.contains("will use it"),
        "a resolvable manager still gets the success sentence: {msg}"
    );
}

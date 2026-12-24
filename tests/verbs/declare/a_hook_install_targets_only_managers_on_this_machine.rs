use super::*;

/// A backend compiled into this build is not a manager installed on this machine. Writing a
/// hook into `/etc/pacman.d/hooks` on a Debian host leaves a file for a manager that will
/// never read it.
#[test]
fn a_hook_install_targets_only_managers_on_this_machine() {
    let reg = registry_with(&["apt"]);
    let chosen = hooks_targeted(hook_specs("/usr/bin/shall"), &[], &reg);
    let managers: Vec<&str> = chosen.iter().map(|spec| spec.manager).collect();
    assert_eq!(
        managers,
        vec!["apt"],
        "hooks were chosen for managers that are not on this machine"
    );
}

/// Naming a manager forces it: the operator may be installing its hook before the manager
/// itself, and the explicit-manager branch has always meant that.
#[test]
fn a_named_manager_is_hooked_even_when_it_is_absent() {
    let reg = registry_with(&["apt"]);
    let chosen = hooks_targeted(hook_specs("/usr/bin/shall"), &["pacman".to_string()], &reg);
    let managers: Vec<&str> = chosen.iter().map(|spec| spec.manager).collect();
    assert_eq!(managers.len(), 2, "pacman has an install and a remove hook");
    assert!(
        managers.iter().all(|m| *m == "pacman"),
        "a named manager selected another manager's hook: {managers:?}"
    );
}

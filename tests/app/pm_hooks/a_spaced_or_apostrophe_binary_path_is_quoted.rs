use super::*;

/// The binary's own path is interpolated into every hook file and shell wrapper; a space or
/// an apostrophe in it silently split or ended the command because it was never quoted.
#[test]
fn a_spaced_binary_path_is_quoted_in_every_hook_and_wrapper() {
    let spec = "/opt/Shall Beta/shall";
    let specs = hook_specs(spec);

    let pacman = specs
        .iter()
        .find(|s| s.manager == "pacman")
        .expect("a pacman hook");
    assert!(
        pacman
            .content
            .contains("Exec = /bin/sh -c 'xargs -r '\\''/opt/Shall Beta/shall'\\'' hook-record"),
        "{}",
        pacman.content
    );

    let apt = specs
        .iter()
        .find(|s| s.manager == "apt")
        .expect("an apt hook");
    assert!(
        apt.content
            .contains("DPkg::Post-Invoke { \"'/opt/Shall Beta/shall' hook-reconcile"),
        "{}",
        apt.content
    );

    for spec in &specs {
        if spec.manager == "dnf" {
            continue;
        }
        assert!(
            spec.content.contains("'/opt/Shall Beta/shall'"),
            "{} leaves the binary path unquoted:\n{}",
            spec.manager,
            spec.content
        );
    }

    let bash = shell_wrappers(spec, "bash", true);
    assert!(bash.contains("'/opt/Shall Beta/shall' hook-observe"));
    assert!(bash.contains("'/opt/Shall Beta/shall' on-miss"));
    assert!(bash.contains("shalllearn() { '/opt/Shall Beta/shall' hook-observe"));

    let fish = shell_wrappers(spec, "fish", true);
    assert!(fish.contains("'/opt/Shall Beta/shall' hook-observe"));
    assert!(fish.contains("'/opt/Shall Beta/shall' on-miss"));
}

/// An apostrophe takes the `'\''` form in POSIX shells and `\'` in fish, and a quote in the
/// path is escaped for apt's own double-quoted string.
#[test]
fn an_apostrophe_binary_path_is_escaped_for_each_shell() {
    let spec = "/home/o'brien/shall";

    let bash = shell_wrappers(spec, "bash", false);
    assert!(
        bash.contains("'/home/o'\\''brien/shall' hook-observe"),
        "{bash}"
    );

    let fish = shell_wrappers(spec, "fish", false);
    assert!(
        fish.contains("'/home/o\\'brien/shall' hook-observe"),
        "{fish}"
    );

    let quoted = hook_specs("/srv/a\"b/shall");
    let apt = quoted
        .iter()
        .find(|s| s.manager == "apt")
        .expect("an apt hook");
    assert!(
        apt.content.contains("/srv/a\\\"b/shall'"),
        "apt's own string must have the quote escaped:\n{}",
        apt.content
    );
}

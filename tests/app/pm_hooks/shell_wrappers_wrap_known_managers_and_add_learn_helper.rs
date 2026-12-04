use super::*;

#[test]
fn shell_wrappers_wrap_known_managers_and_add_learn_helper() {
    let w = shell_wrappers("shall", "bash", false);
    assert!(w.contains("apt()"));
    assert!(w.contains("pacman()"));
    assert!(w.contains("command apt \"$@\""));
    assert!(w.contains("shalllearn()"));
    assert!(w.contains("hook-observe"));
    assert!(!w.contains("command_not_found_handle"));
}

#[test]
fn the_on_miss_handler_is_only_written_when_it_is_asked_for() {
    let bash = shell_wrappers("shall", "bash", true);
    assert!(bash.contains("command_not_found_handle()"));
    assert!(!bash.contains("command_not_found_handler()"));

    let zsh = shell_wrappers("shall", "zsh", true);
    assert!(zsh.contains("command_not_found_handler()"));
    assert!(!zsh.contains("command_not_found_handle()"));
}

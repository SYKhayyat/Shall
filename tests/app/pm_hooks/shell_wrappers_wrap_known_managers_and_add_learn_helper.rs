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

#[test]
fn fish_wrappers_use_fish_syntax_and_its_own_not_found_hook() {
    let w = shell_wrappers("shall", "fish", false);
    assert!(w.contains("function apt\n"));
    assert!(w.contains("command apt $argv"));
    assert!(w.contains("function shalllearn\n"));
    assert!(!w.contains("command_not_found_handle"));
    assert!(!w.contains("command_not_found_handler"));
    assert!(!w.contains("() {"));

    let on = shell_wrappers("shall", "fish", true);
    assert!(on.contains("function fish_command_not_found\n"));
    assert!(on.contains("shall on-miss -- $cmd"));
    assert!(on.contains("and type -q $cmd"));
    assert!(on.contains("return 127"));
}

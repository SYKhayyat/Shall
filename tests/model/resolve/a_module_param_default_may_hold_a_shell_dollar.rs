use super::*;

#[test]
fn a_module_param_default_may_hold_a_shell_dollar() {
    // A default that names no Shall variable is still a valid default: binding it must not
    // fail resolution.
    let f = fx(
        "Work\n",
        &[("Work", "use m\n")],
        &[("m.txt", "param note = $HOME/notes\napt:neovim\n")],
    );
    assert_eq!(names(&resolve(&f).unwrap(), "apt"), ["neovim"]);
}

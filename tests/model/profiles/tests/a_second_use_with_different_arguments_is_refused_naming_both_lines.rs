use super::*;

#[test]
fn a_second_use_with_different_arguments_is_refused_naming_both_lines() {
    let f = fixture(
        &[("Work", "use editors(kind=vim)\nuse editors(kind=emacs)\n")],
        &[("editors.txt", "param kind\napt:neovim\n")],
    );
    let err = resolve(&f, "Work").unwrap_err();
    assert!(err.what.contains("editors"), "{}", err.what);
    assert!(err.what.contains("Work:1"), "{}", err.what);
    assert!(err.what.contains("Work:2"), "{}", err.what);
}

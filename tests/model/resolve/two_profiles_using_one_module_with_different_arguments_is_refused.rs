use super::*;

#[test]
fn two_profiles_using_one_module_with_different_arguments_is_refused() {
    let f = fx(
        "Work\nPlay\n",
        &[
            ("Work", "use editors(kind=vim)\n"),
            ("Play", "use editors(kind=emacs)\n"),
        ],
        &[("editors.txt", "param kind\napt:neovim\n")],
    );
    let err = resolve(&f).unwrap_err();
    assert!(err.what.contains("editors"), "{}", err.what);
    assert!(err.what.contains("Work:1"), "{}", err.what);
    assert!(err.what.contains("Play:1"), "{}", err.what);
}

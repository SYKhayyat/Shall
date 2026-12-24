use super::*;

#[test]
fn a_repeated_use_with_identical_arguments_still_resolves() {
    let f = fixture(
        &[(
            "Work",
            "use editors(kind=vim, theme=dark)\nuse editors(theme=dark, kind=vim)\n",
        )],
        &[("editors.txt", "param kind\nparam theme\napt:neovim\n")],
    );
    assert_eq!(module_names(&resolve(&f, "Work").unwrap()), ["editors"]);
}

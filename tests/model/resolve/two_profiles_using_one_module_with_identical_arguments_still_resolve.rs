use super::*;

#[test]
fn two_profiles_using_one_module_with_identical_arguments_still_resolve() {
    let f = fx(
        "Work\nPlay\n",
        &[
            ("Work", "use editors(kind=vim)\n"),
            ("Play", "use editors(kind=vim)\n"),
        ],
        &[("editors.txt", "param kind\napt:neovim\n")],
    );
    let d = resolve(&f).unwrap();
    assert_eq!(names(&d, "apt"), ["neovim"]);
}

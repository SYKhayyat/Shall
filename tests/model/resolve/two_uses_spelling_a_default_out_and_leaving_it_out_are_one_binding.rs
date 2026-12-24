use super::*;

#[test]
fn two_uses_spelling_a_default_out_and_leaving_it_out_are_one_binding() {
    // Both lines bind `theme=dark`, so they are one binding and not a conflict.
    let f = fx(
        "Work\nPlay\n",
        &[
            ("Work", "use editors\n"),
            ("Play", "use editors(theme=dark)\n"),
        ],
        &[("editors.txt", "param theme = dark\napt:neovim\n")],
    );
    let d = resolve(&f).unwrap();
    assert_eq!(names(&d, "apt"), ["neovim"]);
}

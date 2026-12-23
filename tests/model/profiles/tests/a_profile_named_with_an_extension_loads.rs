use super::*;

#[test]
fn a_profile_named_with_an_extension_loads() {
    let f = fixture(
        &[("Work.txt", "use editors\n")],
        &[("editors.txt", "apt:neovim\n")],
    );
    assert_eq!(module_names(&resolve(&f, "Work.txt").unwrap()), ["editors"]);
}

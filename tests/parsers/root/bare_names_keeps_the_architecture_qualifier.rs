use super::*;

#[test]
fn bare_names_keeps_the_architecture_qualifier() {
    // `apt-mark showmanual` prints `libc6:i386` on a multi-arch host; the architecture is part
    // of the name so a declaration can name the same package.
    let pkgs = parse_bare_names("libc6:i386\n", "apt").expect("this fixture parses");
    assert_eq!(pkgs[0].name, "libc6:i386");
}

use super::*;

/// `pacman -F bin/rg` answers `<path> is owned by <repo>/<package> <version>`. The repository
/// prefix is notation, not part of the package name a declaration uses.
#[test]
fn pacman_file_search_names_the_packages_that_provide_a_program() {
    assert_eq!(
        parse_pacman_file_search(
            "usr/bin/rg is owned by extra/ripgrep 14.1.0-1\n\
             usr/bin/rg-dbg is owned by extra/ripgrep-dbg 14.1.0-1\n"
        ),
        vec!["ripgrep", "ripgrep-dbg"]
    );
    // A line that is not an owner line yields nothing.
    assert!(parse_pacman_file_search("error: No package owns bin/rg\n").is_empty());
}

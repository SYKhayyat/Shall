use super::*;

/// `apt-file search --package-only bin/rg` prints one package name per line. Without
/// `--package-only` the same answer carries the path after `package: `, and both are read.
#[test]
fn apt_file_search_names_the_packages_that_provide_a_program() {
    assert_eq!(
        parse_apt_file_provides("ripgrep\nripgrep-dbgsym\n"),
        vec!["ripgrep", "ripgrep-dbgsym"]
    );
    assert_eq!(
        parse_apt_file_provides("ripgrep: /usr/bin/rg\nripgrep: /bin/rg\n"),
        vec!["ripgrep"]
    );
    // A warning ahead of the answer is not a package.
    assert_eq!(
        parse_apt_file_provides(
            "Warning: unable to read the apt-file cache\nripgrep\n"
        ),
        vec!["ripgrep"]
    );
}

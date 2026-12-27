use super::*;

/// `dnf provides '*/bin/rg'` prints a block per match whose first line is
/// `name-version-release.arch : summary`, followed by `Repo`, `Matched from:` and `Filename`
/// rows. Only the package rows become names; the labelled rows and metadata notice do not.
#[test]
fn dnf_provides_names_the_packages_that_provide_a_program() {
    let output = "Last metadata expiration check: 0:00:01 ago on Tue.\n\
ripgrep-14.1.0-4.fc41.x86_64 : Line-oriented search tool\n\
Repo        : fedora\n\
Matched from:\n\
Filename    : /usr/bin/rg\n\
\n\
python3-pip-23.3.1-1.fc41.noarch : A tool for installing Python packages\n\
Repo        : updates\n\
Matched from:\n\
Filename    : /usr/bin/pip\n";
    assert_eq!(
        parse_dnf_provides(output),
        vec!["python3-pip", "ripgrep"]
    );
}

/// dnf5 can print the bare identification token with no summary column; the same reader takes
/// it.
#[test]
fn dnf_provides_reads_a_bare_identification_token() {
    assert_eq!(
        parse_dnf_provides("ripgrep-14.1.0-1.fc40.x86_64\n"),
        vec!["ripgrep"]
    );
    assert_eq!(
        parse_dnf_provides("libfoo-2-devel-1.0-1.fc40.x86_64\n"),
        vec!["libfoo-2-devel"]
    );
}

use super::*;

/// Three managers, one question, three spellings — and every one of them has to come back as a
/// bare name, because that is the only spelling a declaration can carry (`#211`).
#[test]
fn a_versioned_answer_is_read_as_a_name() {
    // `rpm -qf` with no `--qf` prints the fully qualified name; with `--qf '%{NAME}'` it prints
    // the bare one. Both arrive here, because the row's argv and a manager's default are two
    // things that can disagree.
    assert_eq!(
        dnf::parse_rpm_owner("openssh-server-9.9p1-8.fc41.x86_64\n"),
        vec!["openssh-server".to_string()]
    );
    assert_eq!(
        dnf::parse_rpm_owner("openssh-server\n"),
        vec!["openssh-server".to_string()]
    );
    // The dnf/zypper owner row asks `--qf '%{NAME}'`, so a name with a dash-digit inside it
    // arrives bare and must survive whole — the NEVRA cut does not apply to it.
    for bare in ["dotnet-sdk-8.0", "java-11-openjdk", "compat-libstdc++-33"] {
        assert_eq!(
            dnf::parse_rpm_owner(&format!("{bare}\n")),
            vec![bare.to_string()],
            "a bare %{{NAME}} answer must not be cut at its first dash-digit"
        );
    }
    // rpm's own sentence for a file no package owns — on stdout, with a zero exit.
    assert!(
        dnf::parse_rpm_owner("file /usr/local/bin/thing is not owned by any package\n").is_empty()
    );

    assert_eq!(
        pacman::parse_pacman_owner(
            "/usr/lib/systemd/system/sshd.service is owned by openssh 9.9p1-2\n"
        ),
        vec!["openssh".to_string()]
    );

    assert_eq!(
        common::parse_apk_owner("/usr/bin/ssh is owned by openssh-client-9.9_p1-r0\n"),
        vec!["openssh-client".to_string()]
    );
    assert_eq!(
        common::parse_apk_owner("/usr/bin/java is owned by java-11-openjdk-11.0.20-r0\n"),
        vec!["java-11-openjdk".to_string()],
        "a package name containing a dash-digit must not be cut at it"
    );
    assert!(common::parse_apk_owner("No package owns /usr/local/bin/thing\n").is_empty());
}

/// The version is removed by the right-hand NEVRA shape, so a name whose *own* characters
/// include a hyphen and a digit keeps them.
#[test]
fn a_name_is_cut_where_the_version_starts_and_not_before() {
    assert_eq!(
        dnf::parse_rpm_owner("libfoo-2-devel-1.4-3.fc41.x86_64\n"),
        vec!["libfoo-2-devel".to_string()],
        "the two rightmost fields are the version and release; `-2` belongs to the name"
    );
    assert_eq!(
        pacman::parse_pacman_owner("/usr/share/x is owned by gtk3 3.24.38-1\n"),
        vec!["gtk3".to_string()]
    );
}

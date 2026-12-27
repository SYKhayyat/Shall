use super::*;

/// `rpm -qf`'s refusal is a sentence translated with the locale. Recognising only the English
/// words read a German refusal as a package named `Datei`.
#[test]
fn a_refusal_is_read_regardless_of_the_systems_language() {
    assert!(
        dnf::parse_rpm_owner("Datei /usr/local/bin/thing ist nicht im Besitz eines Pakets\n")
            .is_empty()
    );
    assert_eq!(
        dnf::parse_rpm_owner("openssh-server-9.9p1-8.fc41.x86_64\n"),
        vec!["openssh-server".to_string()]
    );
}

use super::*;

#[test]
fn an_id_like_list_decides_in_the_files_own_order() {
    // RHEL derivatives carry `ID_LIKE="rhel centos fedora"`. The first word that names a
    // known family is the family, so `when family == rhel` holds on them.
    for id in ["almalinux", "rocky", "centos"] {
        let text = format!("ID={id}\nID_LIKE=\"rhel centos fedora\"\n");
        assert_eq!(
            parse_os_release_family(&text).as_deref(),
            Some("rhel"),
            "{id} should be rhel"
        );
    }
    // Mint's `ubuntu debian` still resolves past the word that is not a family.
    assert_eq!(
        parse_os_release_family("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n").as_deref(),
        Some("debian")
    );
}

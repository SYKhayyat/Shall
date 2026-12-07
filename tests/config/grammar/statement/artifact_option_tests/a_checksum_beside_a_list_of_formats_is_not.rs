use super::*;

#[test]
fn a_checksum_beside_a_list_of_formats_is_not() {
    let err = p("github:sharkdp/fd@sha256=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855,formats=deb,formats=rpm").unwrap_err();
    assert!(format!("{}", err).contains("lists 2"), "{}", err);
}

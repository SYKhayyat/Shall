use super::*;

#[test]
fn a_checksum_beside_one_pinned_format_is_legal() {
    assert!(p("github:sharkdp/fd@sha256=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855,formats=deb").is_ok());
}

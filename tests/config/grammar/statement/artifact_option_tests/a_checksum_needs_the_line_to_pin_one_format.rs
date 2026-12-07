use super::*;

#[test]
fn a_checksum_needs_the_line_to_pin_one_format() {
    // D6: `github:x/y@sha256=…` with no format pinned means the Debian box downloads the
    // `.deb` and the Fedora box the `.rpm`, and one hash cannot verify two files.
    let err = p(
        "github:sharkdp/fd@sha256=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    )
    .unwrap_err();
    assert!(format!("{}", err).contains("exactly one format"), "{}", err);
    assert!(format!("{}", err).contains("locks/"), "{}", err);
}

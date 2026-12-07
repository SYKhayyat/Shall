use super::*;

#[test]
fn asset_all_and_a_checksum_cannot_both_be_set() {
    let err = p("github:sharkdp/fd@asset=all,sha256=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855").unwrap_err();
    assert!(format!("{}", err).contains("cannot both be set"));
}

use super::*;

#[test]
fn an_empty_gem_set_is_empty_and_not_unreadable() {
    // `gem list --local` on a machine with no gems prints its heading and nothing else. The
    // banner is the listing's own shape, not a line the reader failed to understand.
    let out = "*** LOCAL GEMS ***\n\n";
    assert_eq!(
        parse_installed("gem", out).expect("an empty gem set is empty, not unreadable"),
        Vec::new()
    );
}

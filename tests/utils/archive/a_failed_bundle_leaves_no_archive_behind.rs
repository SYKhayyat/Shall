use super::*;

#[test]
fn a_failed_bundle_leaves_the_previous_archive_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("bundle.tar.gz");
    fs::write(&dest, b"A PREVIOUS GOOD ARCHIVE").unwrap();
    let missing = dir.path().join("no-such-src");

    assert!(create_tar_gz(&missing, &dest, "root").is_err());
    assert_eq!(
        fs::read(&dest).unwrap(),
        b"A PREVIOUS GOOD ARCHIVE".to_vec(),
        "a failed bundle must not truncate the archive already at the destination"
    );
}

#[test]
fn a_failed_first_bundle_leaves_no_file_at_the_published_name() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("bundle.tar.gz");
    let missing = dir.path().join("no-such-src");

    assert!(create_tar_gz(&missing, &dest, "root").is_err());
    assert!(
        !dest.exists(),
        "a partial archive must not appear under the final name"
    );
}

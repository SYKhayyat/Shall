use super::*;

/// An existing but unparseable `link-written.json` is an error, exactly as the other JSON
/// records are; reading it as an empty record and then saving would wipe every other digest
/// and every `restored` sentinel.
#[test]
fn a_corrupt_written_record_is_refused_not_wiped() {
    let dir = tempdir().unwrap();
    let path = WrittenRecord::file_in(dir.path());
    let corrupt = b"{ this is not the record ".to_vec();
    std::fs::write(&path, &corrupt).unwrap();

    let err = WrittenRecord::load(dir.path())
        .err()
        .expect("a corrupt written record must not read as empty")
        .to_string();
    assert!(
        err.contains("link-written.json"),
        "the error must name the record: {err}"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        corrupt,
        "the refused read must leave the record as it was"
    );

    // A missing record is still the correct empty starting state.
    let empty_root = dir.path().join("no-record-here");
    std::fs::create_dir_all(&empty_root).unwrap();
    assert!(WrittenRecord::load(&empty_root).is_ok());
    assert!(!WrittenRecord::file_in(&empty_root).exists());
}

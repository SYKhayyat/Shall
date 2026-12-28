use super::*;

/// The artifact folder is shared by every package of one backend, so "the folder has a file"
/// is true from the second package onward even when its fetch wrote nothing. What counts is
/// whether *this* fetch added or changed a file (`#616`).
#[test]
fn a_shared_backend_folder_does_not_count_a_later_empty_fetch() {
    let dir = tempfile::tempdir().expect("a temp artifact folder");
    let dest = dir.path().join("brew");
    std::fs::create_dir_all(&dest).unwrap();

    // The first package's fetch wrote one file.
    std::fs::write(dest.join("first.bottle.tar.gz"), b"first").unwrap();
    // The second package's fetch exits 0 without touching the folder.
    let before = dir_snapshot(&dest);
    assert!(
        !dir_gained_file(&before, &dest),
        "a fetch that wrote nothing was counted as having written a file"
    );

    // A new file, even in a nested folder, is this fetch's writing.
    let nested = dest.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("second.bottle.tar.gz"), b"second").unwrap();
    assert!(
        dir_gained_file(&before, &dest),
        "a new file must count as a written artifact"
    );

    // Rewriting a file the folder already had also counts.
    let before = dir_snapshot(&dest);
    std::fs::write(dest.join("first.bottle.tar.gz"), b"first, rewritten longer").unwrap();
    assert!(
        dir_gained_file(&before, &dest),
        "a rewritten file must count as a written artifact"
    );
}

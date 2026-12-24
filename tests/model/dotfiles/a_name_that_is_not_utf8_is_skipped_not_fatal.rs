use super::*;

fn name_that_is_not_utf8() -> std::ffi::OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(b"bad\xff.txt".to_vec())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0x62, 0x61, 0x64, 0xD800, 0x2E, 0x74, 0x78, 0x74])
    }
}

/// A name that is not UTF-8 is skipped, warned about, and does not abort the rest of the
/// tree. `#342` made the whole plan fail instead, so one such file hid every other file in
/// every declared tree.
#[test]
fn a_name_that_is_not_utf8_is_skipped_and_the_rest_resolves() {
    let tree = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tree.path().join("nested")).unwrap();
    std::fs::write(tree.path().join("nested").join("keep.conf"), "x").unwrap();
    let named = std::fs::write(tree.path().join(name_that_is_not_utf8()), "x").is_ok();

    let home = Path::new("/home/me");
    let p = plan(tree.path(), home, &nothing_exists, &nothing_owned)
        .expect("a non-UTF-8 name must be skipped, not fail the tree");

    let rels: Vec<String> = p
        .placements
        .iter()
        .map(|x| x.relative.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(rels, vec!["nested/keep.conf"]);
    if named {
        assert_eq!(p.skipped.len(), 1);
        assert_eq!(p.skipped[0], home.join(name_that_is_not_utf8()));
    } else {
        // macOS refuses to create a filename that is not valid UTF-8; the control is that the
        // ordinary file still plans cleanly.
        assert!(p.skipped.is_empty());
    }
}

/// A tree holding nothing but a skipped entry is still a valid, empty plan.
#[test]
fn a_tree_with_only_a_skipped_name_still_plans() {
    let tree = tempfile::tempdir().unwrap();
    let named = std::fs::write(tree.path().join(name_that_is_not_utf8()), "x").is_ok();
    let home = Path::new("/home/me");
    let p = plan(tree.path(), home, &nothing_exists, &nothing_owned).unwrap();
    assert!(p.placements.is_empty());
    assert_eq!(p.skipped.len(), if named { 1 } else { 0 });
}

/// A directory whose own name is not valid UTF-8 is skipped whole; its contents cannot be
/// expressed as text `link:` lines either, and the sibling tree still resolves.
#[test]
fn a_skipped_directory_does_not_hide_its_sibling() {
    let tree = tempfile::tempdir().unwrap();
    std::fs::write(tree.path().join("keep.conf"), "x").unwrap();
    let bad_dir = tree.path().join(name_that_is_not_utf8());
    let made_dir = std::fs::create_dir(&bad_dir).is_ok();
    if made_dir {
        std::fs::write(bad_dir.join("inside.conf"), "x").unwrap();
    }

    let home = Path::new("/home/me");
    let p = plan(tree.path(), home, &nothing_exists, &nothing_owned).unwrap();
    let rels: Vec<String> = p
        .placements
        .iter()
        .map(|x| x.relative.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(rels, vec!["keep.conf"]);
    if !made_dir {
        assert!(p.skipped.is_empty());
    }
}

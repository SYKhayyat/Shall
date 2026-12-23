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

/// **A name that is not UTF-8 is not a name that is missing.**
///
/// The walk converted each name with `to_string_lossy`, so `bad\xff.txt` became `bad?.txt` and
/// the source validator on the expanded `link:` line said that (nonexistent) path was not
/// there — while the real file sat beside it (`#342`). The tree refuses the name instead, in
/// words that say what is wrong.
#[test]
fn a_name_that_is_not_utf8_is_refused_as_such_not_as_missing() {
    let tree = tempfile::tempdir().unwrap();
    let named = std::fs::write(tree.path().join(name_that_is_not_utf8()), "x").is_ok();
    if !named {
        // macOS refuses to create a filename that is not valid UTF-8 (EILSEQ), so there is no
        // such file to refuse; the control is that an ordinary empty tree plans cleanly.
        assert!(plan(
            tree.path(),
            Path::new("/home/me"),
            &nothing_exists,
            &nothing_owned
        )
        .is_ok());
        return;
    }
    let e = plan(
        tree.path(),
        Path::new("/home/me"),
        &nothing_exists,
        &nothing_owned,
    )
    .expect_err("a name that is not UTF-8 cannot be carried as a `link:` line of text");
    let message = e.to_string();
    assert!(
        message.contains("not valid UTF-8"),
        "the refusal must say the name is not valid UTF-8, not that it is missing: {message}"
    );
    assert!(
        message.contains(&tree.path().display().to_string()),
        "the refusal must name the directory that holds the file: {message}"
    );
}

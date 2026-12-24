//! **The cue the README tells a new user to look for has to be one the command prints.**
//!
//! `shall check`'s config summary reports `0 package(s) declared` when nothing active resolves;
//! `N present` is `shall check config`'s wording. A reader told to watch for `0 present` in a
//! bare `shall check` never sees it and cannot tell whether the file was read.

#[test]
fn the_readme_check_cue_is_the_line_check_prints() {
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))
        .expect("README.md");

    assert!(
        readme.contains("0 package(s) declared"),
        "README tells the reader to look for a `check` output it never quotes; the summary \
         prints `0 package(s) declared`"
    );
    assert!(
        !readme.contains("`check` still says `0 present`"),
        "README still tells the reader `check` says `0 present`, which only `check config` \
         prints"
    );
}

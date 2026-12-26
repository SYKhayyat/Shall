use super::*;

#[test]
fn a_package_in_a_nested_profile_is_an_editable_file() {
    // A profile may `use` another profile and a profile may hold package lines directly, so
    // the nested profile's own file is as active as the top-level one's.
    let f = fx(&[
        ("active", "Main\n"),
        ("profiles/Main", "use Work\n"),
        ("profiles/Work", "apt:jq\n"),
    ]);
    let files = active_module_files(&f.layout, &known, &facts());
    assert!(
        files.contains(&f.layout.profile_file("Work")),
        "a nested profile's direct lines are editable"
    );
    let edits = editor(&f).remove_from(&files, "jq").unwrap();
    assert_eq!(edits.len(), 1, "the line was found in exactly one file");
    assert!(
        !read(&f, "profiles/Work").contains("apt:jq"),
        "the package is gone from the nested profile"
    );
    assert_eq!(read(&f, "profiles/Main"), "use Work\n");
}

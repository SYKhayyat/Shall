use super::*;

#[test]
fn a_schedules_file_that_cannot_be_read_is_an_error_not_an_empty_one() {
    // A directory cannot be read as a file on any platform, where chmod behaves differently.
    // An empty schedule set is a mass-removal input, so the read failure must surface.
    let f = fx("Work\n", &[("Work", "apt:jq\n")], &[]);
    std::fs::create_dir_all(f.layout.schedules_file()).unwrap();
    let err = resolve(&f).unwrap_err();
    assert!(
        err.what.contains("the schedules file cannot be read"),
        "{}",
        err
    );
}

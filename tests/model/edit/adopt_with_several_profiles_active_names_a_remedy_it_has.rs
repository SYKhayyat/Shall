use super::*;

#[test]
fn adopt_with_several_profiles_active_names_a_remedy_it_has() {
    // `adopt` has no `--into`, so its refusal must not tell the user to pass one.
    let f = fx(&[
        ("active", "Work\nHome\n"),
        ("profiles/Work", "use dev\n"),
        ("profiles/Home", "use media\n"),
    ]);
    let err = editor(&f)
        .write_module(&Landing::Adopted.target(), "apt:jq\n")
        .unwrap_err();
    let msg = err.to_string();
    assert!(!msg.contains("--into"), "{}", msg);
    assert!(msg.contains("use adopted"), "{}", msg);
    assert_eq!(read(&f, "modules/adopted.txt"), "");
}

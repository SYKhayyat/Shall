use super::*;

#[test]
fn a_profile_name_may_carry_an_extension_and_cannot_climb_out() {
    let l = layout();
    assert_eq!(
        l.profile_file("Work.txt"),
        l.profiles_dir().join("Work.txt")
    );
    for bad in ["", ".", "..", "Work/../x", "Work\\..\\x", "Work/x"] {
        assert_eq!(
            l.profile_file(bad),
            l.profiles_dir().join("\u{0}invalid-profile"),
            "`{}` must not escape profiles/",
            bad
        );
    }
}

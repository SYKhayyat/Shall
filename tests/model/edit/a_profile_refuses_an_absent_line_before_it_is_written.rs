use super::*;

#[test]
fn a_profile_refuses_an_absent_line_before_it_is_written() {
    // The profile reader refuses `absent:` (II.4). Writing it anyway left a model that
    // refused to resolve, and no later command could withdraw the line.
    let f = fx(&[
        ("active", "Work\n"),
        ("profiles/Work", "use dev\n"),
        ("modules/dev.txt", "apt:curl\n"),
    ]);
    let err = editor(&f)
        .add(&Target::Profile("Work".into()), "absent:apt:jq")
        .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("a profile cannot use"), "{}", msg);
    assert!(msg.contains("absent:apt:jq"), "{}", msg);
    assert_eq!(
        read(&f, "profiles/Work"),
        "use dev\n",
        "a refused write leaves the profile as it was"
    );
    assert!(
        ProfileLoader::new(&f.layout, &known)
            .resolve(
                "Work",
                &Origin::argument(),
                &facts(),
                &mut Vec::new(),
                &Vec::new()
            )
            .is_ok(),
        "the config still resolves after the refusal"
    );
    // The neighbouring line kinds a profile may hold still write.
    editor(&f)
        .add(&Target::Profile("Work".into()), "apt:jq")
        .unwrap();
    assert!(read(&f, "profiles/Work").contains("apt:jq"));
}

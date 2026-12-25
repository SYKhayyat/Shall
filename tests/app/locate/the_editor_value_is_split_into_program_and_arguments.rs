use super::*;

/// `$VISUAL`/`$EDITOR` conventionally carries arguments (`code --wait`, `emacsclient -t`);
/// the whole value must not be looked up as one program name.
#[test]
fn the_editor_value_is_split_into_program_and_arguments() {
    assert_eq!(editor_argv_from("code --wait"), vec!["code", "--wait"]);
    assert_eq!(
        editor_argv_from("emacsclient -t"),
        vec!["emacsclient", "-t"]
    );
    assert_eq!(editor_argv_from("vi"), vec!["vi"]);
    assert_eq!(
        editor_argv_from("\"/opt/My Editor/bin/ed\" --flag"),
        vec!["/opt/My Editor/bin/ed", "--flag"]
    );
}

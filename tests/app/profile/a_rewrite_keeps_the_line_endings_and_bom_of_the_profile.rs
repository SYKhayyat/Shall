use super::*;

#[test]
fn a_rewrite_keeps_the_line_endings_and_bom_of_the_profile() {
    // Removing the `use` line from a Notepad profile must not convert the whole file to LF
    // or drop its BOM, and must match every spelling the grammar accepts.
    assert_eq!(
        without_the_use_of("\u{feff}use imperative\r\napt:curl\r\n", "imperative"),
        Some("\u{feff}apt:curl\r\n".to_string()),
        "the BOM and CRLF endings survive the rewrite"
    );
    assert_eq!(
        without_the_use_of("use  imperative\napt:curl\n", "imperative"),
        Some("apt:curl\n".to_string()),
        "two spaces after `use` is the same line"
    );
    assert_eq!(
        without_the_use_of("use\timperative\n", "imperative"),
        Some(String::new()),
        "a tab after `use` is the same line"
    );
    assert_eq!(
        without_the_use_of("use imperative # written by hand\napt:curl\n", "imperative"),
        Some("apt:curl\n".to_string()),
        "a trailing comment does not hide the line"
    );
    assert_eq!(
        without_the_use_of("use imperative2\nuse  Work\n", "imperative"),
        None,
        "another name is not the module"
    );
    assert_eq!(
        without_the_use_of("apt:curl\r\n", "imperative"),
        None
    );
}

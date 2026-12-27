use super::*;

/// The three copies of the prefix list had drifted, and this is the line that proved it:
/// `starts_with_statement_prefix` had never heard of `setting:`, so a Windows registry key
/// — full of backslashes — was handed to the set-expression parser instead of the setting
/// parser. `generate:` had the same hole.
#[test]
fn a_prefix_whose_payload_looks_like_set_math_is_still_that_statement() {
    let line = r"generate:C:\tools\list-packages.ps1";
    match p(line) {
        Ok(Statement::Generate(path, options)) => {
            assert_eq!(path, r"C:\tools\list-packages.ps1");
            assert!(options.is_empty(), "`{line}` grew options: {options:?}");
        }
        Ok(other) => panic!("`{line}` parsed as the wrong statement: {other:?}"),
        Err(e) => panic!("`{line}` did not parse: {e}"),
    }

    let line = r"link:C:\Users\me\.vimrc @target=~/.vimrc";
    match p(line) {
        Ok(Statement::Link(path, options)) => {
            assert_eq!(path, r"C:\Users\me\.vimrc");
            assert_eq!(options.one("target"), Some("~/.vimrc"));
        }
        Ok(other) => panic!("`{line}` parsed as the wrong statement: {other:?}"),
        Err(e) => panic!("`{line}` did not parse: {e}"),
    }
}

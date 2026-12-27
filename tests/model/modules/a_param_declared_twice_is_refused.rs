use super::*;

/// Two `param` lines for one name silently let the second overwrite the first in the scope, so
/// every `$editor` in the module became `nano` with no error anywhere.
#[test]
fn a_param_declared_twice_is_refused() {
    let f = fixture(&[(
        "editor.txt",
        "param editor = vim\nparam editor = nano\nlink:/tmp/x @content=$editor\n",
    )]);
    let err = expand_module(&f, "editor").unwrap_err();
    assert!(err.what.contains("twice"), "{}", err.what);
    assert!(err.what.contains("editor"), "{}", err.what);
    // Both declarations are named, and the error points at the second one.
    assert!(err.what.contains(":1"), "{}", err.what);
    assert_eq!(err.origin.line, 2, "{}", err.origin);
}

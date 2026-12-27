use super::*;

/// A default that names another parameter of the same module is a value like any other: it
/// resolved as literal text, so `$dir` became `$base/app` and the gate compared that text.
#[test]
fn a_param_default_may_name_another_param() {
    let f = fixture(&[(
        "app.txt",
        "param base = /opt\n\
         param dir = $base/app\n\
         link:/tmp/x @target=$dir\n\
         when $dir == /opt/app {\n  apt:htop\n}\n",
    )]);
    let stmts = expand_module(&f, "app").unwrap();
    let link = stmts
        .iter()
        .find(|s| matches!(s, Statement::Link(..)))
        .expect("the link line resolves");
    assert_eq!(link_target(link), Some("/opt/app"));
    assert!(
        stmts.iter().any(|s| matches!(s, Statement::Package(_))),
        "the gate on `$dir` did not see the resolved default: {stmts:?}"
    );
}

#[test]
fn a_param_cycle_is_an_error() {
    let f = fixture(&[(
        "m.txt",
        "param a = $b/x\nparam b = $a/y\nlink:/tmp/x @target=$a\n",
    )]);
    let err = expand_module(&f, "m").unwrap_err();
    assert!(err.what.contains("cycle"), "{}", err.what);
    assert!(
        err.what.contains('a') && err.what.contains('b'),
        "{}",
        err.what
    );
}

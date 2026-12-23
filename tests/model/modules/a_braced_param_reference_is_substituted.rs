use super::*;

#[test]
fn a_braced_param_reference_is_substituted() {
    // U32: `${name}` is the same reference as `$name`, so a braced reference must resolve
    // in the param scope before the global vars/facts pass can claim the name.
    let f = fixture(&[(
        "p.txt",
        "param user = someone\nlink:/home/${user}/.vimrc@target=/etc/vimrc\n",
    )]);
    let stmts = expand_with_args(&f, "p", &[("user", "u")]).unwrap();
    let Statement::Link(name, _) = &stmts[0] else {
        panic!("expected a link, got {:?}", stmts[0]);
    };
    assert_eq!(name, "/home/u/.vimrc");
}

#[test]
fn a_braced_param_reference_gates_a_when_block() {
    let f = fixture(&[(
        "p.txt",
        "param gpu = none\nwhen ${gpu} == nvidia {\n  apt:nvidia-driver\n}\n",
    )]);
    assert!(expand_with_args(&f, "p", &[]).unwrap().is_empty());
    assert_eq!(
        expand_with_args(&f, "p", &[("gpu", "nvidia")])
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_braced_param_reference_reaches_a_nested_use_argument() {
    let f = fixture(&[
        ("outer.txt", "param ver = 1\nuse inner(x=${ver})\n"),
        ("inner.txt", "param x\nlink:./x@target=/tmp/$x\n"),
    ]);
    let stmts = expand_with_args(&f, "outer", &[("ver", "2")]).unwrap();
    let Statement::Link(_, opts) = &stmts[0] else {
        panic!("expected a link, got {:?}", stmts[0]);
    };
    assert_eq!(opts.one("target"), Some("/tmp/2"));
}

#[test]
fn an_unknown_braced_reference_is_left_for_the_global_vars_pass() {
    let f = fixture(&[(
        "m.txt",
        "param user = u\nlink:./x@target=/home/${user}/${notaparam}\n",
    )]);
    let stmts = expand_with_args(&f, "m", &[]).unwrap();
    let Statement::Link(_, opts) = &stmts[0] else {
        panic!("expected a link, got {:?}", stmts[0]);
    };
    assert_eq!(opts.one("target"), Some("/home/u/${notaparam}"));
}

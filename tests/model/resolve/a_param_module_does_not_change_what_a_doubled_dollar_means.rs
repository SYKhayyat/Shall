use super::*;

/// `$$` is one literal `$`. A module that declares a parameter collapsed the escape during
/// parameter substitution, and the global pass then read the `$` it produced as a reference.
#[test]
fn a_param_module_does_not_change_what_a_doubled_dollar_means() {
    let line = "link:/etc/app/map @content=$$HOME/.config/app\n";
    let with_param_body = format!("param flavor = base\n{line}");
    let with_param = fx(
        "Work\n",
        &[("Work", "use m\n")],
        &[("m.txt", with_param_body.as_str())],
    );
    let plain = fx("Work\n", &[("Work", "use m\n")], &[("m.txt", line)]);
    let content = |f: &Fx| -> Option<String> {
        let d = resolve(f).unwrap();
        match &d.extras[0].0 {
            Statement::Link(_, opts) => opts.one("content").map(str::to_string),
            other => panic!("not a link: {other:?}"),
        }
    };
    assert_eq!(content(&plain).as_deref(), Some("$HOME/.config/app"));
    assert_eq!(content(&with_param).as_deref(), Some("$HOME/.config/app"));
}

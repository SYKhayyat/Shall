use super::*;

#[test]
fn a_missing_module_named_by_intersect_or_exclude_is_an_error() {
    // `intersect`/`exclude` name a module, not a package: a typo must not silently narrow the
    // profile to nothing (or subtract nothing).
    for op in ["intersect", "exclude"] {
        let body = format!("use dev\n{op} security\n");
        let f = fx(
            "Work\n",
            &[("Work", body.as_str())],
            &[("dev.txt", "apt:jq\n")],
        );
        let err = resolve(&f).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("no module named `security`"),
            "`{op} security` should name the missing module, got: {msg}"
        );
    }
}

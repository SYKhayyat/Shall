use super::*;

/// A quoted name is opaque to the prefix split as well as to the option separator: the colon
/// in `"Halo: Reach"` is data, not a backend separator.
#[test]
fn a_quoted_name_may_carry_a_colon() {
    let Statement::Package(d) = p("\"Halo: Reach\"").unwrap() else {
        panic!("a bare quoted name must be a package");
    };
    assert_eq!(d.backend, None);
    assert_eq!(d.selector, Selector::Name("Halo: Reach".into()));
    assert_eq!(after_backend_prefix("\"Halo: Reach\""), "\"Halo: Reach\"");

    let Statement::Package(d) = p("cargo:\"Halo: Reach\"@version=1.2").unwrap() else {
        panic!("a pinned quoted name must be a package");
    };
    assert_eq!(d.backend.as_deref(), Some("cargo"));
    assert_eq!(d.selector, Selector::Name("Halo: Reach".into()));
    assert_eq!(d.options.one("version"), Some("1.2"));

    let Statement::Package(d) = p("\"Halo: Reach\"@version=1.2").unwrap() else {
        panic!("options after a quoted name must still split");
    };
    assert_eq!(d.backend, None);
    assert_eq!(d.options.one("version"), Some("1.2"));

    // A colon outside quotes still marks the backend prefix.
    assert_eq!(
        after_backend_prefix("cargo:\"Halo: Reach\""),
        "\"Halo: Reach\""
    );
    assert_eq!(after_backend_prefix("cargo:ripgrep"), "ripgrep");
}

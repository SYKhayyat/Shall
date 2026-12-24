use super::*;

/// A stub whose backends and group cover the shapes a package line may open with.
struct WithTools;

impl BackendNames for WithTools {
    fn is_backend(&self, name: &str) -> bool {
        matches!(name, "apt" | "dnf" | "winget" | "scoop")
    }
    fn expand_group(&self, name: &str) -> Option<Vec<String>> {
        (name == "tools").then(|| vec!["apt".to_string(), "dnf".to_string()])
    }
}

fn package(line: &str) -> PackageDecl {
    match parse(&o(), line, &WithTools) {
        Ok(Statement::Package(d)) => d,
        Ok(other) => panic!("`{line}` parsed as {other:?}, not a package"),
        Err(e) => panic!("`{line}` did not parse: {e}"),
    }
}

/// A line that `parse_package` can read is a package line, whatever punctuation the name
/// carries — a quoted name, a comma chain or a group prefix is not set math.
#[test]
fn a_package_line_that_looks_like_set_math_is_still_a_package() {
    let d = package("\"Foo (Bar)\"");
    assert_eq!(d.backend, None);
    assert_eq!(d.selector, Selector::Name("Foo (Bar)".into()));

    let d = package(r"winget,scoop:ARP\Machine\X64\Foo");
    assert_eq!(d.backend, None);
    assert_eq!(
        d.candidates,
        Candidates::Named(vec!["winget".into(), "scoop".into()])
    );
    assert_eq!(d.selector, Selector::Name(r"ARP\Machine\X64\Foo".into()));

    let d = package("tools:\"App (Beta)\"");
    assert_eq!(d.backend, None);
    assert_eq!(
        d.candidates,
        Candidates::Named(vec!["apt".into(), "dnf".into()])
    );
    assert_eq!(d.selector, Selector::Name("App (Beta)".into()));
}

/// The control: a real operator outside quotes is still set algebra, and the pinned quoted
/// form that already worked still does.
#[test]
fn an_operator_outside_quotes_is_still_set_math() {
    assert!(matches!(
        parse(&o(), "apt:jq | apt:vim", &WithTools),
        Ok(Statement::Expr(_))
    ));

    let d = package("winget:\"App | Pro\"");
    assert_eq!(d.backend.as_deref(), Some("winget"));
    assert_eq!(d.selector, Selector::Name("App | Pro".into()));
}

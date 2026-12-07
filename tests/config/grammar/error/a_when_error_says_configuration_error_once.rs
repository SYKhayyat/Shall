use super::Path;

/// A `when` predicate is evaluated by a function that answers in core errors, and those
/// already carry the "Configuration error" label; a grammar error that wraps one and is then
/// turned back into a core error must not print the label twice.
fn labels(e: impl Into<shall::core::Error>) -> (usize, String) {
    let shown = e.into().to_string();
    (shown.matches("Configuration error").count(), shown)
}

const BAD_PREDICATES: &[&str] = &["os = windows", "os=windows", "bogus == 1"];

#[test]
fn a_module_when_error_says_configuration_error_once() {
    for pred in BAD_PREDICATES {
        let err = crate::config::grammar::doc(&format!("when {pred} {{\n  apt:htop\n}}\n"))
            .and_then(|d| d.statements_for(&crate::config::grammar::facts()))
            .expect_err(pred);
        let (n, shown) = labels(err);
        assert_eq!(n, 1, "`when {pred}` printed: {shown}");
    }
}

#[test]
fn a_gated_when_error_says_configuration_error_once() {
    let vocab = crate::config::grammar::Vocabulary {
        noun: "backend name",
        holds: "`priority` holds backend names and `when` blocks, nothing else.",
        nesting: "`priority` nests one level: name the condition once.",
        body: Some("a backend's body holds its defaults."),
    };
    for pred in BAD_PREDICATES {
        let body = format!("snap\nwhen {pred} {{\ncargo\n}}\n");
        let err = shall::config::grammar::gated::read(
            Path::new("priority"),
            &body,
            &crate::config::grammar::facts(),
            &vocab,
        )
        .expect_err(pred);
        let (n, shown) = labels(err);
        assert_eq!(n, 1, "`when {pred}` in priority printed: {shown}");
    }
}

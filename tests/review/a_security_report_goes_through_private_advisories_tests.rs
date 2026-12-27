//! **A stranger with a vulnerability report has a private channel, and a bug or backend request
//! has a template that asks for what a maintainer needs.** `PLAN.md`'s 1.0 checklist names
//! `SECURITY.md` and issue templates for bugs and backend requests; nothing checked that they
//! exist, that the policy names GitHub's private advisory form, or that none of them carries an
//! email address.

fn read(rel: &str) -> String {
    let path = super::repo().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A token shaped like `local@domain.tld`, and not a Shall option such as `@allow_http`.
fn email_like(text: &str) -> Option<String> {
    text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '(' | ')' | '<' | '>' | '`' | ',' | ';' | ':' | '"' | '\'' | '[' | ']'
            )
    })
    .find(|token| {
        let Some((local, domain)) = token.split_once('@') else {
            return false;
        };
        !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.contains('/')
    })
    .map(str::to_string)
}

/// A GitHub Markdown issue template starts with YAML front matter, and `name` plus `about` are
/// what the chooser shows.
fn assert_is_template(rel: &str, text: &str) {
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("---"),
        "{rel} does not open with issue-template front matter"
    );
    let front = lines
        .by_ref()
        .take_while(|line| *line != "---")
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("\n---\n") || text.ends_with("\n---\n"),
        "{rel} front matter is not closed"
    );
    assert!(
        front.lines().any(|line| line.starts_with("name:")),
        "{rel} has no `name:` in its front matter"
    );
    assert!(
        front.lines().any(|line| line.starts_with("about:")),
        "{rel} has no `about:` in its front matter"
    );
}

#[test]
fn the_security_policy_reports_through_private_advisories_and_carries_no_address() {
    let policy = read("SECURITY.md");
    let lower = policy.to_lowercase();
    assert!(
        lower.contains("private security advisories"),
        "SECURITY.md must send vulnerability reports through GitHub private security advisories"
    );
    assert!(
        lower.contains("report a vulnerability"),
        "SECURITY.md must name the Security tab's `Report a vulnerability` form"
    );
    assert!(
        !lower.contains("mailto:"),
        "SECURITY.md must not offer an email address for vulnerability reports"
    );
    if let Some(address) = email_like(&policy) {
        panic!("SECURITY.md carries what looks like an email address: {address}");
    }
}

#[test]
fn issue_templates_exist_for_bugs_and_new_backends_and_ask_for_evidence() {
    let bug = read(".github/ISSUE_TEMPLATE/bug_report.md");
    let backend = read(".github/ISSUE_TEMPLATE/new_backend.md");
    assert_is_template(".github/ISSUE_TEMPLATE/bug_report.md", &bug);
    assert_is_template(".github/ISSUE_TEMPLATE/new_backend.md", &backend);

    assert!(
        bug.contains("shall --version") && bug.contains("--dry-run"),
        "the bug template must ask for the version and the read-only preview"
    );
    assert!(
        bug.contains("SECURITY.md"),
        "the bug template must point a suspected vulnerability away from a public issue"
    );
    assert!(
        backend.contains("adapters/backends.toml"),
        "the backend template must point at the data-defined adapter route first"
    );
    assert!(
        backend.contains("install") && backend.contains("remove") && backend.contains("list"),
        "the backend template must ask for the manager's install, remove and list verbs"
    );

    for (rel, text) in [
        (".github/ISSUE_TEMPLATE/bug_report.md", &bug),
        (".github/ISSUE_TEMPLATE/new_backend.md", &backend),
    ] {
        if let Some(address) = email_like(text) {
            panic!("{rel} carries what looks like an email address: {address}");
        }
    }
}

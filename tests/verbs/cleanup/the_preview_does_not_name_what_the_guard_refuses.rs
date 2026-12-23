use super::*;

fn package(backend: &str, name: &str) -> shall::core::Package {
    shall::core::Package {
        name: name.into(),
        backend: backend.into(),
        version: None,
        properties: Default::default(),
    }
}

/// `purge-undeclared`'s preview printed the whole undeclared crawl under "this will remove",
/// including the packages the guard then refused — `apt:apt`, `dpkg`, `bash` on a stock Debian
/// machine. The list a user reads is the list the guard allows.
#[test]
fn the_preview_does_not_name_what_the_guard_refuses() {
    let undeclared = vec![
        package("apt", "apt"),
        package("apt", "some-leftover"),
        package("apt", "other-leftover"),
    ];
    let report = guard::GuardReport {
        objections: vec![guard::Objection::Protected {
            key: "apt:apt".into(),
            reason: "protected by config rule `apt`".into(),
        }],
        allowed_by_flag: Vec::new(),
    };

    let (allowed, blocked) = split_by_guard(&undeclared, &report);
    let allowed_names: Vec<String> = allowed
        .iter()
        .map(|p| format!("{}:{}", p.backend, p.name))
        .collect();

    assert!(
        !allowed_names.iter().any(|k| k == "apt:apt"),
        "the protected package is listed as something this will remove: {allowed_names:?}"
    );
    assert!(
        allowed_names
            .iter()
            .any(|k| k == "apt:some-leftover"),
        "the control failed: a package the guard allows is not in the removal list: \
         {allowed_names:?}"
    );
    assert_eq!(
        blocked.get("apt:apt").map(String::as_str),
        Some("protected by config rule `apt`"),
        "the refusal's reason is not carried: {blocked:?}"
    );
}

/// A manager that cannot report its OS-essential list refuses those removals too; the preview
/// must not call them removable either.
#[test]
fn a_manager_that_cannot_answer_essentials_blocks_the_preview_too() {
    let undeclared = vec![package("apt", "leftover")];
    let report = guard::GuardReport {
        objections: vec![guard::Objection::UnverifiedEssentials {
            key: "apt:leftover".into(),
            backend: "apt".into(),
        }],
        allowed_by_flag: Vec::new(),
    };

    let (allowed, blocked) = split_by_guard(&undeclared, &report);
    assert!(allowed.is_empty(), "{allowed:?}");
    assert!(blocked.contains_key("apt:leftover"), "{blocked:?}");
}

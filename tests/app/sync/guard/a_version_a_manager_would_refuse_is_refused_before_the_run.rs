use super::*;

/// #273: which versions a manager accepts is the user's to say, per manager, and a version the
/// pattern refuses is refused for that manager only — a pattern for `npm` says nothing about
/// `pip`, and `latest` is no pin at all, so there is nothing to check.
#[test]
fn a_version_a_manager_would_refuse_is_refused_before_the_run() {
    let guard = shall::config::GuardSettings {
        version_patterns: [("npm".to_string(), r"\d+\.\d+\.\d+|next".to_string())].into(),
        ..Default::default()
    };
    let os = inspect_desired(
        &guard,
        &desired(&[
            ("npm", "react", Some("18.2.0")),    // matches -> ok
            ("npm", "vue", Some("next")),        // the tag it names -> ok
            ("npm", "lit", Some("canary")),      // a tag it does not -> refused
            ("npm", "svelte", Some("18.2.0-x")), // a prefix match is no match -> refused
            ("npm", "nuxt", Some("latest")),     // not a pin -> ok
            ("npm", "astro", None),              // no version -> ok
            ("pip", "requests", Some("canary")), // no pattern for pip -> ok
        ]),
    );
    let mut refused: Vec<&str> = os
        .iter()
        .map(|o| match o {
            Objection::VersionRefused { key, .. } => key.as_str(),
            other => panic!("version_patterns raised something else: {other:?}"),
        })
        .collect();
    refused.sort_unstable();
    assert_eq!(refused, ["npm:lit", "npm:svelte"]);
    assert!(
        !guard.is_empty(),
        "a guard with only version_patterns set has an install rule, so the install gate must run"
    );
}

/// A pattern that does not compile is refused when the file is read, naming the manager, rather
/// than refusing every version that manager is ever given.
#[test]
fn a_version_pattern_that_does_not_compile_is_refused_when_the_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.toml");
    std::fs::write(&path, "[guard]\nversion_patterns = { npm = '(' }\n").unwrap();
    let Err(err) = shall::config::Config::from_named_file(&path) else {
        panic!("an unclosed group is not a pattern");
    };
    let err = err.to_string();
    assert!(err.contains("version_patterns.npm"), "{err}");
}

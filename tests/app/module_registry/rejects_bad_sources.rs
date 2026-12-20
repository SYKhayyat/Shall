use super::*;

#[test]
fn rejects_bad_sources() {
    assert!(resolve_module_source("github:acme").is_err());
    assert!(resolve_module_source("ftp://nope").is_err());
    // SEC2: the raw file fetch has no HTTP exception; only HTTPS is accepted.
    assert!(resolve_module_source("http://example.com/module.txt").is_err());
    assert!(resolve_module_source("just-a-name").is_err());
}

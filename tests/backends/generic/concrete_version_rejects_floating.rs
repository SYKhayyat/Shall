use shall::backends::concrete_version;

#[test]
fn concrete_version_rejects_floating() {
    assert!(concrete_version("1.2.3"));
    assert!(!concrete_version("latest"));
    assert!(!concrete_version("*"));
    assert!(!concrete_version(""));
}

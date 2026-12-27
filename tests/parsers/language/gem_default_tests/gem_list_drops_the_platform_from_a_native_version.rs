use super::*;

/// A native gem prints its platform beside the version — `1.18.10 x86_64-linux`. The platform
/// is not part of the version, and keeping it made every `@version=` pin mismatch.
#[test]
fn gem_list_drops_the_platform_from_a_native_version() {
    let out = "\
*** LOCAL GEMS ***

bigdecimal (3.1.7)
psych (5.1.2 x86_64-linux)
ffi (1.17.0 java)
nokogiri (1.16.5 x86_64-linux, 1.15.0)
";
    let p = parse_installed("gem", out).expect("this fixture parses");
    assert_eq!(p.len(), 4);
    assert_eq!(p[0].version.as_deref(), Some("3.1.7"));
    assert_eq!(p[1].version.as_deref(), Some("5.1.2"));
    assert_eq!(p[2].version.as_deref(), Some("1.17.0"));
    assert_eq!(p[3].version.as_deref(), Some("1.16.5"));
}

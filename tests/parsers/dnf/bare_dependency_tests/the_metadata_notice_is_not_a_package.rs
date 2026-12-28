use super::*;

#[test]
fn the_metadata_notice_is_not_a_package() {
    // dnf repoquery without -q prints this line to stdout before any name.
    let out = "\
Last metadata expiration check: 0:00:01 ago on Tue 17 Feb 2026 10:00:00 AM UTC.
glibc
libz.so.1()(64bit)
oniguruma
";
    assert_eq!(
        parse_bare_dependency_names(out),
        vec!["glibc", "libz.so.1()(64bit)", "oniguruma"],
        "a metadata notice is not a dependency name"
    );
}

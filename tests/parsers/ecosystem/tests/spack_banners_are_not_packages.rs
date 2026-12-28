use super::*;

/// `spack list <query>` and `spack find --format "{name} {version}"` both print Spack's
/// `==> N packages` banner, and `find` groups rows under a `-- <arch> / <compiler> ---` banner.
/// Neither banner is a package.
#[test]
fn spack_banners_are_not_packages() {
    let listed = "==> 2 packages\nripgrep\nfd\n";
    assert_eq!(
        names_only(listed, "spack")
            .expect("this fixture parses")
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        vec!["ripgrep", "fd"],
        "a spack banner line became a package"
    );

    let found = "\
==> 10 installed packages
-- linux-ubuntu22.04-x86_64 / gcc@11.4.0 -----------------------
ripgrep 14.1.0
fd 10.2.0
";
    let pkgs = ws_name_version(found, "spack").expect("this fixture parses");
    assert_eq!(
        pkgs.iter()
            .map(|p| (p.name.as_str(), p.version.as_deref()))
            .collect::<Vec<_>>(),
        vec![("ripgrep", Some("14.1.0")), ("fd", Some("10.2.0"))],
        "a spack banner line became a package"
    );
}

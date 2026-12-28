use super::*;

/// dnf5 prints `name arch version repo size` in separate columns. The version is the third
/// field, and a name with a dot (`python3.12`) keeps its name instead of taking `x86_64` as
/// its available version.
#[test]
fn dnf5_separate_arch_column_is_not_the_version() {
    let out = "\
Name                        Arch   Version             Repository      Size
bash                        x86_64 5.2.37-1.fc41       updates      1.6 MiB
python3.12                  x86_64 3.12.5-1.fc41       updates      1.2 MiB
tzdata                      noarch 2025a-1.fc41        updates      480 KiB
";
    let pkgs = parse_dnf_outdated(out);
    assert_eq!(
        pkgs.iter()
            .map(|p| (p.name.as_str(), p.version.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            ("bash", Some("5.2.37-1.fc41")),
            ("python3.12", Some("3.12.5-1.fc41")),
            ("tzdata", Some("2025a-1.fc41")),
        ],
        "the architecture column was taken for a version, or the row was dropped"
    );
}

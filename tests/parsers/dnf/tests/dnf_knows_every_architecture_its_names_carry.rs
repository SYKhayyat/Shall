use super::*;

/// `dnf search` rows `name.arch : summary`, and `dnf check-update` rows `name.arch version
/// repo`. The arch list was missing riscv64, armhfp, loongarch64, ppc64, i586, armv6hl,
/// armv7hnl, s390, sparc64 and mips64el, so on those architectures the suffix stayed in the
/// name and matched no installed declaration.
#[test]
fn dnf_strips_the_architectures_every_rpm_release_spells() {
    let arches = [
        "riscv64",
        "armhfp",
        "loongarch64",
        "ppc64",
        "i586",
        "armv6hl",
        "armv7hnl",
        "s390",
        "sparc64",
        "mips64el",
    ];
    let input: String = arches
        .iter()
        .map(|arch| format!("gcc.{arch} : GNU Compiler Collection\n"))
        .collect();
    let res = parse_dnf_search(&input);
    assert_eq!(res.len(), arches.len());
    assert!(
        res.iter().all(|p| p.name == "gcc"),
        "an architecture leaked into a name: {res:?}"
    );

    for arch in arches {
        let out = format!("gcc.{arch} 14.1.1-1.fc44 updates\n");
        assert_eq!(
            parse_dnf_outdated(&out)[0].name,
            "gcc",
            "`dnf check-update` kept the arch `{arch}` in the name"
        );
    }
}

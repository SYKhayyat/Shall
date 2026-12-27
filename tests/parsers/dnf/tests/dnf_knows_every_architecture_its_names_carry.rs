use super::*;

/// `dnf search` rows `name.arch : summary`, and `dnf check-update` rows `name.arch version
/// repo`. The arch list was missing riscv64, armhfp, loongarch64, ppc64 and i586, so on those
/// architectures the suffix stayed in the name and matched no installed declaration.
#[test]
fn dnf_strips_the_architectures_every_rpm_release_spells() {
    let input = "\
gcc.riscv64 : GNU Compiler Collection\n\
gcc.armhfp : GNU Compiler Collection\n\
gcc.loongarch64 : GNU Compiler Collection\n\
gcc.ppc64 : GNU Compiler Collection\n\
gcc.i586 : GNU Compiler Collection\n";
    let res = parse_dnf_search(input);
    assert_eq!(res.len(), 5);
    assert!(
        res.iter().all(|p| p.name == "gcc"),
        "an architecture leaked into a name: {res:?}"
    );

    let out = "gcc.riscv64 14.1.1-1.fc44 updates\n";
    assert_eq!(parse_dnf_outdated(out)[0].name, "gcc");
}

use super::*;

fn localized_table() -> String {
    let row = |name: &str, id: &str, ver: &str, avail: &str, src: &str| {
        format!("{:<24}{:<40}{:<14}{:<14}{}", name, id, ver, avail, src)
    };
    [
        // A French winget: neither "Name" nor "Available" is present, but the dashed rule
        // under the header and the column order are the same in every locale.
        row("Nom", "Id", "Version", "Disponible", "Source"),
        "-----------------------------------------------------------------------------------------------"
            .to_string(),
        row(
            "7-Zip 25.01 (x64)",
            "7zip.7zip",
            "25.01",
            "26.02",
            "winget",
        ),
    ]
    .join("\n")
}

#[test]
fn winget_localized_header_is_found_by_its_rule() {
    let out = localized_table();
    let pkgs = parse_installed("winget", &out).expect("a localized table parses");
    assert_eq!(pkgs.len(), 1);
    assert_eq!(pkgs[0].name, "7zip.7zip");
    assert_eq!(pkgs[0].version.as_deref(), Some("25.01"));

    let outdated = parse_winget_outdated(&out);
    assert_eq!(outdated.len(), 1);
    assert_eq!(outdated[0].name, "7zip.7zip");
    assert_eq!(outdated[0].version.as_deref(), Some("26.02"));
}

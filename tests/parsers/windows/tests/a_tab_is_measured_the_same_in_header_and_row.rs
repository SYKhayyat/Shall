use super::*;

/// A tab is one cell wide wherever it appears — in the header geometry and in the row being
/// sliced. The two functions disagreed (`header_cell_starts` counted a tab as one cell,
/// `char_cells` as zero), so a tab in a data row slid every later column one cell left and the
/// wrong value was read out of the table.
#[test]
fn a_tab_is_measured_the_same_in_the_header_and_in_the_row() {
    let header = format!(
        "{:<8}{:<12}{:<12}{:<12}{}",
        "Nom", "Id", "Version", "Disponible", "Source"
    );
    // The padding between Id and Version is a tab and two spaces: three cells in the
    // header's arithmetic (tab = 1), so the row only lands on the columns when the slicing
    // agrees.
    let out = [
        header,
        "---------------------------------------------".to_string(),
        "7zip    7zip.7zip\t  25.01       26.02       winget".to_string(),
    ]
    .join("\n");

    let pkgs = parse_installed("winget", &out).expect("a localized table parses");
    assert_eq!(pkgs.len(), 1, "the row was mis-sliced: {pkgs:?}");
    assert_eq!(pkgs[0].name, "7zip.7zip");
    assert_eq!(pkgs[0].version.as_deref(), Some("25.01"));

    let outdated = parse_winget_outdated(&out);
    assert_eq!(outdated.len(), 1);
    assert_eq!(outdated[0].name, "7zip.7zip");
    assert_eq!(outdated[0].version.as_deref(), Some("26.02"));
}

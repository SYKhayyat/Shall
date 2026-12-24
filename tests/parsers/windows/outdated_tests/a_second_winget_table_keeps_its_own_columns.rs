use super::*;

fn row(name: &str, id: &str, version: &str, available: &str, source: &str) -> String {
    format!(
        "{:<28}{:<28}{:<10}{:<10}{}",
        name, id, version, available, source
    )
}

/// The `Version`/`Available` columns are ten cells wide because their headers are nine — a
/// narrower width lets the header overflow into the next column, which is not a table winget
/// (or `format!`) ever draws.
fn narrow_row(name: &str, id: &str, version: &str, available: &str, source: &str) -> String {
    format!(
        "{:<20}{:<34}{:<10}{:<10}{}",
        name, id, version, available, source
    )
}

/// winget prints a second `Name Id Version Available Source` table for packages that require
/// explicit targeting. Its column widths differ from the first table's, and the reader used the
/// first header's offsets for every line after it — slicing the second table's rows into
/// fragments and emitting its header as a package named `Id` at `Available`.
#[test]
fn a_second_winget_table_keeps_its_own_columns() {
    let sep = "-".repeat(90);
    let out = [
        row("Name", "Id", "Version", "Available", "Source"),
        sep.clone(),
        row("7-Zip 25.01 (x64)", "7zip.7zip", "25.01", "26.02", "winget"),
        "2 upgrades available.".to_string(),
        String::new(),
        "The following packages have an upgrade available, but require explicit targeting for upgrade:".to_string(),
        narrow_row("Name", "Id", "Version", "Available", "Source"),
        sep,
        narrow_row("Mozilla Firefox", "Mozilla.Firefox", "133.0", "134.0", "winget"),
    ]
    .join("\n");

    let parsed = parse_winget_outdated(&out);
    let names: Vec<&str> = parsed.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["7zip.7zip", "Mozilla.Firefox"],
        "the second table's rows are read at its own header's offsets, and no header or \
         summary line becomes a package"
    );
    assert_eq!(parsed[0].version.as_deref(), Some("26.02"));
    assert_eq!(parsed[1].version.as_deref(), Some("134.0"));
}

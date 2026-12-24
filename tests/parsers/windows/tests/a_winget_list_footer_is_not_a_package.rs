use super::*;

#[test]
fn a_winget_list_footer_is_not_a_package() {
    let with_footer = format!(
        "{}\n2 upgrades available.\n",
        winget_list_fixture().trim_end()
    );
    let res = parse_installed("winget", &with_footer).expect("the listing parses");
    assert_eq!(
        res.len(),
        8,
        "the summary footer became a package: {:?}",
        res.iter().map(|p| p.name.as_str()).collect::<Vec<_>>()
    );
    assert!(
        !res.iter().any(|p| p.name.contains("upgrades available")),
        "the summary footer became a package: {:?}",
        res.iter().map(|p| p.name.as_str()).collect::<Vec<_>>()
    );
}

use super::*;

/// The .NET CLI localizes its column labels, so the header cannot be found by the English word
/// `Package`. The label row above the dashed rule is the anchor, in any language.
#[test]
fn a_localized_header_is_still_a_table() {
    for (label, header) in [
        ("French", "ID du package  Version      Commandes\n"),
        ("German", "Paket-ID       Version      Befehle\n"),
    ] {
        let input = format!(
            "{header}--------------------------------------\ndotnetsay       2.1.4        dotnetsay\npowershell      7.4.0        pwsh\n"
        );
        let res = parse_dotnet_list(&input)
            .unwrap_or_else(|e| panic!("{label} header must parse like English: {e}"));
        assert_eq!(res.len(), 2, "{label}");
        assert_eq!(res[0].name, "dotnetsay");
        assert_eq!(res[0].version.as_deref(), Some("2.1.4"));
        assert_eq!(res[1].name, "powershell");
    }
}

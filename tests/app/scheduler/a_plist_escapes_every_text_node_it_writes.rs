use super::*;

/// Text in a plist is not markup: an unescaped `&` or `<` makes launchd reject the whole job,
/// and one in a path or label is the same defect as one in a command word.
#[test]
fn every_text_node_of_the_plist_is_escaped() {
    let config = ScheduleConfig {
        name: "R&D<x>".into(),
        ..cfg("@daily")
    };
    let plist = MacLaunchdProvisioner.plist(&config, Path::new("/usr/local/r&d/shall"), &here());

    assert!(
        plist.contains("<string>com.shall.R&amp;D&lt;x&gt;</string>"),
        "the label is not escaped:\n{plist}"
    );
    assert!(
        plist.contains("<string>/usr/local/r&amp;d/shall</string>"),
        "the binary path is not escaped:\n{plist}"
    );
    for (i, _) in plist.match_indices('&') {
        let rest = &plist[i..];
        assert!(
            rest.starts_with("&amp;") || rest.starts_with("&lt;") || rest.starts_with("&gt;"),
            "a bare `&` reached the plist at byte {i}:\n{plist}"
        );
    }
}

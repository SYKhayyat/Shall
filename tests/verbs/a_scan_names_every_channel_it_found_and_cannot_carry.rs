use shall::app::adopt::{Discovery, SettingLine};
use shall::app::dotfiles::ManagedLink;
use std::path::PathBuf;

/// `export --from-scan` carried only the package channel and called the answer complete. A scan
/// that found a link or a setting and no package was told "the scan found nothing `shall adopt`
/// would claim" — false — and one with a package dropped the other channels in silence. Each
/// channel `adopt` would write is a named hole.
#[test]
fn a_scan_names_every_channel_it_found_and_cannot_carry() {
    let discovery = Discovery {
        links: vec![ManagedLink {
            source: PathBuf::from("/home/u/dotfiles/vimrc"),
            target: PathBuf::from("/home/u/.vimrc"),
        }],
        settings: vec![SettingLine {
            schema: "org.gnome.desktop.interface".to_string(),
            key: "color-scheme".to_string(),
            value: "prefer-dark".to_string(),
        }],
        ..Default::default()
    };

    assert!(
        !discovery.nothing_to_write(),
        "a found link or setting is something adopt would claim"
    );
    let omitted = shall::verbs::inventory::scan_omissions(&discovery);
    assert_eq!(
        omitted.len(),
        2,
        "every non-package channel the scan found is a named hole: {omitted:?}"
    );
    assert!(
        omitted.iter().any(|o| o.line.starts_with("link:")),
        "the link channel was dropped in silence: {omitted:?}"
    );
    assert!(
        omitted
            .iter()
            .any(|o| o.line == "setting:org.gnome.desktop.interface/color-scheme"),
        "the setting channel was dropped in silence: {omitted:?}"
    );
}

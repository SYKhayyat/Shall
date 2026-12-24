use shall::config::grammar::{Options, Origin, Statement};
use shall::model::resolve::DesiredState;

fn declared(statement: Statement, line: usize) -> (Statement, Origin) {
    (statement, Origin::new("modules/tools.txt", line))
}

/// II.94: an export that exits 0 has covered everything. These three kinds landed in
/// `state.extras` and then hit the catch-all `continue` of `unrepresentable`, so the script
/// exited 0 claiming completeness while dropping them. Each must be a named hole.
#[test]
fn an_export_names_the_firewall_dir_and_clone_lines_it_cannot_carry() {
    let mut clone_options = Options::default();
    clone_options.set("dir", "~/.oh-my-zsh");
    let state = DesiredState {
        extras: vec![
            declared(
                Statement::Firewall("22/tcp".to_string(), Options::default()),
                2,
            ),
            declared(
                Statement::Dir("/srv/state".to_string(), Options::default()),
                3,
            ),
            declared(
                Statement::Clone("github:owner/repo".to_string(), clone_options),
                4,
            ),
        ],
        ..Default::default()
    };

    let omitted = shall::verbs::inventory::unrepresentable(&state);
    assert_eq!(
        omitted.len(),
        3,
        "every kind that cannot become a command is a named hole: {omitted:?}"
    );
    for (line, key) in [
        (2, "firewall:22/tcp"),
        (3, "dir:/srv/state"),
        (4, "clone:github:owner/repo@dir=~/.oh-my-zsh"),
    ] {
        assert!(
            omitted
                .iter()
                .any(|o| o.line == format!("modules/tools.txt:{line} {key}")),
            "the hole for `{key}` is missing or unnamed: {omitted:?}"
        );
    }
}

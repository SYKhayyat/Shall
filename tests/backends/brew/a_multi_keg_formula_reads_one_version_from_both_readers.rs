use super::*;
use shall::core::executor::DryRunOutput;

fn stdout(text: &str) -> Result<shall::core::executor::StdOutput> {
    Ok(DryRunOutput {
        stdout: text.as_bytes().to_vec(),
        stderr: vec![],
    }
    .into())
}

/// A formula with two installed kegs is listed `python@3.12 3.12.4 3.12.3`, and the JSON
/// `installed` array carries the kegs in the same oldest-first order. `info` reads the last
/// keg; the listing read the first token, so the two readers disagreed about the same
/// machine and a pin could match one and miss the other.
#[tokio::test]
async fn a_multi_keg_formula_reads_one_version_from_both_readers() {
    let (mock, core) = mocked();
    mock.set_response(
        "brew list --versions",
        stdout("python@3.12 3.12.4 3.12.3\n"),
    );
    mock.set_response("brew list --versions --cask", stdout(""));
    mock.set_response(
        "brew info --json=v1 -- python@3.12",
        stdout(
            r#"[{"name":"python@3.12","versions":{"stable":"3.12.4"},"cellar":"/opt/homebrew/Cellar","installed":[{"version":"3.12.4","prefix":"/opt/homebrew/Cellar/python@3.12/3.12.4"},{"version":"3.12.3","prefix":"/opt/homebrew/Cellar/python@3.12/3.12.3"}]}]"#,
        ),
    );

    let query = BrewQueryable { core };
    let listed = query
        .fetch_installed()
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.name == "python@3.12")
        .expect("the formula is listed");
    let reported = query
        .info("python@3.12")
        .await
        .unwrap()
        .expect("the formula is installed");

    assert_eq!(
        listed.version, reported.version,
        "the installed listing and `info` must read the same keg of the same formula"
    );
    assert_eq!(listed.version.as_deref(), Some("3.12.3"));
}

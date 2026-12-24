use super::*;
use shall::core::Searchable;

/// zypper answers an up-to-date machine with two preamble lines and `No updates found.`.
/// That is the manager saying "nothing is outdated", not three lines of a table its reader
/// could not understand.
#[tokio::test]
async fn a_zypper_that_says_no_updates_is_nothing_outdated_not_a_failure() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "zypper --non-interactive list-updates",
        Ok(DryRunOutput {
            stdout:
                b"Loading repository data...\nReading installed packages...\n\nNo updates found.\n"
                    .to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let mut core = apt_like_core(mock.clone(), vfs);
    core.config.binary = Some("zypper".into());
    core.config.outdated = Some(OutdatedProbe {
        binary: None,
        args: vec!["--non-interactive".into(), "list-updates".into()],
        parse: std::sync::Arc::new(shall::parsers::dnf::parse_zypper_outdated),
        silence_is_none: false,
    });
    let s = GenericSearchable {
        core: Arc::new(core),
    };

    let out = s
        .outdated_all()
        .await
        .expect("an up-to-date zypper is an answer, not a format change")
        .expect("the row declares an outdated verb");
    assert!(out.is_empty(), "{out:?}");
}

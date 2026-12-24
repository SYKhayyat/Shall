use super::*;
use shall::core::Searchable;

/// The localized-sentence exception must not turn an unreadable table into "nothing outdated":
/// a substantial answer of table-shaped lines its reader recognised nothing in is still refused.
#[tokio::test]
async fn an_unreadable_outdated_answer_is_still_refused() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "zypper --non-interactive list-updates",
        Ok(DryRunOutput {
            stdout: b"aaa bbb\nccc ddd\neee fff\n".to_vec(),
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

    assert!(
        s.outdated_all().await.is_err(),
        "an unreadable table was believed as nothing outdated"
    );
}

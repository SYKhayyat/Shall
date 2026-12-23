use super::*;
use shall::core::Searchable;

/// apt lists installed packages through `dpkg-query` and dnf through `rpm`; neither program
/// knows the manager's outdated verb. The probe must ask the manager itself.
#[tokio::test]
async fn outdated_verb_runs_the_manager_not_the_lister() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "apt list --upgradable",
        Ok(DryRunOutput {
            stdout: b"Listing...\njq/noble-updates 1.7.1-3 amd64 [upgradable from: 1.6]\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let mut core = apt_like_core(mock.clone(), vfs);
    core.config.list_binary = Some("dpkg-query".into());
    core.config.outdated = Some(OutdatedProbe {
        binary: None,
        args: vec!["list".into(), "--upgradable".into()],
        parse: std::sync::Arc::new(shall::parsers::apt::parse_apt_outdated),
        silence_is_none: false,
    });
    let s = GenericSearchable {
        core: Arc::new(core),
    };
    let out = s
        .outdated_all()
        .await
        .expect("the manager answered")
        .expect("the row declares an outdated verb");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].name, "jq");
    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == "apt list --upgradable"),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.starts_with("dpkg-query")),
        "the listing binary cannot answer what is outdated: {calls:?}"
    );
}

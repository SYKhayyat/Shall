use super::*;
use shall::core::Searchable;

/// A non-English zypper on an up-to-date machine prints its two preamble lines and a localized
/// sentence. Every one of those is prose, not table data, and must read as nothing outdated
/// rather than as an answer its reader did not understand.
#[tokio::test]
async fn a_localised_zypper_that_says_no_updates_is_nothing_outdated() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "zypper --non-interactive list-updates",
        Ok(DryRunOutput {
            stdout: "Chargement des données du dépôt...\nLecture des paquets installés...\n\n\
                     Aucune mise à jour trouvée.\n"
                .as_bytes()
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
        .expect("a localized up-to-date zypper is an answer, not a format change")
        .expect("the row declares an outdated verb");
    assert!(out.is_empty(), "{out:?}");
}

use super::*;

/// dpkg reports a package's bare name and its provides; a declaration may name the package
/// with an architecture (`libc6:i386`) or name a virtual package (`libc-dev`) that an
/// installed package provides. Both are installed, not drift.
#[tokio::test]
async fn a_declared_architecture_or_virtual_name_matches_its_install_provider() {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "dpkg-query -W -f=${db:Status-Status} ${Package} ${Version} ${Provides}\\n",
        Ok(DryRunOutput {
            stdout: b"installed libc6 2.39\ninstalled libc6-dev 2.39 libc-dev, linux-libc-dev\n"
                .to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let mut core = apt_like_core(mock, vfs);
    core.config.list_binary = Some("dpkg-query".into());
    core.config.list_args = vec![
        "-W".into(),
        "-f=${db:Status-Status} ${Package} ${Version} ${Provides}\\n".into(),
    ];
    core.parser = Arc::new(shall::parsers::apt::AptParser);
    let q = GenericQueryable {
        core: Arc::new(core),
    };
    assert!(
        q.info("libc6:i386").await.unwrap().is_some(),
        "a declared architecture qualifier matches the package dpkg lists bare"
    );
    assert!(
        q.info("libc-dev").await.unwrap().is_some(),
        "a declared virtual package matches the installed package that provides it"
    );
    assert!(
        q.info("not-installed").await.unwrap().is_none(),
        "an unrelated name is still absent"
    );
}

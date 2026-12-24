use super::*;

fn apt_queryable(listing: &'static str) -> GenericQueryable {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        "dpkg-query -W -f=${db:Status-Status} ${Package} ${Architecture} ${Version} ${Provides}\\n",
        Ok(DryRunOutput {
            stdout: listing.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let mut core = apt_like_core(mock, vfs);
    core.config.list_binary = Some("dpkg-query".into());
    core.config.list_args = vec![
        "-W".into(),
        "-f=${db:Status-Status} ${Package} ${Architecture} ${Version} ${Provides}\\n".into(),
    ];
    core.parser = Arc::new(shall::parsers::apt::AptParser);
    GenericQueryable {
        core: Arc::new(core),
    }
}

/// An architecture-qualified declaration is satisfied only by a package of that architecture:
/// dpkg listing libc6 once as amd64 does not make `libc6:i386` installed.
#[tokio::test]
async fn a_declared_architecture_is_not_satisfied_by_another_architecture() {
    let q = apt_queryable("installed libc6 amd64 2.39\ninstalled tzdata all 2024a\n");
    assert!(
        q.info("libc6:i386").await.unwrap().is_none(),
        "a package of another architecture must not satisfy `libc6:i386`"
    );
    assert!(
        q.info("libc6:amd64").await.unwrap().is_some(),
        "the native architecture is still the package dpkg lists"
    );
    assert!(
        q.info("libc6").await.unwrap().is_some(),
        "a bare name keeps matching the bare package name"
    );
    assert!(
        q.info("tzdata:arm64").await.unwrap().is_some(),
        "an `all` package satisfies any declared architecture"
    );
}

/// A row of the declared architecture matches, and a virtual name a package provides still
/// counts as installed.
#[tokio::test]
async fn a_declared_architecture_and_virtual_name_match_their_provider() {
    let q = apt_queryable(
        "installed libc6 amd64 2.39\ninstalled libc6 i386 2.39\n\
         installed libc6-dev amd64 2.39 libc-dev, linux-libc-dev\n",
    );
    assert!(
        q.info("libc6:i386").await.unwrap().is_some(),
        "the declared architecture is installed"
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

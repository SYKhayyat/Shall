use super::*;

/// The guard an exported script carries has to ask the question `satisfies_declared` asks: a
/// declared `name:arch` is met by that architecture or by `all`, and a declared virtual name is
/// met by the package that provides it. The apt listing prints the architecture and the
/// provided names, so the filter has to hand the guard the alias spellings as well as the bare
/// name — otherwise the guard never matches and the removal it wraps never runs.
fn apt_installable() -> GenericInstallable {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let mut core = apt_like_core(mock, vfs);
    core.config.install_args = vec!["install".into(), "-y".into()];
    core.config.remove_args = vec!["remove".into(), "-y".into()];
    core.config.list_binary = Some("dpkg-query".into());
    core.config.list_args = vec![
        "-W".into(),
        "-f=${db:Status-Status} ${Package} ${Architecture} ${Version} ${Provides}\\n".into(),
    ];
    core.parser = Arc::new(shall::parsers::apt::AptParser);
    GenericInstallable {
        core: Arc::new(core),
    }
}

fn spec(name: &str) -> Vec<PackageSpec> {
    vec![PackageSpec {
        name: name.to_string(),
        backend: "apt".into(),
        ..Default::default()
    }]
}

/// A declared architecture brings the `all`-architecture spelling with it, because dpkg lists
/// an architecture-independent package under `all` and that package satisfies the declaration.
#[test]
fn a_declared_architecture_brings_the_all_architecture_alias_into_the_guard() {
    let apt = apt_installable();
    let cmd = &apt.planned_installs(&spec("libc6:i386")).unwrap()[0];
    let guard = cmd.guard.as_ref().expect("an install carries a guard");
    let script = guard.args.join(" ");
    assert!(
        script.contains("libc6:i386"),
        "the declared name is not in the guard: {script}"
    );
    assert!(
        script.contains("libc6:all"),
        "a `tzdata:amd64`-shaped declaration would not be met by an `all` package: {script}"
    );
}

/// The apt filter reads the architecture column and the `${Provides}` field beside the name.
#[test]
fn the_apt_guard_filter_emits_the_architecture_and_the_provided_names() {
    let filter = shall::parsers::installed_names::filter("apt", "apt").expect("apt has a filter");
    assert!(
        filter.contains("\":\" $3"),
        "the filter prints no `name:arch`: {filter}"
    );
    assert!(
        filter.contains("i = 5"),
        "the filter never reaches the `${{Provides}}` field: {filter}"
    );
}

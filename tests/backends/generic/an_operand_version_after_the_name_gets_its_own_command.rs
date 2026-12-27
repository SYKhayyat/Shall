use super::*;

/// A manager whose version sits after the name as its own token takes one package per command.
///
/// `luarocks install say 1.4.1 luafilesystem` reads `luafilesystem` where luarocks expects a
/// version, and `asdf install nodejs latest python latest` is rejected outright — so two
/// declarations of one such manager cannot share an argv.
fn after_pin_installable(name: &str, pin: VersionPin, install_args: &[&str]) -> GenericInstallable {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(true, false, mock, vfs, Arc::new(DashMap::new()));
    let mut core = apt_like_core_named(name, exec);
    core.config.install_args = install_args.iter().map(|s| s.to_string()).collect();
    core.config.version_pin = Some(pin);
    GenericInstallable {
        core: Arc::new(core),
    }
}

fn spec(backend: &str, name: &str, version: Option<&str>) -> PackageSpec {
    PackageSpec {
        name: name.into(),
        backend: backend.into(),
        options: version
            .map(|v| ("version".to_string(), v.to_string()))
            .into_iter()
            .collect(),
        ..Default::default()
    }
}

fn argvs(commands: &[PlannedInstall]) -> Vec<Vec<String>> {
    commands.iter().map(|c| c.args.clone()).collect()
}

#[test]
fn an_operand_version_after_the_name_gets_its_own_command() {
    let luarocks = after_pin_installable(
        "luarocks",
        VersionPin::after(vec!["{version}".into()]),
        &["install"],
    );
    let commands = luarocks
        .planned_installs(&[
            spec("luarocks", "say", Some("1.4.1")),
            spec("luarocks", "luafilesystem", None),
        ])
        .expect("luarocks pins a version");
    assert_eq!(
        argvs(&commands),
        vec![
            vec![
                "install".to_string(),
                "--".into(),
                "say".into(),
                "1.4.1".into()
            ],
            vec!["install".to_string(), "--".into(), "luafilesystem".into()],
        ],
        "each spec is its own command, version beside its own name"
    );
}

#[test]
fn a_fallback_version_after_the_name_also_gets_its_own_command() {
    // asdf refuses to install without a version, so every declaration is `After` — including
    // two unversioned ones, which must not become `asdf install nodejs latest python latest`.
    let asdf = after_pin_installable(
        "asdf",
        VersionPin::after_required(vec!["{version}".into()], "latest"),
        &["install"],
    );
    let commands = asdf
        .planned_installs(&[spec("asdf", "nodejs", None), spec("asdf", "python", None)])
        .expect("asdf pins a version");
    assert_eq!(
        argvs(&commands),
        vec![
            vec!["install".to_string(), "nodejs".into(), "latest".into()],
            vec!["install".to_string(), "python".into(), "latest".into()],
        ]
    );
}

#[test]
fn an_inline_version_inside_the_operand_still_batches() {
    let pip = after_pin_installable(
        "pip",
        VersionPin::Inline("{name}=={version}".into()),
        &["install"],
    );
    let commands = pip
        .planned_installs(&[
            spec("pip", "requests", Some("2.31.0")),
            spec("pip", "urllib3", Some("2.2.1")),
        ])
        .expect("pip pins a version");
    assert_eq!(
        argvs(&commands),
        vec![vec![
            "install".to_string(),
            "--".into(),
            "requests==2.31.0".into(),
            "urllib3==2.2.1".into(),
        ]]
    );
}

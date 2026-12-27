//! **A declaration names a package, not a spelling.** Two spellings of one installed package
//! are still one package: a client of a shared database (`yay:my-aur` on the pacman database)
//! and a normalized name (`pip:Flask-Login` against `pip:Flask_Login`, PEP 503). The
//! declared-elsewhere check used an exact `backend:name` map lookup, so the other spelling missed
//! it and `adopt` wrote a second line for a package the machine holds once — after which deleting
//! the hand-written line uninstalled nothing.

use super::*;

use crate::mock_providers::TestKernel;

/// One mock for both halves: the registry's listings and the adopter's own probes.
fn mock_exec() -> (Arc<MockExecutor>, CommandExecutor) {
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    (mock, exec)
}

fn pip_registry(exec: &CommandExecutor) -> Arc<BackendRegistry> {
    let config = ManagerConfig {
        binary: Some("pip3".into()),
        list_args: vec!["freeze".into()],
        manual: ManualListing::Command {
            binary: Some("pip3".into()),
            args: vec!["freeze".into()],
            format: ManualFormat::BareNames,
        },
        ..shall::backends::registry::base_config("pip")
    };
    let core = Arc::new(GenericBackendCore {
        name: "pip".into(),
        executor: exec.clone(),
        config,
        parser: Arc::new(shall::parsers::LambdaParser::new(
            |out: &str| shall::parsers::parse_bare_names(out, "pip"),
            |_q: &str| Vec::new(),
        )),
    });
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_queryable(Arc::new(GenericQueryable { core }))
            .build(),
    ));
    Arc::new(reg)
}

/// `pip:Flask_Login` and a listing's `Flask-Login` are one package under PEP 503.
#[tokio::test]
async fn a_normalized_pip_spelling_is_already_declared() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path().to_path_buf();
    std::fs::write(root.join("modules/tools.txt"), "pip:Flask_Login\n").expect("a module");
    std::fs::write(root.join("profiles/Main"), "use tools\n").expect("a profile");
    std::fs::write(root.join("priority"), "apt\nbrew\ncargo\npip\n").expect("a priority list");
    let mut config = (*kernel.app.config).clone();
    config.guard.protected_packages.clear();

    let (mock, exec) = mock_exec();
    mock.set_command_exists("pip3", true);
    mock.set_response(
        "pip3 freeze",
        Ok(DryRunOutput {
            stdout: b"Flask-Login==3.0.3\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let reg = pip_registry(&exec);
    let adopter = Adopter::new(
        over(reg),
        Arc::new(Mutex::new(StateRegistry::default())),
        &config,
        exec,
    )
    .at_home(&root);

    let found = adopter.discover().await.expect("the crawl");

    assert!(
        !found.adopt.iter().any(|p| p.name == "Flask-Login"),
        "the installed `Flask-Login` is declared as `pip:Flask_Login` and must not be adopted \
         again as a second line: {:?}",
        found.adopt
    );
    let skip = found
        .skipped
        .iter()
        .find(|s| s.package.name == "Flask-Login")
        .unwrap_or_else(|| panic!("the finding is reported as already declared: {found:?}"));
    assert!(skip.declared_package, "it is the package crawl's own skip");
    assert!(
        skip.reason
            .starts_with(shall::app::adopt::ALREADY_DECLARED_ELSEWHERE),
        "the reason names the file declaring it: {}",
        skip.reason
    );
}

/// A package declared under pacman's own name is the same installed package an AUR helper
/// reports: pacman stands aside for a foreign package the helper can reinstall, and the helper's
/// row must not become a second declaration beside the hand-written `pacman:` line.
#[tokio::test]
async fn a_client_row_is_already_declared_when_the_owner_line_names_it() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path().to_path_buf();
    std::fs::write(root.join("modules/tools.txt"), "pacman:my-aur\n").expect("a module");
    std::fs::write(root.join("profiles/Main"), "use tools\n").expect("a profile");
    std::fs::write(root.join("priority"), "apt\nbrew\ncargo\npacman\nyay\n")
        .expect("a priority list");
    let mut config = (*kernel.app.config).clone();
    config.guard.protected_packages.clear();

    let (mock, exec) = mock_exec();
    mock.set_command_exists("pacman", true);
    mock.set_command_exists("yay", true);
    mock.set_response(
        "pacman -Qmq",
        Ok(DryRunOutput {
            stdout: b"my-aur\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    for name in ["pacman", "yay"] {
        mock.set_response(
            &format!("{name} -Qe"),
            Ok(DryRunOutput {
                stdout: b"bash 5.2.037-1\nmy-aur 1.0.0-1\n".to_vec(),
                stderr: vec![],
            }
            .into()),
        );
    }
    let mut reg = BackendRegistry::new();
    shall::backends::registry::system::register_pacman(&mut reg, &exec);
    shall::backends::registry::system::register_yay(&mut reg, &exec);
    let adopter = Adopter::new(
        over(Arc::new(reg)),
        Arc::new(Mutex::new(StateRegistry::default())),
        &config,
        exec,
    )
    .at_home(&root);

    let found = adopter.discover().await.expect("the crawl");

    assert!(
        !found.adopt.iter().any(|p| p.name == "my-aur"),
        "`pacman:my-aur` is declared by hand and the helper's row is the same installed \
         package: {:?}",
        found.adopt
    );
    let skip = found
        .skipped
        .iter()
        .find(|s| s.package.name == "my-aur")
        .unwrap_or_else(|| panic!("the finding is reported as already declared: {found:?}"));
    assert!(skip.declared_package, "it is the package crawl's own skip");
}

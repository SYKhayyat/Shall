//! **Two rebuild shapes, named by the user rather than guessed** (`#299`, owner ruling
//! 2026-12-10).
//!
//! `nixos:` used to assume every NixOS machine is built from `configuration.nix` at a fixed name,
//! and pass `-I nixos-config=<that file>`. A flake is `nixos-rebuild switch --flake <dir>#<host>`
//! and often has no `configuration.nix` at all, so on this machine — a flake whose
//! `/etc/nixos/configuration.nix` is a dangling symlink — `nixos:` refused before it could even
//! say which line to paste. Measured 2026-12-09: `shall apply nixos:hello` answered *"is not there
//! to import shall-packages.nix from"* and nothing else.
//!
//! The two settings are what make both layouts reachable without Shall parsing a Nix expression
//! to find an `imports` list: `[nixos] import_into` names the file, `[nixos] flake` names the host.

use super::*;

use shall::config::declaration::NixosSettings;

fn core_with(
    cfg: &Path,
    import_into: &str,
    flake: Option<&str>,
) -> (Arc<NixosBackendCore>, Arc<MockExecutor>) {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = NixosBackendCore::new(exec, cfg.to_path_buf(), true)
        .laid_out(cfg.join(import_into), flake.map(str::to_string));
    (Arc::new(core), mock)
}

/// **A flake rebuilds with `--flake <dir>#<host>` and no `-I`.** Passing `-I nixos-config=` at a
/// flake names a configuration the flake does not build — the "rebuilt the wrong system and exited
/// 0" failure one shape over.
#[tokio::test]
async fn a_flake_host_is_rebuilt_with_flake_and_without_a_config_path() {
    let dir = tempfile::tempdir().unwrap();
    let module = packages(&["hello"]);
    std::fs::create_dir_all(dir.path()).unwrap();
    std::fs::write(dir.path().join("flake.nix"), "{ }\n").unwrap();
    std::fs::write(
        dir.path().join("modules.nix"),
        "{ ... }: { imports = [ ./shall-packages.nix ]; }\n",
    )
    .unwrap();

    let (core, mock) = core_with(dir.path(), "modules.nix", Some("desktop"));

    core.write_and_switch(&module, Switch::UnlessConverged)
        .await
        .expect("a flake switches");

    let ran = mock.unstubbed_registrations();
    let rebuild = ran
        .iter()
        .find(|c| c.contains("nixos-rebuild"))
        .unwrap_or_else(|| panic!("nothing rebuilt the machine: {ran:?}"));
    assert!(
        rebuild.contains("--flake")
            && rebuild.contains(&format!("{}#desktop", dir.path().display())),
        "the host is named in the flake reference: {rebuild}"
    );
    assert!(
        !rebuild.contains("nixos-config"),
        "`-I nixos-config=` names a configuration a flake does not build: {rebuild}"
    );
}

/// **The import goes into the file you named.** A flake keeps its modules in a directory of files
/// and has no `configuration.nix`, so the ordinary name is not where the line belongs.
#[tokio::test]
async fn the_import_lands_in_the_named_file_and_not_in_configuration_nix() {
    let dir = tempfile::tempdir().unwrap();
    let module = packages(&["hello"]);
    std::fs::write(
        dir.path().join("modules.nix"),
        "{ ... }: { environment.systemPackages = [ ]; }\n",
    )
    .unwrap();

    let (core, _mock) = core_with(dir.path(), "modules.nix", Some("desktop"));

    core.write_and_switch(&module, Switch::UnlessConverged)
        .await
        .expect("the import is added where it was told to add it");

    let edited = std::fs::read_to_string(dir.path().join("modules.nix")).unwrap();
    assert!(
        edited.contains("shall-packages.nix"),
        "the named file gained the import:\n{edited}"
    );
    assert!(
        !dir.path().join("configuration.nix").exists(),
        "Shall invented a `configuration.nix` the machine did not have"
    );
}

/// **And when there is no file to edit, the refusal names both ways to do it.** This is the
/// sentence a flake user never reached: the module is written, and the two lines that would make
/// Nix read it are printed.
#[tokio::test]
async fn a_missing_import_file_says_what_to_add_for_either_layout() {
    let dir = tempfile::tempdir().unwrap();
    let module = packages(&["hello"]);
    let (core, _mock) = core_with(dir.path(), "modules.nix", Some("desktop"));

    let error = core
        .write_and_switch(&module, Switch::UnlessConverged)
        .await
        .expect_err("nothing may be switched over a module nobody imports");
    let said = error.to_string();

    assert!(
        said.contains("imports = [ ./shall-packages.nix ]"),
        "the classic line is printed: {said}"
    );
    assert!(
        said.contains("modules = [") && said.contains("shall-packages.nix"),
        "and the flake form, which is the one this machine needs: {said}"
    );
    for key in ["import_into", "flake", "manage_imports"] {
        assert!(said.contains(key), "the refusal names `{key}`: {said}");
    }
    assert!(
        said.contains(&core.generated_path().display().to_string()),
        "it says where the module it wrote is: {said}"
    );
}

/// **A relative `import_into` is read against `config_dir`**, so a flake can keep the module it
/// edits beside the generated file.
#[test]
fn a_relative_import_path_is_resolved_against_config_dir() {
    let settings = NixosSettings {
        config_dir: PathBuf::from("/etc/nixos"),
        import_into: Some(PathBuf::from("modules/shall.nix")),
        ..Default::default()
    };
    assert_eq!(
        settings.import_target(),
        PathBuf::from("/etc/nixos/modules/shall.nix")
    );

    // And the default is the file every classic machine has.
    let classic = NixosSettings::default();
    assert_eq!(
        classic.import_target(),
        PathBuf::from("/etc/nixos/configuration.nix")
    );
}

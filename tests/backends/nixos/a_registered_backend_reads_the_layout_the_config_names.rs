//! **The backend `apply nixos:` drives is the one that has to read the layout** (`#299`, `C70`).
//!
//! `[nixos] flake` and `[nixos] import_into` reached `NixosBackendCore::laid_out`, but two cores
//! are built from one config: the projection core in `app/apply/nixos.rs` that writes `service:`
//! and `firewall:` lines, and the backend registered in `backends/registry.rs` that `apply
//! nixos:<name>` actually installs through. The first called `laid_out`; the second did not, so
//! the settings were read — the review scan saw the names outside `src/config/` — and had no
//! effect on an install. **Measured on the flake VM** (`nix/flake-vm.nix`): the rebuild passed
//! `-I nixos-config=` and built `nixosConfigurations."nixos"`, and `apply` failed.
//!
//! The unit test that should have caught it built its own core with `laid_out` and never went
//! through the registry, so it asserted the seam it had constructed rather than the seam a user
//! reaches. This one goes through `register`.

use super::*;

use shall::backends::registry::BackendRegistry;
use shall::config::declaration::NixosSettings;
use shall::config::grammar::Options;
use shall::config::Config;

#[tokio::test]
async fn a_registered_flake_backend_rebuilds_with_flake_and_without_a_config_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("modules.nix"),
        "{ ... }: { imports = [ ./base.nix ]; }\n",
    )
    .unwrap();

    let cfg = Config {
        config_root: dir.path().to_path_buf(),
        nixos: NixosSettings {
            config_dir: dir.path().to_path_buf(),
            manage_imports: true,
            import_into: Some(PathBuf::from("modules.nix")),
            flake: Some("desktop".to_string()),
        },
        ..Config::default()
    };

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let mut reg = BackendRegistry::new();
    shall::backends::nixos::register(&mut reg, &exec, &cfg);

    let backend = reg.get("nixos").expect("nixos registers");
    let installable = backend.as_installable().expect("nixos installs");
    let spec = PackageSpec {
        name: "hello".into(),
        backend: "nixos".into(),
        options: Options::default(),
        requires: vec![],
        present: true,
    };
    installable
        .install(&[spec], false)
        .await
        .expect("the registered backend switches");

    let ran = mock.unstubbed_registrations();
    let rebuild = ran
        .iter()
        .find(|c| c.contains("nixos-rebuild"))
        .unwrap_or_else(|| panic!("nothing rebuilt the machine: {ran:?}"));
    assert!(
        rebuild.contains("--flake")
            && rebuild.contains(&format!("{}#desktop", dir.path().display())),
        "the registered backend must pass the host from `[nixos] flake`: {rebuild}"
    );
    assert!(
        !rebuild.contains("nixos-config"),
        "`-I nixos-config=` names a configuration a flake does not build: {rebuild}"
    );

    let imported = std::fs::read_to_string(dir.path().join("modules.nix")).unwrap();
    assert!(
        imported.contains("shall-packages.nix"),
        "the import must land in the file `[nixos] import_into` names: {imported}"
    );
}

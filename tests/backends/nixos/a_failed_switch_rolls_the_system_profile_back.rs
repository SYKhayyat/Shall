use super::*;
use shall::core::executor::{fabricate_status, DryRunOutput, StdOutput};
use std::collections::HashMap;
use std::sync::Mutex;

/// A fake `nixos-rebuild` that moves the profile to a new generation and then fails its
/// activation, and a fake `nix-env` that moves it back when asked to `--switch-generation`.
/// `#291`: the files are restored on a failed switch, but before this the system profile link
/// still pointed at the failed generation.
struct ActivationFailure {
    profile: PathBuf,
    calls: Mutex<Vec<Vec<String>>>,
}

#[async_trait]
impl shall::core::ExecutionLayer for ActivationFailure {
    async fn execute(
        &self,
        cmd: &str,
        args: &[String],
        _env: &HashMap<String, String>,
    ) -> Result<StdOutput> {
        self.calls.lock().unwrap().push(
            std::iter::once(cmd.to_string())
                .chain(args.iter().cloned())
                .collect(),
        );
        // The NixOS backend always asks for root, so on a non-root test runner the executor
        // may wrap the command in `sudo -n <cmd>`. Recognize both shapes.
        let rebuild =
            cmd == "nixos-rebuild" || (cmd == "sudo" && args.iter().any(|a| a == "nixos-rebuild"));
        let nix_env = cmd == "nix-env" || (cmd == "sudo" && args.iter().any(|a| a == "nix-env"));
        if rebuild {
            let _ = std::fs::remove_file(&self.profile);
            std::os::unix::fs::symlink("system-3-link", &self.profile).unwrap();
            return Err(Error::Other(
                "error: activation script failed on purpose".to_string(),
            ));
        }
        if nix_env {
            let generation = args
                .iter()
                .position(|a| a == "--switch-generation")
                .and_then(|i| args.get(i + 1))
                .expect("rollback asks nix-env for the previous generation");
            let _ = std::fs::remove_file(&self.profile);
            std::os::unix::fs::symlink(format!("system-{generation}-link"), &self.profile).unwrap();
            return Ok(StdOutput {
                status: fabricate_status(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            });
        }
        Ok(DryRunOutput::new().into())
    }

    fn check_command(&self, _cmd: &str) -> bool {
        true
    }

    async fn symlink(&self, _src: &Path, _dst: &Path) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_failed_switch_rolls_the_profile_generation_back_to_where_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("etc-nixos");
    std::fs::create_dir_all(&cfg).unwrap();
    let before = packages(&[]);
    std::fs::write(cfg.join(GENERATED), render(&before).unwrap()).unwrap();
    std::fs::write(
        cfg.join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{GENERATED} ]; }}\n"),
    )
    .unwrap();

    let profile_dir = dir.path().join("profiles");
    std::fs::create_dir_all(&profile_dir).unwrap();
    let profile = profile_dir.join("system");
    for generation in ["system-1-link", "system-2-link", "system-3-link"] {
        std::fs::create_dir_all(profile_dir.join(generation)).unwrap();
    }
    std::os::unix::fs::symlink("system-2-link", &profile).unwrap();

    let layer = Arc::new(ActivationFailure {
        profile: profile.clone(),
        calls: Mutex::new(Vec::new()),
    });
    let exec = CommandExecutor::with_layer(
        false,
        false,
        layer.clone(),
        Arc::new(DashMap::new()),
        Arc::new(DashMap::new()),
    );
    let mut core = NixosBackendCore::new(exec, cfg.clone(), true);
    core.system_profile = profile.clone();

    let failed = core
        .write_and_switch(&packages(&["hello"]), Switch::Always)
        .await
        .expect_err("a failed activation must fail the switch");
    let said = failed.to_string();
    assert!(
        said.contains("rolled back to its previous generation"),
        "the failure must say the profile was rolled back: {said}"
    );
    assert_eq!(
        std::fs::read_link(&profile).unwrap(),
        PathBuf::from("system-2-link"),
        "the profile link must point at the generation that was current before the failed switch"
    );
    assert_eq!(
        std::fs::read_to_string(cfg.join(GENERATED)).unwrap(),
        render(&before).unwrap(),
        "the generated file is restored alongside the profile"
    );
    let calls = layer.calls.lock().unwrap();
    assert!(
        calls.iter().any(|c| c.iter().any(|a| a == "nix-env")
            && c.windows(2).any(|w| w == ["--switch-generation", "2"])),
        "the rollback asks nix-env for generation 2; calls were {calls:?}"
    );
}

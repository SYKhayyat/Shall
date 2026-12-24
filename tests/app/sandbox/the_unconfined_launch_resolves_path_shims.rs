use super::*;

/// A Windows unconfined launch must resolve PATHEXT shims the same way the standard launch
/// does: a bare `tsc` on PATH has to become `tsc.cmd`, not a bare name that `CreateProcess`
/// cannot find.
#[test]
fn the_unconfined_launch_resolves_path_shims() {
    let args: Vec<std::ffi::OsString> = vec!["--version".into(), "a&b".into()];
    let config = SandboxConfig {
        allow_network: false,
        allow_home: false,
        allow_write: false,
        custom_mounts: Vec::new(),
        custom_read_only_mounts: Vec::new(),
        environment: Vec::new(),
    };
    let dir = std::env::temp_dir()
        .join(format!("shall-unconfined-{}", std::process::id()))
        .join("bin");
    std::fs::create_dir_all(&dir).unwrap();
    let shim = dir.join("shall-unconfined-shim.cmd");
    std::fs::write(&shim, "@echo off\n").unwrap();

    let explicit = Sandbox::unconfined_command(&shim.to_string_lossy(), &args, &config);
    assert_eq!(
        explicit.get_program(),
        shall::core::launch::resolved_launch(shim.as_os_str(), &args).0
    );
    assert_eq!(explicit.get_args().collect::<Vec<_>>(), args);

    #[cfg(windows)]
    {
        let old = std::env::var_os("PATH");
        let joined = match &old {
            Some(old) => {
                std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(old)))
                    .unwrap()
            }
            None => dir.clone().into_os_string(),
        };
        std::env::set_var("PATH", &joined);
        let resolved = Sandbox::unconfined_command("shall-unconfined-shim", &args, &config);
        let program = resolved.get_program().to_string_lossy().into_owned();
        match &old {
            Some(old) => std::env::set_var("PATH", old),
            None => std::env::remove_var("PATH"),
        }
        assert!(
            program.ends_with("shall-unconfined-shim.cmd"),
            "the unconfined launch did not resolve the .cmd shim: {program}"
        );
        assert_eq!(resolved.get_args().collect::<Vec<_>>(), args);
    }

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

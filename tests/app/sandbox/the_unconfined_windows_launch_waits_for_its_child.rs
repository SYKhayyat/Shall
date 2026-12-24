use super::*;

/// The unconfined Windows launch spawns the program directly, with the below-normal
/// priority creation flag, and never through `cmd`.
///
/// `cmd /c start …` re-parsed the argv as shell syntax, so an argument with `&`, `|`, `<`,
/// `>`, `^` or `%` ran as a second command or was corrupted (B-1). The arguments must reach
/// CreateProcess untouched, as `OsString`s; `start`'s job is done by the creation flag on the
/// child itself, which also keeps the launch synchronous (`status()` waits for the child, and
/// the kill path reaches it).
///
/// Asserted as data because no host in the local chain can rely on executing
/// `cfg(windows)`: the check type-checks the block and runs none of it.
#[test]
fn the_unconfined_windows_launch_waits_for_its_child() {
    let args: Vec<std::ffi::OsString> = vec![
        "--version".into(),
        "a b".into(),
        "https://example.test/?a=1&b=2".into(),
    ];
    let config = SandboxConfig {
        allow_network: false,
        allow_home: false,
        allow_write: false,
        custom_mounts: Vec::new(),
        custom_read_only_mounts: Vec::new(),
        environment: vec![("A".into(), "1".into())],
    };

    let command = Sandbox::unconfined_command("cargo", &args, &config);
    assert_eq!(command.get_program(), std::ffi::OsStr::new("cargo"));
    assert_eq!(command.get_args().collect::<Vec<_>>(), args);

    assert_eq!(Sandbox::windows_unconfined_creation_flags(), 0x0000_4000);
}

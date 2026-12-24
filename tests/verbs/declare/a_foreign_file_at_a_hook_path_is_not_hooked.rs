use super::*;

/// `install` and `uninstall` both refuse to touch a file at a hook path that Shall did not
/// write (no ownership marker). Reporting that same file as `HOOKED yes` contradicts them.
#[test]
fn a_foreign_file_at_a_hook_path_is_not_hooked() {
    let dir = tempfile::Builder::new()
        .prefix("shall-hook-status-")
        .tempdir()
        .expect("a temp directory");
    let path = dir.path().join("99shall");

    std::fs::write(&path, "# maintained by hand\nnot a shall hook\n").expect("the foreign file");
    assert_eq!(
        hooked_verdict(&shall::app::pm_hooks::existing_hook_owner(&path)),
        "foreign",
        "somebody else's file at a hook path was reported as Shall's hook"
    );

    std::fs::write(&path, "// Managed by Shall\n// shall hook\n").expect("the shall hook");
    assert_eq!(
        hooked_verdict(&shall::app::pm_hooks::existing_hook_owner(&path)),
        "yes"
    );

    assert_eq!(
        hooked_verdict(&shall::app::pm_hooks::existing_hook_owner(
            &dir.path().join("absent")
        )),
        "no"
    );
}

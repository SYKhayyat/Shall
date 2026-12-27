use super::*;
use shall::app::shim_manager::shim_target;

/// A `shim:` for another account lands in that account's `bin_dir`; the post-deploy warning
/// must name that directory, never the invoker's configured `bin_dir`.
#[test]
fn a_shim_for_another_account_warns_about_that_accounts_bin_dir() {
    let root = if cfg!(windows) { "C:/tmp" } else { "/tmp" };
    let cfg = Config::sandboxed(&PathBuf::from(root).join("alice-bin"));
    let bob_bin = PathBuf::from(root).join("bob").join(".local").join("bin");

    // The invoker's own bin dir is what the old code warned about; it must not appear.
    assert!(
        !is_on_path(&bob_bin),
        "fixture assumption: bob's bin dir is not on this process's PATH"
    );
    let msg = unreachable_warning_at("shim", &bob_bin)
        .expect("a directory nobody's PATH names has to be warned about");
    assert!(
        msg.contains(&bob_bin.display().to_string()),
        "the warning must name bob's directory: {msg}"
    );
    assert!(
        !msg.contains(&cfg.bin_dir.display().to_string()),
        "the warning must not name the invoker's bin dir {}: {msg}",
        cfg.bin_dir.display()
    );

    // With no `@user=` the configured bin dir is still the target.
    let (target, account) = shim_target(&cfg.bin_dir, None).expect("the invoker's own shim");
    assert_eq!(target, cfg.bin_dir);
    assert!(account.is_none());
}

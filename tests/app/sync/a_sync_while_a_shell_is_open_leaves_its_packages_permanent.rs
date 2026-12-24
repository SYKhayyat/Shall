use super::*;
use shall::core::executor::DryRunOutput;

/// Transient means "a package an ephemeral session installed" (II.80), not "installed while a
/// shell happened to be open". Stamped with the shell's id, a package a normal sync installed
/// from the file was removed when that shell exited.
#[tokio::test]
async fn a_sync_while_a_shell_is_open_leaves_its_packages_permanent() {
    let config = Config::sandboxed(&config_dir("shell-open-sync"));
    let (engine, mock) = engine(config).await;
    mock.set_response(
        "brew info --json=v1 -- neovim",
        Ok(DryRunOutput::default().into()),
    );
    mock.set_response("brew list --versions", Ok(DryRunOutput::default().into()));
    mock.set_response("brew install -- neovim", Ok(DryRunOutput::default().into()));
    {
        let mut state = engine.state.lock().await;
        state.active_session_id = Some("shell-live".to_string());
    }

    engine
        .sync(
            install_changes(&[package("brew", "neovim")]),
            GuardScope::Sync,
        )
        .await
        .expect("the install succeeds");

    let state = engine.state.lock().await;
    let pkg = state
        .get_package("brew", "neovim")
        .expect("the install is recorded");
    assert!(
        !pkg.is_transient,
        "an ordinary sync's package was stamped transient for a shell that did not install it"
    );
    assert_eq!(pkg.session_id, None);
    assert!(
        state.get_transient_packages("shell-live").is_empty(),
        "closing the shell would remove a package the file declares"
    );
}

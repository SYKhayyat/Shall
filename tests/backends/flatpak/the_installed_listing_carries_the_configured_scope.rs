use super::*;

/// The installed listing must read the same installation the install and removal write, or a
/// system-wide app answers for a `scope = "user"` declaration that was never installed there.
#[tokio::test]
async fn the_installed_listing_carries_the_configured_scope() {
    let vfs = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(shall::core::executor::MockExecutor::new(vfs.clone()));
    mock.set_response(
        "flatpak list --user --app --columns=application,version,branch",
        Ok(shall::core::executor::DryRunOutput {
            stdout: b"org.gimp.GIMP\t2.10\tstable\n".to_vec(),
            ..Default::default()
        }
        .into()),
    );
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let core = Arc::new(FlatpakBackendCore::new(exec, Scope::User));
    let installed = FlatpakQueryable { core }
        .list_installed()
        .await
        .expect("the user-scoped listing answers");
    assert_eq!(
        installed
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        vec!["org.gimp.GIMP"]
    );
}

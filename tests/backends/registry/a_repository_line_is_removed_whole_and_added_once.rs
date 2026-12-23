use super::*;

/// apk's and pacman's sources are plain files that the rows edit through `sh -c`. A removal
/// takes away the one line that equals what Shall wrote, never a line that merely contains it
/// (a tagged twin, a longer URL, the user's commented-out copy), and an add that finds its
/// line already there does not write a second one.
///
/// The scripts are the registry's own rows, captured from the argv they send and then run
/// against a scratch copy of the file, because a pinned argv says what is sent and not what it
/// does to the file.
#[tokio::test]
async fn a_repository_line_is_removed_whole_and_added_once() {
    use dashmap::DashMap;
    use shall::core::executor::MockExecutor;

    const URL: &str = "https://dl-cdn.alpinelinux.org/alpine/edge/testing";
    let apk_scripts = scripts("apk", register_apk, |rm| async move {
        rm.add_repo("testing", URL, false).await.unwrap();
        rm.remove_repo(
            URL,
            None,
            false,
            crate::harness::reaped_for_a_test(shall::app::sync::guard::GuardScope::Remove).await,
        )
        .await
        .unwrap();
    })
    .await;
    let pacman_scripts = scripts("pacman", register_pacman, |rm| async move {
        rm.add_repo("shallprobe", "https://example.org/repo", false)
            .await
            .unwrap();
        rm.remove_repo(
            "shallprobe",
            None,
            false,
            crate::harness::reaped_for_a_test(shall::app::sync::guard::GuardScope::Remove).await,
        )
        .await
        .unwrap();
    })
    .await;
    assert_eq!(apk_scripts.len(), 2, "{apk_scripts:?}");
    assert_eq!(pacman_scripts.len(), 2, "{pacman_scripts:?}");

    if cfg!(windows) {
        return; // No `sh` to run them under; the argv above is what this platform can check.
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("repositories");
    // Only the quoted paths are files; the Include text the grep compares keeps its real path.
    let run = |script: &str, real: &str| {
        let script = script
            .replace(real, file.to_str().unwrap())
            .replace("'/etc/pacman.d/", &format!("'{}/", dir.path().display()));
        let st = std::process::Command::new("sh")
            .args(["-c", &script])
            .status()
            .unwrap();
        assert!(st.success(), "{script}");
        std::fs::read_to_string(&file).unwrap()
    };

    let others = format!("@testing {URL}\n{URL}-extra\n#{URL}\n");
    std::fs::write(&file, format!("{URL}\n{others}")).unwrap();
    let (add, remove) = (&apk_scripts[0], &apk_scripts[1]);
    assert_eq!(
        run(add, "/etc/apk/repositories"),
        format!("{URL}\n{others}"),
        "a line already present is not added again"
    );
    assert_eq!(
        run(remove, "/etc/apk/repositories"),
        others,
        "only the line equal to the URL goes"
    );
    run(add, "/etc/apk/repositories");
    assert_eq!(
        run(add, "/etc/apk/repositories"),
        format!("{others}{URL}\n"),
        "two adds leave one line"
    );
    std::fs::write(&file, format!("{URL}\n")).unwrap();
    assert_eq!(
        run(remove, "/etc/apk/repositories"),
        "",
        "removing the last line leaves an empty file, not a failure"
    );

    let line = "Include = /etc/pacman.d/shall-shallprobe.conf";
    let kept = format!("#{line}\n{line}.bak\nInclude = /etc/pacman.d/shall-shallprobeXconf\n");
    std::fs::write(&file, format!("[options]\n{line}\n{kept}")).unwrap();
    assert_eq!(
        run(&pacman_scripts[1], "/etc/pacman.conf"),
        format!("[options]\n{kept}"),
        "only the Include line Shall wrote goes"
    );
    run(&pacman_scripts[0], "/etc/pacman.conf");
    let twice = run(&pacman_scripts[0], "/etc/pacman.conf");
    assert_eq!(twice.matches(&format!("\n{line}\n")).count(), 1, "{twice}");

    type Registrar = fn(&mut BackendRegistry, &CommandExecutor);
    async fn scripts<F, Fut>(name: &str, register: Registrar, drive: F) -> Vec<String>
    where
        F: FnOnce(Arc<dyn shall::core::RepoManager>) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        let vfs = Arc::new(DashMap::new());
        let mock = Arc::new(MockExecutor::new(vfs.clone()));
        let exec =
            CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
        let mut reg = BackendRegistry::new();
        register(&mut reg, &exec);
        let rm = reg
            .get(name)
            .and_then(|b| b.as_repo_manager().cloned())
            .unwrap_or_else(|| panic!("{name} manages no repositories"));
        drive(rm).await;
        mock.get_calls()
            .await
            .into_iter()
            .filter_map(|c| c.strip_prefix("sh -c ").map(str::to_string))
            .collect()
    }
}

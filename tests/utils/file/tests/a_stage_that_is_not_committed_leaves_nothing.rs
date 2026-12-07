use super::*;

/// A stage is removed unless it is committed, whatever stopped the install, and a commit
/// replaces the old tree with the new one and leaves neither the stage nor the retired tree.
#[tokio::test]
async fn a_stage_that_is_not_committed_leaves_nothing() {
    let dir = TempDir::new().unwrap();
    let dest = dir.path().join("tool");

    {
        let stage = Stage::beside(&dest).await.unwrap();
        fs::write(stage.path().join("half"), b"x").unwrap();
        // Dropped here, as every `?` between staging and committing drops it.
    }
    let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert!(
        left.is_empty(),
        "an abandoned stage was left behind: {left:?}"
    );

    for round in ["first", "second"] {
        let stage = Stage::beside(&dest).await.unwrap();
        fs::write(stage.path().join("file"), round).unwrap();
        stage.commit(&dest).await.unwrap();
        assert_eq!(fs::read_to_string(dest.join("file")).unwrap(), round);
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["tool".to_string()],
            "{round} commit left: {names:?}"
        );
    }
}

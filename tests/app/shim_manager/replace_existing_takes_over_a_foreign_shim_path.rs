use super::*;

/// The ownership refusal stays the default; `--replace-existing` is the run's acknowledgement
/// that the file at the shim path is meant to be replaced, and the file it replaces is kept.
#[tokio::test]
async fn replace_existing_takes_over_a_foreign_shim_path() {
    let tmp = tempdir().unwrap();
    let bin = tmp.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();

    let victim = bin.join(if cfg!(windows) { "jq.exe" } else { "jq" });
    let contents = b"#!/bin/sh\necho the user's own jq\n";
    tokio::fs::write(&victim, contents).await.unwrap();

    let refusing = ShimManager::with_bin_dir(bin.clone()).await.unwrap();
    assert!(
        refusing.create_shim("jq").await.is_err(),
        "without the switch the foreign file is refused"
    );
    assert_eq!(tokio::fs::read(&victim).await.unwrap(), contents);

    let replacing = ShimManager::with_bin_dir(bin.clone())
        .await
        .unwrap()
        .replacing_existing(true);
    replacing
        .create_shim("jq")
        .await
        .expect("--replace-existing lets the shim take the path over");

    let backup = PathBuf::from(format!("{}.shall-backup", victim.display()));
    assert_eq!(
        tokio::fs::read(&backup).await.unwrap(),
        contents,
        "the file that was there is kept beside the shim"
    );
    assert_ne!(
        tokio::fs::read(&victim).await.unwrap(),
        contents,
        "the shim is deployed at the destination"
    );
}

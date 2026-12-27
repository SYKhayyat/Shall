use super::*;

/// `--replace-existing` is the per-run acknowledgement that a destination Shall did not deploy
/// may be taken over. It waives the refusal, never the preservation: the pre-existing file is
/// kept as `<dest>.shall-backup` before the new one replaces it.
#[tokio::test]
async fn replace_existing_backs_up_and_replaces_a_foreign_file() {
    let (_d, src, bin) = fixture().await;
    let dest = bin.join("fd");
    tokio::fs::write(&dest, b"the user's own fd").await.unwrap();

    // Without the switch the destination is still refused, and untouched.
    assert!(
        deploy_executable(&src, &dest, src.parent().unwrap(), None, false)
            .await
            .is_err(),
        "the default must stay a refusal"
    );
    assert_eq!(
        tokio::fs::read(&dest).await.unwrap(),
        b"the user's own fd".to_vec()
    );

    deploy_executable(&src, &dest, src.parent().unwrap(), None, true)
        .await
        .expect("--replace-existing lets the deployment take the path over");

    let backup = PathBuf::from(format!("{}.shall-backup", dest.display()));
    assert_eq!(
        tokio::fs::read(&backup).await.unwrap(),
        b"the user's own fd".to_vec(),
        "the file that was there must be kept beside the destination"
    );
    assert_ne!(
        tokio::fs::read(&dest).await.unwrap(),
        b"the user's own fd".to_vec(),
        "the destination now holds the deployed program"
    );

    // A second takeover does not clobber the first backup: it is the original.
    deploy_executable(&src, &dest, src.parent().unwrap(), None, true)
        .await
        .expect("re-deploying over our own file is allowed");
    assert_eq!(
        tokio::fs::read(&backup).await.unwrap(),
        b"the user's own fd".to_vec(),
        "an existing backup is never overwritten"
    );
}

/// A symlink at the destination is kept as the link itself — not followed, and not simply
/// dropped — so the backup still says where the user's program lived.
#[cfg(unix)]
#[tokio::test]
async fn replace_existing_keeps_a_foreign_symlink_as_the_link_itself() {
    let (_d, src, bin) = fixture().await;
    let target = bin.join("real-fd");
    tokio::fs::write(&target, b"the user's own fd")
        .await
        .unwrap();
    let dest = bin.join("fd");
    tokio::fs::symlink(&target, &dest).await.unwrap();

    deploy_executable(&src, &dest, src.parent().unwrap(), None, true)
        .await
        .expect("--replace-existing lets the deployment take the path over");

    let backup = PathBuf::from(format!("{}.shall-backup", dest.display()));
    assert_eq!(
        tokio::fs::read_link(&backup).await.unwrap(),
        target,
        "the pre-existing link must be kept as a link pointing where it pointed"
    );
    assert_eq!(
        tokio::fs::read(&target).await.unwrap(),
        b"the user's own fd".to_vec(),
        "the link's target must be untouched"
    );
}

/// The pre-flight question answers the same way the deploy does, so a backend does not spend
/// the network on a destination it would accept.
#[tokio::test]
async fn the_pre_flight_accepts_what_the_switch_allows() {
    let (_d, _src, bin) = fixture().await;
    let dest = bin.join("fd");
    tokio::fs::write(&dest, b"the user's own fd").await.unwrap();

    assert!(ensure_deployable(&dest, &bin, None, false).await.is_err());
    assert!(ensure_deployable(&dest, &bin, None, true).await.is_ok());
}

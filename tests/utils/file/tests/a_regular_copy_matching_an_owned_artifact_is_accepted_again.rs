use super::*;

/// The Windows crash window: a deploy that copied the binary but was killed before the backend
/// persisted its ownership row leaves a regular file on PATH with no record.
#[tokio::test]
async fn a_regular_copy_matching_an_owned_artifact_is_accepted_again() {
    let (_d, src, bin) = fixture().await;
    let dest = bin.join("fd");
    tokio::fs::write(&dest, tokio::fs::read(&src).await.unwrap())
        .await
        .unwrap();

    ensure_deployable(&dest, src.parent().unwrap(), None, false)
        .await
        .expect("a copy whose bytes are an artifact under the owned root is ours to replace");
}

#[tokio::test]
async fn a_regular_file_with_different_bytes_is_still_refused() {
    let (_d, src, bin) = fixture().await;
    let dest = bin.join("fd");
    tokio::fs::write(&dest, b"the user's own fd").await.unwrap();

    let err = ensure_deployable(&dest, src.parent().unwrap(), None, false)
        .await
        .unwrap_err();
    assert!(format!("{}", err).contains("did not create it"), "{}", err);
}

#[tokio::test]
async fn a_deploy_that_never_reached_the_state_file_is_still_deployable() {
    let (_d, src, bin) = fixture().await;
    let dest = bin.join("fd");
    deploy_executable(&src, &dest, src.parent().unwrap(), None, false)
        .await
        .unwrap();

    ensure_deployable(&dest, src.parent().unwrap(), None, false)
        .await
        .expect("the retry after a deploy with no committed state must converge");
}

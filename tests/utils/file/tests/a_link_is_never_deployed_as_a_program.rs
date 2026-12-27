use super::*;

/// The chmod and the PATH link both follow links, so deploying one would make whatever it
/// names executable — a file outside the install tree, if an archive said so.
#[cfg(unix)]
#[tokio::test]
async fn a_link_is_never_deployed_as_a_program() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, src, bin) = fixture().await;
    let elsewhere = dir.path().join("elsewhere");
    fs::write(&elsewhere, b"not a program").unwrap();
    fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o644)).unwrap();
    let link = src.parent().unwrap().join("tool");
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();

    let dest = bin.join("tool");
    let got = deploy_executable(&link, &dest, src.parent().unwrap(), None, false).await;
    assert!(got.is_err(), "a link was deployed as a program");
    assert_eq!(
        fs::metadata(&elsewhere).unwrap().permissions().mode() & 0o777,
        0o644,
        "the link's target was made executable"
    );
    assert!(
        fs::symlink_metadata(&dest).is_err(),
        "something was put on PATH"
    );
}

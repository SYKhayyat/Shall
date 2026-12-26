use super::*;

/// A path recorded last time under another case still names the deployed file on Windows,
/// where NTFS treats `Tool.exe` and `tool.exe` as one file.
#[tokio::test]
async fn a_recorded_path_in_another_case_is_still_ours() {
    let dir = TempDir::new().unwrap();
    let owned = dir.path().join("artifacts");
    let bin = dir.path().join("bin");
    tokio::fs::create_dir_all(&owned).await.unwrap();
    tokio::fs::create_dir_all(&bin).await.unwrap();
    let dest = bin.join("Tool.exe");
    tokio::fs::write(&dest, b"deployed").await.unwrap();
    let recorded = bin.join("tool.exe").to_string_lossy().to_string();

    let outcome = ensure_deployable(&dest, &owned, Some(&recorded), false).await;
    if cfg!(windows) {
        assert!(
            outcome.is_ok(),
            "the recorded path differs only in case: {outcome:?}"
        );
    } else {
        assert!(
            outcome.is_err(),
            "on a case-sensitive filesystem these are two different files"
        );
    }
}

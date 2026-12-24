use super::*;

use crate::mock_providers::TestKernel;

/// A scoped `lock` merges over the pins already on disk. A corrupt file must stop the command
/// before that merge, or the rewrite keeps only the scoped pins and drops every other one.
#[tokio::test]
async fn a_scoped_lock_refuses_a_corrupt_pin_file_instead_of_overwriting_it() {
    let kernel = TestKernel::new().await;
    let path = kernel.app.config.layout().version_lock_file();
    std::fs::create_dir_all(path.parent().expect("the pin file has a directory")).unwrap();
    let corrupt = "<<<<<<< HEAD\n{ broken\n";
    std::fs::write(&path, corrupt).unwrap();

    let scoped = LockSelection::parse("versions:apt", &[]).unwrap();
    let err = handle_lock(&kernel.app, &scoped, &[], false)
        .await
        .expect_err("a scoped lock over a corrupt pin file must refuse");
    let said = err.to_string();
    assert!(
        said.contains("versions.json"),
        "the refusal must name the pin file: {said}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        corrupt,
        "the corrupt pin file was overwritten from an empty base"
    );

    let listed = handle_lock(&kernel.app, &scoped, &[], true)
        .await
        .expect_err("`lock --list` must not call a corrupt pin file empty");
    assert!(
        listed.to_string().contains("versions.json"),
        "the listing's error must name the pin file: {listed}"
    );
}

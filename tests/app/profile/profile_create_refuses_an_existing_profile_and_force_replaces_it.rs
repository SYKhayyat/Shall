use super::*;

/// `profile create` is the sibling of `module create`: a plain refusal plus `--force` (II.8).
/// Without the switch an existing profile is left alone; with it the empty scaffold replaces it.
#[tokio::test]
async fn profile_create_refuses_an_existing_profile_and_force_replaces_it() {
    let kernel = crate::mock_providers::TestKernel::new().await;
    let pm = kernel.app.profile_manager();

    pm.create("Work", false)
        .await
        .expect("a fresh profile scaffolds");
    let path = kernel.app.config.layout().profile_file("Work");
    std::fs::write(&path, "use starter\n").unwrap();

    let err = pm
        .create("Work", false)
        .await
        .expect_err("an existing profile is refused without --force");
    assert!(
        err.to_string().contains("--force"),
        "the refusal names the switch that answers it: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "use starter\n",
        "the existing profile is untouched"
    );

    pm.create("Work", true)
        .await
        .expect("--force replaces it with the scaffold");
    assert_ne!(
        std::fs::read_to_string(&path).unwrap(),
        "use starter\n",
        "the scaffold is in place"
    );
}

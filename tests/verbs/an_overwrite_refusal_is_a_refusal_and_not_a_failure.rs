use crate::mock_providers::TestKernel;
use shall::cli::ModuleCommand;
use shall::core::Error;
use shall::verbs::declare::handle_module;
use shall::verbs::inventory::handle_script_export;

/// "Already exists — pass `--force`" is a guard refusal: exit 3 with `Error::Refused`, the same
/// answer `config init` gives for the same condition. A `bail!` here exited 1 instead, so a
/// script could not tell a refusal from a failure.
#[tokio::test]
async fn an_overwrite_refusal_is_a_refusal_and_not_a_failure() {
    let kernel = TestKernel::new().await;
    let app = &kernel.app;
    let layout = app.config.layout();

    // `module create` over an existing module.
    let module_path = layout.module_file(&shall::model::ModuleName::new("taken").unwrap());
    std::fs::create_dir_all(module_path.parent().unwrap()).unwrap();
    std::fs::write(&module_path, "# mine\n").unwrap();
    let err = handle_module(
        app,
        &ModuleCommand::Create {
            name: "taken".into(),
            force: false,
        },
    )
    .await
    .expect_err("an existing module must refuse");
    assert!(
        matches!(err.downcast_ref::<Error>(), Some(Error::Refused(_))),
        "`module create` refusal is not Error::Refused: {err:?}"
    );

    // `profile create` over an existing profile.
    let profile_path = layout.profile_file("Taken");
    std::fs::create_dir_all(profile_path.parent().unwrap()).unwrap();
    std::fs::write(&profile_path, "[]\n").unwrap();
    let err = app
        .profile_manager()
        .create("Taken", false)
        .await
        .expect_err("an existing profile must refuse");
    assert!(
        matches!(err, Error::Refused(_)),
        "`profile create` refusal is not Error::Refused: {err:?}"
    );

    // `export` over an existing output file.
    let out_dir = kernel.tmp.path().join("export-out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let format = shall::app::bootstrap::Format::Bash;
    std::fs::write(out_dir.join(format.filename()), "# old script\n").unwrap();
    let err = handle_script_export(
        app,
        shall::app::bootstrap::Source::Declarations,
        format,
        false,
        out_dir.to_str().unwrap(),
        false,
    )
    .await
    .expect_err("an existing export file must refuse");
    assert!(
        matches!(err.downcast_ref::<Error>(), Some(Error::Refused(_))),
        "`export` refusal is not Error::Refused: {err:?}"
    );
}

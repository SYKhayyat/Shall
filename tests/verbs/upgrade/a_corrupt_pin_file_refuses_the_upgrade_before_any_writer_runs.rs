use crate::mock_providers::TestKernel;
use shall::verbs::prelude::*;
use shall::verbs::sync::{handle_sync, SyncMode};
use shall::verbs::upgrade::{handle_upgrade, UpgradeRequest};

fn request<'a>(packages: &'a [String]) -> UpgradeRequest<'a> {
    const NONE: &Option<String> = &None;
    UpgradeRequest {
        packages,
        backend: None,
        all: false,
        security: false,
        except: &[],
        ignore_holds: false,
        ignore_pins: false,
        profile: NONE,
        module: NONE,
        out: Output::Human,
        canary: false,
        test: NONE,
        steps: None,
    }
}

/// The pin file is refreshed after an upgrade has already moved the machine, so a corrupt file
/// discovered there used to turn a successful upgrade into exit 1. It must be refused before
/// the first writer runs, for `upgrade` and for `sync --upgrade`.
#[tokio::test]
async fn a_corrupt_pin_file_refuses_before_any_writer_runs() {
    let kernel = TestKernel::new().await;
    let path = kernel.app.config.layout().version_lock_file();
    std::fs::create_dir_all(path.parent().expect("the pin file has a directory")).unwrap();
    let corrupt = "<<<<<<< HEAD\n{ broken\n";
    std::fs::write(&path, corrupt).unwrap();

    let err = handle_upgrade(&kernel.app, request(&[]))
        .await
        .expect_err("an upgrade over a corrupt pin file must refuse");
    let said = err.to_string();
    assert!(
        said.contains("versions.json"),
        "the refusal must name the pin file: {said}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        corrupt,
        "the corrupt pin file was touched by the refused upgrade"
    );

    let err = handle_sync(
        &kernel.app,
        SyncMode {
            locked: false,
            upgrade: true,
        },
        Output::Human,
    )
    .await
    .expect_err("`sync --upgrade` over a corrupt pin file must refuse");
    assert!(
        err.to_string().contains("versions.json"),
        "the refusal must name the pin file: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        corrupt,
        "the corrupt pin file was touched by the refused sync"
    );
}

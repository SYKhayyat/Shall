//! #552: whether the command exits 0 must not decide whether moved pins are re-recorded.
//!
//! `handle_upgrade` ran the pin refresh only after both `upgrade_modes` and `upgrade_steps`
//! returned `Ok`. A targeted upgrade that moved `curl` and then failed on `jq` returned early,
//! leaving `brew:curl` pinned at the version the run had just replaced — and the next ordinary
//! sync would plan the package straight back down (Z2).

use crate::mock_providers::TestKernel;
use shall::core::executor::{DryRunOutput, MockExecutor};
use shall::core::ManagedPackage;
use shall::verbs::prelude::Output;
use shall::verbs::upgrade::{handle_upgrade, UpgradeRequest};

fn answer(mock: &MockExecutor, cmd: &str, stdout: &str) {
    mock.set_response(
        cmd,
        Ok(DryRunOutput {
            stdout: stdout.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
    );
}

fn brew_info(name: &str, version: &str) -> String {
    format!(
        r#"[{{"name":"{name}","versions":{{"stable":"{version}"}},"installed":[{{"prefix":"/opt/homebrew/Cellar/{name}/{version}"}}]}}]"#
    )
}

fn managed(name: &str, version: &str) -> ManagedPackage {
    ManagedPackage {
        name: name.into(),
        backend: "brew".into(),
        version: Some(version.into()),
        installed_at: 0,
        expires_at: None,
        options: shall::config::grammar::Options::default(),
        source: "test".into(),
        is_transient: false,
        session_id: None,
    }
}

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

#[tokio::test]
async fn a_failed_targeted_upgrade_still_re_records_the_pin_that_moved() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.allow_unmatched_registrations();

    {
        let mut state = kernel.state.lock().await;
        state.manage(managed("curl", "1.0.0"));
        state.manage(managed("jq", "1.0.0"));
    }
    let path = kernel.app.config.layout().version_lock_file();
    std::fs::create_dir_all(path.parent().expect("the pin file has a directory")).unwrap();
    std::fs::write(
        &path,
        r#"{"locks":{"brew:curl":"1.0.0","brew:jq":"1.0.0"}}"#,
    )
    .unwrap();

    // The machine after the run: curl moved to 2.0.0, jq is still on 1.0.0.
    answer(
        &kernel.mock_executor,
        "brew info --json=v1 -- curl",
        &brew_info("curl", "2.0.0"),
    );
    answer(
        &kernel.mock_executor,
        "brew info --json=v1 -- jq",
        &brew_info("jq", "1.0.0"),
    );
    answer(&kernel.mock_executor, "brew install -- curl", "");
    kernel.mock_executor.set_response(
        "brew install -- jq",
        Err(shall::core::Error::command_failed(
            "error: jq: no bottle available",
        )),
    );

    let packages = vec!["curl".to_string(), "jq".to_string()];
    let err = handle_upgrade(&kernel.app, request(&packages))
        .await
        .expect_err("the failing package must still fail the command");
    assert!(
        err.to_string().contains("jq") || err.to_string().contains("bottle"),
        "the original failure must be what the command reports: {err}"
    );

    let written = std::fs::read_to_string(&path).unwrap();
    let pins: serde_json::Value = serde_json::from_str(&written).unwrap();
    assert_eq!(
        pins["locks"]["brew:curl"], "2.0.0",
        "the pin that moved in the failed run was not re-recorded:\n{written}"
    );
    assert_eq!(
        pins["locks"]["brew:jq"], "1.0.0",
        "the pin of the package that did not move changed:\n{written}"
    );
}

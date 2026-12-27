//! `#531`: a miss mapped to a package the files already declare must write nothing, and taking a
//! miss back must not forget a bare declaration's manager lock.
//!
//! The post-map guard asked whether the *qualified* line (`brew:ripgrep`) was declared. A bare
//! `ripgrep` line does not match that target, so a duplicate was written — and when the apply
//! failed, `take_back_the_miss` handed the qualified declaration to a lock routine that strips
//! at the last colon, forgetting the remembered manager of the pre-existing bare line.

use crate::mock_providers::TestKernel;
use shall::core::bare_lock::BareLock;
use shall::core::executor::DryRunOutput;
use shall::core::ledger::LockFile;
use shall::verbs::declare::{forgettable_bare_name, handle_on_miss};

#[tokio::test]
async fn a_mapped_package_declared_bare_is_not_written_again() {
    let kernel = TestKernel::new().await;
    // One manager, so the mapped declaration is the same on every host.
    std::fs::write(kernel.tmp.path().join("priority"), "brew\n").unwrap();

    // The bare name is no manager's package; one manager names the package that ships it.
    kernel.mock_executor.set_response(
        "brew search -- shalltest-missing-prog",
        Ok(DryRunOutput::default().into()),
    );
    kernel.mock_executor.set_response(
        "brew which-formula shalltest-missing-prog",
        Ok(DryRunOutput {
            stdout: b"ripgrep\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );

    // The files already declare the package the miss maps to, bare, and the lock remembers
    // which manager that bare name resolved to.
    std::fs::write(kernel.tmp.path().join("modules/tools.txt"), "ripgrep\n").unwrap();
    std::fs::write(kernel.tmp.path().join("profiles/Main"), "use tools\n").unwrap();
    let layout = kernel.app.config.layout();
    std::fs::create_dir_all(layout.locks_dir()).unwrap();
    let lock_path = BareLock::path_in(&layout.locks_dir());
    let mut lock = BareLock::load(&lock_path).unwrap();
    lock.record("ripgrep", "cargo");
    lock.save(&lock_path).unwrap();

    let app = kernel.app.reconfigured(|c| c.declare.on_miss = true);
    let err = handle_on_miss(&app, "shalltest-missing-prog")
        .await
        .expect_err("the mapped package is already declared, so the miss must write nothing");

    let said = format!("{err:#}");
    assert!(
        said.contains("already declared"),
        "the refusal does not say the package is already declared: {said}"
    );
    assert_eq!(
        std::fs::read_to_string(kernel.tmp.path().join("modules/tools.txt")).unwrap(),
        "ripgrep\n",
        "a miss wrote a second declaration for a package the active files already declare"
    );
    let recorded: Vec<(String, String)> = BareLock::load(&lock_path)
        .unwrap()
        .entries()
        .map(|(name, backend)| (name.to_string(), backend.to_string()))
        .collect();
    assert!(
        recorded
            .iter()
            .any(|(name, backend)| name == "ripgrep" && backend == "cargo"),
        "the pre-existing bare declaration's remembered manager was forgotten: {recorded:?}"
    );
}

#[test]
fn a_withdrawn_mapped_miss_forgets_no_bare_lock_entry() {
    assert_eq!(
        forgettable_bare_name("rg", "apt:ripgrep"),
        None,
        "a mapped line is qualified, and stripping that backend would forget the remembered \
         manager of an unrelated bare `ripgrep` declaration"
    );
    assert_eq!(
        forgettable_bare_name("ripgrep", "ripgrep"),
        Some("ripgrep"),
        "a line written bare is the one whose remembered manager a withdrawal forgets"
    );
}

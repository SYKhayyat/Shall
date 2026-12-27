//! `#530`: the recovery command for a mapped miss must name the line the miss wrote.
//!
//! A miss for `rg` is mapped to a package that names it differently (`apt:ripgrep`), and the
//! line written is that qualified declaration. The final message that offers the way back
//! interpolated the program word instead, so it suggested `shall apply rg --delete`, which
//! matches no line at all.

use crate::mock_providers::TestKernel;
use shall::core::executor::DryRunOutput;
use shall::verbs::declare::handle_on_miss;

#[tokio::test]
async fn a_mapped_miss_recovery_names_the_declaration_it_wrote() {
    let kernel = TestKernel::new().await;
    // One manager, so the mapped declaration is the same on every host.
    std::fs::write(kernel.tmp.path().join("priority"), "brew\n").unwrap();

    // The bare name is not a package anyone has, and one manager names the package that ships it.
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

    // The mapped package is installed and recorded, and no program of the missed name is on
    // PATH: the shape the final message exists for.
    {
        let mut state = kernel.app.state.lock().await;
        state.add("brew", "ripgrep", None, Default::default(), "test", None);
    }
    kernel.mock_executor.set_response(
        "brew info --json=v1 -- ripgrep",
        Ok(DryRunOutput {
            stdout: br#"[{"name":"ripgrep","versions":{"stable":"14.0.0"},"installed":[{"version":"14.0.0","prefix":"/opt/homebrew/Cellar/ripgrep/14.0.0"}]}]"#
                .to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    kernel.mock_executor.set_machine_response(
        "brew list --versions",
        Ok(DryRunOutput {
            stdout: b"ripgrep 14.0.0\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    kernel.stub_the_pre_sync_snapshot().await;
    kernel.stub_the_snapshot_listing().await;

    let app = kernel.app.reconfigured(|c| {
        c.declare.on_miss = true;
        c.yes = true;
    });
    let err = handle_on_miss(&app, "shalltest-missing-prog")
        .await
        .expect_err("the mapped package is recorded, but its program is not on PATH");

    let said = format!("{err:#}");
    assert!(
        said.contains("shall apply brew:ripgrep --delete"),
        "the recovery command does not name the declaration the miss wrote, so it removes \
         nothing: {said}"
    );
    assert!(
        !said.contains("shall apply shalltest-missing-prog --delete"),
        "the recovery command names the missed program instead of the declared line: {said}"
    );
}

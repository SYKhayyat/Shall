//! A `--temp` delete asks whether the package is declared, which means reading `active` with
//! this run's variables. Read against the empty set, `when $role == travel` is an unknown key,
//! the active module list comes back empty, and a declared package is refused as undeclared.

use crate::mock_providers::TestKernel;
use shall::core::Output;
use shall::verbs::apply::{handle_apply, ApplyArgs};

#[tokio::test]
async fn a_temp_delete_under_a_variable_gated_active_line_is_not_refused() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path();
    std::fs::write(root.join("vars"), "role = travel\n").unwrap();
    std::fs::write(root.join("active"), "when $role == travel {\n  Main\n}\n").unwrap();
    std::fs::write(root.join("profiles/Main"), "use apps\n").unwrap();
    std::fs::write(root.join("modules/apps.txt"), "brew:orphan-pkg\n").unwrap();

    let lines = ["brew:orphan-pkg".to_string()];
    handle_apply(
        &kernel.app,
        ApplyArgs {
            declarations: &lines,
            delete: true,
            absent: false,
            into: None,
            temp: Some("2h"),
            out: Output::Human,
            confirmed: true,
        },
    )
    .await
    .expect(
        "a declared package under a variable-gated `active` line has something to come back to",
    );
}

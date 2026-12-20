use super::*;
use shall::core::executor::{fabricate_status, StdOutput};

/// `pacman -Qdtq` exits 1 with nothing on either stream when there is nothing to list. That
/// is an answer, not a failed query; a manager whose row does not declare that silence is an
/// answerless failure and must stay one.
#[tokio::test]
async fn a_silent_nonzero_is_no_orphans_only_where_the_row_says_so() {
    let run = |silence_is_none: bool| async move {
        let vfs = Arc::new(DashMap::new());
        let mock = Arc::new(MockExecutor::new(vfs.clone()));
        mock.set_response(
            "pacman -Qdtq",
            Ok(StdOutput {
                status: fabricate_status(1),
                stdout: Vec::new(),
                stderr: Vec::new(),
            }),
        );
        let exec = CommandExecutor::with_layer(true, false, mock, vfs, Arc::new(DashMap::new()));
        let mut core = apt_like_core_named("pacman", exec);
        core.config.orphan_dry_run = Some(OrphanDryRun {
            binary: None,
            args: vec!["-Qdtq".into()],
            removes_line_prefix: String::new(),
            silence_is_none,
        });
        GenericUpgradable {
            core: Arc::new(core),
        }
        .list_orphans()
        .await
    };

    let quiet = run(true).await;
    assert!(
        matches!(quiet, Ok(ref names) if names.is_empty()),
        "a row that declares silence-is-none must read exit 1 with no output as no orphans: {quiet:?}"
    );
    let strict = run(false).await;
    assert!(
        strict.is_err(),
        "a row without that declaration must not turn an answerless failure into an empty list: {strict:?}"
    );
}

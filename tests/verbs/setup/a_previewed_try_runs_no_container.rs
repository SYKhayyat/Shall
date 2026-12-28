use super::*;
use crate::mock_providers::TestKernel;

/// `shall --dry-run try` ignored the preview flag: its image-existence probe went through the
/// dry-run executor (which fabricates exit 0), and then it spawned the real container through
/// `supervised_status`. A preview must print the command it would run and spawn nothing.
#[tokio::test]
async fn a_previewed_try_runs_no_container() {
    let kernel = TestKernel::new().await;
    shall::core::dry_run::set(true);
    let outcome = handle_try(
        &kernel.app.config,
        &kernel.app.executor,
        Some("shall-it-ubuntu"),
    )
    .await;
    shall::core::dry_run::set(false);

    outcome.expect(
        "a previewed try must succeed by printing what it would run — not spawn a container \
         and not demand a container runtime",
    );
}

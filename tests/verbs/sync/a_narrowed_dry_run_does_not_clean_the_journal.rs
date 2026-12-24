use super::*;
use crate::mock_providers::TestKernel;
use shall::core::executor::DryRunOutput;
use shall::core::journal::{ActionStatus, JournalAction};
use shall::core::PackageSpec;
use shall::model::Landing;
use std::collections::HashSet;

/// A narrowed run whose plan is empty must not run maintenance under `--dry-run`: the journal
/// cleanup rewrites the WAL and ages in-progress entries out to Abandoned.
#[tokio::test]
async fn a_narrowed_dry_run_does_not_clean_the_journal() {
    let kernel = TestKernel::new().await;
    kernel.mock_executor.set_machine_response(
        "brew list --versions",
        Ok(DryRunOutput {
            stdout: b"htop 3.3\n".to_vec(),
            stderr: Vec::new(),
        }
        .into()),
    );
    for line in ["brew:htop", "service:nginx"] {
        kernel
            .app
            .declarations()
            .declare(line, None, Landing::Imperative)
            .await
            .expect("the fixture's declaration is written");
    }

    let spec = PackageSpec {
        name: "stale-pkg".into(),
        backend: "brew".into(),
        options: Default::default(),
        requires: Vec::new(),
        present: true,
    };
    let id = {
        let mut journal = kernel.app.journal.lock().await;
        let id = journal
            .record_start(JournalAction::Install(spec))
            .expect("the WAL entry is written");
        let old = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            - 5 * 60 * 60;
        journal.entries.get_mut(&id).unwrap().started_at_unix = old;
        id
    };

    let previewing = kernel.app.reconfigured(|c| c.dry_run = true);
    let keys = HashSet::from(["brew:htop".to_string()]);
    handle_named(&previewing, Output::Human, keys)
        .await
        .expect("the narrowed preview succeeds");

    let journal = kernel.app.journal.lock().await;
    assert_eq!(
        journal.entries.get(&id).map(|e| e.status),
        Some(ActionStatus::InProgress),
        "a narrowed --dry-run aged the journal entry out instead of leaving it alone"
    );
}

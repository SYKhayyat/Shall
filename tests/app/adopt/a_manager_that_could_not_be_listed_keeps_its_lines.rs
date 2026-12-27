//! **A manager that could not be listed has said nothing, not "it has none"** (`#505`).
//!
//! A full `adopt` rewrites `modules/adopted.txt` whole. When a manager's listing fails, its
//! previous lines used to look vanished and were pruned, so the next `sync` removed the packages
//! they declared. They are carried over verbatim instead, and the failed manager is named as
//! unanswered in the report a dry run prints.

use crate::mock_providers::TestKernel;
use super::*;
use shall::core::Error;

const MANIFEST: &str = "modules/adopted.txt";

struct Machine {
    kernel: TestKernel,
    mock: Arc<MockExecutor>,
    home: PathBuf,
}

impl Machine {
    async fn new(manifest: &str) -> Self {
        let kernel = TestKernel::new().await;
        let root = kernel.tmp.path().to_path_buf();
        std::fs::write(root.join("profiles/Main"), "use adopted\n").expect("a profile");
        std::fs::write(root.join(MANIFEST), manifest).expect("a manifest");
        let home = root.join("a-home");
        std::fs::create_dir_all(&home).expect("a home");
        let mock = Arc::new(MockExecutor::new(Arc::new(DashMap::new())));
        Self { kernel, mock, home }
    }

    fn manifest(&self) -> String {
        std::fs::read_to_string(self.kernel.tmp.path().join(MANIFEST)).unwrap_or_default()
    }

    fn adopter(&self, reg: Arc<BackendRegistry>) -> Adopter {
        let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
        let exec = CommandExecutor::with_layer(
            true,
            false,
            self.mock.clone(),
            vfs,
            Arc::new(DashMap::new()),
        );
        Adopter::new(
            over(reg),
            Arc::new(Mutex::new(StateRegistry::default())),
            &self.kernel.app.config,
            exec,
        )
        .at_home(&self.home)
    }

    async fn adopt(&self, reg: Arc<BackendRegistry>, scope: &AdoptScope) {
        self.adopter(reg)
            .adopt_scoped(scope)
            .await
            .expect("adopt writes");
    }
}

/// An apt whose manual listing fails this run.
fn failing_apt(mock: Arc<MockExecutor>) -> Arc<BackendRegistry> {
    mock.set_command_exists("apt", true);
    mock.set_response(
        "apt-mark showmanual",
        Err(Error::Io("simulated listing failure".to_string())),
    );
    registry_with(
        ManualListing::Command {
            binary: Some("apt-mark".into()),
            args: vec!["showmanual".into()],
            format: ManualFormat::BareNames,
        },
        mock,
    )
}

/// A full crawl must not read an unread manager as an empty one: its lines stay verbatim, and
/// the report names it.
#[tokio::test]
async fn a_manager_that_could_not_be_listed_keeps_its_previous_lines() {
    let machine = Machine::new("apt:jq\napt:curl\n").await;
    let reg = failing_apt(machine.mock.clone());

    let found = machine
        .adopter(reg.clone())
        .discover_scoped(&AdoptScope::default())
        .await
        .expect("the crawl finishes around a failed listing");
    assert!(
        found.unanswered.iter().any(|u| u.channel == "apt"),
        "the failed manager is recorded as unanswered: {:?}",
        found.unanswered
    );
    let report = found.nothing_to_adopt_report();
    assert!(
        report.contains("apt"),
        "the report a dry run prints names the manager it could not read: {report}"
    );

    machine.adopt(reg, &AdoptScope::default()).await;

    let after = machine.manifest();
    assert!(
        after.contains("apt:jq"),
        "the line from the unread manager is carried over verbatim: {after}"
    );
    assert!(
        after.contains("apt:curl"),
        "every line from the unread manager is carried over: {after}"
    );
}

/// A manager that could not list its repositories has said nothing about them either: its
/// previous `repo:` lines are carried over and it is named as unanswered.
#[tokio::test]
async fn a_manager_that_could_not_list_repositories_keeps_its_repo_lines() {
    let machine = Machine::new("repo:brew:tap\n").await;
    let reg = super::a_repository_a_line_can_name_is_offered_and_one_it_cannot_is_named::manager_listing_failing("brew");

    let found = machine
        .adopter(reg.clone())
        .discover_scoped(&AdoptScope::default())
        .await
        .expect("the crawl finishes around a failed repository listing");
    assert!(
        found.unanswered.iter().any(|u| u.channel == "brew"),
        "the failed repository manager is recorded as unanswered: {:?}",
        found.unanswered
    );

    machine.adopt(reg, &AdoptScope::default()).await;
    let after = machine.manifest();
    assert!(
        after.contains("repo:brew:tap"),
        "the previous repo line from an unread manager is kept: {after}"
    );
}

/// When some other channel still causes a rewrite, the unread manager's lines are carried into
/// the rewritten manifest instead of being silently dropped with the stale line.
#[tokio::test]
async fn a_rewrite_after_a_failed_listing_still_carries_its_lines() {
    let machine = Machine::new("apt:jq\nlink:./vimrc @target=~/.vimrc\n").await;
    let reg = failing_apt(machine.mock.clone());

    machine.adopt(reg, &AdoptScope::default()).await;

    let after = machine.manifest();
    assert!(
        after.contains("apt:jq"),
        "the unread manager's line survives the rewrite: {after}"
    );
    assert!(
        !after.contains("link:./vimrc"),
        "the stale link line a full crawl covers and did not find is pruned: {after}"
    );
}

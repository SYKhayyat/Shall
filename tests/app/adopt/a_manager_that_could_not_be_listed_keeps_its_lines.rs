//! **A manager that could not be listed has said nothing, not "it has none"** (`#505`).
//!
//! A full `adopt` rewrites `modules/adopted.txt` whole. When a manager's listing fails, its
//! previous lines used to look vanished and were pruned, so the next `sync` removed the packages
//! they declared. They are carried over verbatim instead, and the failed manager is named as
//! unanswered in the report a dry run prints.

use super::*;
use crate::mock_providers::TestKernel;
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

/// An `apt` whose package listing and repository listing answer separately, so one can fail
/// while the other is read.
fn apt_with_readings(
    mock: Arc<MockExecutor>,
    packages: std::result::Result<&str, Error>,
    repos: std::result::Result<&str, Error>,
) -> Arc<BackendRegistry> {
    let output = |out: &str| -> shall::core::Result<DryRunOutput> {
        Ok(DryRunOutput {
            stdout: out.as_bytes().to_vec(),
            stderr: vec![],
        })
    };
    mock.set_command_exists("apt", true);
    mock.set_response(
        "apt-mark showmanual",
        match packages {
            Ok(out) => output(out).map(Into::into),
            Err(e) => Err(e),
        },
    );
    mock.set_response(
        "apt source list",
        match repos {
            Ok(out) => output(out).map(Into::into),
            Err(e) => Err(e),
        },
    );
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let exec = CommandExecutor::with_layer(true, false, mock, vfs, Arc::new(DashMap::new()));
    let config = ManagerConfig {
        name: "apt".into(),
        binary: None,
        remove_binary: None,
        install_args: vec![],
        remove_args: vec![],
        list_args: vec![],
        manual: ManualListing::Command {
            binary: Some("apt-mark".into()),
            args: vec!["showmanual".into()],
            format: ManualFormat::BareNames,
        },
        essential_args: None,
        search_args: vec![],
        search_binary: None,
        enumerate_args: None,
        enumerate_binary: None,
        list_binary: None,
        upgrade_args: vec![],
        update_args: None,
        purge_args: None,
        orphan_dry_run: None,
        foreign_args: None,
        repo: Some(shall::backends::generic::RepoTemplates {
            add_args: vec![
                "source".into(),
                "add".into(),
                "{name}".into(),
                "{url}".into(),
            ],
            remove_args: Some(vec!["source".into(), "remove".into(), "{name}".into()]),
            list_args: Some(vec!["source".into(), "list".into()]),
            binary: None,
            list_binary: None,
            remove_binary: None,
            list_shape: shall::backends::generic::RepoListing::Columns,
        }),
        relations: Default::default(),
        clean_cache: None,
        version_pin: None,
        needs_root: false,
        is_exclusive: false,
        install_source_option: None,
        extra_probes: None,
        upgrade_reinstall_args: None,
        property_probes: Vec::new(),
        machine_list: None,
        outdated: None,
        search_source: SearchSource::Command,
        qualified_names: false,
    };
    let core = Arc::new(GenericBackendCore {
        name: "apt".into(),
        executor: exec,
        config,
        parser: Arc::new(shall::parsers::LambdaParser::new(
            |out: &str| shall::parsers::parse_bare_names(out, "plain"),
            |_q: &str| Vec::new(),
        )),
    });
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_queryable(Arc::new(GenericQueryable { core: core.clone() }))
            .with_repo_manager(Arc::new(shall::backends::generic::GenericRepoManager {
                core,
            }))
            .build(),
    ));
    Arc::new(reg)
}

/// A failed repository listing keeps only that manager's `repo:` lines, not its package lines
/// the successful package listing has just proved gone.
#[tokio::test]
async fn a_failed_repository_listing_keeps_only_the_repo_lines_of_that_manager() {
    let machine = Machine::new("apt:jq\nrepo:apt:deb-src\n").await;
    let reg = apt_with_readings(
        machine.mock.clone(),
        Ok(""),
        Err(Error::Io("simulated repository listing failure".into())),
    );

    let found = machine
        .adopter(reg.clone())
        .discover_scoped(&AdoptScope::default())
        .await
        .expect("the crawl finishes around a failed repository listing");
    assert!(
        found
            .unanswered
            .iter()
            .any(|u| u.channel == "apt" && u.kind == ChannelKind::Repo),
        "the failed repository listing is recorded as a repo channel: {:?}",
        found.unanswered
    );

    machine.adopt(reg, &AdoptScope::default()).await;
    let after = machine.manifest();
    assert!(
        after.contains("repo:apt:deb-src"),
        "the unread repository channel keeps its line: {after}"
    );
    assert!(
        !after.contains("apt:jq"),
        "the package listing was read and did not report jq, so its line is pruned: {after}"
    );
}

/// A failed package listing keeps only that manager's package lines, not its `repo:` lines the
/// successful repository listing has just proved gone.
#[tokio::test]
async fn a_failed_package_listing_keeps_only_the_package_lines_of_that_manager() {
    let machine = Machine::new("apt:jq\nrepo:apt:deb-src\n").await;
    let reg = apt_with_readings(
        machine.mock.clone(),
        Err(Error::Io("simulated listing failure".into())),
        Ok(""),
    );

    let found = machine
        .adopter(reg.clone())
        .discover_scoped(&AdoptScope::default())
        .await
        .expect("the crawl finishes around a failed listing");
    assert!(
        found
            .unanswered
            .iter()
            .any(|u| u.channel == "apt" && u.kind == ChannelKind::Package),
        "the failed package listing is recorded as a package channel: {:?}",
        found.unanswered
    );

    machine.adopt(reg, &AdoptScope::default()).await;
    let after = machine.manifest();
    assert!(
        after.contains("apt:jq"),
        "the unread package channel keeps its line: {after}"
    );
    assert!(
        !after.contains("repo:apt:deb-src"),
        "the repository listing was read and did not report it, so its line is pruned: {after}"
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

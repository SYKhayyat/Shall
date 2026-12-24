//! **A narrowed `adopt` must not drop the manifest lines it never looked at** (`II.9`).
//!
//! `modules/adopted.txt` is one file overwritten whole, so a run that read only one backend or
//! one channel still renders the whole manifest. Before this, `adopt apt` built that manifest
//! from the apt crawl alone: every line from every other channel vanished, and the next `sync`
//! undid them.
//!
//! The second test is the other half: a *full* crawl must prune a line whose package is gone
//! from the machine, or the manifest stops describing the machine as it is.

use super::*;

use crate::mock_providers::TestKernel;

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

    async fn adopt(&self, reg: Arc<BackendRegistry>, scope: &AdoptScope) {
        let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
        let exec = CommandExecutor::with_layer(
            true,
            false,
            self.mock.clone(),
            vfs,
            Arc::new(DashMap::new()),
        );
        let adopter = Adopter::new(
            over(reg),
            Arc::new(Mutex::new(StateRegistry::default())),
            &self.kernel.app.config,
            exec,
        )
        .at_home(&self.home);
        adopter.adopt_scoped(scope).await.expect("adopt writes");
    }
}

fn apt_listing(mock: Arc<MockExecutor>, names: &str) -> Arc<BackendRegistry> {
    mock.set_command_exists("apt", true);
    mock.set_response(
        "apt-mark showmanual",
        Ok(DryRunOutput {
            stdout: names.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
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

/// `adopt apt` reads apt and nothing else, but the manifest it writes is the whole file.
#[tokio::test]
async fn a_narrowed_adopt_keeps_the_lines_it_did_not_read() {
    let machine = Machine::new(
        "apt:jq\n\
         service:nginx@status=running\n\
         setting:kde/AnimationDurationFactor @value=0\n",
    )
    .await;
    let reg = apt_listing(machine.mock.clone(), "jq\ncurl\n");

    machine
        .adopt(
            reg,
            &AdoptScope {
                backends: vec!["apt".into()],
                ..Default::default()
            },
        )
        .await;

    let after = machine.manifest();
    assert!(after.contains("apt:jq"), "{after}");
    assert!(
        after.contains("apt:curl"),
        "the new find is written: {after}"
    );
    for kept in [
        "service:nginx@status=running",
        "setting:kde/AnimationDurationFactor @value=0",
    ] {
        assert!(
            after.contains(kept),
            "a narrowed run dropped a line from a channel it did not read: {kept}\n{after}"
        );
    }
}

/// A full crawl that finds an adopted package gone must write the manifest without it.
#[tokio::test]
async fn a_full_adopt_prunes_a_line_whose_package_vanished() {
    let machine = Machine::new("apt:jq\napt:curl\n").await;
    let reg = apt_listing(machine.mock.clone(), "jq\n");

    machine.adopt(reg, &AdoptScope::default()).await;

    let after = machine.manifest();
    assert!(
        after.contains("apt:jq"),
        "the package still on the machine stays declared: {after}"
    );
    assert!(
        !after.contains("apt:curl"),
        "a line whose package is gone is pruned, not left for the next sync to reinstall: {after}"
    );
}

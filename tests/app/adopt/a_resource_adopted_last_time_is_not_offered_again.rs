//! **`adopt` run twice takes nothing the second time, whatever channel the line came from**
//! (`#330`). `a_line_the_manifest_already_carries_is_not_adopted_again` says it for packages.
//!
//! Each test runs `adopt`, writes the manifest it rendered, and runs it again over an unchanged
//! machine. Two things must hold together: nothing is offered, and the manifest still carries
//! every line — it is rewritten whole, so a line left out is one the next `sync` undoes.

use super::*;

use crate::mock_providers::TestKernel;

const MANIFEST: &str = "modules/adopted.txt";

struct Machine {
    kernel: TestKernel,
    reg: Arc<BackendRegistry>,
    mock: Arc<MockExecutor>,
    home: PathBuf,
    scope: AdoptScope,
}

impl Machine {
    /// A machine with an empty home and a config whose profile reaches the manifest.
    async fn new(reg: Arc<BackendRegistry>) -> Self {
        let kernel = TestKernel::new().await;
        let root = kernel.tmp.path().to_path_buf();
        std::fs::write(root.join("profiles/Main"), "use adopted\n").expect("a profile");
        std::fs::write(root.join(MANIFEST), "").expect("a manifest");
        let home = root.join("a-home");
        std::fs::create_dir_all(&home).expect("a home");
        Self {
            kernel,
            reg,
            mock: Arc::new(MockExecutor::new(Arc::new(DashMap::new()))),
            home,
            scope: AdoptScope::default(),
        }
    }

    #[allow(dead_code)]
    fn answers(&self, command: &str, stdout: &str) {
        self.mock.set_response(
            command,
            Ok(DryRunOutput {
                stdout: stdout.as_bytes().to_vec(),
                stderr: vec![],
            }
            .into()),
        );
    }

    fn write(&self, file: &str, body: &str) {
        std::fs::write(self.kernel.tmp.path().join(file), body).expect("a config file");
    }

    async fn discover(&self) -> (Discovery, String) {
        let exec = CommandExecutor::with_layer(
            true,
            false,
            self.mock.clone(),
            Arc::new(DashMap::new()),
            Arc::new(DashMap::new()),
        );
        let adopter = Adopter::new(
            over(self.reg.clone()),
            Arc::new(Mutex::new(StateRegistry::default())),
            &self.kernel.app.config,
            exec,
        )
        .at_home(&self.home);
        let found = adopter
            .discover_scoped(&self.scope)
            .await
            .expect("the crawl");
        let manifest = adopter.render_manifest(&found, &HashMap::new());
        (found, manifest)
    }

    /// `adopt`, its manifest written, and `adopt` again.
    async fn adopt_twice(&self) -> ((Discovery, String), (Discovery, String)) {
        let first = self.discover().await;
        self.write(MANIFEST, &first.1);
        (first, self.discover().await)
    }
}

/// The declarations a manifest holds with this prefix, in the order it holds them.
fn lines<'a>(manifest: &'a str, prefix: &str) -> Vec<&'a str> {
    manifest.lines().filter(|l| l.starts_with(prefix)).collect()
}

#[tokio::test]
async fn a_repository() {
    let reg =
        super::a_repository_a_line_can_name_is_offered_and_one_it_cannot_is_named::manager_listing(
            "brew",
            "homebrew/core  https://github.com/Homebrew/homebrew-core\nme/tap  me/tap\n",
        );
    let ((first, before), (second, after)) = Machine::new(reg).await.adopt_twice().await;

    assert_eq!(first.repositories.len(), 2, "{first:?}");
    assert!(second.repositories.is_empty(), "{:?}", second.repositories);
    assert_eq!(lines(&before, "repo:").len(), 2, "{before}");
    assert_eq!(lines(&after, "repo:"), lines(&before, "repo:"), "{after}");
}

#[tokio::test]
async fn a_service() {
    let reg = super::the_services_the_os_runs_for_itself_are_reported_and_not_offered::registry_of_services(
        "nginx\nMSSQL$SQLEXPRESS\n",
    );
    let ((first, before), (second, after)) = Machine::new(reg).await.adopt_twice().await;

    assert_eq!(first.adopt.len(), 2, "{first:?}");
    assert!(second.adopt.is_empty(), "{:?}", second.adopt);
    assert_eq!(lines(&before, "service:").len(), 2, "{before}");
    assert_eq!(
        lines(&after, "service:"),
        lines(&before, "service:"),
        "{after}"
    );
}

/// The other half of the same question: a service declared by hand is the user's line, and a
/// second one in the manifest would keep the service running after they deleted theirs.
#[tokio::test]
async fn a_service_declared_by_hand_is_not_written_a_second_time() {
    let reg = super::the_services_the_os_runs_for_itself_are_reported_and_not_offered::registry_of_services(
        "nginx\n",
    );
    let machine = Machine::new(reg).await;
    machine.write("modules/web.txt", "service:nginx@status=running\n");
    machine.write("profiles/Main", "use web\nuse adopted\n");
    let (found, manifest) = machine.discover().await;

    assert!(found.adopt.is_empty(), "{:?}", found.adopt);
    assert!(lines(&manifest, "service:").is_empty(), "{manifest}");
    let skipped = found
        .skipped
        .iter()
        .find(|s| s.package.name == "nginx")
        .expect("the service is named as left out");
    assert!(skipped.reason.contains("web.txt"), "{}", skipped.reason);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link() {
    let machine = Machine::new(Arc::new(BackendRegistry::default())).await;
    // **Outside `$HOME` and inside a git working tree**: a link whose target stays under home
    // is a rearrangement (#171), and a file no repository tracks is not a kept dotfile (#59).
    let dots = machine.kernel.tmp.path().join("dotfiles");
    std::fs::create_dir_all(dots.join(".git")).expect("a dotfiles repository");
    std::fs::write(dots.join("vimrc"), "set nu\n").expect("a dotfile");
    std::os::unix::fs::symlink(dots.join("vimrc"), machine.home.join(".vimrc")).expect("a link");
    let ((first, before), (second, after)) = machine.adopt_twice().await;

    assert_eq!(first.links.len(), 1, "{first:?}");
    assert!(second.links.is_empty(), "{:?}", second.links);
    assert_eq!(lines(&before, "link:").len(), 1, "{before}");
    assert_eq!(lines(&after, "link:"), lines(&before, "link:"), "{after}");
}

// The rows of the firewall and settings tables these drive are Linux's own.
#[cfg(target_os = "linux")]
mod on_linux {
    use super::*;

    #[tokio::test]
    async fn a_firewall_rule() {
        let mut machine = Machine::new(Arc::new(BackendRegistry::default())).await;
        machine.scope.backends = vec!["firewall".into()];
        machine.mock.set_command_exists("ufw", true);
        machine.answers(
            "sudo -n ufw status verbose",
            "Status: active\nDefault: deny (incoming), allow (outgoing), disabled (routed)\n\n\
             To                         Action      From\n\
             --                         ------      ----\n\
             22/tcp                     ALLOW IN    Anywhere\n",
        );
        let ((first, before), (second, after)) = machine.adopt_twice().await;

        assert_eq!(first.firewall.len(), 3, "{first:?}");
        assert!(second.firewall.is_empty(), "{:?}", second.firewall);
        assert_eq!(lines(&before, "firewall:").len(), 3, "{before}");
        assert_eq!(
            lines(&after, "firewall:"),
            lines(&before, "firewall:"),
            "{after}"
        );
    }

    /// And the case that must still be offered: the line is there, and says something else.
    #[tokio::test]
    async fn a_setting_until_its_value_changes() {
        let machine = Machine::new(Arc::new(BackendRegistry::default())).await;
        machine.mock.set_command_exists("gsettings", true);
        machine.mock.set_command_exists("dconf", true);
        machine.answers(
            "dconf dump /",
            "[/org/gnome/desktop/interface]\nclock-format='24h'\n",
        );
        let read = "gsettings get org.gnome.desktop.interface clock-format";
        machine.answers(read, "'24h'");
        let ((first, before), (second, after)) = machine.adopt_twice().await;

        assert_eq!(first.settings.len(), 1, "{first:?}");
        assert!(second.settings.is_empty(), "{:?}", second.settings);
        assert_eq!(lines(&before, "setting:").len(), 1, "{before}");
        assert_eq!(lines(&after, "setting:"), lines(&before, "setting:"));

        machine.answers(read, "'12h'");
        let (third, _) = machine.discover().await;
        assert_eq!(
            third.settings.len(),
            1,
            "the value differs, so the next sync would undo it: {third:?}"
        );
    }
}

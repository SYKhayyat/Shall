//! **`adopt` and `check unmanaged` both ask whether your files already say it** (`#298`).
//!
//! The defect, found by dogfooding on NixOS rather than by reading: a machine adopted its twelve
//! hand-installed packages, and then
//!
//! ```text
//! $ shall check
//! -> unmanaged   12 package(s) `shall adopt` would take
//!                    run `shall adopt`
//! ```
//!
//! `adopt` again said *"Adopted 12 declaration(s)"* about lines it had written an hour earlier.
//! Follow the advice and you adopt for ever; the row can never go green.
//!
//! **Why the obvious fix is wrong.** `modules/adopted.txt` is a *snapshot*: `adopt` rewrites the
//! whole file from what it just found. A run that skipped the lines already in it would write a
//! manifest containing only the new ones, and the next `sync` would uninstall everything the
//! file used to hold (`II.9`). So the lines have to be written again — what must change is the
//! **count**: `check unmanaged` is documented as what `adopt` would take, and taking again is
//! not what rewriting a line means.
//!
//! The assertions below are the three ways this can go wrong: `adopt` reports work it is not
//! doing, `check unmanaged` never goes green, and the rewrite silently drops the line.

use super::*;

use shall::app::adopt::report;

use crate::mock_providers::TestKernel;

/// A machine over a hermetic config: `manifest` is what a previous `adopt` wrote, and `apt`
/// reports both `jq` and `curl` as chosen by hand.
async fn adopted_machine(manifest: &str) -> (Discovery, String) {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path();

    // The manifest a previous `adopt` wrote, and the profile that reaches it. Real files in the
    // kernel's hermetic config: the subject is what the *files* say, so a fixture that stubbed
    // the model would be asserting against its own stub.
    std::fs::write(root.join("modules/adopted.txt"), manifest).expect("a manifest");
    std::fs::write(root.join("profiles/Main"), "use adopted\n").expect("a profile");

    // **One mock for both halves.** The registry's backends answer through the executor they were
    // built with, and the adopter's own probes go through the executor it was given — a fixture
    // that stubbed one and handed the other a *real* executor asks a NixOS host whether `apt` is
    // there, and gets "no" (this test's first version discovered nothing at all that way).
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists("apt", true);
    mock.set_response(
        "apt-mark showmanual",
        Ok(DryRunOutput {
            stdout: b"jq\ncurl\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let reg = registry_with(
        ManualListing::Command {
            binary: Some("apt-mark".into()),
            args: vec!["showmanual".into()],
            format: ManualFormat::BareNames,
        },
        mock.clone(),
    );

    // **Only `jq` is recorded**, because only `jq` has been adopted: a package in the registry
    // that the manifest does not carry is one a *previous* run took and wrote somewhere else, and
    // discovery leaves those alone. The manifest line is what makes a recorded package the
    // manifest's; a hand-installed one is in neither.
    let mut state = StateRegistry::default();
    state.add("apt", "jq", None, Default::default(), "adopt", false);

    let config = Config {
        guard: shall::config::GuardSettings {
            protected_packages: vec![],
            ..Default::default()
        },
        ..(*kernel.app.config).clone()
    };
    let adopter = Adopter::new(over(reg), Arc::new(Mutex::new(state)), &config, exec);
    let found = adopter.discover().await.expect("the crawl");
    let manifest = adopter.render_manifest(&found, &HashMap::new());
    (found, manifest)
}

fn keys(pkgs: &[Package]) -> Vec<String> {
    pkgs.iter()
        .map(|p| format!("{}:{}", p.backend, p.name))
        .collect()
}

#[tokio::test]
async fn a_line_the_manifest_already_carries_is_written_again_but_not_adopted() {
    // One line adopted an hour ago, one installed by hand since.
    let (found, manifest) = adopted_machine("apt:jq\n").await;

    assert_eq!(
        keys(&found.adopt),
        vec!["apt:curl"],
        "only the package the manifest does not carry is a new declaration: {found:?}"
    );
    assert_eq!(
        keys(&found.already_declared),
        vec!["apt:jq"],
        "the line the manifest already carried is kept, not taken: {found:?}"
    );
    assert!(
        manifest.contains("apt:jq") && manifest.contains("apt:curl"),
        "the manifest is a snapshot: dropping the old line would uninstall jq on the next \
         sync:\n{manifest}"
    );
}

/// **The row a user reads.** This is the sentence that told a machine which had just adopted to
/// adopt again.
#[tokio::test]
async fn a_machine_that_has_already_adopted_reports_nothing_left_to_take() {
    // Every finding the previous run made is already in the file it wrote.
    let (found, _) = adopted_machine("apt:jq\napt:curl\n").await;

    assert_eq!(
        keys(&found.already_declared),
        vec!["apt:curl", "apt:jq"],
        "both lines are the manifest's own: {found:?}"
    );
    // **The row is asserted over the package half alone.** The same crawl reads the host's own
    // machines — `/etc/crontab`, the firewall, `$HOME` — and a CI runner has six cron entries
    // nobody here controls, so a machine-wide `nothing_to_write()` asserts the runner's
    // `/etc/cron.d` instead of this defect. (It passed on the box where it was written and
    // failed the first CI run: exactly the shape this comment exists to stop repeating.)
    let only_packages = Discovery {
        already_declared: found.already_declared.clone(),
        ..Default::default()
    };
    assert!(
        only_packages.nothing_to_write(),
        "a package channel that took nothing has nothing to write: {only_packages:?}"
    );
    let finding = report::finding(&only_packages);
    assert!(
        finding.ok,
        "the row must be ok, not an instruction: {finding:?}"
    );
    assert_eq!(finding.counts.get("unmanaged_packages"), Some(&0));
    assert!(
        finding.next.is_none(),
        "an ok row names no command to run: {finding:?}"
    );

    // And the real crawl agrees about its own part of it, whatever the host contributes.
    assert!(found.adopt.is_empty(), "nothing was taken: {found:?}");
    assert_eq!(
        report::counts(&found).get("unmanaged_packages"),
        Some(&0),
        "the real crawl still counts zero packages to adopt: {found:?}"
    );
}

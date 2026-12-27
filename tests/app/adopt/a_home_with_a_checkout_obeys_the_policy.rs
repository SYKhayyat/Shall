//! **A machine's managers, decided end to end against a real `git`** (`C66`, `#215`).
//!
//! The policy tests next door drive `decide` with a table of states; the clone tests in
//! `tests/app/apply/` drive a pin. This file is the join: a real `$HOME` with a real checkout,
//! the real crawl over it, and the lines that come out — because the seam between "git says the
//! tree is dirty" and "the manifest gets a line anyway" is where the person's setting is either
//! honoured or quietly ignored.
//!
//! **No process-wide `HOME` is touched.** The adopter is given the home to read
//! (`Adopter::at_home`), so these tests can run beside every other test in the binary instead of
//! serialising on an environment variable — which is how a test becomes a flake under load.

use std::path::{Path, PathBuf};

use shall::app::adopt::{qualify_checkouts, AdoptScope, Adopter, Discovery};
use shall::app::dotfiles::ShellManager;
use shall::config::Config;
use shall::core::CommandExecutor;

use crate::mock_providers::TestKernel;

fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("shall-manager-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

fn git(cwd: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .current_dir(cwd)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A home holding an `.oh-my-zsh` checkout of `github:me/omz`, clean and at its upstream.
/// Returns the home and the commit it is at.
fn home_with_a_checkout(name: &str) -> (PathBuf, String) {
    let home = workdir(name);
    let dir = home.join(".oh-my-zsh");
    std::fs::create_dir_all(&dir).expect("the checkout");
    git(&dir, &["init", "--quiet", "--initial-branch=main"]);
    git(
        &dir,
        &["remote", "add", "origin", "https://github.com/me/omz"],
    );
    std::fs::write(dir.join("oh-my-zsh.sh"), "# shell\n").expect("a file");
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    // The upstream the crawl asks about: `@{upstream}` resolves only with a tracking ref.
    git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&dir, &["branch", "--set-upstream-to=origin/main", "main"]);
    let sha = git(&dir, &["rev-parse", "HEAD"]);
    (home, sha)
}

/// The manager row `shell_managers.toml` would produce for `.oh-my-zsh`.
fn the_manager(home: &Path) -> (ShellManager, PathBuf) {
    (
        ShellManager {
            name: "oh-my-zsh".into(),
            kind: "framework".into(),
            path: ".oh-my-zsh".into(),
        },
        home.join(".oh-my-zsh"),
    )
}

/// The crawl, over a home given to it, with `[adopt]` set as the test wants.
async fn crawl(home: &Path, adopt: shall::config::declaration::AdoptSettings) -> Discovery {
    let kernel = TestKernel::new().await;
    let mut config = (*kernel.app.config).clone();
    config.adopt = adopt;
    // A **real** executor: the subject is what `git` answers about a real tree, and the kernel's
    // mock answers nothing, which is the same shape as "not a checkout".
    let adopter = Adopter::new(
        kernel.app.backends().await.clone(),
        kernel.app.state.clone(),
        &config,
        CommandExecutor::new(false, false),
    )
    .at_home(home);
    let mut found = Discovery::default();
    found.shell_managers.push(the_manager(home));
    qualify_checkouts(&adopter, &mut found).await;
    found
}

fn settings(
    dirty: Option<&str>,
    managers: Option<&str>,
) -> shall::config::declaration::AdoptSettings {
    shall::config::declaration::AdoptSettings {
        managers: managers.map(str::to_string),
        dirty_checkout: dirty.map(str::to_string),
        ..Default::default()
    }
}

/// **A clean checkout becomes a pinned line**, and the commit on it is the one that is there.
#[tokio::test]
async fn a_clean_checkout_becomes_a_pinned_clone_line() {
    let (home, sha) = home_with_a_checkout("clean");
    let found = crawl(&home, settings(None, None)).await;

    assert_eq!(
        found.clones,
        vec![format!("clone:github:me/omz @dir=.oh-my-zsh,rev={sha}")],
        "the line names the commit the checkout is at: {found:?}"
    );
    assert!(
        found.clones_left_out.is_empty(),
        "{:?}",
        found.clones_left_out
    );
}

/// The default: work in progress is named and nothing is written.
#[tokio::test]
async fn a_dirty_checkout_is_named_and_not_written() {
    let (home, _) = home_with_a_checkout("dirty-report");
    std::fs::write(home.join(".oh-my-zsh/WIP"), "half a change\n").expect("a file");

    let found = crawl(&home, settings(None, None)).await;

    assert!(found.clones.is_empty(), "{:?}", found.clones);
    assert_eq!(found.clones_left_out.len(), 1);
    assert!(
        found.clones_left_out[0].1.contains("uncommitted changes"),
        "{:?}",
        found.clones_left_out
    );
}

/// `declare` writes the line the address supports, and says nothing about the work it will not
/// contain — which is the trade the owner chose.
#[tokio::test]
async fn declare_writes_the_line_over_the_work_in_progress() {
    let (home, sha) = home_with_a_checkout("dirty-declare");
    std::fs::write(home.join(".oh-my-zsh/WIP"), "half a change\n").expect("a file");

    let found = crawl(&home, settings(Some("declare"), None)).await;

    assert_eq!(
        found.clones,
        vec![format!("clone:github:me/omz @dir=.oh-my-zsh,rev={sha}")],
        "`declare` is a decision to write it anyway"
    );
    assert!(
        found.clones_left_out.is_empty(),
        "{:?}",
        found.clones_left_out
    );
}

/// **`run:` runs the script the person supplied, in that checkout, and then the line is honest.**
/// The script here commits the work in progress, which is the one thing a person would do to make
/// a dirty tree reproducible.
#[tokio::test]
async fn run_makes_the_tree_honest_and_then_writes_the_line() {
    let (home, _) = home_with_a_checkout("dirty-run");
    std::fs::write(home.join(".oh-my-zsh/WIP"), "half a change\n").expect("a file");

    // The script lives in the **config repo**, which is what makes it travel with the machine.
    //
    // **The file is named and written for the platform that will run it** (`#295`'s Windows leg):
    // a `#!/bin/sh` file on Windows is `%1 is not a valid Win32 application` (os error 193), and
    // the test was green here and red on the Windows runner for exactly that reason. What `run:`
    // promises is "the script you supplied", so on Windows that is a `.cmd` and on Unix a shell
    // script — the same policy code path either way.
    std::fs::create_dir_all(home.join("scripts")).expect("a scripts directory");
    let (name, body) = if cfg!(windows) {
        (
            "scripts/commit.cmd",
            "@echo off\r\n\
             rem %1 is the checkout: Shall starts no shell to change directory.\r\n\
             cd /d %1 || exit /b 1\r\n\
             git -c user.email=t@example.invalid -c user.name=t add -A || exit /b 1\r\n\
             git -c user.email=t@example.invalid -c user.name=t commit -qm wip || exit /b 1\r\n\
             git update-ref refs/remotes/origin/main HEAD || exit /b 1\r\n",
        )
    } else {
        (
            "scripts/commit.sh",
            "#!/bin/sh\n\
             # `$1` is the checkout: Shall starts no shell to change directory.\n\
             cd \"$1\" || exit 1\n\
             git -c user.email=t@example.invalid -c user.name=t add -A || exit 1\n\
             git -c user.email=t@example.invalid -c user.name=t commit -qm 'wip' || exit 1\n\
             git update-ref refs/remotes/origin/main HEAD || exit 1\n",
        )
    };
    let script = home.join(name);
    std::fs::write(&script, body).expect("the script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("an executable script");
    }

    let kernel = TestKernel::new().await;
    let mut config = (*kernel.app.config).clone();
    config.config_root = home.clone();
    let policy = format!("run:{name}");
    config.adopt = settings(Some(&policy), None);
    let adopter = Adopter::new(
        kernel.app.backends().await.clone(),
        kernel.app.state.clone(),
        &config,
        CommandExecutor::new(false, false),
    )
    .at_home(&home);
    let mut found = Discovery::default();
    found.shell_managers.push(the_manager(&home));
    qualify_checkouts(&adopter, &mut found).await;

    assert_eq!(
        found.clones.len(),
        1,
        "the script committed the work, so the checkout is the address again: {found:?}"
    );
    let line = &found.clones[0];
    assert!(
        line.starts_with("clone:github:me/omz @dir=.oh-my-zsh,rev="),
        "{line}"
    );
    assert_ne!(
        line.rsplit('=').next().unwrap(),
        "",
        "the commit after the script is on the line: {line}"
    );
}

/// A manager the policy says is a package is a package line, and the directory is never read —
/// which is the whole point for `rustup`, whose home is not a checkout at all.
#[tokio::test]
async fn a_package_policy_does_not_look_at_the_directory() {
    let kernel = TestKernel::new().await;
    let home = workdir("no-checkout");
    let mut config = (*kernel.app.config).clone();
    config.adopt = settings(None, Some("package:cargo"));
    let adopter = Adopter::new(
        kernel.app.backends().await.clone(),
        kernel.app.state.clone(),
        &config,
        CommandExecutor::new(false, false),
    )
    .at_home(&home);

    let mut found = Discovery::default();
    found.shell_managers.push((
        ShellManager {
            name: "rustup".into(),
            kind: "version-manager".into(),
            path: ".rustup".into(),
        },
        home.join(".rustup"),
    ));
    qualify_checkouts(&adopter, &mut found).await;

    assert_eq!(found.clones, vec!["cargo:rustup".to_string()]);
    assert!(
        found.clones_left_out.is_empty(),
        "nothing to say about a directory this policy never reads: {:?}",
        found.clones_left_out
    );
}

/// **A run limited to one backend leaves the checkout alone.** `shall adopt apt` named a
/// backend, so the shell-manager pass — like the dotfile link pass — is not this run's business:
/// it must not add a `clone:` line to the manifest the person never asked about.
#[tokio::test]
async fn a_narrowed_adopt_leaves_the_checkout_alone() {
    let (home, _) = home_with_a_checkout("narrowed");
    let kernel = TestKernel::new().await;
    let mut config = (*kernel.app.config).clone();
    config.adopt = settings(None, None);
    let reg = std::sync::Arc::new(shall::backends::BackendRegistry::default());
    let backends = shall::app::Backends::new(
        reg,
        Ok(shall::model::priority::Priority::from_backends(
            Vec::<String>::new(),
        )),
    );
    let adopter = Adopter::new(
        backends,
        kernel.app.state.clone(),
        &config,
        CommandExecutor::new(false, false),
    )
    .at_home(&home);

    // The control: the same checkout is offered to a bare run, so its absence below is the
    // narrowing and not a fixture that never qualified.
    let mut all = Discovery::default();
    all.shell_managers.push(the_manager(&home));
    qualify_checkouts(&adopter, &mut all).await;
    assert_eq!(
        all.clones.len(),
        1,
        "the fixture checkout is an honest clone line: {all:?}"
    );

    let found = adopter
        .discover_scoped(&AdoptScope {
            backends: vec!["apt".into()],
            ..AdoptScope::default()
        })
        .await
        .expect("discovery");
    assert!(
        found.clones.is_empty(),
        "a run limited to apt must not write a clone line: {:?}",
        found.clones
    );
    assert!(
        found.shell_managers.is_empty(),
        "the shell-manager pass is not this run's business: {:?}",
        found.shell_managers
    );
}

/// The config type is what the settings come from, so a test that builds one by hand is a test
/// that the field is reachable where the crawl reads it.
#[test]
fn the_config_carries_the_adopt_table() {
    let config = Config::default();
    assert!(config.adopt.managers.is_none(), "the default is `checkout`");
    assert!(config.adopt.dirty_checkout.is_none());
}

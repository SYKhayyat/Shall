//! `#215`: what a `clone:` line does to a directory, and what it refuses to undo.
//!
//! **The refusal is the feature.** A checkout in `$HOME` is somebody's working tree: it can hold
//! uncommitted work, and it can be a fork whose commits the line's address has never seen. A
//! teardown that removed either is data loss dressed as convergence, so the tests below drive a
//! real `git` in a real temporary directory — the shape the rule is about cannot be faked from a
//! string table, because "is this a checkout of that URL" is `git`'s answer and not ours.

use shall::app::apply::checkouts::{self, Present};
use shall::core::CommandExecutor;

fn workdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("shall-clone-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A checkout at `dir` whose `origin` is `remote`, with one commit.
fn checkout(dir: &std::path::Path, remote: &str) {
    std::fs::create_dir_all(dir).expect("the checkout directory");
    git(dir, &["init", "--quiet"]);
    git(dir, &["remote", "add", "origin", remote]);
    std::fs::write(dir.join("README"), "hello\n").expect("a file to commit");
    git(dir, &["add", "."]);
    git(dir, &["commit", "--quiet", "-m", "first"]);
}

#[test]
fn a_forge_becomes_the_address_its_clone_needs() {
    assert_eq!(
        checkouts::url_for("github:ohmyzsh/ohmyzsh").unwrap(),
        "https://github.com/ohmyzsh/ohmyzsh"
    );
    assert_eq!(
        checkouts::url_for("codeberg:o/r").unwrap(),
        "https://codeberg.org/o/r"
    );
    // The escape for a self-hosted forge: the address is written out, because there is no word
    // for it in the grammar.
    assert_eq!(
        checkouts::url_for("any:https://git.example/o/r").unwrap(),
        "https://git.example/o/r"
    );
    assert!(checkouts::url_for("forgejo:o/r").is_err());
    assert!(
        checkouts::url_for("github:ohmyzsh").is_err(),
        "a forge is not a repository"
    );
}

#[test]
fn an_address_adopt_reads_becomes_the_name_a_line_carries() {
    // `adopt` reads a checkout's `origin` and has to spell it back, so the two mappings are
    // checked against each other: whatever a clone produced, `adopt` must name the same way.
    for name in ["github:ohmyzsh/ohmyzsh", "gitlab:o/r", "codeberg:o/r"] {
        let url = checkouts::url_for(name).unwrap();
        assert_eq!(
            checkouts::name_for(&url).as_deref(),
            Some(name),
            "`{url}` should spell back as `{name}`"
        );
    }
    // The ssh form a person's `origin` actually holds.
    assert_eq!(
        checkouts::name_for("git@github.com:ohmyzsh/ohmyzsh.git").as_deref(),
        Some("github:ohmyzsh/ohmyzsh")
    );
    // A self-hosted server has no word for its address, and a line that invented one would put
    // an address in the grammar: reported rather than offered.
    assert_eq!(checkouts::name_for("https://git.example/o/r"), None);
}

#[test]
fn a_destination_is_home_relative_unless_it_says_otherwise() {
    let home = shall::core::account::home().expect("this test needs a home directory");
    assert_eq!(checkouts::absolute(".oh-my-zsh"), home.join(".oh-my-zsh"));
    assert_eq!(checkouts::absolute("~/.oh-my-zsh"), home.join(".oh-my-zsh"));
    // Absolute in the platform's own spelling: `/opt/omz` is only rooted on Windows, not
    // absolute, and lands on the home's drive.
    let abs = if cfg!(windows) {
        "C:\\opt\\omz"
    } else {
        "/opt/omz"
    };
    assert_eq!(checkouts::absolute(abs), std::path::PathBuf::from(abs));
}

#[tokio::test]
async fn nothing_at_the_destination_is_something_to_clone_and_a_clean_checkout_is_left_alone() {
    let dir = workdir("state");
    let executor = CommandExecutor::new(false, false);

    assert_eq!(
        checkouts::state(&executor, &dir.join("absent")).await,
        Present::Missing
    );

    let checkout_dir = dir.join("omz");
    checkout(&checkout_dir, "https://github.com/ohmyzsh/ohmyzsh");
    match checkouts::state(&executor, &checkout_dir).await {
        Present::Checkout { remote, clean } => {
            assert_eq!(remote, "https://github.com/ohmyzsh/ohmyzsh");
            assert!(clean, "a checkout with nothing uncommitted is clean");
        }
        other => panic!("a fresh checkout read as {other:?}"),
    }

    // A plain directory is not a checkout, and cloning over it would replace whatever it is.
    let plain = dir.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(
        checkouts::state(&executor, &plain).await,
        Present::SomethingElse
    );
    assert!(
        checkouts::apply(&executor, &plain, "https://github.com/o/r", true)
            .await
            .is_err(),
        "a dry run refuses a destination that is not a checkout, rather than planning over it"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_teardown_removes_the_checkout_it_placed() {
    let dir = workdir("clean");
    let checkout_dir = dir.join("omz");
    let url = "https://github.com/ohmyzsh/ohmyzsh";
    checkout(&checkout_dir, url);
    let executor = CommandExecutor::new(false, false);

    checkouts::undo(&executor, &checkout_dir, url)
        .await
        .expect("a clean checkout of that address is the one this line placed");
    assert!(!checkout_dir.exists(), "it is gone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_checkout_with_uncommitted_work_is_never_removed() {
    let dir = workdir("dirty");
    let checkout_dir = dir.join("omz");
    let url = "https://github.com/ohmyzsh/ohmyzsh";
    checkout(&checkout_dir, url);
    std::fs::write(checkout_dir.join("README"), "edited\n").expect("uncommitted work");
    let executor = CommandExecutor::new(false, false);

    let refused = checkouts::undo(&executor, &checkout_dir, url)
        .await
        .expect_err("uncommitted work is not removed by a convergence");
    assert!(
        format!("{refused}").contains("uncommitted changes"),
        "the refusal says what would be lost: {refused}"
    );
    assert!(checkout_dir.exists(), "the tree is still there");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_checkout_of_another_repository_is_not_this_line_s_to_remove() {
    let dir = workdir("other");
    let checkout_dir = dir.join("omz");
    checkout(&checkout_dir, "https://github.com/someone-else/their-fork");
    let executor = CommandExecutor::new(false, false);

    let refused = checkouts::undo(
        &executor,
        &checkout_dir,
        "https://github.com/ohmyzsh/ohmyzsh",
    )
    .await
    .expect_err("a tree from another address was not placed by this line");
    let said = format!("{refused}");
    assert!(
        said.contains("not of") && said.contains("their-fork"),
        "the refusal names the address that is actually there: {said}"
    );
    assert!(checkout_dir.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_spellings_of_one_repository_are_one_repository() {
    // A person's `origin` is whichever they typed: the ssh form and the https form name the same
    // repository, and a teardown that compared the strings would refuse to remove what it placed.
    let dir = workdir("same");
    let checkout_dir = dir.join("omz");
    checkout(&checkout_dir, "git@github.com:ohmyzsh/ohmyzsh.git");
    let executor = CommandExecutor::new(false, false);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    runtime.block_on(async {
        checkouts::undo(
            &executor,
            &checkout_dir,
            "https://github.com/ohmyzsh/ohmyzsh",
        )
        .await
        .expect("the ssh spelling is the same repository");
    });
    assert!(!checkout_dir.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

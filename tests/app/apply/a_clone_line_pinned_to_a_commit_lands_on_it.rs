//! **A `clone:` line that names a commit lands on that commit** (`C66`, `#215`).
//!
//! Without a pin the line means "whatever the branch is the day you sync", so a machine rebuilt
//! a year later is the same *shape* and not the same code. `@rev=<sha>` is the difference, and it
//! cannot be tested from a string table: `git` decides whether a commit is fetchable, whether a
//! checkout is clean, and whether a move is safe. So these tests drive a real `git` against a
//! real local remote in a temporary directory.
//!
//! Four cases, and the fourth is the one that keeps the feature from being dangerous:
//!
//! - a fresh directory, pinned to the older of two commits, ends at that commit;
//! - `@rev=latest` ends at the tip, which is what an unpinned line always did;
//! - an existing clean checkout at another commit is moved, because the line names it;
//! - an existing checkout with work in it is **not** moved, and says so.

use shall::app::apply::checkouts;
use shall::core::CommandExecutor;

fn workdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("shall-pin-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

/// A path the clone is expected to create. **Not created here**: a plain directory at the
/// destination is `Present::SomethingElse`, which `apply` refuses rather than filling — so a
/// fixture that made it would be testing the refusal instead of the clone.
fn target(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("shall-pin-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn git(cwd: &std::path::Path, args: &[&str]) -> String {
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

/// A remote with two commits; answers `(url, older commit, tip)`.
fn remote_with_two_commits(name: &str) -> (String, String, String) {
    let root = workdir(name);
    let bare = root.join("remote.git");
    git(&root, &["init", "--quiet", "--bare", "remote.git"]);

    let seed = root.join("seed");
    std::fs::create_dir_all(&seed).expect("a seed checkout");
    git(&seed, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(seed.join("README"), "first\n").expect("a file");
    git(&seed, &["add", "."]);
    git(&seed, &["commit", "--quiet", "-m", "first"]);
    let older = git(&seed, &["rev-parse", "HEAD"]);

    std::fs::write(seed.join("SECOND"), "second\n").expect("a second file");
    git(&seed, &["add", "."]);
    git(&seed, &["commit", "--quiet", "-m", "second"]);
    let tip = git(&seed, &["rev-parse", "HEAD"]);

    git(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&seed, &["push", "--quiet", "origin", "main"]);
    // **A bare repository's HEAD still names `master` after a push to `main`**, and cloning one
    // whose HEAD points at a branch it does not have yields an empty repo: no HEAD, nothing to
    // rev-parse. Point it at what was pushed.
    git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    (bare.display().to_string(), older, tip)
}

fn head(dir: &std::path::Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

#[tokio::test]
async fn a_pinned_clone_lands_on_the_commit_the_line_names() {
    let (url, older, tip) = remote_with_two_commits("fresh");
    assert_ne!(older, tip, "the fixture has two different commits");
    let dir = target("fresh-target");
    let executor = CommandExecutor::new(false, false);

    checkouts::apply(&executor, &dir, &url, Some(&older), false)
        .await
        .expect("a commit the remote has is fetchable");

    assert_eq!(head(&dir), older, "the checkout is the commit asked for");
    assert!(
        dir.join("README").exists() && !dir.join("SECOND").exists(),
        "the second commit's file must not be there: this is the first commit"
    );
}

#[tokio::test]
async fn latest_is_the_branch_and_that_is_what_an_unpinned_line_did() {
    let (url, older, tip) = remote_with_two_commits("latest");
    let dir = target("latest-target");
    let executor = CommandExecutor::new(false, false);

    checkouts::apply(&executor, &dir, &url, Some("latest"), false)
        .await
        .expect("the branch clones as it always did");

    assert_eq!(head(&dir), tip, "`latest` is the tip");
    assert_ne!(head(&dir), older);
}

/// The declaration owns what it placed: a clean checkout of that address at another commit is
/// moved, because the line names one.
#[tokio::test]
async fn a_clean_checkout_is_moved_to_the_pinned_commit() {
    let (url, older, tip) = remote_with_two_commits("move");
    let dir = target("move-target");
    let executor = CommandExecutor::new(false, false);

    checkouts::apply(&executor, &dir, &url, Some("latest"), false)
        .await
        .expect("clone at the tip");
    assert_eq!(head(&dir), tip);

    checkouts::apply(&executor, &dir, &url, Some(&older), false)
        .await
        .expect("a clean checkout is the line's to move");

    assert_eq!(head(&dir), older, "the line asked for the older commit");
}

/// **And the one that matters.** A checkout with work in it is nobody's to move, whatever the
/// line says: the pin is a statement about what to *place*, not a licence to throw away changes.
#[tokio::test]
async fn a_checkout_with_work_in_it_is_left_where_it_is() {
    let (url, older, tip) = remote_with_two_commits("dirty");
    let dir = target("dirty-target");
    let executor = CommandExecutor::new(false, false);

    checkouts::apply(&executor, &dir, &url, Some("latest"), false)
        .await
        .expect("clone at the tip");
    std::fs::write(dir.join("WIP"), "not committed\n").expect("a file in progress");

    checkouts::apply(&executor, &dir, &url, Some(&older), false)
        .await
        .expect("a dirty checkout is not an error — it is left alone");

    assert_eq!(head(&dir), tip, "the commit must not move under the work");
    assert!(
        dir.join("WIP").exists(),
        "the uncommitted file is still there"
    );
}

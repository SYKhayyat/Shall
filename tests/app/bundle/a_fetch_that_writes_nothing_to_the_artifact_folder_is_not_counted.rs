use super::*;

/// `brew fetch` downloads into `$(brew --cache)`, not the working directory, and `pacman -Sw`
/// into `/var/cache/pacman/pkg`; both exited 0 with `.shall-bundle/artifacts/<backend>/`
/// empty and the package counted as fetched. The commands must land in `dest`, and a fetch
/// that writes nothing there must not be counted as fetched.
#[test]
fn a_fetch_that_writes_nothing_to_the_artifact_folder_is_not_counted() {
    // brew has no destination flag: its download is steered by HOMEBREW_CACHE.
    let env = offline_fetch_env("brew", "/d");
    assert!(
        env.iter()
            .any(|(k, v)| k == "HOMEBREW_CACHE" && v == "/d"),
        "brew fetch must be pointed at the artifact folder: {env:?}"
    );
    assert!(offline_fetch_env("apt", "/d").is_empty());

    // pacman takes its cache directory on the command line, ahead of the name.
    let (prog, args) = offline_fetch_command("pacman", "ripgrep", "/d").unwrap();
    assert_eq!(prog, "pacman");
    let cachedir = args.windows(2).position(|w| w[0] == "--cachedir");
    assert!(
        cachedir.is_some_and(|i| args[i + 1] == "/d"),
        "pacman must be told to write into the artifact folder: {args:?}"
    );
    assert_eq!(
        args.last().map(String::as_str),
        Some("ripgrep"),
        "the package name still follows the terminator"
    );

    // An exit 0 over an empty folder is not a fetched artifact.
    assert!(artifact_was_fetched(true, true));
    assert!(!artifact_was_fetched(true, false));
    assert!(!artifact_was_fetched(false, true));
    assert!(!artifact_was_fetched(false, false));
}

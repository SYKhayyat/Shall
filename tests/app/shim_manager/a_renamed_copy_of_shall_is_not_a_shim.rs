//! **A copy of this binary is not a shim, whatever it is called** (`#298`).
//!
//! Found while fetching tonight's release asset, which is the way anybody first holds the file:
//!
//! ```text
//! $ gh release download v0.9.2 -p 'shall-x86_64-unknown-linux-musl*'
//! $ chmod +x shall-x86_64-unknown-linux-musl && ./shall-x86_64-unknown-linux-musl --version
//! Error: Configuration error: <argument>: no package manager this line accepts has
//! `shall-x86_64-unknown-linux-musl`. tried nix, appimage, cargo, emacs, github, go, lvm,
//! nixos, web in order.
//! ```
//!
//! The shim mechanism reads `current_exe()`'s file name: anything that is not `shall` is a
//! request to run the package of that name. That is right for `shim:jq` deployed as `jq`, and it
//! is wrong for every copy of the binary somebody renames — the asset name, a version-suffixed
//! copy, a build artefact left in the target directory.
//!
//! The rule is a prefix rather than an exact match so the *published assets* and any suffix a
//! person invents are covered; the cost is that a shim for a package literally called
//! `shall-something` is not reachable by this route.

use super::*;

use shall::app::shim_manager::is_a_shim_name;

/// The two shapes a copy of this file takes, plus the plain name it ships under.
#[test]
fn a_name_beginning_shall_is_this_binary_and_not_a_shim() {
    for name in [
        "shall",
        "shall-x86_64-unknown-linux-musl",
        "shall-aarch64-apple-darwin",
        "shall-x86_64-pc-windows-msvc",
        "shall-0.9.2",
    ] {
        assert!(
            !is_a_shim_name(name),
            "`{name}` is a copy of this binary, so it must run as Shall"
        );
    }
}

/// And the mechanism itself still works: a shim is named after the package it runs.
#[test]
fn a_name_that_is_not_shall_is_a_shim() {
    for name in ["jq", "ripgrep", "node", "python3", "code"] {
        assert!(
            is_a_shim_name(name),
            "`{name}` names a package, so it runs the shim of that name"
        );
    }
}

/// The `.exe` is stripped before the question is asked, so a Windows copy is answered the same
/// way as a Linux one — the same reason the hijack lowercases the name.
#[test]
fn the_suffix_does_not_decide_it() {
    assert!(!is_a_shim_name(
        "shall-x86_64-pc-windows-msvc".trim_end_matches(".exe")
    ));
    assert!(is_a_shim_name("jq.exe".trim_end_matches(".exe")));
}

//! `install.sh` skipped checksum verification whenever `sha256sum` was missing, so a macOS
//! install (which ships `shasum -a 256`, not `sha256sum`) installed a published binary
//! unchecked, even with `SHALL_INSTALL_SHA256` pinned. The installer must use a portable
//! SHA-256 tool and refuse the download when none exists.

use super::*;

#[test]
fn the_shell_installer_verifies_without_sha256sum_and_refuses_when_no_tool_exists() {
    let sh = read_source("scripts/install.sh");
    assert!(
        sh.contains("shasum -a 256"),
        "install.sh still cannot hash with macOS's `shasum`: no sha256sum there means no check"
    );
    assert!(
        !sh.contains("skipping the checksum check"),
        "install.sh still skips the checksum and installs the unverified download"
    );
    let no_tool = sh
        .find("no SHA-256 tool")
        .expect("install.sh must say when it has no way to verify the download");
    let after = &sh[no_tool..];
    assert!(
        after.contains("refusing the unverified") && after.contains("return 1"),
        "a download nobody could verify must be refused and return non-zero"
    );
}

//! Both installers offered `adopt` on a clean machine, before `shall init` had written the
//! `priority` file `adopt` needs; under `set -eu` the failed `adopt` also ended `install.sh`
//! before its final line. The offer must be gated on the config repo existing, the adopt call
//! must not abort the installer when it fails, and an uninitialised machine must be pointed at
//! `shall init`.

use super::*;

#[test]
fn the_shell_installer_gates_adopt_on_an_initialised_config() {
    let sh = read_source("scripts/install.sh");
    let health = sh
        .find("check health")
        .expect("install.sh runs the health check");
    let path = sh
        .find("CONFIG_ROOT=\"$(\"$SHALL\" path")
        .expect("install.sh never asks the binary for the config root");
    let gate = sh
        .find("[ -f \"$CONFIG_ROOT/priority\" ]")
        .expect("install.sh offers adopt without checking for the priority file");
    let adopt = sh
        .find("    \"$SHALL\" adopt ||")
        .expect("install.sh's adopt can abort the script under `set -eu`");
    assert!(health < path && path < gate && gate < adopt);
    assert!(
        sh.contains("run \\`shall init\\`, then \\`shall adopt\\`"),
        "install.sh never points an uninitialised machine at `shall init`"
    );
    assert!(
        sh.contains("done. Try \\`shall init\\` to create your config."),
        "install.sh's closing line still recommends check/sync on a machine with no config"
    );
}

#[test]
fn the_powershell_installer_gates_adopt_on_an_initialised_config() {
    let ps1 = read_source("scripts/install.ps1");
    let health = ps1
        .find("check health")
        .expect("install.ps1 runs the health check");
    let path = ps1
        .find("& $shall path")
        .expect("install.ps1 never asks the binary for the config root");
    let gate = ps1
        .find("Test-Path (Join-Path $configRoot 'priority')")
        .expect("install.ps1 offers adopt without checking for the priority file");
    let adopt = ps1
        .find("& $shall adopt")
        .expect("install.ps1 never offers adopt");
    assert!(health < path && path < gate && gate < adopt);
    assert!(
        ps1.contains("$LASTEXITCODE -ne 0"),
        "install.ps1 ignores a failed adopt"
    );
    assert!(
        ps1.contains("run 'shall init', then 'shall adopt'"),
        "install.ps1 never points an uninitialised machine at `shall init`"
    );
    assert!(
        ps1.contains("done. Try 'shall init' to create your config."),
        "install.ps1's closing line still recommends check/sync on a machine with no config"
    );
}

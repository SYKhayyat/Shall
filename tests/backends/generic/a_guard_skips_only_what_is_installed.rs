//! The guard an exported script runs, run by a real shell against a real listing (`#334`).
#![cfg(unix)]

use super::*;
use std::io::Write;

/// dpkg's listing on a stock Debian with `cowsay` added and `nano` removed: `vim` itself is not
/// there, though three packages have it in their name. `libc6` is listed for two architectures
/// and `libc6-dev` provides the virtual `libc-dev`.
const LISTING: &str = "\
installed cowsay amd64 3.03+dfsg2-8
installed vim-common amd64 2:9.1.0016-1
installed vim-runtime amd64 2:9.1.0016-1
installed vim-tiny amd64 2:9.1.0016-1
config-files nano 7.2-1
triggers-pending man-db amd64 2.12.0-4
installed libc6 amd64 2.39-0ubuntu8.7
installed libc6 i386 2.39-0ubuntu8.7
installed libc6-dev amd64 2.39-0ubuntu8.7 libc-dev
installed tzdata all 2024a-2ubuntu1
";

/// An apt whose listing is a file, so that the guard's own `list` command can run anywhere.
fn apt_listing(
    parser: Arc<dyn shall::parsers::OutputParser>,
) -> (GenericInstallable, tempfile::NamedTempFile) {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(LISTING.as_bytes()).unwrap();
    let vfs = Arc::new(DashMap::new());
    let mut core = apt_like_core(Arc::new(MockExecutor::new(vfs.clone())), vfs);
    core.config.install_args = vec!["install".into(), "-y".into()];
    core.config.remove_args = vec!["remove".into(), "-y".into()];
    core.config.list_binary = Some("cat".into());
    core.config.list_args = vec![file.path().to_string_lossy().into_owned()];
    core.parser = parser;
    let core = Arc::new(core);
    (GenericInstallable { core }, file)
}

fn specs(names: &[&str]) -> Vec<PackageSpec> {
    names
        .iter()
        .map(|n| PackageSpec {
            name: n.to_string(),
            backend: "apt".into(),
            ..Default::default()
        })
        .collect()
}

/// Whether the script would run the command: `unless` runs it on success, otherwise on failure.
fn runs(command: &PlannedInstall) -> bool {
    let Some(guard) = &command.guard else {
        return true;
    };
    let status = std::process::Command::new(&guard.binary)
        .args(&guard.args)
        .status()
        .unwrap();
    status.success() == guard.unless
}

#[test]
fn an_install_is_skipped_only_when_every_package_is_installed() {
    let (apt, _file) = apt_listing(Arc::new(shall::parsers::apt::AptParser));
    let installs = |names: &[&str]| runs(&apt.planned_installs(&specs(names)).unwrap()[0]);

    assert!(installs(&["vim"]), "vim-common is not vim");
    assert!(installs(&["nano"]), "a removed package is not installed");
    assert!(installs(&["cowsay", "vim"]), "one of the two is missing");
    assert!(!installs(&["cowsay"]));
    assert!(!installs(&["cowsay", "man-db"]));
}

#[test]
fn a_removal_runs_only_when_a_package_is_installed() {
    let (apt, _file) = apt_listing(Arc::new(shall::parsers::apt::AptParser));
    let removes = |names: &[&str]| runs(&apt.planned_removals(&specs(names)).unwrap()[0]);

    assert!(removes(&["cowsay"]));
    assert!(removes(&["vim", "cowsay"]));
    assert!(!removes(&["vim"]));
    assert!(!removes(&["nano"]));
}

/// An architecture-qualified or virtual declaration is found when the package that answers it
/// is installed — the same match `sync` makes, asked by the shell instead of the planner.
#[test]
fn an_architecture_or_virtual_declaration_is_met_by_the_package_that_answers_it() {
    let (apt, _file) = apt_listing(Arc::new(shall::parsers::apt::AptParser));
    let installs = |names: &[&str]| runs(&apt.planned_installs(&specs(names)).unwrap()[0]);
    let removes = |names: &[&str]| runs(&apt.planned_removals(&specs(names)).unwrap()[0]);

    assert!(!installs(&["libc6:i386"]), "the i386 libc6 is installed");
    assert!(!installs(&["libc-dev"]), "libc6-dev provides libc-dev");
    assert!(
        !installs(&["tzdata:arm64"]),
        "an `all` package answers any architecture"
    );
    assert!(
        removes(&["libc6:i386"]),
        "the removal of libc6:i386 is installed"
    );
    assert!(
        removes(&["libc-dev"]),
        "the removal of libc-dev is installed"
    );
    assert!(
        installs(&["libc6:s390x"]),
        "dpkg lists no libc6 for s390x, so that install still runs"
    );
}

/// A listing nothing here reads exactly must never cost an install or a removal.
#[test]
fn a_listing_without_a_filter_lets_the_command_run() {
    let (apt, _file) = apt_listing(Arc::new(LambdaParser::new(|_| Ok(vec![]), |_| vec![])));
    let install = &apt.planned_installs(&specs(&["vim"])).unwrap()[0];
    assert!(install.guard.is_none(), "{:?}", install.guard);
    assert!(runs(&apt.planned_removals(&specs(&["cowsay"])).unwrap()[0]));
}

/// A machine without `awk` cannot say what is installed, which is not the same as nothing.
#[test]
fn a_filter_that_cannot_run_lets_the_command_run() {
    let (apt, _file) = apt_listing(Arc::new(
        LambdaParser::new(|_| Ok(vec![]), |_| vec![])
            .with_names_filter(Some("a-program-this-machine-does-not-have")),
    ));
    assert!(runs(&apt.planned_installs(&specs(&["cowsay"])).unwrap()[0]));
    assert!(runs(&apt.planned_removals(&specs(&["cowsay"])).unwrap()[0]));
}

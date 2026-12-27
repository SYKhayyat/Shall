// C40: `adopt` offers the repositories this machine's managers list — and offers only the ones a
// `repo:` line can describe, because that line carries one string which the applying half hands
// to the manager as both its name and its source.

use super::*;
use shall::core::manager::RepoManager;

/// A manager that lists `name source` columns, as `brew source list` and `scoop bucket list` do.
pub(super) fn manager_listing(name: &str, listing: &str) -> Arc<BackendRegistry> {
    manager_listing_adding(
        name,
        listing,
        vec![
            "source".into(),
            "add".into(),
            "--name".into(),
            "{name}".into(),
            "--arg".into(),
            "{url}".into(),
        ],
    )
}

/// The same, with the manager's own add command spelled out — which is what decides whether a
/// `repo:` line may carry `@url=` (`#214`): a row whose `add_args` never substitute `{url}` takes
/// a name and nothing else, and the address has nowhere to go.
fn manager_listing_adding(
    name: &str,
    listing: &str,
    add_args: Vec<String>,
) -> Arc<BackendRegistry> {
    manager_registry(
        name,
        Ok(DryRunOutput {
            stdout: listing.as_bytes().to_vec(),
            stderr: vec![],
        }
        .into()),
        add_args,
    )
}

/// A manager whose repository listing fails this run (`#505`): it has said nothing, not "none".
pub(super) fn manager_listing_failing(name: &str) -> Arc<BackendRegistry> {
    manager_registry(
        name,
        Err(shall::core::Error::Io(
            "simulated repository listing failure".to_string(),
        )),
        vec![
            "source".into(),
            "add".into(),
            "--name".into(),
            "{name}".into(),
            "--arg".into(),
            "{url}".into(),
        ],
    )
}

fn manager_registry(
    name: &str,
    response: Result<shall::core::executor::StdOutput>,
    add_args: Vec<String>,
) -> Arc<BackendRegistry> {
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_command_exists(name, true);
    mock.set_response(&format!("{} source list", name), response);
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let config = ManagerConfig {
        name: name.into(),
        binary: None,
        remove_binary: None,
        install_args: vec![],
        remove_args: vec![],
        list_args: vec![],
        manual: ManualListing::AllInstalled,
        essential_args: None,
        search_args: vec![],
        search_binary: None,
        enumerate_args: None,
        enumerate_binary: None,
        list_binary: None,
        upgrade_args: vec![],
        update_args: None,
        purge_args: None,
        orphan_dry_run: None,
        foreign_args: None,
        repo: Some(shall::backends::generic::RepoTemplates {
            add_args,
            remove_args: Some(vec![
                "source".into(),
                "remove".into(),
                "--name".into(),
                "{name}".into(),
            ]),
            list_args: Some(vec!["source".into(), "list".into()]),
            binary: None,
            list_binary: None,
            remove_binary: None,
            list_shape: shall::backends::generic::RepoListing::Columns,
        }),
        relations: Default::default(),
        clean_cache: None,
        version_pin: None,
        needs_root: false,
        is_exclusive: false,
        install_source_option: None,
        extra_probes: None,
        upgrade_reinstall_args: None,
        property_probes: Vec::new(),
        machine_list: None,
        outdated: None,
        search_source: SearchSource::Command,
        qualified_names: false,
    };
    let core = Arc::new(GenericBackendCore {
        name: name.into(),
        executor: exec,
        config,
        parser: Arc::new(shall::parsers::LambdaParser::new(
            |out: &str| shall::parsers::parse_bare_names(out, "plain"),
            |_q: &str| Vec::new(),
        )),
    });
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_queryable(Arc::new(GenericQueryable { core: core.clone() }))
            .with_repo_manager(Arc::new(shall::backends::generic::GenericRepoManager {
                core,
            }))
            .build(),
    ));
    Arc::new(reg)
}

fn adopter(reg: Arc<BackendRegistry>) -> Adopter {
    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(true, false, mock, vfs, Arc::new(DashMap::new()));
    let config = Config::default();
    Adopter::new(
        over(reg),
        Arc::new(Mutex::new(StateRegistry::default())),
        &config,
        exec,
    )
}

#[tokio::test]
async fn a_repository_whose_address_differs_from_its_name_is_offered_with_both() {
    // **`#214`: the line carries both strings now.** `brew source list` prints
    // `homebrew/core  https://github.com/Homebrew/homebrew-core`, and a line carrying one string
    // for both would re-add the repository at an address that does not exist. A source that is
    // its own name is still the plain line it always was — the option appears only where the two
    // differ, so a manifest written before this ruling is still what this writes.
    let m = adopter(manager_listing(
        "brew",
        "homebrew/core        https://github.com/Homebrew/homebrew-core\n\
         https://mirror.example/tap    https://mirror.example/tap\n",
    ));
    let found = m.discover_scoped(&AdoptScope::default()).await.unwrap();

    let offered: Vec<(String, String)> = found
        .repositories
        .iter()
        .map(|r| (r.spec.clone(), r.source.clone()))
        .collect();
    assert_eq!(
        offered,
        vec![
            (
                "homebrew/core".to_string(),
                "https://github.com/Homebrew/homebrew-core".to_string()
            ),
            (
                "https://mirror.example/tap".to_string(),
                "https://mirror.example/tap".to_string()
            ),
        ],
        "both are offered, each with the address its manager printed"
    );
    assert!(
        found.skipped.iter().all(|s| s.package.backend != "repo"),
        "nothing is left unspelled now that a line can hold two strings: {:?}",
        found.skipped
    );

    let manifest = m.render_manifest(&found, &HashMap::new());
    assert!(
        manifest
            .lines()
            .any(|l| l == "repo:brew:homebrew/core @url=https://github.com/Homebrew/homebrew-core"),
        "the tap is written with its address: {manifest}"
    );
    assert!(
        manifest
            .lines()
            .any(|l| l == "repo:brew:https://mirror.example/tap"),
        "and a repository whose name is its address keeps the plain line: {manifest}"
    );
    assert!(
        !manifest
            .lines()
            .any(|l| l == "repo:brew:https://mirror.example/tap @url=https://mirror.example/tap"),
        "spelling the default out loud would make the same repository two lines: {manifest}"
    );

    // And it round-trips: what the manifest writes is what the grammar reads, with the address
    // intact — a line whose `@url=` came back as something else would add the wrong repository.
    for line in manifest.lines().filter(|l| l.starts_with("repo:")) {
        let parsed = shall::config::grammar::statement::parse(
            &shall::config::grammar::Origin::argument(),
            line,
            &|n: &str| n == "brew",
        )
        .unwrap_or_else(|e| panic!("the manifest wrote a line the grammar refuses: {line}: {e}"));
        assert!(!parsed.key().is_empty());
    }
}

#[tokio::test]
async fn a_manager_that_takes_no_address_is_named_rather_than_given_one() {
    // The other direction of `#214`'s ruling: where the manager's own add command substitutes no
    // `{url}`, a repository with two strings still has no line — and the reason says which
    // manager, which name and which address, because "cannot spell it" is the sentence this
    // repository keeps replacing with the actual reason.
    let m = adopter(manager_listing_adding(
        "brew",
        "homebrew/core        https://github.com/Homebrew/homebrew-core\n",
        vec!["source".into(), "add".into(), "{name}".into()],
    ));
    let found = m.discover_scoped(&AdoptScope::default()).await.unwrap();

    assert!(
        found.repositories.is_empty(),
        "a manager that reads no address gets no line: {:?}",
        found.repositories
    );
    let named = found
        .skipped
        .iter()
        .find(|s| s.package.name == "homebrew/core")
        .expect("the one that differs is reported, not silently dropped");
    assert!(
        named.reason.contains("takes no address")
            && named
                .reason
                .contains("https://github.com/Homebrew/homebrew-core"),
        "the reason names the manager, the name and the address: {}",
        named.reason
    );
}

#[tokio::test]
async fn a_manager_that_cannot_list_its_repositories_is_named_rather_than_read_as_empty() {
    // `apt` has no repository listing at all (`repo: None`), so its answer is an
    // error. An error is not "no repositories": a manifest that says nothing about apt's
    // sources reads as a machine with none, and a PPA nobody declared is exactly the missing
    // line V.253 argues about.
    let m = adopter(Arc::new(BackendRegistry::default()));
    let found = m.discover_scoped(&AdoptScope::default()).await.unwrap();
    assert!(found.repositories.is_empty());
}

#[tokio::test]
async fn user_added_refuses_by_name_where_this_host_has_no_base_rows() {
    // `--user-added` subtracts the base repositories a distribution ships, which
    // `repo_base.toml` keeps for some families and not others. Where this host's family has no
    // rows the flag must refuse by name — never offer everything under a label promising a
    // filter — and where it has rows it must not refuse. The answer is the host's, so the test
    // asks the same question the product does rather than assuming one: it used to assume a
    // refusal, which held on a NixOS desk and failed on every Ubuntu runner.
    let expected =
        shall::app::adopt::base_repositories_for(shall::config::parser::distro_family().as_deref());
    let m = adopter(Arc::new(BackendRegistry::default()));
    let scope = AdoptScope {
        user_added: true,
        user_only: true,
        ..AdoptScope::default()
    };
    let found = m.discover_scoped(&scope).await.unwrap();

    assert!(
        found.repositories.is_empty(),
        "a machine with no manager offers no repository: {:?}",
        found.repositories
    );
    let refusal = found
        .skipped_backends
        .iter()
        .find(|(name, _)| name == "repo");
    match expected {
        Err(why) => {
            let got = refusal.expect("the refusal is reported");
            assert_eq!(got.1, why, "the refusal is the one the base table gives");
            assert!(got.1.contains("--user-added"), "the reason names the flag");
        }
        Ok(_) => assert!(
            refusal.is_none(),
            "a family with base rows is filtered, not refused: {refusal:?}"
        ),
    }
}

/// A source that refused is said whether or not anything else was left alone: on a family with
/// no base rows, `--user-added` refuses, and a second adopt with nothing new to write printed
/// "Nothing to adopt" and dropped the refusal, because the reasons rode on the left-alone list.
#[test]
fn nothing_to_adopt_still_names_every_source_that_said_why() {
    use shall::app::adopt::Discovery;
    let refusal = || {
        (
            "repo".to_string(),
            "refuses rather than answering".to_string(),
        )
    };
    let left = || shall::app::adopt::Skipped {
        package: Package::new("base-files", "apt"),
        reason: "protected".to_string(),
        declared_package: false,
    };

    let mut only_refused = Discovery::default();
    only_refused.skipped_backends.push(refusal());
    let mut only_left = Discovery::default();
    only_left.skipped.push(left());
    let mut both = Discovery::default();
    both.skipped_backends.push(refusal());
    both.skipped.push(left());
    let neither = Discovery::default();

    for (case, found, refused, left_alone) in [
        ("only a refusal", &only_refused, true, false),
        ("only left alone", &only_left, false, true),
        ("both", &both, true, true),
        ("neither", &neither, false, false),
    ] {
        assert!(found.nothing_to_write(), "{case}");
        let said = found.nothing_to_adopt_report();
        assert!(said.starts_with("Nothing to adopt"), "{case}: {said}");
        assert_eq!(
            said.contains("  repo: refuses rather than answering"),
            refused,
            "{case}: {said}"
        );
        assert_eq!(
            said.contains("Nothing taken from: 1"),
            refused,
            "{case}: {said}"
        );
        assert_eq!(said.contains("Left alone: 1"), left_alone, "{case}: {said}");
    }
}

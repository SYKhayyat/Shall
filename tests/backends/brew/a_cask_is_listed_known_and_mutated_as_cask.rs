use super::*;
use shall::core::executor::DryRunOutput;

fn stdout(text: &str) -> Result<shall::core::executor::StdOutput> {
    Ok(DryRunOutput {
        stdout: text.as_bytes().to_vec(),
        stderr: vec![],
    }
    .into())
}

fn cask_json(token: &str, installed_versions: &[&str]) -> String {
    let versions: Vec<String> = installed_versions
        .iter()
        .map(|v| format!("{:?}", v))
        .collect();
    format!(
        r#"{{"formulae":[],"casks":[{{"token":{:?},"installed_versions":[{}]}}]}}"#,
        token,
        versions.join(",")
    )
}

/// A declared cask is installed by the same declaration as a formula, and `brew search` and
/// `brew outdated` both read casks — so the installed listing, the manual listing and `info`
/// must see one too. `brew list --versions` alone lists formulae only.
#[tokio::test]
async fn a_cask_is_in_the_installed_listing_and_the_manual_listing() {
    let (mock, core) = mocked();
    mock.set_response("brew list --versions", stdout("jq 1.7\n"));
    mock.set_response("brew list --versions --cask", stdout("firefox 141.0\n"));
    mock.set_response("brew leaves", stdout("jq\n"));
    mock.set_response("brew list --cask", stdout("firefox\n"));

    let query = BrewQueryable { core: core.clone() };
    let installed = query.fetch_installed().await.unwrap();
    let firefox = installed
        .iter()
        .find(|p| p.name == "firefox")
        .unwrap_or_else(|| panic!("an installed cask is missing from the listing: {installed:?}"));
    assert_eq!(firefox.version.as_deref(), Some("141.0"));
    assert!(installed.iter().any(|p| p.name == "jq"), "{installed:?}");

    let manual = query.list_manual().await.unwrap();
    assert!(
        manual.iter().any(|p| p.name == "firefox"),
        "`brew leaves` has no cask entry, so the cask listing supplies it: {manual:?}"
    );
    assert!(manual.iter().any(|p| p.name == "jq"), "{manual:?}");
}

/// `brew info --json=v1` answers about formulae; a cask gets no formula record, so `info`
/// must read the cask record or an installed cask is never reported as installed.
#[tokio::test]
async fn info_reads_an_installed_cask_record() {
    let (mock, core) = mocked();
    // A spoken non-zero exit: `run_output` hands this back as an empty answer, which is the
    // "not a formula" the cask lookup below answers.
    mock.set_response(
        "brew info --json=v1 -- firefox",
        Ok(DryRunOutput::faulted(
            "No available formula with the name \"firefox\"",
        )),
    );
    mock.set_response(
        "brew info --json=v2 --cask -- firefox",
        stdout(&cask_json("firefox", &["141.0"])),
    );

    let found = BrewQueryable { core }
        .info("firefox")
        .await
        .unwrap()
        .expect("an installed cask is reported as installed");
    assert_eq!(found.name, "firefox");
    assert_eq!(found.version.as_deref(), Some("141.0"));
}

/// Homebrew refuses a cask token without `--cask` ("No available formula…"), so the mutating
/// verbs have to route a cask to the cask shelf.
#[tokio::test]
async fn a_cask_is_installed_and_removed_with_the_cask_flag() {
    let (mock, core) = mocked();
    let cask = cask_json("firefox", &["141.0"]);
    mock.set_response("brew info --json=v2 --cask -- firefox", stdout(&cask));
    mock.set_response("brew install --cask -- firefox", stdout(""));
    mock.set_response("brew uninstall --cask -- firefox", stdout(""));

    let spec = PackageSpec {
        name: "firefox".into(),
        backend: "brew".into(),
        ..Default::default()
    };
    BrewInstallable { core: core.clone() }
        .install(&[spec], false)
        .await
        .unwrap();
    BrewInstallable { core: core.clone() }
        .remove(
            &["firefox".to_string()],
            false,
            crate::harness::reaped_for_a_test(shall::app::sync::guard::GuardScope::Remove).await,
        )
        .await
        .unwrap();

    let calls = mock.get_calls().await;
    assert!(
        calls.iter().any(|c| c == "brew install --cask -- firefox"),
        "a cask was not installed through `--cask`: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|c| c == "brew uninstall --cask -- firefox"),
        "a cask was not removed through `--cask`: {calls:?}"
    );
}

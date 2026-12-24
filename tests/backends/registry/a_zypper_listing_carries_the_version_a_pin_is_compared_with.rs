//! `zypper search --installed-only` has no version column, so a zypper listing carried none:
//! an `@version` line was `Missing` on every sync and `list --outdated` never saw a zypper
//! package. rpm's database is what zypper installs into, and it answers with the version.
use super::*;
use shall::core::executor::{DryRunOutput, MockExecutor};
use shall::core::Queryable;

/// The listing argv zypper's row sends: rpm's query format, through the same reader and name
/// filter dnf uses.
const ZYPPER_LISTING: &str = "rpm -qa --queryformat %{NAME}|%{VERSION}-%{RELEASE}\n";

#[tokio::test]
async fn a_zypper_listing_carries_the_installed_version() {
    let vfs: Arc<dashmap::DashMap<std::path::PathBuf, String>> = Arc::new(dashmap::DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.set_response(
        ZYPPER_LISTING,
        Ok(DryRunOutput {
            stdout: b"bash|5.2.21-1.1\njq|1.8.2-1.3\n".to_vec(),
            stderr: vec![],
        }
        .into()),
    );
    let exec = CommandExecutor::with_layer(
        true,
        false,
        mock.clone(),
        vfs,
        Arc::new(dashmap::DashMap::new()),
    );
    let mut reg = BackendRegistry::new();
    register_zypper(&mut reg, &exec);
    let q = reg
        .get("zypper")
        .and_then(|b| b.as_queryable().cloned())
        .expect("zypper is queryable");

    let jq = q
        .info("jq")
        .await
        .expect("the listing is read")
        .expect("jq is installed");
    assert_eq!(
        jq.version.as_deref(),
        Some("1.8.2-1.3"),
        "the version a `@version` declaration is compared with must come from the listing"
    );
    // The name the planner looks for is the bare one, with no version or architecture attached.
    assert!(q.info("bash").await.unwrap().is_some());
}

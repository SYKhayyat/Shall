//! A `[sync] continue_past` list that names `permanent` is the file spelling of
//! `--keep-going` for a bad name, so it must split the batch the same way. A single command
//! carrying `jq`, `real-pkg` and `no-such-pkg-zzz` fails every member when the repository does
//! not carry the third; one package per command loses only that one.

use super::*;
use std::sync::Mutex as StdMutex;

struct RefusingTheBadName {
    calls: AtomicUsize,
    widest: AtomicUsize,
    commands: StdMutex<Vec<Vec<String>>>,
    listings: shall::core::installed::InstalledListings,
}

const BAD: &str = "no-such-pkg-zzz";

#[async_trait::async_trait]
impl BackendCore for RefusingTheBadName {
    fn name(&self) -> &str {
        "apt"
    }
    fn is_available(&self) -> bool {
        true
    }
    fn probes(&self) -> Vec<String> {
        Vec::new()
    }
    fn needs_root(&self) -> bool {
        false
    }
    async fn check_health(&self) -> Result<HealthReport> {
        Ok(HealthReport {
            status: HealthStatus::Ok,
            message: None,
        })
    }
}

#[async_trait::async_trait]
impl Installable for RefusingTheBadName {
    async fn install(&self, specs: &[PackageSpec], _sudo: bool) -> Result<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.widest.fetch_max(specs.len(), Ordering::SeqCst);
        let names: Vec<String> = specs.iter().map(|s| s.name.clone()).collect();
        self.commands.lock().unwrap().push(names.clone());
        if names.iter().any(|n| n == BAD) {
            Err(Error::command_failed_absent(format!(
                "E: Unable to locate package {BAD}"
            )))
        } else {
            Ok(())
        }
    }
    async fn remove(
        &self,
        _names: &[String],
        _sudo: bool,
        _reaped: shall::app::sync::guard::Reaped,
    ) -> Result<()> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl Queryable for RefusingTheBadName {
    fn installed_cache(&self) -> (&shall::core::installed::InstalledListings, &str) {
        (&self.listings, "apt")
    }
    async fn fetch_installed(&self) -> Result<Vec<Package>> {
        Ok(Vec::new())
    }
    async fn list_manual(&self) -> Result<Vec<Package>> {
        Ok(Vec::new())
    }
    async fn info(&self, _name: &str) -> Result<Option<Package>> {
        Ok(None)
    }
}

#[tokio::test]
async fn a_policy_that_carries_past_permanent_does_not_batch() {
    let backend = Arc::new(RefusingTheBadName {
        calls: AtomicUsize::new(0),
        widest: AtomicUsize::new(0),
        commands: StdMutex::new(Vec::new()),
        listings: shall::core::installed::InstalledListings::new(),
    });
    let mut registry = BackendRegistry::new();
    registry.register(Arc::new(
        BackendCapabilities::builder(backend.clone())
            .with_installable(backend.clone())
            .with_queryable(backend.clone())
            .build(),
    ));

    let mut graph = StableDiGraph::new();
    for name in ["jq", "real-pkg", BAD] {
        graph.add_node(GraphAction::Install(spec("apt", name)));
    }

    let tmp = tempfile::tempdir().unwrap();
    let config = shall::config::Config::default();
    let journal = Arc::new(Mutex::new(
        Journal::at(tmp.path().join("journal.jsonl")).unwrap(),
    ));
    let diagnostics = shall::app::diagnostics::FailureDiagnosticEngine::init(&config).await;
    let mut tx = Transaction::with_config(
        graph,
        Arc::new(registry),
        journal,
        Arc::new(diagnostics),
        Arc::new(config),
        TransactionConfig {
            auto_rollback: false,
            max_retries: 0,
            continue_past: ContinuePast::Kinds(Kinds {
                permanent: true,
                ..Kinds::NONE
            }),
            ..TransactionConfig::patient()
        },
    )
    .guarded_by(crate::harness::reaped_for_a_test(shall::app::sync::guard::GuardScope::Sync).await);

    let results = tx
        .execute_with_telemetry()
        .await
        .expect("a policy that names `permanent` carries the round past it");

    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        3,
        "each install must be its own command so one bad name cannot take the good ones down"
    );
    assert_eq!(backend.widest.load(Ordering::SeqCst), 1);
    let outcome = |name: &str| {
        results
            .iter()
            .find(|r| r.package_name == name)
            .unwrap_or_else(|| panic!("{name} missing from the report"))
            .result
            .is_ok()
    };
    assert!(
        outcome("jq"),
        "the installable member beside the bad name was lost"
    );
    assert!(
        outcome("real-pkg"),
        "the installable member beside the bad name was lost"
    );
    assert!(!outcome(BAD), "the repository does not carry this name");
}

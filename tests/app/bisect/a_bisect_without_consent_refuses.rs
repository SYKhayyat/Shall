use super::*;
use crate::mock_providers::MockSnapshotProvider;
use shall::core::SnapshotManager;

/// An unconfirmed bisect used to warn and return success, which a script could not tell from
/// a bisect that ran. It is the same `Error::Refused` the other confirmation-gated verbs use,
/// and the global `--yes` position must count too.
#[tokio::test]
async fn a_bisect_without_consent_is_a_refusal_not_success() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("bisect-refused");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut config = Config::sandboxed(&dir);

    let provider = MockSnapshotProvider::new();
    provider.add_historical_snapshot("a", 2).await;
    provider.add_historical_snapshot("b", 1).await;
    let manager = SnapshotManager::with_provider(Box::new(provider));

    let err = bisect(&config, &manager, "exit 0", false)
        .await
        .expect_err("an unconfirmed bisect returned success");
    assert!(
        matches!(err, Error::Refused(_)),
        "an unconfirmed bisect was not the documented refusal: {err:?}"
    );
    assert!(
        err.to_string().contains("--yes"),
        "the refusal did not name `--yes`: {err}"
    );

    // `--yes` before the subcommand lands in `config.yes`; it has to count as consent.
    config.yes = true;
    bisect(&config, &manager, "exit 0", false)
        .await
        .expect("the global `--yes` was ignored");
}

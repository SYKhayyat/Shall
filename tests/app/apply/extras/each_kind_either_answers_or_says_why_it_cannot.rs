use super::*;

/// **Which kinds the probe can answer, stated as an assertion rather than as a `_` arm.**
///
/// `None` means *unverifiable*, and unverifiable **places** — so a kind falling through
/// here is re-applied on every sync for ever. That used to be a `_ => None` at the bottom
/// of a `match` on a `&str`, where a kind arrived by omission and nobody had to say why.
/// The dispatch is exhaustive over `ResourceKind` now; this pins the answers it gives, so
/// changing one is a visible decision.
#[tokio::test]
async fn each_kind_either_answers_or_says_why_it_cannot() {
    let config = Arc::new(shall::config::Config::default());
    let reg = BackendRegistry::new();
    let exec = CommandExecutor::new(false, false);
    let mut opts = Options::default();
    opts.insert("value", "1");

    let key: ExtraKey = "schedule:nightly".parse().expect("well formed");
    assert_eq!(
        in_effect(
            &config,
            &reg,
            &exec,
            &Statement::Schedule("nightly".into(), opts.clone()),
            &key
        )
        .await,
        None,
        "`schedule:nightly` is documented as unverifiable; if that changed, say so here"
    );

    // `firewall:` answers from the adapter's listing. With no firewall on the machine there is
    // nothing to read, and that is still `None`. A mock, so the answer does not depend on which
    // firewall the machine running the suite happens to have.
    let kernel = crate::mock_providers::TestKernel::new().await;
    for absent in ["ufw", "firewall-cmd", "netsh"] {
        kernel.mock_executor.set_command_exists(absent, false);
    }
    let key: ExtraKey = "firewall:22/tcp".parse().expect("well formed");
    assert_eq!(
        in_effect(
            &config,
            &reg,
            &kernel.app.executor,
            &Statement::Firewall("22/tcp".into(), opts.clone()),
            &key
        )
        .await,
        None,
        "with no firewall detected there is no listing to answer from"
    );

    // `repo:` left this list too: it answers from the manager's own listing, the one the apply
    // loop reads before it adds (`a_repository_the_manager_already_lists_is_not_added_again`).
    // With no manager registered there is no listing to read, and that is still `None`.
    let key: ExtraKey = "repo:apt:ppa:x/y".parse().expect("well formed");
    assert_eq!(
        in_effect(
            &config,
            &reg,
            &exec,
            &Statement::Repo {
                backend: "apt".into(),
                spec: "ppa:x/y".into(),
                options: Default::default(),
            },
            &key
        )
        .await,
        None,
        "a manager this machine does not register has no listing to answer from"
    );

    // `setting:` left it first (J2). It answers from the store now, and
    // what it still cannot answer it reports as unanswerable rather than as absent: a key
    // whose name is not `SCHEMA/KEY` addresses nothing, and a store this machine does not
    // run has no value to compare. Both place, which is what they did before.
    let key: ExtraKey = "setting:dark".parse().expect("well formed");
    assert_eq!(
        in_effect(
            &config,
            &reg,
            &exec,
            &Statement::Setting("dark".into(), opts.clone()),
            &key
        )
        .await,
        None,
        "`dark` is not `SCHEMA/KEY`, so it addresses no key in any store"
    );
    // A line with no `@value=` is invalid and the installer refuses it by name. Answering
    // here would be answering for a declaration that is never going to apply.
    let key: ExtraKey = "setting:org.gnome.x/theme".parse().expect("well formed");
    assert_eq!(
        in_effect(
            &config,
            &reg,
            &exec,
            &Statement::Setting("org.gnome.x/theme".into(), Options::default()),
            &key
        )
        .await,
        None,
    );

    // A key whose kind is not a keyword at all — a package line's `backend:name` — cannot
    // even be built now, which is the point of the type: `ExtraKey` refuses it at the parse.
    assert_eq!("apt:jq".parse::<ExtraKey>(), Err(()));
}

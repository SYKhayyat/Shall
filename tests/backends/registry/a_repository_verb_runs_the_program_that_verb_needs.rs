use super::*;
use shall::core::executor::DryRunOutput;

/// dnf's repository listing: the drop-ins, read out of their files.
const DNF_CAT: &str = "sh -c cat /etc/yum.repos.d/*.repo 2>/dev/null";

fn stdout_of(text: &str) -> shall::core::Result<shall::core::executor::StdOutput> {
    Ok(DryRunOutput {
        stdout: text.as_bytes().to_vec(),
        stderr: vec![],
    }
    .into())
}

/// What dnf's removal runs: the stanza script, with the id and the address as its operands.
fn dnf_remove_argv(name: &str, url: &str) -> String {
    format!("sh -c {DNF_REMOVE_REPO} dnf {name} {url}")
}

/// Adding a repository, removing one and listing them are three commands, and a row may
/// name a different program for each.
///
/// **The argv table drives `install` and `remove` and nothing else**, so a repository verb
/// has never been in it — which is how apt spent months running `apt add-apt-repository`,
/// a command apt refuses (`S44`). Converting `dnf` and `pacman` to rows put two more
/// three-program managers on that path: dnf adds with its own plugin and removes a stanza
/// with `sh`, and pacman writes both through `sh` and reads through `pacman-conf`. Each
/// combination is asserted here, because "it compiled" says nothing about which program ran.
#[tokio::test]
async fn a_repository_verb_runs_the_program_that_verb_needs() {
    use dashmap::DashMap;
    use shall::core::executor::MockExecutor;

    type Registrar = fn(&mut BackendRegistry, &CommandExecutor);
    for (name, register) in [
        ("dnf", register_dnf as Registrar),
        ("pacman", register_pacman),
    ] {
        let vfs = Arc::new(DashMap::new());
        let mock = Arc::new(MockExecutor::new(vfs.clone()));

        let exec =
            CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
        let mut reg = BackendRegistry::new();
        register(&mut reg, &exec);
        let rm = reg
            .get(name)
            .and_then(|b| b.as_repo_manager().cloned())
            .unwrap_or_else(|| panic!("{name} manages no repositories"));

        // **Every command this manager's two verbs send, stated rather than fallen through**
        // (`#162`). The repo verbs write files through `sh -c`, `rm` and a manager's own plugin, so
        // the answers are the empty success they read before. Split by manager because each
        // iteration builds its own mock — one list for both would leave half of it dead.
        let argv: Vec<String> = if name == "dnf" {
            vec![
                "dnf config-manager --add-repo https://example.invalid/r".to_string(),
                dnf_remove_argv("shallprobe", "https://example.invalid/r"),
                DNF_CAT.to_string(),
            ]
        } else {
            PACMAN_REPO_ARGV.iter().map(|s| s.to_string()).collect()
        };
        for a in &argv {
            mock.set_response(a, Ok(DryRunOutput::default().into()));
        }
        if name == "dnf" {
            // The removal resolves the declared address from the drop-ins, so the listing has
            // to answer with the repository that was added.
            mock.set_response(
                DNF_CAT,
                stdout_of("[shallprobe]\nbaseurl=https://example.invalid/r\n"),
            );
        }

        rm.add_repo("shallprobe", "https://example.invalid/r", false)
            .await
            .unwrap_or_else(|e| panic!("{name} add_repo: {e}"));
        rm.remove_repo("shallprobe", None, false, removal_token().await)
            .await
            .unwrap_or_else(|e| panic!("{name} remove_repo: {e}"));
        let _ = rm.list_repos().await;

        let calls = mock.get_calls().await;
        let want: Vec<String> = if name == "dnf" {
            vec![
                "dnf config-manager --add-repo https://example.invalid/r".to_string(),
                dnf_remove_argv("shallprobe", "https://example.invalid/r"),
                DNF_CAT.to_string(),
            ]
        } else {
            PACMAN_REPO_ARGV.iter().map(|s| s.to_string()).collect()
        };
        for w in &want {
            assert!(
                calls.iter().any(|c| c == w),
                "{name}: no call was `{w}` — it ran {calls:?}"
            );
        }
    }

    // The name lands in a path, so it is validated as a path segment — which is what both
    // hand-written modules did and the shared repo path did not, because until these two
    // became rows no row put a name in a path.
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    // The control's own commands, stated rather than fallen through (`#162`): removing a real
    // name that is not Shall's prefix runs the manager's listing and its removal exactly as the
    // probed name does.
    mock.set_response(
        DNF_CAT,
        stdout_of("[epel]\nbaseurl=https://example.invalid/epel\n"),
    );
    mock.set_response(
        &dnf_remove_argv("epel", "https://example.invalid/epel"),
        Ok(DryRunOutput::default().into()),
    );
    let mut reg = BackendRegistry::new();
    register_dnf(&mut reg, &exec);
    let rm = reg.get("dnf").unwrap().as_repo_manager().unwrap().clone();
    for escape in ["../../etc/cron.d/x", "..", "", "a/b"] {
        assert!(
            rm.remove_repo(escape, None, false, removal_token().await)
                .await
                .is_err(),
            "`{escape}` became part of the repository removal unchallenged"
        );
    }
    assert!(
        mock.get_calls().await.is_empty(),
        "a refused repository name still ran something: {:?}",
        mock.get_calls().await
    );
    // The control: a real name still works, so this is not a check that refuses everything.
    rm.remove_repo("epel", None, false, removal_token().await)
        .await
        .expect("a plain name");
}

/// Every argv pacman's two repo verbs send: both files through `sh -c`, and the listing.
const PACMAN_REPO_ARGV: [&str; 3] = [
    "sh -c set -e; printf '[%s]\\nServer = %s\\n' 'shallprobe' 'https://example.invalid/r' > '/etc/pacman.d/shall-shallprobe.conf'; grep -qxF 'Include = /etc/pacman.d/shall-shallprobe.conf' /etc/pacman.conf || printf '\\n%s\\n' 'Include = /etc/pacman.d/shall-shallprobe.conf' >> /etc/pacman.conf",
    "sh -c set -e; rm -f '/etc/pacman.d/shall-shallprobe.conf'; f=/etc/pacman.conf; { grep -vxF -- 'Include = /etc/pacman.d/shall-shallprobe.conf' \"$f\" || [ $? -eq 1 ]; } > \"$f.shall\"; cat \"$f.shall\" > \"$f\"; rm -f \"$f.shall\"",
    "pacman-conf --repo-list",
];

//! P9: `repo add` and `repo remove` are compound verbs — a declaration is written and the
//! repository phase applies exactly that line. They used to call the manager directly and leave
//! no line, so the next `sync` could not reproduce the machine and `--dry-run` had nothing to
//! preview as a declaration.

#[cfg(target_os = "linux")]
#[test]
fn repo_add_and_remove_write_and_remove_their_declaration() {
    use crate::harness::Fixture;
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("audit-repo-p9");
    f.write("priority", "apt\n");
    let stubs = f.root.join("stubs");
    std::fs::create_dir_all(&stubs).unwrap();
    let log = f.root.join("repo.log");
    let scripts = [
        (
            "apt",
            "#!/bin/sh\nexit 0\n".to_string(),
        ),
        (
            "sudo",
            format!(
                "#!/bin/sh\nif [ \"$1\" = \"-n\" ]; then shift; fi\nif [ \"$1\" = \"-v\" ]; then exit 0; fi\necho \"sudo $*\" >> '{}'\nexec \"$@\"\n",
                log.display()
            ),
        ),
        (
            "add-apt-repository",
            format!(
                "#!/bin/sh\necho \"add $*\" >> '{}'\nexit 0\n",
                log.display()
            ),
        ),
    ];
    for (name, body) in scripts {
        let path = stubs.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let (out, code) = f.run_with_path(
        &stubs,
        &[
            "repo",
            "add",
            "myrepo",
            "https://example.com/repo",
            "--backend",
            "apt",
        ],
    );
    assert_eq!(code, 0, "{out}");
    let module_path = f.cfg().join("modules/imperative.txt");
    let module = std::fs::read_to_string(&module_path).unwrap_or_default();
    assert!(
        module.contains("repo:apt:myrepo@url=https://example.com/repo"),
        "`repo add` left no declaration in {}:\n{module}\n{out}",
        module_path.display()
    );
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        logged.contains("add-apt-repository") && logged.contains("https://example.com/repo"),
        "the repo phase did not call the manager:\n{logged}\n{out}"
    );

    let locks = f.cfg().join("locks");
    let extras_says_repo = std::fs::read_dir(&locks)
        .map(|rd| {
            rd.flatten().any(|e| {
                std::fs::read_to_string(e.path())
                    .map(|body| body.contains("kind = \"repo\"") && body.contains("apt:myrepo"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    assert!(
        extras_says_repo,
        "the placed repo was not recorded in the extras ledger under {}:\n{out}",
        locks.display()
    );

    let _ = std::fs::remove_file(&log);
    let (out, code) = f.run_with_path(&stubs, &["repo", "remove", "myrepo", "--backend", "apt"]);
    assert_eq!(code, 0, "{out}");
    let module = std::fs::read_to_string(&module_path).unwrap_or_default();
    assert!(
        !module.contains("repo:apt:myrepo"),
        "`repo remove` left the declaration in {}:\n{module}\n{out}",
        module_path.display()
    );
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        logged.contains("--remove") && logged.contains("https://example.com/repo"),
        "`repo remove` did not undo the address the add was given:\n{logged}\n{out}"
    );
}

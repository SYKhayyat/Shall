//! **A sync that added a repository does not report `already up to date`.**
//!
//! The repository phase ran before the resource diff was computed, so the repo was already in
//! effect by the time the diff was taken: `place` was empty, `applied` was zero, and the summary
//! claimed nothing had changed right after `add-apt-repository` ran (#358).
#[cfg(target_os = "linux")]
#[test]
fn a_repository_added_by_sync_is_reported_as_placed() {
    use crate::harness::Fixture;
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("audit-repo-placed");
    f.write("priority", "apt\n");
    f.write(
        "modules/starter.txt",
        "repo:apt:myrepo @url=https://example.com/repo\n",
    );
    let stubs = f.root.join("stubs");
    std::fs::create_dir_all(&stubs).unwrap();
    let marker = f.root.join("repo-added");
    let log = f.root.join("repo.log");
    let scripts = [
        ("apt", "#!/bin/sh\nexit 0\n".to_string()),
        ("apt-get", "#!/bin/sh\nexit 0\n".to_string()),
        ("dpkg-query", "#!/bin/sh\nexit 0\n".to_string()),
        (
            "add-apt-repository",
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\ntouch '{}'\nexit 0\n",
                log.display(),
                marker.display()
            ),
        ),
        (
            "sh",
            format!(
                "#!/bin/sh\ncase \"$2\" in *sources.list*) if [ -f '{}' ]; then echo 'deb https://example.com/repo ./'; fi;; esac\nexit 0\n",
                marker.display()
            ),
        ),
        (
            "sudo",
            "#!/bin/sh\nif [ \"$1\" = \"-n\" ]; then shift; fi\nif [ \"$1\" = \"-v\" ]; then exit 0; fi\nexec \"$@\"\n"
                .to_string(),
        ),
    ];
    for (name, body) in scripts {
        let path = stubs.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let (out, code) = f.run_with_path(&stubs, &["-y", "sync"]);
    assert_eq!(code, 0, "{out}");
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        logged.contains("https://example.com/repo"),
        "the repository was not added at all:\n{logged}\n{out}"
    );
    assert!(
        out.contains("repo:apt:myrepo"),
        "the run added the repository and never named it as placed:\n{out}"
    );
    assert!(
        !out.contains("already up to date"),
        "the run added a repository and reported nothing changed:\n{out}"
    );
}

//! P3: a manager that fails to list or clean must not turn into exit 0 over a sentence that
//! says there was nothing to do (`No orphaned packages.` / `No backend on this machine has a
//! cache to clear.`).

#[cfg(target_os = "linux")]
#[test]
fn a_failing_apt_makes_clean_cache_and_remove_orphans_exit_nonzero() {
    use crate::harness::Fixture;
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("audit-failing-manager");
    f.write("priority", "apt\n");
    let stubs = f.root.join("stubs");
    std::fs::create_dir_all(&stubs).unwrap();
    let scripts = [
        ("apt", "#!/bin/sh\nexit 0\n"),
        (
            "sudo",
            "#!/bin/sh\nif [ \"$1\" = \"-n\" ]; then shift; fi\nif [ \"$1\" = \"-v\" ]; then exit 0; fi\nexec \"$@\"\n",
        ),
        // Silence on both streams is the failure `run_output` does not turn into an empty
        // answer; a noisy stderr is the separate read-policy case this test is not about.
        ("apt-get", "#!/bin/sh\nexit 1\n"),
    ];
    for (name, body) in scripts {
        let path = stubs.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let (out, code) = f.run_with_path(&stubs, &["clean-cache"]);
    assert_ne!(
        code, 0,
        "a failed `apt-get clean` was reported as success:\n{out}"
    );
    assert!(
        out.contains("could not clear"),
        "the failure was not named:\n{out}"
    );

    let (out, code) = f.run_with_path(&stubs, &["remove-orphans"]);
    assert_ne!(
        code, 0,
        "a failed orphan listing was reported as success:\n{out}"
    );
    assert!(
        out.contains("could not list orphans"),
        "the failed listing was not named:\n{out}"
    );
}

//! `purge-undeclared --skip-protected` keeps the packages the guard blocks and removes the rest.
//!
//! The bare command still refuses the whole set (the sibling test next door); the flag is the
//! explicit opt-in to the split, and the list that is printed, counted and handed to the engine
//! is the guard-allowed one.

#[cfg(unix)]
mod unix_only {
    use crate::harness::Fixture;
    use std::os::unix::fs::PermissionsExt;

    fn stub_cargo_with(f: &Fixture, calls: &std::path::Path, body: &str) {
        let stub = f.root.join("stub-bin");
        std::fs::create_dir_all(&stub).unwrap();
        let script = stub.join("cargo");
        let log = calls.display();
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 printf '%s\\n' \"$*\" >> '{log}'\n\
                 {body}"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn list_body() -> &'static str {
        "case \"$1\" in\n\
         install)\n\
           if [ \"$2\" = \"--list\" ]; then\n\
             printf 'bash v5.2.0 (/t):\\n    bash\\nleftover v1.0.0 (/t):\\n    leftover\\n'\n\
           fi\n\
           exit 0 ;;\n\
         esac\n\
         exit 0\n"
    }

    fn fixture(name: &str) -> Fixture {
        let f = Fixture::new(name);
        f.write("priority", "cargo\n");
        // The ratio would refuse one removal against nothing managed; the test is about the
        // flag, so protection is the only rule left to exercise.
        f.write("preferences.toml", "[guard]\npurge_ratio = 0.0\n");
        f
    }

    /// (a) The flag keeps `cargo:bash` — a default protected package — and removes `leftover`.
    #[test]
    fn the_flag_keeps_the_protected_package_and_removes_the_rest() {
        let f = fixture("purge-skip-protected-removes");
        let calls = f.root.join("calls.log");
        stub_cargo_with(&f, &calls, list_body());

        let (out, code) = f.run_with_path(
            &f.root.join("stub-bin"),
            &["-y", "purge-undeclared", "--skip-protected"],
        );
        assert_eq!(
            code, 0,
            "`purge-undeclared --skip-protected` should remove the allowed package and exit 0:\n{out}"
        );
        assert!(
            out.contains("Kept") && out.contains("cargo:bash"),
            "the protected package was not listed under the kept heading:\n{out}"
        );
        assert!(
            out.to_lowercase().contains("protected"),
            "the kept list did not carry the guard's reason:\n{out}"
        );

        let recorded = std::fs::read_to_string(&calls).unwrap_or_default();
        assert!(
            recorded.contains("uninstall -- leftover"),
            "the stub never saw the removal of the allowed package:\n{recorded}"
        );
        assert!(
            !recorded.contains("uninstall -- bash"),
            "the flag caused the protected package to be handed to the manager:\n{recorded}"
        );
    }

    /// (b) The dry-run count is the allowed list's count, not the whole undeclared set's.
    #[test]
    fn the_dry_run_count_matches_the_allowed_list() {
        let f = fixture("purge-skip-protected-count");
        let calls = f.root.join("calls.log");
        stub_cargo_with(&f, &calls, list_body());

        let (out, code) = f.run_with_path(
            &f.root.join("stub-bin"),
            &["purge-undeclared", "--skip-protected", "--dry-run"],
        );
        assert_eq!(code, 0, "the dry run should exit 0:\n{out}");
        assert!(
            out.contains("This will remove 1:"),
            "the preview counted something other than the one allowed package:\n{out}"
        );
        assert!(
            out.contains("cargo:leftover") && out.contains("Kept") && out.contains("cargo:bash"),
            "the preview did not separate the removed from the kept package:\n{out}"
        );
        let recorded = std::fs::read_to_string(&calls).unwrap_or_default();
        assert!(
            !recorded.contains("uninstall"),
            "a dry run handed a removal to the manager:\n{recorded}"
        );
    }
}

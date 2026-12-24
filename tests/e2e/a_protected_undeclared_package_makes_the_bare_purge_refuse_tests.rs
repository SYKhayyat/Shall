//! `shall -y purge-undeclared` on a machine that has a protected package nobody declared must
//! refuse, not remove everything else around it.
//!
//! The regression (677d5dcf): the guard-allowed list was dropped before `vet_deliberate`, so the
//! protected package never reached the guard, the purge was allowed, and a machine with one
//! protected undeclared package mass-removed the rest. docker/integration/run-in-container.sh
//! asserts the contract after `adopt`: the bare command exits 3 and names its rule.
//!
//! This runs the built binary against a stub `cargo` that reports `bash` — a default protected
//! package — installed and undeclared, with the ratio check turned off so protection is the only
//! rule that can refuse.

use crate::harness::Fixture;

#[cfg(unix)]
#[test]
fn a_protected_undeclared_package_makes_the_bare_purge_refuse() {
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new("purge-protected-undeclared");
    f.write("priority", "cargo\n");
    // The ratio check would also refuse (one undeclared package, nothing managed); turning it
    // off leaves the protected rule as the only possible reason this command says no.
    f.write("preferences.toml", "[guard]\npurge_ratio = 0.0\n");

    let stub = f.root.join("stub-bin");
    std::fs::create_dir_all(&stub).unwrap();
    let script = stub.join("cargo");
    std::fs::write(
        &script,
        "#!/bin/sh\n\
         case \"$1\" in\n\
         install)\n\
           if [ \"$2\" = \"--list\" ]; then\n\
             printf 'bash v5.2.0 (/t):\\n    bash\\n'\n\
           fi\n\
           exit 0 ;;\n\
         esac\n\
         exit 0\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (out, code) = f.run_with_path(&stub, &["-y", "purge-undeclared"]);
    assert_eq!(
        code, 3,
        "`shall -y purge-undeclared` did not refuse with exit 3 while `cargo:bash` is protected \
         and undeclared; it exited {code}:\n{out}"
    );
    assert!(
        out.contains("cargo:bash") && out.to_lowercase().contains("protected"),
        "the refusal did not name the protected package it refused:\n{out}"
    );
    assert!(
        out.contains("--skip-protected"),
        "the whole-set refusal did not name --skip-protected as one way forward:\n{out}"
    );
}

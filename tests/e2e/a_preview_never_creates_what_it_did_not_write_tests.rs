//! Audit 2026-12-20: preview promises that were not kept by the filesystem.
//!
//! Each case names a preview that was asked to write nothing and did write, or a real export
//! that wrote nothing. They run as the real binary so the config/executor boundary is the one
//! the user meets, not a directly constructed Config.

use crate::harness::Fixture;

#[test]
fn a_script_export_preview_writes_no_artifact_and_says_would_write() {
    let f = Fixture::new("audit-preview-script");
    f.write_module("cargo:hexyl\n");
    let out_dir = f.root.join("artifact");

    let (out, code) = f.run(&[
        "--dry-run",
        "export",
        "--from-declaration",
        "--format",
        "bash",
        "--out",
        out_dir.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        !out_dir.join("bootstrap.sh").exists(),
        "`--dry-run export --format bash` wrote bootstrap.sh:\n{out}"
    );
    assert!(
        out.contains("would write") && out.contains("bootstrap.sh"),
        "the preview did not say what it would write:\n{out}"
    );

    let (out, code) = f.run(&[
        "export",
        "--from-declaration",
        "--format",
        "bash",
        "--out",
        out_dir.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out_dir.join("bootstrap.sh").is_file(),
        "the real script export wrote nothing:\n{out}"
    );
}

#[test]
fn a_native_nix_manifest_is_written_without_dry_run_and_previewed_with_it() {
    let f = Fixture::new("audit-export-nix");
    let registry = f.data().join("registry.json");
    std::fs::write(
        &registry,
        r#"{"packages":[{"name":"hello","backend":"nix","version":"2.18",
            "installed_at":1700000000,"expires_at":null,"options":{},
            "source":"modules/starter.txt:1","is_transient":false,"session_id":null}],
            "active_session_id":null,"suspensions":[],"held":[]}"#,
    )
    .unwrap();

    let out_dir = f.root.join("nix-out");
    let (out, code) = f.run(&[
        "export",
        "--format",
        "nix",
        "--out",
        out_dir.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");
    let manifest = out_dir.join("shall-packages.nix");
    assert!(
        manifest.is_file(),
        "native `export --format nix` wrote no manifest:\n{out}"
    );
    let body = std::fs::read_to_string(&manifest).unwrap();
    assert!(body.contains("hello"), "{body}");

    let preview_dir = f.root.join("nix-preview");
    let (out, code) = f.run(&[
        "--dry-run",
        "export",
        "--format",
        "nix",
        "--out",
        preview_dir.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        !preview_dir.join("shall-packages.nix").exists(),
        "`--dry-run export --format nix` wrote the manifest:\n{out}"
    );
    assert!(
        out.contains("would write"),
        "the native preview did not say it would write:\n{out}"
    );
}

#[test]
fn a_reader_check_does_not_create_the_shim_bin_directory() {
    let f = Fixture::new("audit-check-shim");
    f.write_module("shim:shall-audit-test-shim\n");
    let bin = f.root.join(".local/bin");
    assert!(!bin.exists(), "fixture started with {}", bin.display());

    let (out, _) = f.run(&["check", "drift"]);
    assert!(
        !bin.exists(),
        "`check drift` created the shim bin directory:\n{out}"
    );

    let (out, _) = f.run(&["--dry-run", "sync"]);
    assert!(
        !bin.exists(),
        "`--dry-run sync` created the shim bin directory:\n{out}"
    );
}

#[test]
fn a_restore_preview_says_would_restore_and_writes_nothing() {
    let f = Fixture::new("audit-restore-preview");
    let bundle = f.root.join("bundle");
    std::fs::create_dir_all(bundle.join("modules")).unwrap();
    std::fs::write(bundle.join("modules/starter.txt"), "cargo:bat\n").unwrap();
    let old = std::fs::read_to_string(f.cfg().join("modules/starter.txt")).unwrap_or_default();

    let (out, code) = f.run(&["--dry-run", "restore", "--force", bundle.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("would restore") && !out.contains("Restored "),
        "the preview was reported in the past tense:\n{out}"
    );
    let after = std::fs::read_to_string(f.cfg().join("modules/starter.txt")).unwrap_or_default();
    assert_eq!(after, old, "the preview changed a config file:\n{out}");
}
